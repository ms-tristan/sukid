//! The first train, a bare handcar, and the pump that drives it, by one player, or faster by two.

use avian3d::prelude::{AngularVelocity, LinearVelocity, Position as BodyPosition};
use bevy::prelude::*;
use core::time::Duration;
use lightyear::prelude::PeerId;
use sukid_shared::aim::Aim;
use sukid_shared::battery::Charger;
use sukid_shared::city::{Element, ParkedTrain};
use sukid_shared::map::{Map, Placement};
use sukid_shared::player;
use sukid_shared::props::{Grabbed, PropKind};
use sukid_shared::protocol::{Actions, FramePosition, PlayerInput, Position, Stance};
use sukid_shared::train::motion::PUMPED;
use sukid_shared::train::{self, Car, CarKind, CarPlace};

use crate::harness::{Harness, HoldingButtons};
use crate::introduction::line;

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
    // Both as the server has them: rolling, it isn't where the player sees it.
    let place = place_of(harness, None, car);
    let eye = player::eye_position(place.to_world(feet), Stance::Standing);
    let handle = place.to_world(pivot - Vec3::X * 0.8 * way);
    let input = PlayerInput::default().with_aim(Aim::from_direction(handle - eye));
    harness.send(client, input.holding(Actions::USE));
}

/// The line the introduction leads to, thus without a train, with a bare handcar and a pump for it further on,
/// along `x` from there: more of what the introduction has.
pub(crate) fn parts() -> (Map, Vec3) {
    let mut map = line();
    let at = Vec3::new(120.0, 0.0, 0.0);
    map.elements.push(Element::Train(ParkedTrain {
        at: at.xz(),
        height: 0.0,
        cars: 1,
        kind: CarKind::Handcar,
        dead: false,
    }));
    let pump = at + Vec3::new(30.0, 0.6, 0.0);
    map.props = vec![Placement::new(PropKind::Pump, pump, 0.0)];
    (map, at)
}

/// The props of a `kind` laid along the line from `at`, not the introduction's.
pub(crate) fn laid(harness: &mut Harness, kind: PropKind, at: Vec3) -> Vec<(Entity, Vec3)> {
    let mut props = harness.props(None, kind);
    props.retain(|(_, prop)| prop.distance(at) < 60.0);
    props
}

/// The handcar at `at`, its pump set on it.
pub(crate) fn make(harness: &mut Harness, at: Vec3) -> Car {
    let world = harness.server.world_mut();
    let mut cars = world.query::<(&Car, &CarPlace)>();
    let mut cars = cars.iter(world);
    let found = cars.find(|(_, place)| place.position.xz().distance(at.xz()) < 1.0);
    let (&car, &place) = found.expect("the handcar");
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

/// Sets the introduction's charger, a full battery on it, on its mount of `car`, let go of there by a player.
pub(crate) fn power(harness: &mut Harness, car: Car) -> Entity {
    let (charger, _) = harness.props(None, PropKind::Charger)[0];
    let world = harness.server.world_mut();
    world.entity_mut(charger).insert(Charger::full());
    let place = place_of(harness, None, car);
    let seat = train::seat(place.kind, PropKind::Charger).unwrap();
    lay(harness, charger, place.to_world(seat));
    harness.run_for(Duration::from_millis(50));
    let held = Grabbed {
        by: PeerId::Server,
        distance: 1.0,
        grip: Vec3::ZERO,
    };
    let mut charged = harness.server.world_mut().entity_mut(charger);
    charged.insert(held).remove::<Grabbed>();
    charger
}

#[test]
fn a_pump_makes_a_bare_handcar_a_train_which_two_drive_faster_than_one() {
    let (map, at) = parts();
    let mut harness = Harness::with_map(map);
    let (a, ada) = harness.join_as("Ada");
    let (b, bob) = harness.join_as("Bob");
    let car = make(&mut harness, at);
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
