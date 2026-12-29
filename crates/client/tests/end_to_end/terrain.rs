//! A map with relief and creatures of its own: the server and the clients walk on the same
//! ground, and the creatures the map places stand where it says.

use bevy::prelude::*;
use core::time::Duration;
use sukid_shared::arena::Arena;
use sukid_shared::city::{Element, Tree};
use sukid_shared::map::{Creature, Map};
use sukid_shared::npc::NpcKind;
use sukid_shared::pose::Pose;
use sukid_shared::relief::Patch;
use sukid_shared::terrain::{Surface, Terrain};

use crate::harness::Harness;

/// 120 m of open ground, rising 0.1 m per meter towards the east, with a tree on the slope and
/// a cat standing further up.
fn slope() -> Map {
    let mut terrain = Terrain::covering(Vec2::splat(60.0), 4.0).unwrap();
    for row in 0..terrain.rows() {
        for column in 0..terrain.columns() {
            let at = terrain.node_position(column, row);
            terrain.set_node(column, row, (at.x + 60.0) * 0.1);
        }
    }
    // Some of it painted: the paint travels with the map too.
    terrain.set_surface(5, 5, Surface::Sand);
    let mut map = Map::empty(Vec2::splat(60.0));
    map.spawns = vec![Pose::default()];
    map.elements = vec![
        Element::Ground,
        Element::Tree(Tree {
            at: Vec2::new(30.0, 20.0),
            yaw: 0.0,
            scale: 1.0,
            height: 0.0,
        }),
    ];
    map.creatures = vec![Creature::new(NpcKind::Cat, Vec2::new(10.0, 10.0), 1.0)];
    map.terrain = Some(terrain);
    map
}

#[test]
fn players_walk_uphill_and_the_map_places_creatures() {
    let map = slope();
    let mut harness = Harness::with_map(map.clone());
    let (a, peer) = harness.join();

    // The client got the relief with its token, and simulates the same ground.
    assert_eq!(harness.clients[a].world().resource::<Map>(), &map);
    let sandy = map.terrain.as_ref().unwrap().cell_position(5, 5);
    let terrain = harness.clients[a]
        .world()
        .resource::<Map>()
        .terrain
        .clone()
        .unwrap();
    assert_eq!(terrain.surface_at(sandy), Surface::Sand);
    let probes = [Vec3::new(-30.0, 0.0, 5.0), Vec3::new(25.0, 0.0, -9.0)];
    for probe in probes {
        let client = harness.clients[a].world().resource::<Arena>().ground(probe);
        assert_eq!(client, harness.arena().ground(probe));
        assert!(client > 0.0, "{probe}: {client}");
    }

    // A appears on the ground, not under it: the spawn point is at the foot of the map's origin.
    let (_, start) = harness.server_player(peer).unwrap();
    let ground = harness.arena().ground(start);
    assert!((ground - 6.0).abs() < 0.05, "{ground}");
    assert!(start.y >= ground - 1e-3, "{start}");

    // Walking east carries it up the slope, on the ground all the way, the same for both sides.
    harness.set_input(a, Vec2::X);
    harness.run_for(Duration::from_secs(2));
    harness.set_input(a, Vec2::ZERO);
    harness.run_for(Duration::from_millis(500));
    let (_, moved) = harness.server_player(peer).unwrap();
    assert!(moved.x > start.x + 3.0, "{start} -> {moved}");
    let ground = harness.arena().ground(moved);
    assert!(
        (moved.y - ground).abs() < 0.05 && moved.y > start.y + 0.3,
        "{moved} on ground at {ground}"
    );
    harness.run_until("A's prediction to match the server", |h| {
        h.client_player(a, peer)
            .is_some_and(|(_, predicted, _)| predicted.distance(moved) < 0.02)
    });

    // The cat of the map stands where it was placed, on the ground, for everyone to see.
    for world in [None, Some(a)] {
        harness.run_until("the cat to show up", |h| {
            h.creatures(world, NpcKind::Cat).len() == 1
        });
        let (_, at) = harness.creatures(world, NpcKind::Cat)[0];
        let ground = harness.arena().ground(Vec3::new(10.0, 20.0, 10.0));
        assert!(at.xz().distance(Vec2::new(10.0, 10.0)) < 3.0, "{at}");
        assert!(at.y >= ground - 0.5 && at.y < ground + 3.0, "{at}");
    }
    assert!(harness.creatures(None, NpcKind::Zombie).is_empty());
}

#[test]
fn the_fog_round_a_town_turns_players_back() {
    // A town 200 m wide on the snow, the player in the fog over its last 60 m, a few steps from
    // where it is thickest.
    let mut map = Map::empty(Vec2::splat(140.0));
    map.elements = vec![Element::Ground];
    map.terrain = Some(Terrain::covering(Vec2::splat(140.0), 10.0).unwrap());
    map.patches = vec![Patch {
        at: Vec2::ZERO,
        yaw: 0.0,
        terrain: Terrain::flat(10.0, 21, 21).unwrap(),
        sky: None,
    }];
    map.spawns = vec![Pose {
        position: Vec3::X * 62.0,
        ..Pose::default()
    }];
    let mut harness = Harness::with_map(map);
    let (a, peer) = harness.join();
    let (_, start) = harness.server_player(peer).unwrap();
    // Out of the town: in three seconds it would be 18 m further, past the thickest at 70 m.
    harness.set_input(a, Vec2::X);
    harness.run_for(Duration::from_secs(3));
    let (_, stopped) = harness.server_player(peer).unwrap();
    assert!(stopped.x > start.x + 0.5, "{start} -> {stopped}");
    assert!(stopped.x < 69.0, "through the fog: {stopped}");
    // Back into the town, as fast as ever.
    harness.set_input(a, -Vec2::X);
    harness.run_for(Duration::from_secs(2));
    harness.set_input(a, Vec2::ZERO);
    harness.run_for(Duration::from_millis(500));
    let (_, back) = harness.server_player(peer).unwrap();
    assert!(back.x < stopped.x - 9.0, "{stopped} -> {back}");
    harness.run_until("the client's prediction to match the server", |h| {
        h.client_player(a, peer)
            .is_some_and(|(_, predicted, _)| predicted.distance(back) < 0.02)
    });
}
