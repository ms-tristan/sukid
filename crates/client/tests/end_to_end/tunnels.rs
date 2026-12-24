//! The tunnels: a map made of tunnel modules reaches the clients whole, they rebuild the same
//! rails and openings as the server, a player walks along a tunnel between its walls, and wakes in
//! a train of its own on a network.

use bevy::prelude::*;
use core::time::Duration;
use std::path::Path;
use sukid_shared::arena::Arena;
use sukid_shared::city::tunnel::HALF_WIDTH;
use sukid_shared::city::tunnel::network::{NetworkParams, generate};
use sukid_shared::map::Map;
use sukid_shared::protocol::FramePosition;
use sukid_shared::train::{Car, CarPlace};

use crate::harness::Harness;

/// The map chaining every module (see the `tunnel_modules` example).
fn tunnels() -> Map {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../shared/maps/tunnels.ron");
    Map::load(&path).expect("the map of the tunnels opens")
}

#[test]
fn clients_rebuild_the_tunnels_and_players_walk_them() {
    let map = tunnels();
    let mut harness = Harness::with_map(map.clone());
    let (a, peer) = harness.join();

    // The client got the modules with its token, and built the same track and openings.
    assert_eq!(harness.clients[a].world().resource::<Map>(), &map);
    let client = harness.clients[a].world().resource::<Arena>();
    let (rails, portals) = (client.rails().clone(), client.portals().to_vec());
    assert!(rails.len() > 20 && portals.len() > 20);
    assert_eq!(&rails, harness.arena().rails());
    assert_eq!(portals, harness.arena().portals());

    // From the spawn point, a player walks down the first tunnel, along its track, on its floor,
    // between its walls.
    let start = harness.arena().spawn_points().next().unwrap();
    harness.teleport(a, peer, start);
    harness.set_input(a, Vec2::X);
    harness.run_for(Duration::from_secs(2));
    harness.set_input(a, Vec2::ZERO);
    harness.run_for(Duration::from_millis(500));
    let (_, moved) = harness.server_player(peer).unwrap();
    assert!(moved.x > start.x + 5.0, "{start} -> {moved}");
    assert!(moved.y.abs() < 0.05, "on the tunnel's floor: {moved}");
    assert!(moved.z.abs() < HALF_WIDTH, "between the walls: {moved}");
    // Pushing into the left wall, it stays inside.
    harness.set_input(a, Vec2::NEG_Y);
    harness.run_for(Duration::from_secs(2));
    harness.set_input(a, Vec2::ZERO);
    harness.run_for(Duration::from_millis(500));
    let (_, pressed) = harness.server_player(peer).unwrap();
    assert!(pressed.z > -HALF_WIDTH, "through the wall: {pressed}");
    assert!(
        pressed.z < moved.z - 0.3,
        "it didn't move: {moved} -> {pressed}"
    );
}

#[test]
fn clients_rebuild_a_network_grown_from_a_seed() {
    let map = generate(3, &NetworkParams::default()).map();
    let mut harness = Harness::with_map(map.clone());
    let (a, peer) = harness.join();

    // The client got the network with its token, and built the same track and openings.
    assert_eq!(harness.clients[a].world().resource::<Map>(), &map);
    let client = harness.clients[a].world().resource::<Arena>();
    assert!(client.rails().len() > 40);
    assert_eq!(client.rails(), harness.arena().rails());
    assert_eq!(client.portals(), harness.arena().portals());

    // The player wakes standing in a car of its own, on the track.
    let car = harness
        .player::<FramePosition>(None, peer)
        .and_then(|frame| frame.car)
        .expect("the player wakes in a car");
    let (_, feet) = harness.server_player(peer).unwrap();
    let world = harness.server.world_mut();
    let mut cars = world.query::<(&Car, &CarPlace)>();
    let (_, place) = cars
        .iter(world)
        .find(|(other, _)| **other == car)
        .expect("its car stands on the track");
    assert!(place.holds(feet + Vec3::Y * 0.5), "{feet} not in {place:?}");
}
