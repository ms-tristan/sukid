//! The first train, made of what players find: axles that roll along the rails, a pallet let go over two of
//! them, and the pump that drives it, by one player, or faster by two.

use avian3d::prelude::{AngularVelocity, LinearVelocity, Position as BodyPosition};
use bevy::prelude::*;
use core::time::Duration;
use lightyear::prelude::PeerId;
use sukid_shared::battery::Charger;
use sukid_shared::city::tunnel::RAIL_TOP;
use sukid_shared::map::{Map, Placement};
use sukid_shared::player;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Actions, FramePosition, PlayerInput, Position};
use sukid_shared::train::motion::PUMPED;
use sukid_shared::train::{self, Car, CarKind, CarPlace};

use crate::harness::{Harness, HoldingButtons};
use crate::introduction::line;

/// How high over the floor the middle of an axle is on the rails.
const ON_RAILS: f32 = RAIL_TOP + 0.42;

/// Puts `prop` at `at`, at rest.
pub(crate) fn lay(harness: &mut Harness, prop: Entity, at: Vec3) {
    let still = (LinearVelocity::ZERO, AngularVelocity::ZERO);
    let world = harness.server.world_mut();
    (world.entity_mut(prop)).insert((BodyPosition(at), Position(at), still));
}

/// Puts `peer` on `car`, its feet at `feet` in the car's frame.
pub(crate) fn aboard(harness: &mut Harness, peer: PeerId, car: Car, feet: Vec3) {
    let place = place_of(harness, None, car);
    let (entity, _) = harness.server_player(peer).unwrap();
    let frame = FramePosition {
        car: Some(car),
        feet,
    };
    let world = harness.server.world_mut();
    (world.entity_mut(entity)).insert((Position(place.to_world(feet)), frame));
}

pub(crate) fn place_of(harness: &mut Harness, client: Option<usize>, car: Car) -> CarPlace {
    let world = harness.world_mut(client);
    let mut cars = world.query::<(&Car, &CarPlace)>();
    let found = cars.iter(world).find(|(other, _)| **other == car);
    *found.expect("the car").1
}

/// Has the player at an end of the pump of `car` hold its handle, to push it towards its front (1) or its
/// rear (-1).
pub(crate) fn pumping(harness: &mut Harness, (client, peer): (usize, PeerId), car: Car, way: f32) {
    let layout = place_of(harness, None, car).kind.layout();
    let pivot = layout.pump.unwrap();
    let feet = Vec3::new(pivot.x - 1.2 * way, layout.floor(), 0.85 * pivot.z);
    aboard(harness, peer, car, feet);
    harness.run_until("the player to see itself aboard", |h| {
        h.player::<FramePosition>(Some(client), peer)
            .is_some_and(|frame| frame.car == Some(car) && frame.feet.distance(feet) < 0.1)
    });
    let handle = pivot - Vec3::X * 0.8 * way;
    let handle = place_of(harness, None, car).to_world(handle);
    let input = harness.aiming_at(client, peer, handle);
    harness.send(client, input.holding(Actions::USE));
}

/// The line the introduction leads to, thus without a train, with what makes a handcar further on, along `x`
/// from there: more of what the introduction has.
pub(crate) fn parts() -> (Map, Vec3) {
    let mut map = line();
    let at = Vec3::new(120.0, 0.0, 0.0);
    let prop = |kind, x: f32, y: f32| Placement::new(kind, at + Vec3::new(x, y, 0.0), 0.0);
    map.props = vec![
        prop(PropKind::Axle, 0.0, ON_RAILS),
        prop(PropKind::Axle, 12.0, ON_RAILS),
        prop(PropKind::Pallet, 24.0, 0.5),
        prop(PropKind::Pump, 30.0, 0.6),
    ];
    (map, at)
}

/// The props of a `kind` laid along the line from `at`, not the introduction's.
pub(crate) fn laid(harness: &mut Harness, kind: PropKind, at: Vec3) -> Vec<(Entity, Vec3)> {
    let mut props = harness.props(None, kind);
    props.retain(|(_, prop)| prop.distance(at) < 60.0);
    props
}

/// The handcar made of the parts, its pump on it.
pub(crate) fn make(harness: &mut Harness, at: Vec3) -> Car {
    let axles = laid(harness, PropKind::Axle, at);
    for ((axle, _), aside) in axles.into_iter().zip([-0.8, 0.9]) {
        lay(harness, axle, at + Vec3::new(aside, ON_RAILS, 0.0));
    }
    let (pallet, _) = laid(harness, PropKind::Pallet, at)[0];
    // Let go askew over them, a little aside.
    lay(harness, pallet, at + Vec3::new(0.3, 1.7, 0.2));
    let car = handcar(harness, "the pallet to settle on the axles");
    let place = place_of(harness, None, car);
    let (pump, _) = laid(harness, PropKind::Pump, at)[0];
    let seat = train::seat(CarKind::Handcar, PropKind::Pump).unwrap();
    lay(
        harness,
        pump,
        place.to_world(seat + Vec3::new(0.1, 0.1, 0.0)),
    );
    harness.run_for(Duration::from_millis(300));
    car
}

/// Sets the introduction's charger, a full battery on it, on its mount of `car`.
pub(crate) fn power(harness: &mut Harness, car: Car) -> Entity {
    let (charger, _) = harness.props(None, PropKind::Charger)[0];
    let world = harness.server.world_mut();
    world.entity_mut(charger).insert(Charger::full());
    let place = place_of(harness, None, car);
    let seat = train::seat(place.kind, PropKind::Charger).unwrap();
    lay(harness, charger, place.to_world(seat));
    charger
}

