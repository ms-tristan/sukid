//! The harness: a real server and headless clients in one process, updated in turn, with the
//! inputs and messages tests send and the queries of what each of them sees.

use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use core::time::Duration;
use lightyear::netcode::generate_key;
use lightyear::prelude::client::input::InputSystems;
use lightyear::prelude::input::native::{ActionState, InputMarker};
use lightyear::prelude::*;
use std::net::{TcpListener, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::Instant;
use sukid_client::ClientNetworkPlugin;
use sukid_client::connection::{ConnectionStatus, JoinServer, ServerAddress};
use sukid_server::{Population, Save, ServerListenAddr, ServerPlugin, ServerSettings};
use sukid_shared::aim::Aim;
use sukid_shared::arena::Arena;
use sukid_shared::chat::ChatLine;
use sukid_shared::explosions::Explosion;
use sukid_shared::hits::HitConfirmed;
use sukid_shared::inventory::{HotbarSlot, Inventory, SelectedSlot};
use sukid_shared::items::ItemKind;
use sukid_shared::map::Map;
use sukid_shared::names::PlayerName;
use sukid_shared::npc::{Npc, NpcKind};
use sukid_shared::pack::MapPack;
use sukid_shared::paint::PaintedEyes;
use sukid_shared::player::eye_position;
use sukid_shared::props::{Grabbed, PropKind};
use sukid_shared::protocol::{
    Actions, FramePosition, Health, PlayerId, PlayerInput, Position, Stance, Traversal,
};
use sukid_shared::ragdoll::{Corpse, Remains};
use sukid_shared::sky::Sky;
use sukid_shared::train::Crash;
use sukid_shared::voice::VoiceFrame;

const TIMEOUT: Duration = Duration::from_secs(10);

/// The input a test client sends for every entity it marked with an `InputMarker`.
#[derive(Resource, Default)]
struct TestInput(PlayerInput);

fn send_test_input(
    input: Res<TestInput>,
    mut states: Query<&mut ActionState<PlayerInput>, With<InputMarker<PlayerInput>>>,
) {
    for mut state in &mut states {
        state.0 = input.0;
    }
}

/// The messages of a kind a test client received, in order.
#[derive(Resource)]
struct Inbox<M>(Vec<M>);

impl<M> Default for Inbox<M> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

fn collect<M: Send + Sync + 'static>(
    mut receivers: Query<&mut MessageReceiver<M>>,
    mut inbox: ResMut<Inbox<M>>,
) {
    for mut receiver in &mut receivers {
        inbox.0.extend(receiver.receive());
    }
}

/// A port of localhost free for both TCP and UDP, which no other test gets. It is below those the
/// OS hands out: any test's client may hold one of those in UDP that is free in TCP, and the server
/// needs both.
pub(crate) fn free_port() -> u16 {
    static NEXT: AtomicU16 = AtomicU16::new(0);
    // Two runs of the tests at once start apart.
    let run = (std::process::id() % 100) as u16 * 100;
    (0..10_000)
        .map(|_| 20_000 + (run + NEXT.fetch_add(1, Ordering::Relaxed)) % 10_000)
        .find(|&port| {
            TcpListener::bind(("127.0.0.1", port)).is_ok()
                && UdpSocket::bind(("127.0.0.1", port)).is_ok()
        })
        .expect("a free port")
}

