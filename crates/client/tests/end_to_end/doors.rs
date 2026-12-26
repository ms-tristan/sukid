//! Doors: a closed door stops players; using it (the pick-up button) opens it, away from who used
//! it, and everyone sees its handle turn and it swing; a locked one only rattles. A gate opens outwards even towards
//! who opens it: it pushes them back.

use bevy::prelude::*;
use core::time::Duration;
use sukid_shared::city::{Element, Fixture, FixtureKind};
use sukid_shared::doors::{Door, DoorStyle, DoorSwing, DoorTries};
use sukid_shared::inventory::Inventory;
use sukid_shared::items::ItemKind;
use sukid_shared::map::Map;
use sukid_shared::player::MAX_HEALTH;
use sukid_shared::pose::Pose;
use sukid_shared::protocol::{Actions, Position};

use crate::harness::{Harness, slot};

/// The militia post (one door, unlocked, on its east side) and a substation (two, locked).
fn post_and_substation() -> Map {
    let mut map = Map::empty(Vec2::splat(40.0));
    let fixture = |kind, x| {
        Element::Fixture(Fixture {
            kind,
            at: Vec2::new(x, 0.0),
            yaw: 0.0,
            height: 0.0,
        })
    };
    map.elements = vec![
        Element::Ground,
        fixture(FixtureKind::MilitiaPost, 0.0),
        fixture(FixtureKind::Substation, 20.0),
    ];
    map.spawns = vec![Pose::at(Vec3::new(10.0, 0.0, -10.0))];
    map
}

/// The swing and the tries of door `index`, as a world sees it.
fn door(harness: &mut Harness, client: Option<usize>, index: u16) -> Option<(f32, u8)> {
    let world = harness.world_mut(client);
    let mut doors = world.query::<(&Door, &DoorSwing, Option<&DoorTries>)>();
    doors
        .iter(world)
        .find(|(door, ..)| door.0 == index)
        .map(|(_, swing, tries)| (swing.0, tries.map_or(0, |tries| tries.0)))
}

#[test]
fn players_open_doors_and_everyone_sees_them_swing() {
    let mut harness = Harness::with_map(post_and_substation());
    let (a, peer_a) = harness.join();
    let (b, peer_b) = harness.join();
    harness.run_until("everyone to see the doors", |h| {
        [None, Some(a), Some(b)]
            .into_iter()
            .all(|world| door(h, world, 0).is_some() && door(h, world, 2).is_some())
    });
    assert_eq!(door(&mut harness, None, 0), Some((0.0, 0)));

    // Shut, the post's door stops A, who walks into it.
    let outside = Vec3::new(3.6, 0.0, 0.85);
    harness.teleport(a, peer_a, outside);
    harness.set_input(a, Vec2::NEG_X);
    harness.run_for(Duration::from_secs(1));
    let stopped: Position = harness.player(None, peer_a).unwrap();
    assert!(stopped.x > 2.3, "walked through a shut door: {stopped:?}");
    harness.set_input(a, Vec2::ZERO);

    // It doesn't stop a shot, which hurts B behind it; but it stops a blow.
    let behind = Vec3::new(stopped.x - 1.3, stopped.y, stopped.z);
    harness.teleport(b, peer_b, behind);
    let mut inventory = Inventory::default();
    inventory.insert(ItemKind::Pistol, slot(0));
    harness.equip(a, peer_a, inventory);
    let input = harness
        .aiming_at(a, peer_a, behind + Vec3::Y)
        .with_slot(slot(0));
    harness.press(a, input, Actions::STRIKE);
    harness.run_for(Duration::from_millis(600));
    assert_eq!(harness.server_health(peer_b), Some(MAX_HEALTH));
    harness.press(a, input, Actions::USE);
    harness.run_until("B to be shot through the door", |h| {
        h.client_health(b, peer_b)
            .is_some_and(|health| health < MAX_HEALTH)
    });
    harness.teleport(b, peer_b, Vec3::new(8.0, 0.0, 8.0));
    harness.equip(a, peer_a, Inventory::default());

    // Used, it opens away from A, and everyone sees it open.
    let leaf = Vec3::new(2.075, 1.2, 0.85);
    let input = harness.aiming_at(a, peer_a, leaf);
    harness.press(a, input, Actions::PICK_UP);
    harness.run_until("everyone to see the door open", |h| {
        [None, Some(a), Some(b)]
            .into_iter()
            .all(|world| door(h, world, 0).is_some_and(|(swing, _)| swing.abs() > 1.0))
    });
    // Its handle was turned once: clients show it.
    for world in [None, Some(a), Some(b)] {
        assert_eq!(
            door(&mut harness, world, 0).map(|(_, tries)| tries),
            Some(1)
        );
    }
    // Then A walks in.
    harness.set_input(a, Vec2::NEG_X);
    harness.run_until("A to walk into the post", |h| {
        h.player::<Position>(None, peer_a)
            .is_some_and(|p| p.x < 1.2)
    });
    harness.set_input(a, Vec2::ZERO);

    // The substation's doors are locked: they rattle, and stay shut. (Standing still first: the
    // inputs on their way would walk A off where it is put.)
    harness.run_for(Duration::from_millis(500));
    harness.teleport(a, peer_a, Vec3::new(18.6, 0.0, 3.3));
    harness.run_for(Duration::from_millis(300));
    let leaf = Vec3::new(18.62, 1.2, 1.65);
    let input = harness.aiming_at(a, peer_a, leaf);
    harness.press(a, input, Actions::PICK_UP);
    harness.run_until("everyone to hear the locked door", |h| {
        [None, Some(a), Some(b)]
            .into_iter()
            .all(|world| door(h, world, 1).is_some_and(|(_, tries)| tries == 1))
    });
    assert_eq!(
        door(&mut harness, None, 1).map(|(swing, _)| swing),
        Some(0.0)
    );
}