/// The only handcar there is, once there is one.
fn handcar(harness: &mut Harness, what: &str) -> Car {
    let find = |h: &mut Harness| {
        let world = h.server.world_mut();
        let mut cars = world.query::<(&Car, &CarPlace)>();
        let mut cars = cars.iter(world);
        (cars.find(|(_, place)| place.kind == CarKind::Handcar)).map(|(car, _)| *car)
    };
    harness.run_until(what, |h| find(h).is_some());
    find(harness).unwrap()
}

#[test]
fn an_axle_rolls_along_the_rails_and_comes_off_pulled_aside() {
    let (map, at) = parts();
    let mut harness = Harness::with_map(map);
    let (a, ada) = harness.join();
    let axles = laid(&mut harness, PropKind::Axle, at);
    let (axle, from) = *(axles.iter())
        .min_by(|a, b| a.1.x.total_cmp(&b.1.x))
        .unwrap();
    assert!(from.distance(at + Vec3::Y * ON_RAILS) < 0.05, "{from}");

    // Walked into from behind, it rolls ahead, on the rails.
    harness.teleport(a, ada, at + Vec3::new(-2.0, 0.05, 0.1));
    let ahead = harness
        .aiming_at(a, ada, at + Vec3::new(9.0, 0.6, 0.1))
        .aim();
    harness.send(
        a,
        PlayerInput::new(Vec2::X * 0.4, Actions::NONE).with_aim(ahead),
    );
    harness.run_until_within(Duration::from_secs(12), "the axle to roll", |h| {
        h.server_prop(axle).x > from.x + 3.0
    });
    let rolled = harness.server_prop(axle);
    assert!(
        rolled.z.abs() < 0.05 && (rolled.y - from.y).abs() < 0.05,
        "{rolled}"
    );
    harness.run_until("A to see it there too", |h| {
        let seen = h.props(Some(a), PropKind::Axle);
        seen.iter().any(|(_, seen)| seen.x > from.x + 3.0)
    });
    harness.send(a, PlayerInput::default());

    // Held from its side and pulled away, it is dragged off them.
    harness.run_until_within(Duration::from_secs(20), "it to stand", |h| {
        let entity = h.server.world().entity(axle);
        entity
            .get::<LinearVelocity>()
            .is_some_and(|v| v.length() < 0.02)
    });
    let stands = harness.server_prop(axle);
    harness.teleport(a, ada, stands + Vec3::new(0.0, 0.05 - stands.y, 2.6));
    let input = harness.aiming_at(a, ada, stands + Vec3::Z * 0.8);
    harness.send(a, input.holding(Actions::USE));
    harness.run_until("A to hold it", |h| h.holder(axle) == Some(ada));
    harness.run_until_within(Duration::from_secs(20), "it to come off", |h| {
        let at = h.server_prop(axle);
        let (_, feet) = h.server_player(ada).unwrap();
        // Walking backwards, no faster than it follows.
        let pace = if feet.distance(at) > 2.8 { 0.05 } else { 0.3 };
        let aim = h.aiming_at(a, ada, at).aim();
        h.send(
            a,
            PlayerInput::new(Vec2::Y * pace, Actions::USE).with_aim(aim),
        );
        h.run_for(Duration::from_millis(30));
        // On the floor beside them: the tunnel is no wider.
        at.z > 0.4 && at.y < ON_RAILS - 0.15
    });
}

#[test]
fn a_pallet_on_two_axles_and_a_pump_make_a_handcar_which_two_drive_faster_than_one() {
    let (map, at) = parts();
    let mut harness = Harness::with_map(map);
    let (a, ada) = harness.join_as("Ada");
    let (b, bob) = harness.join_as("Bob");
    let car = make(&mut harness, at);
    for kind in [PropKind::Axle, PropKind::Pallet] {
        assert!(laid(&mut harness, kind, at).is_empty(), "{kind:?} left");
    }
    harness.run_until("both to see it", |h| {
        [a, b].into_iter().all(|client| {
            let world = h.world_mut(Some(client));
            let mut cars = world.query::<&Car>();
            cars.iter(world).any(|other| *other == car)
        })
    });

    // Nobody at it, it stands; A at its rear, it goes towards its front.
    let speed = |h: &mut Harness| place_of(h, None, car).speed;
    assert_eq!(speed(&mut harness), 0.0);
    pumping(&mut harness, (a, ada), car, 1.0);
    let alone = PUMPED[0];
    harness.run_until_within(Duration::from_secs(12), "it to go as one drives it", |h| {
        speed(h) > alone - 0.05
    });
    harness.run_for(Duration::from_secs(1));
    assert!(speed(&mut harness) < alone + 0.05);
    // B across from A adds its strength.
    pumping(&mut harness, (b, bob), car, -1.0);
    harness.run_until_within(Duration::from_secs(12), "it to go as two drive it", |h| {
        speed(h) > PUMPED[1] - 0.05
    });
    // Both still stand on it, as they see it themselves.
    for (client, peer) in [(a, ada), (b, bob)] {
        let frame = harness.player::<FramePosition>(Some(client), peer).unwrap();
        assert_eq!(frame.car, Some(car), "{frame:?}");
        assert!((frame.feet.y - CarKind::Handcar.layout().floor()).abs() < player::RADIUS);
    }
    // Let go, it slows down by itself.
    harness.send(a, PlayerInput::default());
    harness.send(b, PlayerInput::default());
    harness.run_until_within(Duration::from_secs(12), "it to slow down", |h| {
        speed(h) < alone
    });
}
