//! What others left on the rails, and what a crew makes of it: a headlamp unbolted from a wagon, which shines
//! on the handcar once that has power, a dead metro car brought back to life, and an engine for the pump.

use avian3d::prelude::Rotation as BodyRotation;
use bevy::prelude::*;
use core::time::Duration;
use lightyear::prelude::PeerId;
use sukid_shared::battery::Charge;
use sukid_shared::city::{Element, ParkedTrain};
use sukid_shared::map::Placement;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Actions, FramePosition, Orientation, PlayerInput, Position};
use sukid_shared::train::motion::PUMPED;
use sukid_shared::train::{
    self, Blasts, Bolted, Car, CarControls, CarDoors, CarKind, CarPlace, Lever,
};
use sukid_shared::uses::SwitchedOff;

use crate::handcar::{laid, lay, make, parts, place_of, pumping};
use crate::harness::{Harness, HoldingButtons};

/// The line with the parts of a handcar at the place returned, a car of a `kind` left for dead `ahead`
/// meters further along, and an engine, a battery and a horn between them.
fn left(kind: CarKind, ahead: f32) -> (Harness, Vec3) {
    let (mut map, at) = parts();
    map.elements.push(Element::Train(ParkedTrain {
        at: Vec2::new(at.x + ahead, 0.0),
        height: 0.0,
        cars: 1,
        kind,
        dead: true,
    }));
    for (kind, x) in [
        (PropKind::Engine, 33.0),
        (PropKind::Battery, 35.0),
        (PropKind::Horn, 36.5),
    ] {
        let at = at + Vec3::new(x, 0.6, 0.0);
        map.props.push(Placement::new(kind, at, 0.0));
    }
    (Harness::with_map(map), at)
}

/// The car of a `kind` in the world of the server, or of a client.
fn car_of(harness: &mut Harness, client: Option<usize>, kind: CarKind) -> Option<(Car, bool)> {
    let world = harness.world_mut(client);
    let mut cars = world.query::<(&Car, &CarPlace, Has<SwitchedOff>)>();
    let mut cars = cars.iter(world);
    (cars.find(|(_, place, _)| place.kind == kind)).map(|(car, _, off)| (*car, off))
}

/// Whether a prop is on, as a world knows it.
fn is_on(harness: &mut Harness, prop: Entity) -> bool {
    !harness
        .server
        .world()
        .entity(prop)
        .contains::<SwitchedOff>()
}

/// Sets a prop of a `kind` laid by the parts on its mount of `car`.
fn set(harness: &mut Harness, kind: PropKind, at: Vec3, car: Car) -> Entity {
    let (prop, _) = laid(harness, kind, at)[0];
    let place = place_of(harness, None, car);
    let seat = train::seat(place.kind, kind).unwrap();
    lay(harness, prop, place.to_world(seat));
    prop
}

/// Has a player beside `prop` hold `actions` on it.
fn on(harness: &mut Harness, (client, peer): (usize, PeerId), prop: Entity, actions: Actions) {
    let at = harness.server_prop(prop);
    // On its side of the track, off what it is on.
    let z = if at.z < -0.5 { -2.6 } else { 2.5 };
    harness.teleport(client, peer, Vec3::new(at.x, 0.1, z));
    let input = harness.aiming_at(client, peer, at);
    harness.send(client, input);
    harness.run_for(Duration::from_millis(150));
    harness.send(client, input.holding(actions));
}

