//! End-to-end test: a real server and headless clients, talking over sockets on localhost.

use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use core::time::Duration;
use lightyear::netcode::generate_key;
use lightyear::prelude::client::input::InputSystems;
use lightyear::prelude::input::native::{ActionState, InputMarker};
use lightyear::prelude::*;
use std::time::Instant;
use sukid_client::ClientNetworkPlugin;
use sukid_client::connection::{ConnectionStatus, JoinServer, LeaveServer, ServerAddress};
use sukid_server::{ServerListenAddr, ServerPlugin, ServerSettings};
use sukid_shared::player::{MAX_HEALTH, RUN_SPEED, WALK_SPEED};
// 0.7 × RUN_SPEED is above WALK_SPEED: walking could not cover it.
const _: () = assert!(0.7 * RUN_SPEED > 1.1 * WALK_SPEED);
use sukid_shared::protocol::{Actions, Health, PlayerId, PlayerInput, Position, Stance};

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

struct Harness {
    server: App,
    port: u16,
    clients: Vec<App>,
}

impl Harness {
    fn new() -> Self {
        let mut server = App::new();
        server.add_plugins((MinimalPlugins, StatesPlugin));
        server.add_plugins(ServerPlugin {
            settings: ServerSettings {
                bind: "127.0.0.1:0".parse().unwrap(),
                max_players: 4,
                private_key: generate_key(),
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

    fn add_client(&mut self) -> usize {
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
        client.finish();
        client.cleanup();
        let server = ServerAddress {
            host: "127.0.0.1".into(),
            port: self.port,
        };
        client.world_mut().trigger(JoinServer(server));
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

    /// The stance of a player, as seen by the server, or by a client.
    fn stance(&mut self, client: Option<usize>, peer: PeerId) -> Option<Stance> {
        let world = match client {
            Some(client) => self.clients[client].world_mut(),
            None => self.server.world_mut(),
        };
        let mut query = world.query::<(&PlayerId, &Stance)>();
        query
            .iter(world)
            .find(|(id, _)| id.0 == peer)
            .map(|(_, stance)| *stance)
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
