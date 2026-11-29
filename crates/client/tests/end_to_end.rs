//! End-to-end test: a real server and headless clients, talking over sockets on localhost.

use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use core::time::Duration;
use lightyear::netcode::generate_key;
use lightyear::prelude::client::input::InputSystems;
use lightyear::prelude::input::native::{ActionState, InputMarker};
use lightyear::prelude::server::LinkOf;
use lightyear::prelude::*;
use std::io::ErrorKind;
use std::net::{TcpStream, UdpSocket};
use std::time::Instant;
use sukid_client::ClientNetworkPlugin;
use sukid_client::connection::{ConnectionStatus, JoinServer, LeaveServer, ServerAddress};
use sukid_client::discovery::{DiscoveryTargets, LanServers};
use sukid_server::{DiscoveryAddr, Population, ServerListenAddr, ServerPlugin, ServerSettings};
use sukid_shared::aim::Aim;
use sukid_shared::arena::Arena;
use sukid_shared::chat::{ChatChannel, ChatLine, SendChat};
use sukid_shared::city::{DROP_TOWER_TOP, TRAINING_WALL_HEIGHTS, training_wall_foot};
use sukid_shared::emotes::{Emote, EmoteKind, PlayEmote};
use sukid_shared::explosions::Explosion;
use sukid_shared::inventory::{HotbarSlot, Inventory, SLOT_COUNT, SelectedSlot};
use sukid_shared::items::{AmmoKind, ItemKind, LastUse, UseKind};
use sukid_shared::life::{DeathCause, Life};
use sukid_shared::map::Map;
use sukid_shared::names::PlayerName;
use sukid_shared::npc::{Activity, Npc, NpcKind, Pats};
use sukid_shared::pickups::PickupKind;
use sukid_shared::player::{
    GRAVITY, JUMP_SPEED, MAX_HEALTH, RADIUS, RUN_SPEED, WALK_SPEED, eye_position,
};
use sukid_shared::props::{Grabbed, PropKind};
use sukid_shared::protocol::{
    Actions, Health, Latency, Orientation, PlayerId, PlayerInput, Position, Stance, Traversal,
};
use sukid_shared::ragdoll::{Corpse, Remains, Skeleton};
use sukid_shared::voice::{
    BLOCK_BYTES, MAX_PACKET_BYTES, VOICE_RANGE, VoiceChannel, VoiceFrame, VoicePacket,
};

// 0.7 × RUN_SPEED is above WALK_SPEED: walking could not cover it.
const _: () = assert!(0.7 * RUN_SPEED > 1.1 * WALK_SPEED);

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

struct Harness {
    server: App,
    port: u16,
    clients: Vec<App>,
}

impl Harness {
    fn new() -> Self {
        Self::with_discovery(None)
    }

    fn with_discovery(discovery: Option<std::net::SocketAddr>) -> Self {
        Self::with(discovery, Population::none())
    }

    /// A server where `npcs` live, nothing else.
    fn with_npcs(npcs: Population) -> Self {
        Self::with(None, npcs)
    }

    fn with(discovery: Option<std::net::SocketAddr>, npcs: Population) -> Self {
        let mut server = App::new();
        server.add_plugins((MinimalPlugins, StatesPlugin));
        server.add_plugins(ServerPlugin {
            settings: ServerSettings {
                bind: "127.0.0.1:0".parse().unwrap(),
                max_players: 4,
                name: "Test".into(),
                discovery,
                private_key: generate_key(),
                npcs,
                map: Map::town_square(),
            },
        });
        server.finish();
        server.cleanup();
        server.update();
        let port = server.world().resource::<ServerListenAddr>().0.port();
        Self {
            server,
            port,
            clients: Vec::new(),
        }
    }

    /// The server's arena: what the rules collide with.
    fn arena(&self) -> &Arena {
        self.server.world().resource::<Arena>()
    }

    fn add_client(&mut self) -> usize {
        self.add_named_client("Tester")
    }