/// A folder of its own for a test's save, empty.
pub(crate) fn folder(test: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("sukid-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    folder
}

pub(crate) struct Harness {
    pub(crate) server: App,
    pub(crate) port: u16,
    pub(crate) clients: Vec<App>,
}

impl Harness {
    pub(crate) fn new() -> Self {
        Self::with_discovery(None)
    }

    pub(crate) fn with_discovery(discovery: Option<std::net::SocketAddr>) -> Self {
        Self::with(
            discovery,
            Population::none(),
            MapPack::of(Map::town_square()),
        )
    }

    /// A server running another map, where no creature lives but those the map places.
    pub(crate) fn with_map(map: Map) -> Self {
        Self::with(None, Population::none(), MapPack::of(map))
    }

    /// The game saved in `folder`, or a new one on `map` saved there.
    pub(crate) fn with_save(map: Map, folder: &Path) -> Self {
        Self::of(Self::saved(map, folder, free_port()))
    }

    /// Starts the server again where it was, as its binary does, for the game saved in `folder`, or a new
    /// one on `map`.
    pub(crate) fn restart(&mut self, map: Map, folder: &Path) {
        // The one before leaves its port first.
        self.server = App::new();
        self.server = Self::saved(map, folder, self.port);
    }

    fn saved(map: Map, folder: &Path, port: u16) -> App {
        let (save, pack) = Save::open(folder.to_owned(), || Ok(MapPack::of(map))).unwrap();
        Self::serve(port, None, Population::none(), pack, Some(save))
    }

    /// A server running a map that brings assets.
    pub(crate) fn with_pack(pack: MapPack) -> Self {
        Self::with(None, Population::none(), pack)
    }

    /// A server where `npcs` live, nothing else.
    pub(crate) fn with_npcs(npcs: Population) -> Self {
        Self::with(None, npcs, MapPack::of(Map::town_square()))
    }

    pub(crate) fn with(
        discovery: Option<std::net::SocketAddr>,
        npcs: Population,
        pack: MapPack,
    ) -> Self {
        Self::of(Self::serve(free_port(), discovery, npcs, pack, None))
    }

    fn serve(
        port: u16,
        discovery: Option<std::net::SocketAddr>,
        npcs: Population,
        pack: MapPack,
        save: Option<Save>,
    ) -> App {
        let mut server = App::new();
        server.add_plugins((MinimalPlugins, StatesPlugin));
        server.add_plugins(ServerPlugin {
            settings: ServerSettings {
                bind: ([127, 0, 0, 1], port).into(),
                max_players: 4,
                name: "Test".into(),
                discovery,
                private_key: generate_key(),
                npcs,
                map: pack.map,
                assets: pack.assets,
                day_seconds: sukid_shared::sky::DEFAULT_DAY_SECONDS,
                save,
            },
        });
        server.finish();
        server.cleanup();
        server.update();
        server
    }

    fn of(server: App) -> Self {
        let port = server.world().resource::<ServerListenAddr>().0.port();
        Self {
            server,
            port,
            clients: Vec::new(),
        }
    }

    /// The server's arena: what the rules collide with.
    pub(crate) fn arena(&self) -> &Arena {
        self.server.world().resource::<Arena>()
    }

    pub(crate) fn add_client(&mut self) -> usize {
        self.add_named_client("Tester", None)
    }

    fn add_named_client(&mut self, name: &str, conditions: Option<LinkConditionerConfig>) -> usize {
        let mut client = App::new();
        client.add_plugins((MinimalPlugins, StatesPlugin));
        client.add_plugins(ClientNetworkPlugin {
            server: ServerAddress::default(),
            link_conditions: conditions,
        });
        client.init_resource::<TestInput>();
        client.add_systems(
            FixedPreUpdate,
            send_test_input.in_set(InputSystems::WriteClientInputs),
        );
        client.init_resource::<Inbox<ChatLine>>();
        client.init_resource::<Inbox<VoiceFrame>>();
        client.init_resource::<Inbox<Explosion>>();
        client.init_resource::<Inbox<HitConfirmed>>();
        client.init_resource::<Inbox<Crash>>();
        client.init_resource::<Inbox<Sky>>();
        client.init_resource::<Inbox<PaintedEyes>>();
        client.add_systems(
            Update,
            (
                collect::<ChatLine>,
                collect::<VoiceFrame>,
                collect::<Explosion>,
                collect::<HitConfirmed>,
                collect::<Crash>,
                collect::<Sky>,
                collect::<PaintedEyes>,
            ),
        );
        client.finish();
        client.cleanup();
        let server = ServerAddress {
            host: "127.0.0.1".into(),
            port: self.port,
        };
        let name = PlayerName::new(name).unwrap();
        client.world_mut().trigger(JoinServer { server, name });
        self.clients.push(client);
        self.clients.len() - 1
    }

    pub(crate) fn update(&mut self) {
        self.server.update();
        for client in &mut self.clients {
            client.update();
        }
        std::thread::sleep(Duration::from_millis(2));
    }

    pub(crate) fn run_for(&mut self, duration: Duration) {
        let deadline = Instant::now() + duration;
        while Instant::now() < deadline {
            self.update();
        }
    }

    pub(crate) fn run_until(&mut self, what: &str, condition: impl FnMut(&mut Self) -> bool) {
        self.run_until_within(TIMEOUT, what, condition);
    }

    /// As [`Self::run_until`], for what takes longer than its usual timeout.
    pub(crate) fn run_until_within(
        &mut self,
        timeout: Duration,
        what: &str,
        mut condition: impl FnMut(&mut Self) -> bool,
    ) {
        let deadline = Instant::now() + timeout;
        while !condition(self) {
            assert!(Instant::now() < deadline, "timed out waiting for: {what}");
            self.update();
        }
    }

    pub(crate) fn status(&self, client: usize) -> ConnectionStatus {
        self.clients[client]
            .world()
            .resource::<ConnectionStatus>()
            .clone()
    }

    pub(crate) fn set_input(&mut self, client: usize, direction: Vec2) {
        self.set_input_with_actions(client, direction, Actions::NONE);
    }

    pub(crate) fn set_input_with_actions(
        &mut self,
        client: usize,
        direction: Vec2,
        actions: Actions,
    ) {
        self.clients[client]
            .world_mut()
            .resource_mut::<TestInput>()
            .0 = PlayerInput::new(direction, actions);
    }

    pub(crate) fn send(&mut self, client: usize, input: PlayerInput) {
        self.clients[client]
            .world_mut()
            .resource_mut::<TestInput>()
            .0 = input;
    }

    /// The world of a client, or of the server.
    pub(crate) fn world_mut(&mut self, client: Option<usize>) -> &mut World {
        match client {
            Some(client) => self.clients[client].world_mut(),
            None => self.server.world_mut(),
        }
    }

    /// A component of a player, as seen by the server, or by a client.
    pub(crate) fn player<C: Component + Clone>(
        &mut self,
        client: Option<usize>,
        peer: PeerId,
    ) -> Option<C> {
        let world = self.world_mut(client);
        let mut query = world.query::<(&PlayerId, &C)>();
        query
            .iter(world)
            .find(|(id, _)| id.0 == peer)
            .map(|(_, component)| component.clone())
    }

    /// The stance of a player, as seen by the server, or by a client.
    pub(crate) fn stance(&mut self, client: Option<usize>, peer: PeerId) -> Option<Stance> {
        self.player(client, peer)
    }

    /// Connects a client, and waits for it to control its player.
    pub(crate) fn join(&mut self) -> (usize, PeerId) {
        self.join_as("Tester")
    }

    pub(crate) fn join_as(&mut self, name: &str) -> (usize, PeerId) {
        let joined = self.join_through(name, None);
        self.woken(joined)
    }

    /// Connects a client whose network is as bad as `conditions` say (on what it receives).
    pub(crate) fn join_over(&mut self, conditions: LinkConditionerConfig) -> (usize, PeerId) {
        let joined = self.join_through("Tester", Some(conditions));
        self.woken(joined)
    }

    /// Connects a client whose player wakes as players do, lying down.
    pub(crate) fn join_waking(&mut self) -> (usize, PeerId) {
        self.join_through("Tester", None)
    }

    /// Has a player who joined on its feet at once: the tests that don't look at waking don't wait for it.
    fn woken(&mut self, (client, peer): (usize, PeerId)) -> (usize, PeerId) {
        let (entity, _) = self.server_player(peer).unwrap();
        self.server
            .world_mut()
            .entity_mut(entity)
            .insert(Traversal::Free);
        self.run_until("the client to see its player awake", |h| {
            h.player::<Traversal>(Some(client), peer) == Some(Traversal::Free)
        });
        (client, peer)
    }

    fn join_through(
        &mut self,
        name: &str,
        conditions: Option<LinkConditionerConfig>,
    ) -> (usize, PeerId) {
        let client = self.add_named_client(name, conditions);
        self.run_until("the client to connect", |h| {
            h.status(client) == ConnectionStatus::Connected
        });
        let peer = self.peer_id(client).unwrap();
        self.run_until("the client to receive its predicted player", |h| {
            h.client_player(client, peer)
                .is_some_and(|(_, _, predicted)| predicted)
        });
        (client, peer)
    }

    /// Moves a player on the server, onto the ground, and waits for its client to know.
    pub(crate) fn teleport(&mut self, client: usize, peer: PeerId, position: Vec3) {
        let position = position.with_y(self.arena().ground(position));
        let (entity, _) = self.server_player(peer).unwrap();
        // Out of the car it rides, if any.
        self.server
            .world_mut()
            .entity_mut(entity)
            .insert((Position(position), FramePosition::world(position)));
        // Where it shows it: a correction eases the jump there.
        self.run_until("the client to show its player there", |h| {
            h.player::<FramePosition>(Some(client), peer)
                .is_some_and(|shown| shown.car.is_none() && shown.feet.distance(position) < 0.02)
        });
    }

    /// Every prop of a kind, as seen by the server, or by a client.
    pub(crate) fn props(&mut self, client: Option<usize>, kind: PropKind) -> Vec<(Entity, Vec3)> {
        let world = self.world_mut(client);
        let mut query = world.query::<(Entity, &PropKind, &Position)>();
        query
            .iter(world)
            .filter(|(_, prop, _)| **prop == kind)
            .map(|(entity, _, position)| (entity, position.0))
            .collect()
    }

    /// The prop of a kind that is closest to a point, as seen by the server, or by a client.
    pub(crate) fn prop_near(
        &mut self,
        client: Option<usize>,
        kind: PropKind,
        point: Vec3,
    ) -> Option<(Entity, Vec3)> {
        self.props(client, kind)
            .into_iter()
            .min_by(|(_, a), (_, b)| a.distance(point).total_cmp(&b.distance(point)))
    }

    /// Where the server has a given prop.
    pub(crate) fn server_prop(&mut self, prop: Entity) -> Vec3 {
        self.server.world().get::<Position>(prop).unwrap().0
    }

    /// Who holds a prop, according to the server.
    pub(crate) fn holder(&mut self, prop: Entity) -> Option<PeerId> {
        self.server
            .world()
            .get::<Grabbed>(prop)
            .map(|grabbed| grabbed.by)
    }

    /// The input of a player standing still and aiming at a point.
    pub(crate) fn aiming_at(&mut self, client: usize, peer: PeerId, point: Vec3) -> PlayerInput {
        let (_, feet, _) = self.client_player(client, peer).unwrap();
        let eye = eye_position(feet, Stance::Standing);
        PlayerInput::default().with_aim(Aim::from_direction(point - eye))
    }

    /// Presses a button for a moment, keeping the rest of the input.
    pub(crate) fn press(&mut self, client: usize, input: PlayerInput, actions: Actions) {
        self.send(client, input.holding(actions));
        self.run_for(Duration::from_millis(100));
        self.send(client, input);
        self.run_for(Duration::from_millis(200));
    }

    pub(crate) fn held_item(&mut self, client: Option<usize>, peer: PeerId) -> Option<ItemKind> {
        let inventory: Inventory = self.player(client, peer)?;
        let selected: SelectedSlot = self.player(client, peer)?;
        inventory.get(selected.0)
    }

    /// The id the server assigned to a client.
    pub(crate) fn peer_id(&mut self, client: usize) -> Option<PeerId> {
        let world = self.clients[client].world_mut();
        let mut query = world.query_filtered::<&LocalId, (With<Client>, With<Connected>)>();
        query.single(world).ok().map(|id| id.0)
    }

    /// A player as seen by the server: its entity and position.
    pub(crate) fn server_player(&mut self, peer: PeerId) -> Option<(Entity, Vec3)> {
        let world = self.server.world_mut();
        let mut query = world.query::<(Entity, &PlayerId, &Position)>();
        query
            .iter(world)
            .find(|(_, id, _)| id.0 == peer)
            .map(|(entity, _, position)| (entity, position.0))
    }

    /// A player's health as seen by the server.
    pub(crate) fn server_health(&mut self, peer: PeerId) -> Option<f32> {
        let world = self.server.world_mut();
        let mut query = world.query::<(&PlayerId, &Health)>();
        query
            .iter(world)
            .find(|(id, _)| id.0 == peer)
            .map(|(_, health)| health.current())
    }

    /// A player's health as seen by a client.
    pub(crate) fn client_health(&mut self, client: usize, peer: PeerId) -> Option<f32> {
        let world = self.clients[client].world_mut();
        let mut query = world.query::<(&PlayerId, &Health)>();
        query
            .iter(world)
            .find(|(id, _)| id.0 == peer)
            .map(|(_, health)| health.current())
    }

    /// Sends a message from a client to the server, as the game would.
    pub(crate) fn send_message<M: Send + Sync + 'static, C: Send + Sync + 'static>(
        &mut self,
        client: usize,
        message: M,
    ) {
        let world = self.clients[client].world_mut();
        let mut query = world.query_filtered::<&mut MessageSender<M>, With<Client>>();
        query.single_mut(world).unwrap().send::<C>(message);
    }

    /// The chat lines a client received.
    pub(crate) fn chat(&self, client: usize) -> &[ChatLine] {
        &self.clients[client].world().resource::<Inbox<ChatLine>>().0
    }

    /// The voice frames a client received.
    pub(crate) fn voices(&self, client: usize) -> &[VoiceFrame] {
        &self.clients[client]
            .world()
            .resource::<Inbox<VoiceFrame>>()
            .0
    }

    /// Every creature of a kind, as seen by the server, or by a client: its entity and position.
    pub(crate) fn creatures(
        &mut self,
        client: Option<usize>,
        kind: NpcKind,
    ) -> Vec<(Entity, Vec3)> {
        let world = self.world_mut(client);
        let mut query = world.query::<(Entity, &Npc, &Position)>();
        query
            .iter(world)
            .filter(|(_, npc, _)| npc.kind == kind)
            .map(|(entity, _, position)| (entity, position.0))
            .collect()
    }

    /// A component of the only creature of a kind, as seen by the server, or by a client.
    pub(crate) fn creature<C: Component + Clone>(
        &mut self,
        client: Option<usize>,
        kind: NpcKind,
    ) -> Option<C> {
        let world = self.world_mut(client);
        let mut query = world.query::<(&Npc, &C)>();
        query
            .iter(world)
            .find(|(npc, _)| npc.kind == kind)
            .map(|(_, component)| component.clone())
    }

    /// Moves a creature on the server, onto the ground.
    pub(crate) fn place(&mut self, creature: Entity, position: Vec3) -> Vec3 {
        let position = position.with_y(self.arena().ground(position));
        let world = self.server.world_mut();
        world.entity_mut(creature).get_mut::<Position>().unwrap().0 = position;
        position
    }

    /// The parts of the bodies a kind of creature left, as seen by the server, or by a client.
    pub(crate) fn creature_remains(&mut self, client: Option<usize>, kind: NpcKind) -> usize {
        let world = self.world_mut(client);
        let mut query = world.query::<(&Corpse, &PropKind)>();
        query
            .iter(world)
            .filter(|(corpse, _)| matches!(corpse.of, Remains::Npc(npc) if npc.kind == kind))
            .count()
    }

    /// Gives a player an inventory, on the server, and waits for its client to know.
    pub(crate) fn equip(&mut self, client: usize, peer: PeerId, inventory: Inventory) {
        let (entity, _) = self.server_player(peer).unwrap();
        self.server
            .world_mut()
            .entity_mut(entity)
            .insert(inventory.clone());
        self.run_until("the client to know what its player carries", |h| {
            h.player::<Inventory>(Some(client), peer).as_ref() == Some(&inventory)
        });
    }

    /// The rounds in the magazine of a player's gun in hand, and those of its kind it carries, as
    /// seen by the server, or by a client.
    pub(crate) fn rounds(&mut self, client: Option<usize>, peer: PeerId) -> Option<(u16, u16)> {
        let inventory: Inventory = self.player(client, peer)?;
        let selected: SelectedSlot = self.player(client, peer)?;
        let gun = inventory.carried(selected.0)?;
        let carried = inventory.ammunition().rounds(gun.item.magazine()?.ammo);
        Some((gun.loaded, carried))
    }

    /// The explosions a client was told about.
    pub(crate) fn explosions(&self, client: usize) -> &[Explosion] {
        &self.clients[client]
            .world()
            .resource::<Inbox<Explosion>>()
            .0
    }

    /// What the trains hit, as a client was told.
    pub(crate) fn crashes(&self, client: usize) -> &[Crash] {
        &self.clients[client].world().resource::<Inbox<Crash>>().0
    }

    /// The skies (time of day and weather) the server told a client about.
    pub(crate) fn skies(&self, client: usize) -> &[Sky] {
        &self.clients[client].world().resource::<Inbox<Sky>>().0
    }

    /// The hit confirmations a client received: the shots of its player that hurt someone.
    pub(crate) fn hit_confirmations(&self, client: usize) -> &[HitConfirmed] {
        &self.clients[client]
            .world()
            .resource::<Inbox<HitConfirmed>>()
            .0
    }

    /// The paint the server said a client got in the eyes.
    pub(crate) fn painted_eyes(&self, client: usize) -> &[PaintedEyes] {
        &self.clients[client]
            .world()
            .resource::<Inbox<PaintedEyes>>()
            .0
    }

    /// A player as seen by a client: its entity, position, and whether it's predicted.
    pub(crate) fn client_player(
        &mut self,
        client: usize,
        peer: PeerId,
    ) -> Option<(Entity, Vec3, bool)> {
        let world = self.clients[client].world_mut();
        let mut query = world.query::<(Entity, &PlayerId, &Position, Has<Predicted>)>();
        query
            .iter(world)
            .find(|(_, id, ..)| id.0 == peer)
            .map(|(entity, _, position, predicted)| (entity, position.0, predicted))
    }
}

pub(crate) fn slot(index: usize) -> HotbarSlot {
    HotbarSlot::new(index).unwrap()
}

/// The same input, holding buttons down.
pub(crate) trait HoldingButtons {
    fn holding(self, actions: Actions) -> PlayerInput;
}

impl HoldingButtons for PlayerInput {
    fn holding(self, actions: Actions) -> PlayerInput {
        PlayerInput::new(self.direction(), actions)
            .with_aim(self.aim())
            .with_slot(self.slot())
    }
}