#[test]
fn a_headlamp_is_unbolted_from_a_wagon_and_shines_on_a_handcar_that_has_power() {
    let (mut harness, at) = left(CarKind::Flat, 16.0);
    let (a, ada) = harness.join();
    let (lamp, _) = laid(&mut harness, PropKind::Headlamp, at)[0];
    harness.run_until("the lamp to shine on the wagon", |h| is_on(h, lamp));

    // Bolted, nobody drags it off.
    on(&mut harness, (a, ada), lamp, Actions::USE);
    harness.run_for(Duration::from_millis(400));
    assert_eq!(harness.holder(lamp), None);
    // Held long enough, it comes loose, as its player sees.
    on(&mut harness, (a, ada), lamp, Actions::PICK_UP);
    harness.run_until("A to see it loosened", |h| {
        let world = h.world_mut(Some(a));
        let mut bolted = world.query::<&Bolted>();
        bolted.iter(world).any(|bolted| bolted.0 > 0.2)
    });
    harness.run_until_within(Duration::from_secs(8), "it to be unbolted", |h| {
        !h.server.world().entity(lamp).contains::<Bolted>()
    });
    on(&mut harness, (a, ada), lamp, Actions::USE);
    harness.run_until("A to hold it", |h| h.holder(lamp) == Some(ada));
    harness.send(a, PlayerInput::default());

    // On the handcar, out; with a battery beside it, it shines, and falters with what that has left.
    let car = make(&mut harness, at);
    let world = harness.server.world_mut();
    let askew = BodyRotation(Quat::from_rotation_y(1.2));
    world.entity_mut(lamp).insert(askew);
    set(&mut harness, PropKind::Headlamp, at, car);
    harness.run_until_within(Duration::from_secs(4), "it to go out", |h| !is_on(h, lamp));
    // However it was put down, it looks ahead, though the handcar stands.
    let ahead = place_of(&mut harness, None, car).rotation();
    let turn = harness.server.world().get::<Orientation>(lamp).unwrap().0;
    assert!(turn.angle_between(ahead) < 0.05, "{turn}, not {ahead}");
    let batteries = laid(&mut harness, PropKind::Battery, at);
    let ours = |(battery, _): &&(Entity, Vec3)| {
        harness.server.world().get::<Charge>(*battery) == Some(&Charge(1.0))
    };
    let battery = batteries.iter().find(ours).expect("a full battery").0;
    let seat = train::seat(CarKind::Handcar, PropKind::Battery).unwrap();
    let there = place_of(&mut harness, None, car).to_world(seat);
    lay(&mut harness, battery, there);
    harness.run_until_within(Duration::from_secs(4), "it to shine", |h| is_on(h, lamp));

    // The horn beside it, worked itself: the handcar has no button for it.
    let horn = set(&mut harness, PropKind::Horn, at, car);
    harness.run_for(Duration::from_millis(300));
    let blasts = |h: &mut Harness| h.server.world().get::<Blasts>(horn).map_or(0, |b| b.0);
    let before = blasts(&mut harness);
    on(&mut harness, (a, ada), horn, Actions::PICK_UP);
    harness.run_until("the horn to sound", |h| blasts(h) != before);
}

#[test]
fn what_is_bolted_on_another_crews_handcar_stays_each_on_its_mount() {
    let (mut harness, _) = left(CarKind::Handcar, 16.0);
    harness.run_for(Duration::from_secs(2));
    let world = harness.server.world_mut();
    let mut cars = world.query::<&CarPlace>();
    let place = *cars.single(world).expect("one car");
    let mut pieces = world.query::<(&PropKind, &Position, &Orientation, &Bolted)>();
    let sides: Vec<_> = (pieces.iter(world))
        .filter(|(kind, ..)| **kind == PropKind::Side)
        .map(|(_, at, turn, _)| (place.to_local(at.0), place.rotation().inverse() * turn.0))
        .collect();
    let mut seats: Vec<_> = train::seats(place.kind, PropKind::Side).collect();
    assert_eq!((sides.len(), seats.len()), (4, 4));
    for (at, turn) in sides {
        let index = (seats.iter()).position(|seat| seat.translation.distance(at) < 0.02);
        let seat = seats.swap_remove(index.unwrap_or_else(|| panic!("{at} is on no mount left")));
        assert!(turn.angle_between(seat.rotation) < 0.02, "{at}");
        // Its painted face out.
        assert!((turn * Vec3::Z).z * at.z > 0.9, "{at}");
    }
}

