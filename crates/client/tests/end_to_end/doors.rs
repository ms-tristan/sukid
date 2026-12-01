//! Doors: a closed door stops players; using it (the pick-up button) opens it, away from who used
//! it, and everyone sees it swing; a locked one only rattles.

use bevy::prelude::*;
use core::time::Duration;
use sukid_shared::city::{Element, Fixture, FixtureKind};
use sukid_shared::doors::{Door, DoorKnocks, DoorSwing};
use sukid_shared::map::Map;
use sukid_shared::pose::Pose;
use sukid_shared::protocol::{Actions, Position};

use crate::harness::Harness;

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

/// The swing and the knocks of door `index`, as a world sees it.
fn door(harness: &mut Harness, client: Option<usize>, index: u16) -> Option<(f32, u8)> {
    let world = harness.world_mut(client);
    let mut doors = world.query::<(&Door, &DoorSwing, Option<&DoorKnocks>)>();
    doors
        .iter(world)
        .find(|(door, ..)| door.0 == index)
        .map(|(_, swing, knocks)| (swing.0, knocks.map_or(0, |knocks| knocks.0)))
}

#[test]
fn players_open_doors_and_everyone_sees_them_swing() {
    let mut harness = Harness::with_map(post_and_substation());
    let (a, peer_a) = harness.join();
    let (b, _) = harness.join();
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

    // Used, it opens away from A, and everyone sees it open.
    let leaf = Vec3::new(2.075, 1.2, 0.85);
    let input = harness.aiming_at(a, peer_a, leaf);
    harness.press(a, input, Actions::PICK_UP);
    harness.run_until("everyone to see the door open", |h| {
        [None, Some(a), Some(b)]
            .into_iter()
            .all(|world| door(h, world, 0).is_some_and(|(swing, _)| swing.abs() > 1.0))
    });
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
            .all(|world| door(h, world, 1).is_some_and(|(_, knocks)| knocks == 1))
    });
    assert_eq!(
        door(&mut harness, None, 1).map(|(swing, _)| swing),
        Some(0.0)
    );
}
