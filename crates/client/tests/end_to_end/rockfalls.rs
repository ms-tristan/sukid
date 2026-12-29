//! Rockfalls: a train stops at one, which no hand moves and nobody walks through; a barrel shot beside it
//! clears it for everyone, the train goes on, and it stays cleared in the team's save.

use avian3d::prelude::{AngularVelocity, LinearVelocity, Position as BodyPosition};
use bevy::prelude::*;
use core::time::Duration;
use sukid_shared::inventory::Inventory;
use sukid_shared::items::ItemKind;
use sukid_shared::life::Life;
use sukid_shared::map::{Map, Placement};
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Actions, FramePosition, PlayerInput, Position};
use sukid_shared::train::{self, CarKind, Lever};

use crate::harness::{Harness, folder, slot};
use crate::train::{long_line, place_of};

/// Where the map has the rocks along the long line: between its station and the players' train, which stands
/// at random towards its other end. The test brings them near it.
const ROCKS: Vec3 = Vec3::new(150.0, 2.5, 0.0);

fn map() -> Map {
    let mut map = long_line();
    map.props
        .push(Placement::new(PropKind::Rockfall, ROCKS, 0.0));
    map
}

/// Puts a prop of the server's at `at`, at rest.
fn put(harness: &mut Harness, prop: Entity, at: Vec3) {
    let world = harness.server.world_mut();
    world.entity_mut(prop).insert((
        BodyPosition(at),
        LinearVelocity::ZERO,
        AngularVelocity::ZERO,
    ));
}

#[test]
fn a_barrel_clears_the_rockfall_that_stops_a_train_for_good() {
    let folder = folder("rockfalls");
    let mut harness = Harness::with_save(map(), &folder);
    let (a, ada) = harness.join_as("Ada");
    let everyone = [None, Some(a)];
    let half = PropKind::Rockfall.definition().shape.size() / 2.0;
    harness.run_until("A to see the rocks", |h| {
        h.props(Some(a), PropKind::Rockfall).len() == 1
    });

    // The engine on its mount, their train runs back to the rocks, and stops there with a crash.
    let own = |h: &mut Harness| h.player::<FramePosition>(None, ada).unwrap().car.unwrap();
    let car = own(&mut harness);
    let place = place_of(&mut harness, None, car).unwrap();
    let (engine, _) = harness.props(None, PropKind::Engine)[0];
    let seat = place.to_world(train::seat(CarKind::Metro, PropKind::Engine).unwrap());
    put(&mut harness, engine, seat);
    let (rocks, _) = harness.props(None, PropKind::Rockfall)[0];
    let at = ROCKS.with_x(place.position.x - 25.0);
    put(&mut harness, rocks, at);
    let back = -(place.rotation() * Vec3::X).x.signum();
    let drive = |h: &mut Harness, lever: f32| {
        let lever = Lever(lever as i8);
        h.server.world_mut().entity_mut(engine).insert(lever);
    };
    harness.run_for(Duration::from_millis(300));
    drive(&mut harness, 2.0 * back);
    let gap = half.x + CarKind::Metro.layout().max.x;
    let stopped = |h: &mut Harness, world: Option<usize>| {
        let place = place_of(h, world, car).unwrap();
        place.speed == 0.0 && (place.position.x - at.x - gap).abs() < 0.2
    };
    harness.run_until_within(Duration::from_secs(30), "the train to hit the rocks", |h| {
        everyone.into_iter().all(|world| stopped(h, world))
            && (h.crashes(a).iter()).any(|crash| (at.x - crash.position.x).abs() < 3.0)
    });
    harness.run_for(Duration::from_secs(1));
    assert!(stopped(&mut harness, None), "it goes through");
    drive(&mut harness, 0.0);

    // On the other side, bare hands do nothing to them, and nobody walks through them.
    let beyond = at.x - half.x;
    harness.teleport(a, ada, Vec3::new(beyond - 1.5, 0.1, 0.0));
    let input = harness.aiming_at(a, ada, at.with_y(1.5));
    let hold = PlayerInput::new(Vec2::X, Actions::USE).with_aim(input.aim());
    harness.send(a, hold);
    for _ in 0..20 {
        harness.run_for(Duration::from_millis(100));
        assert_eq!(harness.holder(rocks), None);
    }
    harness.send(a, PlayerInput::default());
    harness.run_for(Duration::from_millis(300));
    for world in everyone {
        let feet: Position = harness.player(world, ada).unwrap();
        assert!(feet.x < beyond, "{world:?}: {feet:?}");
        assert!(feet.x > beyond - 1.0, "it never got there: {feet:?}");
    }

    // The station's barrel, brought beside them and shot from afar: they are gone.
    let mut inventory = Inventory::default();
    inventory.insert(ItemKind::Pistol, slot(0));
    harness.equip(a, ada, inventory);
    harness.teleport(a, ada, Vec3::new(beyond - 14.0, 0.1, 0.0));
    let barrel = harness.props(None, PropKind::Barrel)[0].0;
    let beside = Vec3::new(beyond - 1.2, 0.8, 0.0);
    put(&mut harness, barrel, beside);
    harness.run_until("A to see the barrel by the rocks", |h| {
        (h.prop_near(Some(a), PropKind::Barrel, beside))
            .is_some_and(|(_, at)| at.distance(beside) < 0.5)
    });
    let target = harness.server_prop(barrel);
    let input = harness.aiming_at(a, ada, target);
    harness.press(a, input, Actions::USE);
    harness.run_until("everyone to see the rocks gone", |h| {
        everyone
            .into_iter()
            .all(|world| h.props(world, PropKind::Rockfall).is_empty())
    });
    assert_eq!(harness.explosions(a).len(), 1);
    assert_eq!(harness.player::<Life>(None, ada), Some(Life::Alive));

    // The way is free, for the train and for good.
    harness.teleport(a, ada, Vec3::new(40.0, 1.3, 5.0));
    drive(&mut harness, 2.0 * back);
    harness.run_until_within(Duration::from_secs(20), "the train to go on", |h| {
        place_of(h, Some(a), car).is_some_and(|place| place.position.x < at.x)
    });
    harness.server.world_mut().write_message(AppExit::Success);
    harness.run_for(Duration::from_millis(300));
    harness.restart(map(), &folder);
    harness.update();
    assert_eq!(harness.props(None, PropKind::Rockfall), []);
    drop(harness);
    std::fs::remove_dir_all(folder).unwrap();
}