#[test]
fn a_dead_car_met_comes_back_to_life_and_its_crew_lives_there() {
    let (mut harness, at) = left(CarKind::Metro, 26.0);
    let (a, ada) = harness.join();
    let metro = |h: &mut Harness, client| car_of(h, client, CarKind::Metro);
    harness.run_until_within(Duration::from_secs(4), "it to be dark", |h| {
        metro(h, Some(a)).is_some_and(|(_, off)| off)
    });
    let car = make(&mut harness, at);
    set(&mut harness, PropKind::Battery, at, car);
    pumping(&mut harness, (a, ada), car, 1.0);
    // Run into, it couples, and has its power from the handcar's battery.
    harness.run_until_within(Duration::from_secs(30), "it to light up", |h| {
        metro(h, Some(a)).is_some_and(|(_, off)| !off)
    });
    let (dead, _) = metro(&mut harness, None).unwrap();
    let was = place_of(&mut harness, None, dead).position;
    harness.run_until_within(Duration::from_secs(20), "it to be pushed along", |h| {
        place_of(h, None, dead).position.distance(was) > 1.0
    });
    harness.send(a, PlayerInput::default());
    // Who comes later wakes there.
    let (_, bob) = harness.join_as("Bob");
    let frame = harness.player::<FramePosition>(None, bob).unwrap();
    assert_eq!(frame.car, Some(dead));

    // Its end door stays shut onto the bare deck, for nothing to walk in.
    let of = |h: &mut Harness, client: Option<usize>, wanted: Car| {
        let world = h.world_mut(client);
        let mut cars = world.query::<(&Car, &CarDoors, &CarControls)>();
        let found = cars.iter(world).find(|(car, ..)| **car == wanted);
        found
            .map(|(_, doors, controls)| (doors.ends, controls.coupled))
            .unwrap()
    };
    let (ends, coupled) = of(&mut harness, None, dead);
    assert_eq!(ends, [false; 2]);
    let end = coupled
        .iter()
        .position(|coupled| *coupled)
        .expect("coupled");

    // From beside the track, the lever at their coupler lets go of it: each stands apart, and it is dark again,
    // the battery being on the other.
    harness.run_until_within(Duration::from_secs(20), "them to stand", |h| {
        place_of(h, None, dead).speed == 0.0
    });
    let place = place_of(&mut harness, None, dead);
    let joint = place.to_world(place.kind.layout().couplers[end]);
    harness.teleport(a, ada, Vec3::new(joint.x, 0.1, 2.4));
    let input = harness.aiming_at(a, ada, joint);
    harness.press(a, input, Actions::PICK_UP);
    harness.run_until("A to see them let go", |h| {
        [dead, car]
            .into_iter()
            .all(|car| of(h, Some(a), car).1 == [false; 2])
    });
    let apart = |h: &mut Harness| {
        let (a, b) = (place_of(h, None, dead), place_of(h, None, car));
        a.position.distance(b.position) - (a.kind.length() + b.kind.length()) / 2.0
    };
    harness.run_until_within(Duration::from_secs(20), "them to stand apart", |h| {
        let still = [dead, car].map(|car| place_of(h, None, car).speed == 0.0);
        still == [true; 2] && apart(h) > 0.15
    });
    assert!(apart(&mut harness) < 3.0);
    harness.run_until_within(Duration::from_secs(4), "it to be dark again", |h| {
        metro(h, Some(a)).is_some_and(|(_, off)| off)
    });
}

#[test]
fn an_engine_set_where_the_pump_was_drives_the_handcar() {
    let (mut harness, at) = left(CarKind::Flat, 60.0);
    let (_, ada) = harness.join();
    let car = make(&mut harness, at);
    let pump = laid(&mut harness, PropKind::Pump, at)[0].0;
    lay(&mut harness, pump, at + Vec3::new(-8.0, 0.6, 1.5));
    set(&mut harness, PropKind::Battery, at, car);
    let engine = set(&mut harness, PropKind::Engine, at, car);
    harness.run_for(Duration::from_millis(1500));
    harness
        .server
        .world_mut()
        .entity_mut(engine)
        .insert(Lever(2));
    harness.run_until_within(Duration::from_secs(10), "it to outrun any crew", |h| {
        place_of(h, None, car).speed > PUMPED[1] + 0.5
    });
    let place = place_of(&mut harness, None, car);
    let at = harness.server_prop(engine);
    assert!(train::is_seated(
        place.kind,
        PropKind::Engine,
        place.to_local(at)
    ));
    assert!(harness.server_player(ada).is_some());
}