    fn add_named_client(&mut self, name: &str) -> usize {
        let mut client = App::new();
        client.add_plugins((MinimalPlugins, StatesPlugin));
        client.add_plugins(ClientNetworkPlugin {
            server: ServerAddress::default(),
            link_conditions: None,
        });
        client.init_resource::<TestInput>();
        client.add_systems(
            FixedPreUpdate,
            send_test_input.in_set(InputSystems::WriteClientInputs),
        );
        client.init_resource::<Inbox<ChatLine>>();
        client.init_resource::<Inbox<VoiceFrame>>();
        client.init_resource::<Inbox<Explosion>>();
        client.add_systems(
            Update,
            (
                collect::<ChatLine>,
                collect::<VoiceFrame>,
                collect::<Explosion>,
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

    fn update(&mut self) {
        self.server.update();
        for client in &mut self.clients {
            client.update();
        }
        std::thread::sleep(Duration::from_millis(2));
    }

    fn run_for(&mut self, duration: Duration) {
        let deadline = Instant::now() + duration;
        while Instant::now() < deadline {
            self.update();
        }
    }

    fn run_until(&mut self, what: &str, mut condition: impl FnMut(&mut Self) -> bool) {
        let deadline = Instant::now() + TIMEOUT;
        while !condition(self) {
            assert!(Instant::now() < deadline, "timed out waiting for: {what}");
            self.update();
        }
    }

    fn status(&self, client: usize) -> ConnectionStatus {
        self.clients[client]
            .world()
            .resource::<ConnectionStatus>()
            .clone()
    }

    fn set_input(&mut self, client: usize, direction: Vec2) {
        self.set_input_with_actions(client, direction, Actions::NONE);
    }

    fn set_input_with_actions(&mut self, client: usize, direction: Vec2, actions: Actions) {
        self.clients[client]
            .world_mut()
            .resource_mut::<TestInput>()
            .0 = PlayerInput::new(direction, actions);
    }

    fn send(&mut self, client: usize, input: PlayerInput) {
        self.clients[client]
            .world_mut()
            .resource_mut::<TestInput>()
            .0 = input;
    }

    /// The world of a client, or of the server.
    fn world_mut(&mut self, client: Option<usize>) -> &mut World {
        match client {
            Some(client) => self.clients[client].world_mut(),
            None => self.server.world_mut(),
        }
    }

    /// A component of a player, as seen by the server, or by a client.
    fn player<C: Component + Clone>(&mut self, client: Option<usize>, peer: PeerId) -> Option<C> {
        let world = self.world_mut(client);
        let mut query = world.query::<(&PlayerId, &C)>();
        query
            .iter(world)
            .find(|(id, _)| id.0 == peer)
            .map(|(_, component)| component.clone())
    }

    /// The stance of a player, as seen by the server, or by a client.
    fn stance(&mut self, client: Option<usize>, peer: PeerId) -> Option<Stance> {
        self.player(client, peer)
    }

    /// Connects a client, and waits for it to control its player.
    fn join(&mut self) -> (usize, PeerId) {
        self.join_as("Tester")
    }

    fn join_as(&mut self, name: &str) -> (usize, PeerId) {
        let client = self.add_named_client(name);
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
    fn teleport(&mut self, client: usize, peer: PeerId, position: Vec3) {
        let position = position.with_y(self.arena().ground(position));
        let (entity, _) = self.server_player(peer).unwrap();
        self.server
            .world_mut()
            .entity_mut(entity)
            .get_mut::<Position>()
            .unwrap()
            .0 = position;
        self.run_until("the client to know where its player is", |h| {
            h.client_player(client, peer)
                .is_some_and(|(_, predicted, _)| predicted.distance(position) < 0.02)
        });
    }

    /// Every prop of a kind, as seen by the server, or by a client.
    fn props(&mut self, client: Option<usize>, kind: PropKind) -> Vec<(Entity, Vec3)> {
        let world = self.world_mut(client);
        let mut query = world.query::<(Entity, &PropKind, &Position)>();
        query
            .iter(world)
            .filter(|(_, prop, _)| **prop == kind)
            .map(|(entity, _, position)| (entity, position.0))
            .collect()
    }

    /// The prop of a kind that is closest to a point, as seen by the server, or by a client.
    fn prop_near(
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
    fn server_prop(&mut self, prop: Entity) -> Vec3 {
        self.server.world().get::<Position>(prop).unwrap().0
    }

    /// Who holds a prop, according to the server.
    fn holder(&mut self, prop: Entity) -> Option<PeerId> {
        self.server
            .world()
            .get::<Grabbed>(prop)
            .map(|grabbed| grabbed.by)
    }

    /// The input of a player standing still and aiming at a point.
    fn aiming_at(&mut self, client: usize, peer: PeerId, point: Vec3) -> PlayerInput {
        let (_, feet, _) = self.client_player(client, peer).unwrap();
        let eye = eye_position(feet, Stance::Standing);
        PlayerInput::default().with_aim(Aim::from_direction(point - eye))
    }

    /// Presses a button for a moment, keeping the rest of the input.
    fn press(&mut self, client: usize, input: PlayerInput, actions: Actions) {
        self.send(client, input.holding(actions));
        self.run_for(Duration::from_millis(100));
        self.send(client, input);
        self.run_for(Duration::from_millis(200));
    }

    fn held_item(&mut self, client: Option<usize>, peer: PeerId) -> Option<ItemKind> {
        let inventory: Inventory = self.player(client, peer)?;
        let selected: SelectedSlot = self.player(client, peer)?;
        inventory.get(selected.0)
    }

    /// The id the server assigned to a client.
    fn peer_id(&mut self, client: usize) -> Option<PeerId> {
        let world = self.clients[client].world_mut();
        let mut query = world.query_filtered::<&LocalId, (With<Client>, With<Connected>)>();
        query.single(world).ok().map(|id| id.0)
    }

    /// A player as seen by the server: its entity and position.
    fn server_player(&mut self, peer: PeerId) -> Option<(Entity, Vec3)> {
        let world = self.server.world_mut();
        let mut query = world.query::<(Entity, &PlayerId, &Position)>();
        query
            .iter(world)
            .find(|(_, id, _)| id.0 == peer)
            .map(|(entity, _, position)| (entity, position.0))
    }

    /// A player's health as seen by the server.
    fn server_health(&mut self, peer: PeerId) -> Option<f32> {
        let world = self.server.world_mut();
        let mut query = world.query::<(&PlayerId, &Health)>();
        query
            .iter(world)
            .find(|(id, _)| id.0 == peer)
            .map(|(_, health)| health.current())
    }

    /// A player's health as seen by a client.
    fn client_health(&mut self, client: usize, peer: PeerId) -> Option<f32> {
        let world = self.clients[client].world_mut();
        let mut query = world.query::<(&PlayerId, &Health)>();
        query
            .iter(world)
            .find(|(id, _)| id.0 == peer)
            .map(|(_, health)| health.current())
    }

    /// Sends a message from a client to the server, as the game would.
    fn send_message<M: Send + Sync + 'static, C: Send + Sync + 'static>(
        &mut self,
        client: usize,
        message: M,
    ) {
        let world = self.clients[client].world_mut();
        let mut query = world.query_filtered::<&mut MessageSender<M>, With<Client>>();
        query.single_mut(world).unwrap().send::<C>(message);
    }

    /// The chat lines a client received.
    fn chat(&self, client: usize) -> &[ChatLine] {
        &self.clients[client].world().resource::<Inbox<ChatLine>>().0
    }

    /// The voice frames a client received.
    fn voices(&self, client: usize) -> &[VoiceFrame] {
        &self.clients[client]
            .world()
            .resource::<Inbox<VoiceFrame>>()
            .0
    }

    /// Every creature of a kind, as seen by the server, or by a client: its entity and position.
    fn creatures(&mut self, client: Option<usize>, kind: NpcKind) -> Vec<(Entity, Vec3)> {
        let world = self.world_mut(client);
        let mut query = world.query::<(Entity, &Npc, &Position)>();
        query
            .iter(world)
            .filter(|(_, npc, _)| npc.kind == kind)
            .map(|(entity, _, position)| (entity, position.0))
            .collect()
    }

    /// A component of the only creature of a kind, as seen by the server, or by a client.
    fn creature<C: Component + Clone>(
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
    fn place(&mut self, creature: Entity, position: Vec3) -> Vec3 {
        let position = position.with_y(self.arena().ground(position));
        let world = self.server.world_mut();
        world.entity_mut(creature).get_mut::<Position>().unwrap().0 = position;
        position
    }

    /// The parts of the bodies a kind of creature left, as seen by the server, or by a client.
    fn creature_remains(&mut self, client: Option<usize>, kind: NpcKind) -> usize {
        let world = self.world_mut(client);
        let mut query = world.query::<(&Corpse, &PropKind)>();
        query
            .iter(world)
            .filter(|(corpse, _)| matches!(corpse.of, Remains::Npc(npc) if npc.kind == kind))
            .count()
    }

    /// Gives a player an inventory, on the server, and waits for its client to know.
    fn equip(&mut self, client: usize, peer: PeerId, inventory: Inventory) {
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
    fn rounds(&mut self, client: Option<usize>, peer: PeerId) -> Option<(u8, u16)> {
        let inventory: Inventory = self.player(client, peer)?;
        let selected: SelectedSlot = self.player(client, peer)?;
        let gun = inventory.carried(selected.0)?;
        let carried = inventory.ammunition().rounds(gun.item.magazine()?.ammo);
        Some((gun.loaded, carried))
    }

    /// The explosions a client was told about.
    fn explosions(&self, client: usize) -> &[Explosion] {
        &self.clients[client]
            .world()
            .resource::<Inbox<Explosion>>()
            .0
    }

    /// A player as seen by a client: its entity, position, and whether it's predicted.
    fn client_player(&mut self, client: usize, peer: PeerId) -> Option<(Entity, Vec3, bool)> {
        let world = self.clients[client].world_mut();
        let mut query = world.query::<(Entity, &PlayerId, &Position, Has<Predicted>)>();
        query
            .iter(world)
            .find(|(_, id, ..)| id.0 == peer)
            .map(|(entity, _, position, predicted)| (entity, position.0, predicted))
    }
}

#[test]
fn players_join_move_see_each_other_and_cannot_drive_others() {
    let mut harness = Harness::new();

    // Client A joins: token handshake over TCP, then netcode over UDP.
    let a = harness.add_client();
    harness.run_until("A to connect", |h| {
        h.status(a) == ConnectionStatus::Connected
    });
    let peer_a = harness.peer_id(a).unwrap();
    harness.run_until("A to receive its predicted player", |h| {
        h.client_player(a, peer_a)
            .is_some_and(|(_, _, predicted)| predicted)
    });

    // A got the server's map with its token, and simulates the same arena.
    assert_eq!(
        harness.clients[a].world().get_resource::<Map>(),
        Some(harness.server.world().resource::<Map>())
    );
    let client_arena = harness.clients[a].world().resource::<Arena>();
    let probe = Vec3::new(23.0, 0.15, 0.0);
    assert_eq!(client_arena.clamp(probe), harness.arena().clamp(probe));

    // Health is spawned full on the server and replicated to the client.
    assert_eq!(harness.server_health(peer_a), Some(MAX_HEALTH));
    harness.run_until("A's health to replicate", |h| {
        h.client_health(a, peer_a) == Some(MAX_HEALTH)
    });

    // The server moves A's player according to A's inputs.
    let (_, start) = harness.server_player(peer_a).unwrap();
    harness.set_input(a, Vec2::X);
    harness.run_for(Duration::from_secs(1));
    harness.set_input(a, Vec2::ZERO);
    harness.run_for(Duration::from_millis(500));
    let (_, moved) = harness.server_player(peer_a).unwrap();
    let travelled = moved - start;
    assert!(
        travelled.x > 0.5 * WALK_SPEED && travelled.x < 1.5 * WALK_SPEED,
        "unexpected movement: {travelled}"
    );
    assert!(travelled.z.abs() < 0.01, "unexpected movement: {travelled}");

    // A's prediction agrees with the server once A stops. If a rollback corrected it on the way,
    // the rendered position eases towards the corrected one (half the error every 200 ms) instead
    // of snapping: wait for it to converge rather than for a fixed delay.
    harness.run_until("A's prediction to match the server", |h| {
        h.client_player(a, peer_a)
            .is_some_and(|(_, predicted, _)| predicted.distance(moved) < 0.01)
    });

    // Client B joins, and sees A's player interpolated at its authoritative position.
    let b = harness.add_client();
    harness.run_until("B to connect", |h| {
        h.status(b) == ConnectionStatus::Connected
    });
    let peer_b = harness.peer_id(b).unwrap();
    assert_ne!(peer_a, peer_b);
    harness.run_until("B to see A's player at its position", |h| {
        h.client_player(b, peer_a)
            .is_some_and(|(_, position, predicted)| !predicted && position.distance(moved) < 0.01)
    });

    // A modified client B tries to drive A's player: the server must ignore it.
    harness.run_until("B to receive its own player", |h| {
        h.client_player(b, peer_b).is_some()
    });
    let (a_on_b, ..) = harness.client_player(b, peer_a).unwrap();
    harness.clients[b]
        .world_mut()
        .entity_mut(a_on_b)
        .insert(InputMarker::<PlayerInput>::default());
    let (_, b_start) = harness.server_player(peer_b).unwrap();
    harness.set_input(b, Vec2::NEG_X);
    harness.run_for(Duration::from_secs(1));
    let (_, b_moved) = harness.server_player(peer_b).unwrap();
    assert!(
        b_moved.x < b_start.x - 1.0,
        "B's own inputs should still work"
    );
    let (_, a_now) = harness.server_player(peer_a).unwrap();
    assert_eq!(a_now, moved, "the server applied B's inputs to A's player");

    // A leaves: the server despawns A's player, and B stops seeing it.
    harness.clients[a].world_mut().trigger(LeaveServer);
    harness.run_until("A to disconnect", |h| h.status(a) == ConnectionStatus::Idle);
    harness.run_until("A's player to be despawned", |h| {
        h.server_player(peer_a).is_none() && h.client_player(b, peer_a).is_none()
    });
}

#[test]
fn players_jump_crouch_and_run() {
    let mut harness = Harness::new();
    let a = harness.add_client();
    harness.run_until("A to connect", |h| {
        h.status(a) == ConnectionStatus::Connected
    });
    let peer_a = harness.peer_id(a).unwrap();
    harness.run_until("A to receive its predicted player", |h| {
        h.client_player(a, peer_a)
            .is_some_and(|(_, _, predicted)| predicted)
    });
    let b = harness.add_client();
    harness.run_until("B to connect", |h| {
        h.status(b) == ConnectionStatus::Connected
    });
    harness.run_until("B to see A", |h| h.client_player(b, peer_a).is_some());

    // Jumping lifts the player off the floor on the server, then it lands.
    harness.set_input_with_actions(a, Vec2::ZERO, Actions::JUMP);
    harness.run_until("A's player to jump on the server", |h| {
        h.server_player(peer_a)
            .is_some_and(|(_, position)| position.y > 0.5)
    });
    harness.set_input(a, Vec2::ZERO);
    harness.run_until("A's player to land", |h| {
        h.server_player(peer_a)
            .is_some_and(|(_, position)| position.y == 0.0)
    });

    // Letting the button go right after taking off hops: the server cuts the jump short.
    harness.set_input_with_actions(a, Vec2::ZERO, Actions::JUMP);
    harness.run_until("A to take off", |h| {
        h.client_player(a, peer_a)
            .is_some_and(|(_, predicted, _)| predicted.y > 0.05)
    });
    harness.set_input(a, Vec2::ZERO);
    let mut apex = 0.0_f32;
    harness.run_until("A's hop to land on the server", |h| {
        let (_, position) = h.server_player(peer_a).unwrap();
        apex = apex.max(position.y);
        apex > 0.0 && position.y == 0.0
    });
    let full = JUMP_SPEED * JUMP_SPEED / (2.0 * GRAVITY);
    assert!(
        apex < 0.75 * full,
        "hopped {apex} m, a full jump rises {full} m"
    );

    // Crouching is replicated, to the other clients too.
    harness.set_input_with_actions(a, Vec2::ZERO, Actions::CROUCH);
    harness.run_until("B to see A crouch", |h| {
        h.stance(None, peer_a) == Some(Stance::Crouching)
            && h.stance(Some(b), peer_a) == Some(Stance::Crouching)
    });
    harness.set_input(a, Vec2::ZERO);
    harness.run_until("A to stand up", |h| {
        h.stance(Some(b), peer_a) == Some(Stance::Standing)
    });

    // Running is faster than walking.
    let (_, start) = harness.server_player(peer_a).unwrap();
    harness.set_input_with_actions(a, Vec2::Y, Actions::RUN);
    harness.run_for(Duration::from_secs(1));
    harness.set_input(a, Vec2::ZERO);
    harness.run_for(Duration::from_millis(300));
    let (_, end) = harness.server_player(peer_a).unwrap();
    let travelled = end.z - start.z;
    assert!(
        travelled > 0.7 * RUN_SPEED && travelled < 1.3 * RUN_SPEED,
        "ran {travelled} m in a second"
    );

    // The prediction ends up where the server is, through all of it.
    harness.run_until("A's prediction to match the server", |h| {
        h.client_player(a, peer_a)
            .is_some_and(|(_, predicted, _)| predicted.distance(end) < 0.01)
    });
}

#[test]
fn players_slide_and_climb() {
    let mut harness = Harness::new();
    let (a, peer_a) = harness.join();
    let (b, _) = harness.join();
    harness.run_until("B to see A", |h| h.client_player(b, peer_a).is_some());

    // Running then crouching slides on: the server slides, and B sees the low body.
    harness.teleport(a, peer_a, Vec3::new(2.0, 0.0, 160.0));
    harness.set_input_with_actions(a, Vec2::NEG_Y, Actions::RUN);
    harness.run_for(Duration::from_millis(500));
    // As a gamepad does it: crouching ends the run.
    harness.set_input_with_actions(a, Vec2::NEG_Y, Actions::CROUCH);
    harness.run_until("B to see A slide", |h| {
        h.stance(Some(b), peer_a) == Some(Stance::Sliding)
    });
    harness.run_until("A's slide to end", |h| {
        h.stance(None, peer_a) == Some(Stance::Crouching)
    });
    harness.set_input_with_actions(a, Vec2::ZERO, Actions::CROUCH);
    harness.run_for(Duration::from_millis(300));
    let (_, stopped) = harness.server_player(peer_a).unwrap();
    harness.run_until("A's prediction to match the server", |h| {
        h.client_player(a, peer_a)
            .is_some_and(|(_, predicted, _)| predicted.distance(stopped) < 0.02)
    });

    // Jumping towards a wall within reach climbs onto it, for everyone to see.
    let index = 1;
    let foot = training_wall_foot(index);
    let top = foot.y + TRAINING_WALL_HEIGHTS[index];
    harness.teleport(a, peer_a, foot - Vec3::X * (RADIUS + 0.1));
    harness.set_input_with_actions(a, Vec2::X, Actions::JUMP);
    harness.run_until("A to climb on the server", |h| {
        matches!(h.player(None, peer_a), Some(Traversal::Climb(_)))
    });
    harness.set_input(a, Vec2::ZERO);
    harness.run_until("B to see A climb", |h| {
        matches!(h.player(Some(b), peer_a), Some(Traversal::Climb(_)))
    });
    harness.run_until("A to stand on the wall", |h| {
        h.player(None, peer_a) == Some(Traversal::Free)
            && h.server_player(peer_a)
                .is_some_and(|(_, position)| (position.y - top).abs() < 1e-3)
    });
    let (_, on_top) = harness.server_player(peer_a).unwrap();
    assert!(on_top.x > foot.x, "{on_top}");
    harness.run_until("A's prediction to be on the wall too", |h| {
        h.client_player(a, peer_a)
            .is_some_and(|(_, predicted, _)| predicted.distance(on_top) < 0.02)
    });
}

#[test]
fn a_menu_client_finds_the_server_on_the_lan() {
    let mut harness = Harness::with_discovery(Some("127.0.0.1:0".parse().unwrap()));
    let discovery = harness.server.world().resource::<DiscoveryAddr>().0;
    // A client that stays in the menu, probing the server's discovery socket directly.
    let mut client = App::new();
    client.add_plugins((MinimalPlugins, StatesPlugin));
    client.add_plugins(ClientNetworkPlugin {
        server: ServerAddress::default(),
        link_conditions: None,
    });
    client.insert_resource(DiscoveryTargets {
        addrs: vec![discovery],
        interface_broadcasts: false,
    });
    client.finish();
    client.cleanup();
    harness.clients.push(client);
    harness.run_until("the server to be listed", |h| {
        !h.clients[0].world().resource::<LanServers>().0.is_empty()
    });
    let port = harness.port;
    let servers = &harness.clients[0].world().resource::<LanServers>().0;
    assert_eq!(servers.len(), 1);
    assert_eq!(servers[0].name, "Test");
    assert_eq!(servers[0].addr.port(), port);
    assert!(servers[0].compatible);
    assert_eq!(servers[0].players, 0);
}

#[test]
fn unreachable_servers_are_reported() {
    let mut harness = Harness::new();
    // Point the client to a port nothing listens on (reserved, then released right away).
    harness.port = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let client = harness.add_client();
    harness.run_until("the attempt to fail", |h| {
        matches!(h.status(client), ConnectionStatus::Failed(_))
    });
    let ConnectionStatus::Failed(reason) = harness.status(client) else {
        unreachable!()
    };
    assert!(reason.starts_with("Could not reach the server"), "{reason}");
}

fn slot(index: usize) -> HotbarSlot {
    HotbarSlot::new(index).unwrap()
}

/// The same input, holding buttons down.
trait HoldingButtons {
    fn holding(self, actions: Actions) -> PlayerInput;
}

impl HoldingButtons for PlayerInput {
    fn holding(self, actions: Actions) -> PlayerInput {
        PlayerInput::new(self.direction(), actions)
            .with_aim(self.aim())
            .with_slot(self.slot())
    }
}

#[test]
fn props_settle_and_are_replicated() {
    let mut harness = Harness::new();
    let (a, _) = harness.join();
    harness.run_for(Duration::from_secs(2));
    for kind in PropKind::all() {
        let on_server = harness.props(None, kind);
        assert!(!on_server.is_empty(), "{kind:?}");
        for (_, position) in &on_server {
            assert!(position.y > 0.0, "{kind:?} at {position}");
        }
        // Once at rest, clients see props exactly where they are.
        harness.run_until("the client to see props where they are", |h| {
            on_server.iter().all(|(_, expected)| {
                h.prop_near(Some(a), kind, *expected)
                    .is_some_and(|(_, position)| position.distance(*expected) < 1e-3)
            })
        });
        assert_eq!(harness.props(Some(a), kind).len(), on_server.len());
    }
    // And they cost no bandwidth: only changes are sent.
    let changes = |h: &mut Harness| -> Vec<_> {
        let world = h.server.world_mut();
        let mut props = world.query_filtered::<(Ref<Position>, Ref<Orientation>), With<PropKind>>();
        props
            .iter(world)
            .map(|(position, orientation)| (position.last_changed(), orientation.last_changed()))
            .collect()
    };
    let before = changes(&mut harness);
    harness.run_for(Duration::from_millis(500));
    assert_eq!(changes(&mut harness), before, "props still move");
}

#[test]
fn players_pick_up_use_and_throw_items() {
    let mut harness = Harness::new();
    let (a, peer_a) = harness.join();
    let (b, peer_b) = harness.join();
    harness.run_for(Duration::from_secs(1));
    let kind = PropKind::Item(ItemKind::Pistol);
    let (pistol, position) = harness
        .prop_near(None, kind, Vec3::new(6.5, 0.0, 4.0))
        .unwrap();
    let count = harness.props(None, kind).len();

    // Too far to be picked up.
    let input = harness.aiming_at(a, peer_a, position);
    harness.press(a, input, Actions::PICK_UP);
    assert_eq!(harness.props(None, kind).len(), count);

    // Close enough: the item leaves the world, for everyone, and ends up in A's hands.
    let beside = Vec3::new(position.x - 1.5, 0.0, position.z);
    harness.teleport(a, peer_a, beside);
    let input = harness.aiming_at(a, peer_a, position);
    harness.press(a, input, Actions::PICK_UP);
    harness.run_until("everyone to see A hold the pistol", |h| {
        [None, Some(a), Some(b)].into_iter().all(|world| {
            h.held_item(world, peer_a) == Some(ItemKind::Pistol)
                && h.props(world, kind).len() == count - 1
        })
    });
    assert!(harness.server.world().get_entity(pistol).is_err());
    assert_eq!(harness.held_item(None, peer_b), None);

    // Selecting another slot empties A's hands, and the others see it.
    harness.send(a, input.with_slot(slot(3)));
    harness.run_until("everyone to see A's empty hands", |h| {
        [None, Some(a), Some(b)]
            .into_iter()
            .all(|world| h.held_item(world, peer_a).is_none())
    });
    harness.send(a, input);

    // Shooting a ball pushes it away, and everyone sees the shot.
    harness.teleport(a, peer_a, Vec3::new(-3.0, 0.0, 2.0));
    let (ball, start) = harness
        .prop_near(None, PropKind::Ball, Vec3::new(-8.0, 0.3, 2.0))
        .unwrap();
    let input = harness.aiming_at(a, peer_a, start);
    harness.press(a, input, Actions::USE);
    let moved = harness.server_prop(ball);
    assert!(moved.x < start.x - 0.3, "{start} -> {moved}");
    harness.run_until("everyone to see the shot", |h| {
        let last_use: LastUse = h.player(None, peer_a).unwrap();
        assert!(last_use.is_some_and(|last| last.item == ItemKind::Pistol));
        [Some(a), Some(b)]
            .into_iter()
            .all(|world| h.player::<LastUse>(world, peer_a) == Some(last_use))
    });

    // With an item in hand, the button doesn't grab.
    let (crate_entity, position) = harness
        .prop_near(None, PropKind::Crate, Vec3::new(0.9, 0.4, -9.0))
        .unwrap();
    harness.teleport(a, peer_a, Vec3::new(0.9, 0.0, -7.0));
    let input = harness.aiming_at(a, peer_a, position);
    harness.send(a, input.holding(Actions::USE));
    harness.run_for(Duration::from_millis(150));
    assert_eq!(harness.holder(crate_entity), None);
    harness.send(a, PlayerInput::default());

    // Throwing it puts it back in the world, where A aims.
    harness.teleport(a, peer_a, Vec3::new(0.0, 0.0, 5.0));
    let right = PlayerInput::default().with_aim(Aim::from_direction(Vec3::X));
    harness.press(a, right, Actions::THROW);
    harness.run_until("everyone to see the thrown pistol", |h| {
        [None, Some(a), Some(b)].into_iter().all(|world| {
            h.held_item(world, peer_a).is_none() && h.props(world, kind).len() == count
        })
    });
    harness.run_for(Duration::from_secs(1));
    let (_, thrown) = harness
        .prop_near(None, kind, Vec3::new(4.0, 0.0, 5.0))
        .unwrap();
    assert!(thrown.x > 1.0 && thrown.y < 1.0, "thrown to {thrown}");
    // There's nothing left to throw.
    harness.press(a, PlayerInput::default(), Actions::THROW);
    assert_eq!(harness.props(None, kind).len(), count);
}

#[test]
fn players_with_empty_hands_drag_props_within_their_strength() {
    let mut harness = Harness::new();
    let (a, peer_a) = harness.join();
    let (b, peer_b) = harness.join();
    harness.run_for(Duration::from_secs(1));

    // A light crate is lifted, and follows where A aims.
    let top = Vec3::new(0.0, 2.0, -9.0);
    let (crate_entity, position) = harness.prop_near(None, PropKind::Crate, top).unwrap();
    harness.teleport(a, peer_a, Vec3::new(0.0, 0.0, -6.5));
    let input = harness.aiming_at(a, peer_a, position);
    harness.send(a, input.holding(Actions::USE));
    harness.run_until("A to hold the crate", |h| {
        h.holder(crate_entity) == Some(peer_a)
    });
    let up = Aim::from_direction(Vec3::new(1.0, 0.7, 0.0));
    harness.send(a, input.with_aim(up).holding(Actions::USE));
    harness.run_for(Duration::from_secs(1));
    let (_, feet, _) = harness.client_player(a, peer_a).unwrap();
    let eye = eye_position(feet, Stance::Standing);
    let lifted = harness.server_prop(crate_entity);
    let distance = lifted.distance(eye);
    assert!(
        lifted.distance(eye + up.direction() * distance) < 0.15,
        "{lifted} isn't where A aims"
    );

    // Someone else sees it there, and can't take it.
    harness.run_until("B to see the crate where A holds it", |h| {
        h.prop_near(Some(b), PropKind::Crate, lifted)
            .is_some_and(|(_, position)| position.distance(lifted) < 0.1)
    });
    harness.teleport(b, peer_b, Vec3::new(lifted.x + 1.5, 0.0, lifted.z));
    let steal = harness.aiming_at(b, peer_b, lifted);
    harness.send(b, steal.holding(Actions::USE));
    harness.run_for(Duration::from_millis(300));
    assert_eq!(harness.holder(crate_entity), Some(peer_a));
    harness.send(b, PlayerInput::default());

    // Letting the button go drops it.
    harness.send(a, input.with_aim(up));
    harness.run_until("A to let the crate go", |h| {
        h.holder(crate_entity).is_none()
    });
    harness.run_for(Duration::from_secs(1));
    let dropped = harness.server_prop(crate_entity);
    assert!(dropped.y < 1.0, "still at {dropped}");

    // A block that is too heavy doesn't move, however long A pulls it.
    // The one of the square: the drop tower's stands on it, out of reach.
    let (block, position) = harness
        .prop_near(None, PropKind::SteelBlock, Vec3::new(4.0, 0.45, 10.0))
        .unwrap();
    harness.teleport(a, peer_a, Vec3::new(position.x, 0.0, position.z - 2.5));
    let input = harness.aiming_at(a, peer_a, position);
    harness.send(a, input.holding(Actions::USE));
    harness.run_until("A to hold the block", |h| h.holder(block) == Some(peer_a));
    harness.send(a, input.with_aim(up).holding(Actions::USE));
    harness.run_for(Duration::from_secs(1));
    let pulled = harness.server_prop(block);
    assert!(pulled.distance(position) < 0.05, "{position} -> {pulled}");

    // A heavy crate is dragged, but stays on the floor.
    harness.send(a, PlayerInput::default());
    harness.run_for(Duration::from_millis(200));
    let (heavy, position) = harness
        .prop_near(None, PropKind::HeavyCrate, Vec3::new(-3.0, 0.5, 10.0))
        .unwrap();
    harness.teleport(a, peer_a, Vec3::new(position.x, 0.0, position.z - 3.0));
    let input = harness.aiming_at(a, peer_a, position);
    harness.send(a, input.holding(Actions::USE));
    harness.run_until("A to hold the heavy crate", |h| {
        h.holder(heavy) == Some(peer_a)
    });
    let left = Aim::from_direction(Vec3::new(-1.0, 0.3, 0.2));
    harness.send(a, input.with_aim(left).holding(Actions::USE));
    harness.run_for(Duration::from_millis(1500));
    let dragged = harness.server_prop(heavy);
    assert!(dragged.x < position.x - 0.3, "{position} -> {dragged}");
    assert!(dragged.y < position.y + 0.3, "{position} -> {dragged}");

    // Leaving the game lets go too.
    harness.clients[a].world_mut().trigger(LeaveServer);
    harness.run_until("the crate to be let go", |h| h.holder(heavy).is_none());
}

#[test]
fn an_item_is_only_picked_up_once_and_dropped_when_leaving() {
    let mut harness = Harness::new();
    let (a, peer_a) = harness.join();
    let (b, peer_b) = harness.join();
    harness.run_for(Duration::from_secs(1));
    let kind = PropKind::Item(ItemKind::Hammer);
    let count = harness.props(None, kind).len();
    let (_, position) = harness
        .prop_near(None, kind, Vec3::new(-6.5, 0.0, 4.0))
        .unwrap();

    // Both players go for the same item, at the same time.
    harness.teleport(a, peer_a, Vec3::new(position.x - 1.3, 0.0, position.z));
    harness.teleport(b, peer_b, Vec3::new(position.x + 1.3, 0.0, position.z));
    for (client, peer) in [(a, peer_a), (b, peer_b)] {
        let input = harness.aiming_at(client, peer, position);
        harness.send(client, input.holding(Actions::PICK_UP));
    }
    harness.run_for(Duration::from_millis(500));
    let held = [peer_a, peer_b].map(|peer| harness.held_item(None, peer));
    assert_eq!(held.iter().flatten().count(), 1, "{held:?}");
    assert_eq!(harness.props(None, kind).len(), count - 1);

    // Whoever has it leaves: the item stays in the game.
    let (leaving, staying) = if held[0].is_some() { (a, b) } else { (b, a) };
    harness.clients[leaving].world_mut().trigger(LeaveServer);
    harness.run_until("the hammer to be back in the world", |h| {
        h.props(None, kind).len() == count && h.props(Some(staying), kind).len() == count
    });
    harness.run_for(Duration::from_secs(1));
    let (_, dropped) = harness.prop_near(None, kind, position).unwrap();
    assert!(dropped.distance(position) < 3.0, "dropped at {dropped}");
}

#[test]
fn full_inventories_leave_items_in_the_world() {
    let mut harness = Harness::new();
    let (a, peer_a) = harness.join();
    let (entity, _) = harness.server_player(peer_a).unwrap();
    let mut inventory = Inventory::default();
    for _ in 0..SLOT_COUNT {
        inventory.insert(ItemKind::Bat, slot(0));
    }
    harness
        .server
        .world_mut()
        .entity_mut(entity)
        .insert(inventory.clone());
    let kind = PropKind::Item(ItemKind::Pistol);
    let count = harness.props(None, kind).len();
    let (_, position) = harness
        .prop_near(None, kind, Vec3::new(6.5, 0.0, 4.0))
        .unwrap();
    harness.teleport(a, peer_a, Vec3::new(position.x - 1.5, 0.0, position.z));
    let input = harness.aiming_at(a, peer_a, position);
    harness.press(a, input, Actions::PICK_UP);
    assert_eq!(harness.props(None, kind).len(), count);
    assert_eq!(harness.player::<Inventory>(None, peer_a), Some(inventory));
}

#[test]
fn heavy_props_block_players_as_predicted() {
    let mut harness = Harness::new();
    let (a, peer_a) = harness.join();
    harness.run_for(Duration::from_secs(1));
    // Straight in front of the player: it would slide around an obstacle at an angle.
    let (block, position) = harness
        .prop_near(None, PropKind::HeavyCrate, Vec3::new(0.0, 0.5, 10.0))
        .unwrap();
    // Run into it.
    harness.teleport(a, peer_a, Vec3::new(position.x, 0.0, position.z - 4.0));
    harness.set_input_with_actions(a, Vec2::Y, Actions::RUN);
    let mut furthest = f32::MIN;
    let deadline = Instant::now() + Duration::from_millis(1500);
    while Instant::now() < deadline {
        harness.update();
        let (_, predicted, _) = harness.client_player(a, peer_a).unwrap();
        furthest = furthest.max(predicted.z);
    }
    // Neither the server nor the prediction went through it.
    assert!(furthest < position.z, "predicted up to {furthest}");
    let (_, stopped) = harness.server_player(peer_a).unwrap();
    assert!(stopped.z < position.z - RADIUS, "{stopped}");
    assert_eq!(stopped.y, harness.arena().ground(stopped));
    harness.run_until("A's prediction to match the server", |h| {
        h.client_player(a, peer_a)
            .is_some_and(|(_, predicted, _)| predicted.distance(stopped) < 0.02)
    });
    // And the player doesn't move it.
    let pushed = harness.server_prop(block);
    assert!(pushed.distance(position) < 0.01, "{position} -> {pushed}");

    // Light props are pushed away instead.
    let (ball, start) = harness
        .prop_near(None, PropKind::Ball, Vec3::new(-8.0, 0.3, 0.0))
        .unwrap();
    harness.set_input(a, Vec2::ZERO);
    harness.run_for(Duration::from_millis(200));
    harness.teleport(a, peer_a, Vec3::new(start.x + 2.0, 0.0, start.z));
    harness.set_input(a, Vec2::NEG_X);
    harness.run_for(Duration::from_millis(800));
    let pushed = harness.server_prop(ball);
    assert!(pushed.x < start.x - 0.5, "{start} -> {pushed}");
}

#[test]
fn players_are_hurt_die_and_come_back() {
    let mut harness = Harness::new();
    let (a, peer_a) = harness.join();
    let (b, peer_b) = harness.join();
    harness.run_for(Duration::from_secs(1));

    // A has a pistol, and shoots B in the chest: B loses health, and both clients see it.
    let (entity, _) = harness.server_player(peer_a).unwrap();
    let mut inventory = Inventory::default();
    inventory.insert(ItemKind::Pistol, slot(0));
    harness
        .server
        .world_mut()
        .entity_mut(entity)
        .insert(inventory);
    harness.run_until("A to hold the pistol", |h| {
        h.held_item(Some(a), peer_a) == Some(ItemKind::Pistol)
    });
    let target = Vec3::new(20.0, 0.0, -25.0);
    harness.teleport(a, peer_a, Vec3::new(20.0, 0.0, -20.0));
    harness.teleport(b, peer_b, target);
    let damage = ItemKind::Pistol.definition().usage.damage;
    let chest = target.with_y(harness.arena().ground(target) + 1.0);
    let aim = harness.aiming_at(a, peer_a, chest);
    harness.press(a, aim, Actions::USE);
    harness.run_until("everyone to see B hurt", |h| {
        let hurt = Some(MAX_HEALTH - damage);
        h.server_health(peer_b) == hurt
            && h.client_health(b, peer_b) == hurt
            && h.client_health(a, peer_b) == hurt
    });
    assert_eq!(harness.server_health(peer_a), Some(MAX_HEALTH));

    // A walks off the top of the drop tower: the fall kills it, for everyone.
    let pistols = harness.props(None, PropKind::Item(ItemKind::Pistol)).len();
    // By its west edge: the props of the platform are on the other side.
    harness.teleport(a, peer_a, DROP_TOWER_TOP + Vec3::new(-1.2, 0.0, 1.0));
    harness.set_input(a, Vec2::NEG_X);
    harness.run_until("A to die", |h| {
        h.player::<Life>(None, peer_a)
            .is_some_and(|life| !life.is_alive())
    });
    harness.set_input(a, Vec2::ZERO);
    let life: Life = harness.player(None, peer_a).unwrap();
    let death = *life.death().unwrap();
    assert_eq!(death.cause, DeathCause::Fall);
    harness.run_until("everyone to see A dead", |h| {
        [Some(a), Some(b)]
            .into_iter()
            .all(|world| h.player::<Life>(world, peer_a) == Some(life))
    });

    // It left its body, a ragdoll everyone sees, and dropped its pistol.
    let parts = |h: &mut Harness, client: Option<usize>| {
        let world = h.world_mut(client);
        let mut query = world.query::<(&Corpse, &PropKind)>();
        query
            .iter(world)
            .filter(|(corpse, _)| corpse.id == death.corpse && corpse.of == Remains::Player(peer_a))
            .count()
    };
    assert_eq!(parts(&mut harness, None), Skeleton::Human.parts().len());
    harness.run_until("B to see A's body", |h| {
        parts(h, Some(b)) == Skeleton::Human.parts().len()
    });
    assert_eq!(harness.held_item(None, peer_a), None);
    assert_eq!(
        harness.props(None, PropKind::Item(ItemKind::Pistol)).len(),
        pistols + 1
    );

    // A comes back as new at a spawn point, and its body stays.
    harness.run_until("A to come back", |h| {
        h.player::<Life>(Some(a), peer_a) == Some(Life::Alive)
            && h.client_health(a, peer_a) == Some(MAX_HEALTH)
    });
    let (_, spawn) = harness.server_player(peer_a).unwrap();
    assert!(
        harness
            .arena()
            .spawn_points()
            .any(|point| point.distance(spawn) < 0.01),
        "came back at {spawn}"
    );
    harness.run_until("A's prediction to be at the spawn point", |h| {
        h.client_player(a, peer_a)
            .is_some_and(|(_, predicted, _)| predicted.distance(spawn) < 0.02)
    });
    assert_eq!(parts(&mut harness, Some(b)), Skeleton::Human.parts().len());
}

#[test]
fn players_have_names_and_talk_emote_and_speak() {
    let mut harness = Harness::new();
    let (a, peer_a) = harness.join_as("Carl");
    // The same name again: the server tells them apart.
    let (b, peer_b) = harness.join_as(" Carl ");
    let name = |h: &mut Harness, client, peer| {
        h.player::<PlayerName>(client, peer)
            .map(|name| name.as_str().to_owned())
    };
    assert_eq!(name(&mut harness, None, peer_a).as_deref(), Some("Carl"));
    assert_eq!(name(&mut harness, None, peer_b).as_deref(), Some("Carl 2"));
    harness.run_until("B to see A's name, and A B's", |h| {
        name(h, Some(b), peer_a).as_deref() == Some("Carl")
            && name(h, Some(a), peer_b).as_deref() == Some("Carl 2")
    });
    harness.run_until("A to hear that B joined", |h| {
        h.chat(a).iter().any(|line| {
            matches!(line, ChatLine::Joined { player, name } if *player == peer_b && name.as_str() == "Carl 2")
        })
    });

    // Chat: the server cleans the text, and says who spoke, whatever the client claims.
    harness.send_message::<_, ChatChannel>(a, SendChat("  hello\u{202e}   world ".into()));
    let said_by_a = |line: &ChatLine| match line {
        ChatLine::Said {
            speaker,
            name,
            text,
        } if *speaker == peer_a => {
            assert_eq!(name.as_str(), "Carl");
            Some(text.clone())
        }
        _ => None,
    };
    harness.run_until("B to read A's message", |h| {
        h.chat(b).iter().filter_map(said_by_a).count() == 1
    });
    assert_eq!(
        harness.chat(b).iter().find_map(said_by_a).as_deref(),
        Some("hello world")
    );
    // A flood is cut short.
    for i in 0..20 {
        harness.send_message::<_, ChatChannel>(a, SendChat(format!("spam {i}")));
    }
    harness.run_for(Duration::from_millis(500));
    let said = harness.chat(b).iter().filter_map(said_by_a).count();
    assert!((3..10).contains(&said), "{said} messages got through");

    // Emotes: the server starts them for everyone to see, and moving ends them.
    let emote = |h: &mut Harness, client| h.player::<Emote>(client, peer_a).map(|emote| emote.0);
    harness.send_message::<_, ChatChannel>(a, PlayEmote(EmoteKind::Wave));
    harness.run_until("B to see A wave", |h| {
        emote(h, Some(b)) == Some(Some(EmoteKind::Wave))
    });
    harness.set_input(a, Vec2::X);
    harness.run_until("A's wave to stop as A walks", |h| {
        emote(h, None) == Some(None) && emote(h, Some(b)) == Some(None)
    });
    // A moving player can't start one.
    harness.run_for(Duration::from_secs(1));
    harness.send_message::<_, ChatChannel>(a, PlayEmote(EmoteKind::Dance));
    harness.run_for(Duration::from_millis(300));
    assert_eq!(emote(&mut harness, None), Some(None));
    harness.set_input(a, Vec2::ZERO);

    // Voice: forwarded to those close enough, tagged with the speaker, never back to it.
    let (_, at_a) = harness.server_player(peer_a).unwrap();
    harness.teleport(b, peer_b, at_a + Vec3::X);
    let packet = |sequence| VoicePacket {
        sequence,
        blocks: (0..MAX_PACKET_BYTES).map(|i| i as u8).collect(),
    };
    harness.send_message::<_, VoiceChannel>(a, packet(7));
    // Not whole blocks: dropped.
    let mut broken = packet(8);
    broken.blocks.truncate(BLOCK_BYTES + 1);
    harness.send_message::<_, VoiceChannel>(a, broken);
    harness.run_until("B to hear A", |h| !h.voices(b).is_empty());
    harness.run_for(Duration::from_millis(200));
    let frame = &harness.voices(b)[0];
    assert_eq!(frame.speaker, peer_a);
    assert_eq!((frame.sequence, &frame.blocks), (7, &packet(7).blocks));
    assert_eq!(
        harness.voices(b).len(),
        1,
        "the broken packet was forwarded"
    );
    assert!(harness.voices(a).is_empty(), "A heard itself");

    // Out of earshot, B hears nothing.
    let side = Vec3::X * harness.arena().half_extent().x * 0.8;
    harness.teleport(a, peer_a, -side);
    harness.teleport(b, peer_b, side);
    assert!(2.0 * side.length() > VOICE_RANGE);
    harness.send_message::<_, VoiceChannel>(a, packet(9));
    harness.run_for(Duration::from_millis(300));
    assert_eq!(harness.voices(b).len(), 1, "B heard A from afar");

    // Leaving is announced.
    harness.clients[b].world_mut().trigger(LeaveServer);
    harness.run_until("A to hear that B left", |h| {
        h.chat(a)
            .iter()
            .any(|line| matches!(line, ChatLine::Left { player, .. } if *player == peer_b))
    });
}

#[test]
fn creatures_are_petted_strike_die_and_leave_bodies() {
    let npcs = NpcKind::ALL
        .into_iter()
        .fold(Population::none(), |population, kind| {
            population.with(kind, 1)
        });
    let mut harness = Harness::with_npcs(npcs);
    let (a, peer_a) = harness.join();
    let (b, peer_b) = harness.join();

    // The server spawns them, and everyone sees them, doing something.
    harness.run_until("everyone to see the creatures", |h| {
        NpcKind::ALL.into_iter().all(|kind| {
            [None, Some(a), Some(b)].into_iter().all(|world| {
                h.creatures(world, kind).len() == 1 && h.creature::<Activity>(world, kind).is_some()
            })
        })
    });

    // A, with empty hands, clicks a cat: one pat, which everyone sees.
    let spot = Vec3::new(20.0, 0.0, -20.0);
    harness.teleport(a, peer_a, spot);
    harness.run_for(Duration::from_millis(300));
    let (cat, _) = harness.creatures(None, NpcKind::Cat)[0];
    let cat_at = harness.place(cat, spot + Vec3::NEG_Z * 1.5);
    harness.run_for(Duration::from_millis(200));
    let input = harness.aiming_at(a, peer_a, cat_at + Vec3::Y * 0.2);
    harness.press(a, input, Actions::USE);
    harness.run_until("everyone to see A pet the cat", |h| {
        [None, Some(a), Some(b)]
            .into_iter()
            .all(|world| h.creature::<Pats>(world, NpcKind::Cat) == Some(Pats(1)))
    });

    // A zombie reaches B: it strikes, and B sees itself hurt.
    let (zombie, _) = harness.creatures(None, NpcKind::Zombie)[0];
    let (_, at_b) = harness.server_player(peer_b).unwrap();
    harness.place(zombie, at_b + Vec3::X * 0.8);
    harness.run_until("B to be struck, and to see it", |h| {
        h.server_health(peer_b)
            .is_some_and(|health| health < MAX_HEALTH)
            && h.client_health(b, peer_b)
                .is_some_and(|health| health < MAX_HEALTH)
    });

    // A shoots the zombie: everyone sees it hurt (and bleed).
    let (entity, _) = harness.server_player(peer_a).unwrap();
    let mut inventory = Inventory::default();
    inventory.insert(ItemKind::Pistol, slot(0));
    harness
        .server
        .world_mut()
        .entity_mut(entity)
        .insert(inventory);
    harness.run_until("A to hold the pistol", |h| {
        h.held_item(Some(a), peer_a) == Some(ItemKind::Pistol)
    });
    let zombie_at = harness.place(zombie, spot + Vec3::new(-6.0, 0.0, 3.0));
    harness.run_for(Duration::from_millis(150));
    let aim = harness.aiming_at(a, peer_a, zombie_at + Vec3::Y * 1.0);
    harness.press(a, aim, Actions::USE);
    let wounded = NpcKind::Zombie.definition().health - ItemKind::Pistol.definition().usage.damage;
    harness.run_until("everyone to see the zombie hurt", |h| {
        [None, Some(a), Some(b)].into_iter().all(|world| {
            h.creature::<Health>(world, NpcKind::Zombie)
                .is_some_and(|health| health.current() == wounded)
        })
    });
    harness.place(zombie, Vec3::new(0.0, 0.0, 200.0));

    // A shoots a pigeon: it dies, leaves its body for everyone to see, and goes.
    let (pigeon, _) = harness.creatures(None, NpcKind::Pigeon)[0];
    // Far enough from A and the cat not to fly off.
    harness.place(pigeon, spot + Vec3::X * 6.0);
    harness.run_for(Duration::from_millis(500));
    let pigeon_at = harness.server.world().get::<Position>(pigeon).unwrap().0;
    let aim = harness.aiming_at(a, peer_a, pigeon_at + Vec3::Y * 0.12);
    harness.press(a, aim, Actions::USE);
    harness.run_until("the pigeon to die", |h| {
        h.creature::<Life>(None, NpcKind::Pigeon)
            .is_none_or(|life| !life.is_alive())
    });
    let parts = Skeleton::Pigeon.parts().len();
    assert_eq!(harness.creature_remains(None, NpcKind::Pigeon), parts);
    harness.run_until("everyone to see the pigeon's body", |h| {
        [Some(a), Some(b)]
            .into_iter()
            .all(|world| h.creature_remains(world, NpcKind::Pigeon) == parts)
    });
    harness.run_until("the pigeon to be gone, its body staying", |h| {
        [None, Some(a), Some(b)]
            .into_iter()
            .all(|world| h.creatures(world, NpcKind::Pigeon).is_empty())
    });
    assert_eq!(harness.creature_remains(Some(b), NpcKind::Pigeon), parts);
    assert!(harness.server.world().get_entity(pigeon).is_err());
}

#[test]
fn strangers_cannot_pile_up_links_nor_hold_every_handshake() {
    let mut harness = Harness::new();
    let (a, _) = harness.join();
    let links = |h: &mut Harness| {
        let world = h.server.world_mut();
        let mut query = world.query_filtered::<(), With<LinkOf>>();
        query.iter(world).count()
    };
    // Junk from new addresses gets links, which don't last since they never authenticate.
    let senders: Vec<_> = (0..20)
        .map(|_| UdpSocket::bind("127.0.0.1:0").unwrap())
        .collect();
    for sender in &senders {
        sender
            .send_to(&[0x55; 64], ("127.0.0.1", harness.port))
            .unwrap();
    }
    harness.run_until("the junk to get links", |h| links(h) == 21);
    harness.run_until("those links to be dropped", |h| links(h) == 1);
    assert_eq!(harness.status(a), ConnectionStatus::Connected);
    // Their addresses are forgotten too: a single datagram is enough to be new again. (Upstream
    // Lightyear would still remember them, and swallow that datagram.)
    for sender in &senders {
        sender
            .send_to(&[0x55; 64], ("127.0.0.1", harness.port))
            .unwrap();
    }
    harness.run_until("the same addresses to get links again", |h| links(h) == 21);
    harness.run_until("those links to be dropped too", |h| links(h) == 1);

    // Silent connections to the token endpoint: one source only keeps its share of them.
    let silent: Vec<_> = (0..20)
        .map(|_| {
            let stream = TcpStream::connect(("127.0.0.1", harness.port)).unwrap();
            stream.set_nonblocking(true).unwrap();
            stream
        })
        .collect();
    harness.run_for(Duration::from_millis(500));
    let held = silent
        .iter()
        .filter(|stream| {
            matches!(stream.peek(&mut [0]), Err(error) if error.kind() == ErrorKind::WouldBlock)
        })
        .count();
    assert_eq!(held, 8, "silent connections kept open");
    // Once they are gone, the same source can join again.
    drop(silent);
    harness.run_for(Duration::from_millis(200));
    harness.join();
}

#[test]
fn players_fire_reload_and_take_supplies() {
    let mut harness = Harness::new();
    let (a, peer_a) = harness.join();
    let (b, _) = harness.join();
    harness.run_for(Duration::from_secs(1));
    let mut inventory = Inventory::default();
    inventory.insert(ItemKind::Pistol, slot(0));
    inventory.insert(ItemKind::Rifle, slot(1));
    harness.equip(a, peer_a, inventory);
    let capacity = |item: ItemKind| item.magazine().unwrap().capacity;
    let pistol = capacity(ItemKind::Pistol);

    // A pistol fires once per press: the server and A's prediction spend the same rounds.
    harness.teleport(a, peer_a, Vec3::new(20.0, 0.0, -20.0));
    let ahead = PlayerInput::default().with_aim(Aim::from_direction(Vec3::new(0.0, 0.1, -1.0)));
    for _ in 0..3 {
        harness.press(a, ahead, Actions::USE);
    }
    harness.run_until("everyone to count three shots", |h| {
        let fired = Some((pistol - 3, 0));
        h.rounds(None, peer_a) == fired && h.rounds(Some(a), peer_a) == fired
    });
    // Without rounds to load, reloading does nothing.
    harness.press(a, ahead, Actions::RELOAD);
    assert_eq!(harness.rounds(None, peer_a), Some((pistol - 3, 0)));

    // A full first aid kit is left where it is; a hurt player takes it, and heals.
    let kit = PropKind::Pickup(PickupKind::FirstAid);
    let kits = harness.props(None, kit).len();
    let (_, at) = harness
        .prop_near(None, kit, Vec3::new(-5.5, 0.0, 6.0))
        .unwrap();
    harness.teleport(a, peer_a, Vec3::new(at.x + 1.5, 0.0, at.z));
    let take = harness.aiming_at(a, peer_a, at);
    harness.press(a, take, Actions::PICK_UP);
    assert_eq!(harness.props(None, kit).len(), kits);
    let (entity, _) = harness.server_player(peer_a).unwrap();
    harness
        .server
        .world_mut()
        .entity_mut(entity)
        .insert(Health::new(30.0));
    harness.press(a, take, Actions::PICK_UP);
    harness.run_until("A to be healed, and everyone to see the kit gone", |h| {
        h.client_health(a, peer_a) == Some(80.0)
            && [None, Some(a), Some(b)]
                .into_iter()
                .all(|world| h.props(world, kit).len() == kits - 1)
    });

    // A box of rounds restocks every kind, and the gun is reloaded from them.
    let ammunition = PropKind::Pickup(PickupKind::Ammo);
    let (_, at) = harness
        .prop_near(None, ammunition, Vec3::new(5.5, 0.0, 6.0))
        .unwrap();
    harness.teleport(a, peer_a, Vec3::new(at.x - 1.5, 0.0, at.z));
    let take = harness.aiming_at(a, peer_a, at);
    harness.press(a, take, Actions::PICK_UP);
    harness.run_until("A to carry rounds", |h| {
        h.player::<Inventory>(Some(a), peer_a)
            .is_some_and(|inventory| {
                AmmoKind::ALL
                    .into_iter()
                    .all(|kind| inventory.ammunition().rounds(kind) > 0)
            })
    });
    let (_, carried) = harness.rounds(None, peer_a).unwrap();
    harness.press(a, take, Actions::RELOAD);
    harness.run_until("everyone to see A reload", |h| {
        [Some(a), Some(b)].into_iter().all(|world| {
            h.player::<LastUse>(world, peer_a)
                .and_then(|last| last.0)
                .is_some_and(|last| last.kind == UseKind::Reload)
        })
    });
    harness.run_until("the rounds to go in", |h| {
        let reloaded = Some((pistol, carried - 3));
        h.rounds(None, peer_a) == reloaded && h.rounds(Some(a), peer_a) == reloaded
    });

    // Held down, the rifle fires again and again.
    harness.send(a, ahead.with_slot(slot(1)));
    harness.run_until("A to hold the rifle", |h| {
        h.held_item(None, peer_a) == Some(ItemKind::Rifle)
    });
    let rifle = capacity(ItemKind::Rifle);
    harness.send(a, ahead.with_slot(slot(1)).holding(Actions::USE));
    harness.run_for(Duration::from_millis(500));
    harness.send(a, ahead.with_slot(slot(1)));
    let (loaded, _) = harness.rounds(None, peer_a).unwrap();
    assert!(loaded < rifle - 3, "{loaded} rounds left of {rifle}");
    harness.run_until("A's prediction to agree", |h| {
        h.rounds(Some(a), peer_a) == h.rounds(None, peer_a)
    });

    // Everyone knows how long A's messages take, for the list of players.
    harness.run_until("B to know A's latency", |h| {
        h.player::<Latency>(Some(b), peer_a).is_some()
    });
}

#[test]
fn shot_barrels_go_off_and_hurt_who_is_around() {
    let mut harness = Harness::new();
    let (a, peer_a) = harness.join();
    let (b, peer_b) = harness.join();
    harness.run_for(Duration::from_secs(1));
    let mut inventory = Inventory::default();
    inventory.insert(ItemKind::Pistol, slot(0));
    harness.equip(a, peer_a, inventory);
    let barrels = harness.props(None, PropKind::Barrel).len();
    let (barrel, at) = harness
        .prop_near(None, PropKind::Barrel, Vec3::new(9.0, 0.0, -1.5))
        .unwrap();

    // A shoots a barrel of the stack from out of reach of the blast; B stands right behind it.
    harness.teleport(a, peer_a, Vec3::new(at.x - 6.0, 0.0, at.z));
    harness.teleport(b, peer_b, Vec3::new(at.x + 2.5, 0.0, at.z));
    let aim = harness.aiming_at(a, peer_a, at);
    harness.press(a, aim, Actions::USE);

    // It goes off, and sets off the barrels around it: everyone is told each explosion, and sees
    // them gone.
    harness.run_until("everyone to hear the barrels go off", |h| {
        [a, b]
            .into_iter()
            .all(|client| h.explosions(client).len() >= 4)
    });
    assert!(harness.server.world().get_entity(barrel).is_err());
    let first = harness.explosions(a)[0].position;
    assert!(first.distance(at) < 0.1, "{first} for a barrel at {at}");
    harness.run_until("everyone to see the barrels gone", |h| {
        [None, Some(a), Some(b)]
            .into_iter()
            .all(|world| h.props(world, PropKind::Barrel).len() == barrels - 4)
    });

    // The blasts killed B, who was too close, and spared A.
    harness.run_until("B to die of it, for everyone to see", |h| {
        [None, Some(a), Some(b)].into_iter().all(|world| {
            h.player::<Life>(world, peer_b)
                .and_then(|life| life.death().copied())
                .is_some_and(|death| death.cause == DeathCause::Exploded)
        })
    });
    assert_eq!(harness.server_health(peer_a), Some(MAX_HEALTH));
}
