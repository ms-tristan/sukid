//! Driving: the horn set on the bracket on a car's front sounds as its button is pressed, once a blast,
//! and nothing does without one; the brake stops the train against its engine, holds it, and lets it go;
//! the handle of an end door nothing is coupled to turns for nothing. Everyone sees it all.

use avian3d::prelude::{AngularVelocity, LinearVelocity, Position as BodyPosition};
use bevy::prelude::*;
use core::time::Duration;
use lightyear::prelude::PeerId;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Actions, FramePosition, Position};
use sukid_shared::train::{self, Blasts, Car, CarControls, CarKind, Lever};

use crate::harness::{Harness, HoldingButtons as _};
use crate::train::{car_at_the_back_of_the_station, place_of};

/// The controls of a car, as a world sees them.
fn controls(harness: &mut Harness, client: Option<usize>, car: Car) -> Option<CarControls> {
    let world = harness.world_mut(client);
    let mut cars = world.query::<(&Car, &CarControls)>();
    let known = cars.iter(world).find(|(other, _)| **other == car);
    known.map(|(_, controls)| *controls)
}

/// How many times the station's horn sounded, as a world sees it.
fn blasts(harness: &mut Harness, client: Option<usize>) -> Option<u8> {
    let world = harness.world_mut(client);
    world.query::<&Blasts>().iter(world).next().map(|b| b.0)
}

/// A player works what is at `at`, in the frame of the car it stands in.
fn work(harness: &mut Harness, client: usize, peer: PeerId, car: Car, at: Vec3) {
    let place = place_of(harness, Some(client), car).unwrap();
    let input = harness.aiming_at(client, peer, place.to_world(at));
    harness.press(client, input, Actions::PICK_UP);
}

/// Puts a player at the driver's post at a car's front, inside.
fn to_the_post(harness: &mut Harness, client: usize, peer: PeerId, car: Car) {
    let feet = Vec3::new(8.4, CarKind::Metro.layout().floor(), 0.3);
    let place = place_of(harness, None, car).unwrap();
    let (player, _) = harness.server_player(peer).unwrap();
    harness.server.world_mut().entity_mut(player).insert((
        Position(place.to_world(feet)),
        FramePosition {
            car: Some(car),
            feet,
        },
    ));
    harness.run_until("the player to be at the driver's post", |h| {
        h.player::<FramePosition>(Some(client), peer)
            .is_some_and(|frame| frame.car == Some(car) && frame.feet.distance(feet) < 0.1)
    });
}