#[test]
fn a_gate_opens_towards_who_opens_it_and_pushes_them_back() {
    let mut map = Map::empty(Vec2::splat(40.0));
    map.elements = vec![
        Element::Ground,
        Element::Fixture(Fixture {
            kind: FixtureKind::Garages,
            at: Vec2::ZERO,
            yaw: 0.0,
            height: 0.0,
        }),
    ];
    map.spawns = vec![Pose::at(Vec3::new(0.0, 0.0, 15.0))];
    let mut harness = Harness::with_map(map);
    let (a, peer_a) = harness.join();
    // A gate that opens, and where its leaf swings to: A stands there, in its way.
    let (index, gate) = harness
        .arena()
        .doors()
        .iter()
        .enumerate()
        .find(|(_, door)| door.style == DoorStyle::Garage && !door.locked)
        .map(|(index, door)| (index as u16, *door))
        .expect("an open garage");
    let (closed, _) = gate.leaf(0.0);
    let (open, _) = gate.leaf(gate.opening_from(closed));
    let towards = (open - closed).with_y(0.0).normalize();
    let before = closed.with_y(0.0) + towards * 0.9;
    harness.teleport(a, peer_a, before);
    harness.run_until("A to see the gate", |h| door(h, Some(a), index).is_some());
    let input = harness.aiming_at(a, peer_a, closed);
    harness.press(a, input, Actions::PICK_UP);
    harness.run_until("the gate to open wide", |h| {
        door(h, None, index).is_some_and(|(swing, _)| swing.abs() > 1.5)
    });
    let after: Position = harness.player(None, peer_a).unwrap();
    let back = (after.0 - closed).with_y(0.0).dot(towards);
    assert!(
        back > 0.95,
        "A wasn't pushed out of the gate's way: {after:?}"
    );
}

/// The militia post broken apart into its parts, as a map editor does it.
fn post_in_parts() -> Map {
    let mut map = post_and_substation();
    let Element::Fixture(post) = map.elements[1] else {
        panic!("the post comes second");
    };
    let parts = post.broken_apart(0.0, "Militia post", &mut map.groups);
    map.elements = vec![Element::Ground];
    map.elements.extend(parts.into_iter().map(Element::Part));
    map
}

#[test]
fn a_fixture_broken_apart_stops_players_and_opens_its_doors_the_same() {
    let mut harness = Harness::with_map(post_in_parts());
    let (a, peer_a) = harness.join();
    harness.run_until("A to see the door", |h| door(h, Some(a), 0).is_some());
    // Its walls and its shut door stop A, as the whole post's do.
    let outside = Vec3::new(3.6, 0.0, 0.85);
    harness.teleport(a, peer_a, outside);
    harness.set_input(a, Vec2::NEG_X);
    harness.run_for(Duration::from_secs(1));
    let stopped: Position = harness.player(None, peer_a).unwrap();
    assert!(stopped.x > 2.3, "walked through a shut door: {stopped:?}");
    harness.set_input(a, Vec2::ZERO);
    harness.run_for(Duration::from_millis(300));
    let leaf = Vec3::new(2.075, 1.2, 0.85);
    let input = harness.aiming_at(a, peer_a, leaf);
    harness.press(a, input, Actions::PICK_UP);
    harness.run_until("the door of the parts to open", |h| {
        door(h, Some(a), 0).is_some_and(|(swing, _)| swing.abs() > 1.0)
    });
}
