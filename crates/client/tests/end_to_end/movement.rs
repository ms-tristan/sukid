//! Joining and moving: the server moves players by their inputs alone, clients predict their own
//! and see the others, through jumps, crouches, runs, slides and climbs.

use bevy::prelude::*;
use core::time::Duration;
use lightyear::prelude::input::native::InputMarker;
use sukid_client::connection::{ConnectionStatus, LeaveServer};
use sukid_shared::aim::{Aim, Gaze};
use sukid_shared::arena::Arena;
use sukid_shared::city::{TRAINING_WALL_HEIGHTS, training_wall_foot};
use sukid_shared::map::Map;
use sukid_shared::player::{GRAVITY, JUMP_SPEED, MAX_HEALTH, RADIUS, RUN_SPEED, WALK_SPEED};
use sukid_shared::protocol::{Actions, PlayerInput, Stance, Traversal};

use crate::harness::Harness;

// 0.7 × RUN_SPEED is above WALK_SPEED: walking could not cover it.
const _: () = assert!(0.7 * RUN_SPEED > 1.1 * WALK_SPEED);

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

    // Looking down is replicated, for the others to see the head follow.
    let down = Aim::from_direction(Vec3::new(0.0, -1.0, -1.0));
    harness.send(a, PlayerInput::default().with_aim(down));
    harness.run_until("B to see A look down", |h| {
        h.player::<Gaze>(None, peer_a) == Some(Gaze::of(down))
            && h.player::<Gaze>(Some(b), peer_a) == Some(Gaze::of(down))
    });
    let seen = harness.player::<Gaze>(Some(b), peer_a).unwrap().pitch();
    assert!((seen + core::f32::consts::FRAC_PI_4).abs() < 0.02, "{seen}");
    harness.set_input(a, Vec2::ZERO);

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