#[test]
fn a_driver_sounds_the_horn_and_brakes_the_train_which_everyone_sees() {
    let (mut harness, a, peer_a, car, engine) = car_at_the_back_of_the_station();
    let (b, _) = harness.join();
    let everyone = [None, Some(a), Some(b)];

    let place = place_of(&mut harness, None, car).unwrap();
    to_the_post(&mut harness, a, peer_a, car);

    // Without a horn on the train, its button only goes in.
    let button = CarKind::Metro.layout().buttons[1];
    work(&mut harness, a, peer_a, car, button);
    harness.run_until("everyone to see the button pressed", |h| {
        everyone
            .into_iter()
            .all(|world| controls(h, world, car).is_some_and(|c| c.pressed == [0, 1]))
    });
    assert_eq!(blasts(&mut harness, None), Some(0));

    // The station's horn lies on the track before the car: A lifts it by hand up to the bracket outside,
    // lets go of it, and it stays there.
    let bracket = place.to_world(train::seat(CarKind::Metro, PropKind::Horn).unwrap());
    let ahead = place.rotation() * Vec3::X;
    let (horn, _) = harness.props(None, PropKind::Horn)[0];
    harness.server.world_mut().entity_mut(horn).insert((
        BodyPosition((bracket + ahead * 0.6).with_y(place.position.y + 0.3)),
        LinearVelocity::ZERO,
        AngularVelocity::ZERO,
    ));
    let before_it = bracket + ahead * 1.8;
    harness.teleport(a, peer_a, before_it.with_y(place.position.y + 0.5));
    harness.run_for(Duration::from_millis(500));
    let lies = harness.server_prop(horn);
    assert!(lies.y < bracket.y - 1.0, "{lies} under {bracket}");
    let grab = harness.aiming_at(a, peer_a, lies).holding(Actions::USE);
    harness.send(a, grab);
    harness.run_until("A to hold the horn", |h| h.holder(horn) == Some(peer_a));
    let lift = harness.aiming_at(a, peer_a, bracket + Vec3::Y * 0.2);
    harness.send(a, lift.holding(Actions::USE));
    harness.run_until("A to lift the horn to its bracket", |h| {
        train::is_seated(
            CarKind::Metro,
            PropKind::Horn,
            place.to_local(h.server_prop(horn)),
        )
    });
    harness.send(a, lift);
    harness.run_until("everyone to see the horn on its bracket", |h| {
        everyone.into_iter().all(|world| {
            let at = h.props(world, PropKind::Horn)[0].1;
            at.distance(bracket) < 0.02
        })
    });
    to_the_post(&mut harness, a, peer_a, car);

    // Its button sounds it, once however often it is pressed while it does; then again.
    work(&mut harness, a, peer_a, car, button);
    work(&mut harness, a, peer_a, car, button);
    harness.run_until("everyone to hear the horn", |h| {
        everyone
            .into_iter()
            .all(|world| blasts(h, world) == Some(1))
    });
    harness.run_for(Duration::from_secs(2));
    assert_eq!(controls(&mut harness, None, car).unwrap().pressed, [0, 3]);
    assert_eq!(blasts(&mut harness, None), Some(1));
    work(&mut harness, a, peer_a, car, button);
    harness.run_until("the horn to sound again", |h| blasts(h, Some(b)) == Some(2));

    // Nothing is coupled in front: the end door's handle turns, and it stays shut.
    let door = CarKind::Metro.layout().end_leaves(1).unwrap()[0];
    work(&mut harness, a, peer_a, car, door);
    harness.run_until("everyone to see the end door tried", |h| {
        everyone
            .into_iter()
            .all(|world| controls(h, world, car).is_some_and(|c| c.tried == [0, 1]))
    });

    // The train at speed, its horn still on it, A pulls the brake: it stops, its engine still pushing.
    let ahead = (place.rotation() * Vec3::X).x > 0.0;
    let full = Lever(if ahead { 2 } else { -2 });
    harness.server.world_mut().entity_mut(engine).insert(full);
    harness.run_until_within(Duration::from_secs(10), "the train to run", |h| {
        place_of(h, None, car).is_some_and(|place| place.speed.abs() > 3.0)
    });
    let brake = CarKind::Metro.layout().brakes[1];
    work(&mut harness, a, peer_a, car, brake);
    harness.run_until("everyone to see the brake on", |h| {
        everyone
            .into_iter()
            .all(|world| controls(h, world, car).is_some_and(|c| c.brake))
    });
    harness.run_until("the train to stop", |h| {
        place_of(h, None, car).is_some_and(|place| place.speed == 0.0)
    });
    let stopped = place_of(&mut harness, None, car).unwrap();
    harness.run_for(Duration::from_secs(1));
    assert_eq!(place_of(&mut harness, None, car), Some(stopped));
    let at = harness.server_prop(horn);
    assert!(
        train::is_seated(CarKind::Metro, PropKind::Horn, stopped.to_local(at)),
        "{at}"
    );

    // Let off, it goes on.
    work(&mut harness, a, peer_a, car, brake);
    harness.run_until("the train to run again", |h| {
        place_of(h, None, car).is_some_and(|place| place.speed.abs() > 1.0)
            && controls(h, Some(b), car).is_some_and(|c| !c.brake)
    });
}
