//! Batteries: a train goes on those clipped on its charger, a robot on its own, charged against it. Flat,
//! a train is dark, drives nowhere and brings nobody back; a robot goes down, until a teammate gives it some of
//! its own. With both, the game is over: a new one starts, from the beginning. Nobody has to stand still to charge,
//! to give nor to be given.

use avian3d::prelude::{LinearVelocity, Position as BodyPosition};
use bevy::prelude::*;
use core::time::Duration;
use lightyear::prelude::PeerId;
use sukid_server::NEW_GAME;
use sukid_shared::battery::{
    Charge, Charger, DRIVE, EFFORT, GAME_OVER, Giving, LIGHTS, Power, REBIRTH, REVIVED, ROBOT,
    Stranded, Supply, stands_at,
};
use sukid_shared::city::{Element, ParkedTrain};
use sukid_shared::config::TICK_RATE_HZ;
use sukid_shared::life::{DeathCause, Life, RESPAWN_DELAY};
use sukid_shared::player;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Actions, FramePosition, Health, Orientation, PlayerInput, Position};
use sukid_shared::ragdoll::{BodyPart, Corpse, HumanPart};
use sukid_shared::train::{self, Car, CarKind, CarPlace, Lever, motion};
use sukid_shared::uses::SwitchedOff;

use crate::handcar::{aboard as put_aboard, lay};
use crate::harness::{Harness, HoldingButtons, folder};
use crate::train::{long_line, place_of};

/// A player in its own car, alone on a line, and where that stands.
fn aboard() -> (Harness, usize, PeerId, Car, CarPlace) {
    aboard_in(Harness::with_map(long_line()))
}

fn aboard_in(mut harness: Harness) -> (Harness, usize, PeerId, Car, CarPlace) {
    let (a, peer) = harness.join();
    harness.run_until("A to wake in its car", |h| {
        own_car(h, Some(a), peer).is_some()
    });
    let car = own_car(&mut harness, None, peer).unwrap();
    let place = place_of(&mut harness, None, car).unwrap();
    (harness, a, peer, car, place)
}

fn own_car(h: &mut Harness, client: Option<usize>, peer: PeerId) -> Option<Car> {
    h.player::<FramePosition>(client, peer)?.car
}

/// The charger on the mount of the car at `place`, as a world sees it, and what is left in it.
pub(crate) fn charger(
    h: &mut Harness,
    client: Option<usize>,
    place: CarPlace,
) -> Option<(Entity, f32)> {
    let world = h.world_mut(client);
    let mut chargers = world.query::<(Entity, &PropKind, &Position, &Charger)>();
    let mut seated = (chargers.iter(world))
        .filter(|(_, kind, at, _)| train::is_seated(place.kind, **kind, place.to_local(at.0)));
    seated
        .next()
        .map(|(entity, .., charger)| (entity, charger.left()))
}

/// Leaves `left` in the only battery on the charger of the car at `place`.
fn drain(h: &mut Harness, place: CarPlace, left: f32) {
    let (charger, _) = charger(h, None, place).unwrap();
    let world = h.server.world_mut();
    world.get_mut::<Charger>(charger).unwrap().batteries = [Some(left), None];
}

/// Where a charger is, and how it is turned.
pub(crate) fn pose(h: &Harness, charger: Entity) -> (Vec3, Quat) {
    let world = h.server.world();
    let at = world.get::<Position>(charger).unwrap().0;
    (at, world.get::<Orientation>(charger).unwrap().0)
}

/// Has a player beside `charger` take hold of `battery`, laid there, and let go of it.
pub(crate) fn clip(
    h: &mut Harness,
    (client, peer): (usize, PeerId),
    battery: Entity,
    charger: Entity,
) {
    let (at, turn) = pose(h, charger);
    let beside = at + turn * Vec3::new(-0.1, -0.44, 0.75);
    lay(h, battery, beside);
    h.teleport(client, peer, at + turn * Vec3::new(0.5, -0.75, 1.9));
    h.run_for(Duration::from_millis(150));
    let input = h.aiming_at(client, peer, beside);
    h.send(client, input.holding(Actions::USE));
    h.run_until("the player to hold the battery", |h| {
        h.holder(battery) == Some(peer)
    });
    h.send(client, PlayerInput::default());
    h.run_until("the battery to be clipped on the charger", |h| {
        h.server.world().get_entity(battery).is_err()
    });
}

pub(crate) fn set_power(h: &mut Harness, peer: PeerId, power: f32) {
    let (player, _) = h.server_player(peer).unwrap();
    let world = h.server.world_mut();
    world.entity_mut(player).insert(Power(power));
}

/// Whether the lamps of a car are out, as a world sees it.
fn is_dark(h: &mut Harness, client: Option<usize>, car: Car) -> bool {
    let world = h.world_mut(client);
    let mut dark = world.query_filtered::<&Car, With<SwitchedOff>>();
    dark.iter(world).any(|other| *other == car)
}

/// Sets the station's prop of a kind down in a car, at a place of its frame.
fn bring(h: &mut Harness, kind: PropKind, at: Vec3) -> Entity {
    let (prop, _) = h.props(None, kind)[0];
    let world = h.server.world_mut();
    let mut prop = world.entity_mut(prop);
    prop.insert((BodyPosition(at), Position(at), LinearVelocity::ZERO));
    prop.id()
}

/// Presses the button that brings back, for a tick or two.
fn come_back(h: &mut Harness, client: usize) {
    h.send(client, PlayerInput::new(Vec2::ZERO, Actions::JUMP));
    h.run_for(Duration::from_millis(150));
    h.send(client, PlayerInput::default());
    h.run_for(Duration::from_millis(300));
}

fn is_alive(h: &mut Harness, client: Option<usize>, peer: PeerId) -> bool {
    h.player::<Life>(client, peer)
        .is_some_and(|life| life.is_alive())
}

#[test]
fn a_robot_charges_from_the_batteries_its_train_goes_on() {
    let (mut harness, a, peer, car, place) = aboard();
    harness.run_until("A to see its battery drain, and the train's", |h| {
        let left = charger(h, Some(a), place).is_some_and(|(_, left)| left < 1.0 && left > 0.9);
        left && (h.player::<Power>(Some(a), peer))
            .is_some_and(|power| power.0 < 1.0 && power.0 > 0.9)
    });
    assert!(!is_dark(&mut harness, None, car));

    // On the plate of the charger, its harness on, it takes from the train what it lacks.
    set_power(&mut harness, peer, 0.5);
    drain(&mut harness, place, 0.5);
    harness.run_until("A to see its power gone", |h| {
        (h.player::<Power>(Some(a), peer)).is_some_and(|power| power.0 <= 0.5)
    });
    let (player, _) = harness.server_player(peer).unwrap();
    let (dock, _) = charger(&mut harness, None, place).unwrap();
    let feet = place.to_local(stands_at(pose(&harness, dock)).unwrap());
    let world = harness.server.world_mut();
    world.entity_mut(player).insert((
        Position(place.to_world(feet)),
        FramePosition {
            car: Some(car),
            feet,
        },
    ));
    harness.run_until("A to see itself charged", |h| {
        h.player::<Power>(Some(a), peer)
            .is_some_and(|power| power.0 > 0.6)
    });
    let charges = |h: &mut Harness, client| {
        let world = h.world_mut(client);
        let mut chargers = world.query::<&Charger>();
        (chargers.iter(world)).any(|charger| charger.robot == Some(peer))
    };
    assert!(
        charges(&mut harness, Some(a)),
        "A isn't seen in its harness"
    );
    let (_, left) = charger(&mut harness, None, place).unwrap();
    assert!((0.45..0.496).contains(&left), "{left}");

    // It walks off when it wants, away from the train's battery beside it, and keeps what it has.
    harness.set_input(a, Vec2::NEG_X);
    harness.run_until("A to walk off the charger", |h| {
        own_car(h, Some(a), peer) == Some(car)
            && (h.player::<FramePosition>(None, peer)).is_some_and(|at| at.feet.x < feet.x - 1.5)
    });
    harness.set_input(a, Vec2::ZERO);
    let kept = harness.player::<Power>(None, peer).unwrap().0;
    assert!((0.6..0.95).contains(&kept), "{kept}");
    harness.run_for(Duration::from_millis(1500));
    let power = harness.player::<Power>(None, peer).unwrap().0;
    assert!(power < kept && power > kept - 0.01, "{power}, not {kept}");

    // The station's engine, set on its mount, drives while there is power for it.
    let seat = place.to_world(train::seat(CarKind::Metro, PropKind::Engine).unwrap());
    let engine = bring(&mut harness, PropKind::Engine, seat);
    harness.run_for(Duration::from_millis(300));
    let lever = |h: &mut Harness| h.server.world().get::<Lever>(engine).copied();
    harness
        .server
        .world_mut()
        .entity_mut(engine)
        .insert(Lever(1));
    harness.run_for(Duration::from_millis(1500));
    assert_eq!(lever(&mut harness), Some(Lever(1)));

    // Flat, its lamps go out, its engine stops, and no hand gets it going again.
    let now = place_of(&mut harness, None, car).unwrap();
    drain(&mut harness, now, 0.0);
    harness.run_until("A to see its train go dark, its engine stopped", |h| {
        is_dark(h, Some(a), car) && lever(h) == Some(Lever(0))
    });
    harness.run_until_within(Duration::from_secs(8), "the train to stand", |h| {
        place_of(h, None, car).is_some_and(|place| place.speed == 0.0)
    });
    let now = place_of(&mut harness, None, car).unwrap();
    let beside = Vec3::new(-8.4, CarKind::Metro.layout().floor(), 0.2);
    let world = harness.server.world_mut();
    world.entity_mut(player).insert((
        Position(now.to_world(beside)),
        FramePosition {
            car: Some(car),
            feet: beside,
        },
    ));
    harness.run_for(Duration::from_millis(400));
    let top = train::seat(CarKind::Metro, PropKind::Engine).unwrap() + Vec3::new(0.3, 0.4, 0.0);
    let input = harness.aiming_at(a, peer, now.to_world(top));
    harness.press(a, input, Actions::PICK_UP);
    harness.run_for(Duration::from_millis(300));
    assert_eq!(lever(&mut harness), Some(Lever(0)));

    // Power again, and there is light.
    drain(&mut harness, now, 1.0);
    harness.run_until("A to see its train lit", |h| !is_dark(h, Some(a), car));
    let input = harness.aiming_at(a, peer, now.to_world(top));
    harness.press(a, input, Actions::PICK_UP);
    harness.run_until("its engine to start", |h| lever(h) == Some(Lever(1)));
}

#[test]
fn a_charger_hurts_nobody_beside_it_however_fast_its_train_goes() {
    // The map's train, at the start of the line: the players' own may stand anywhere on it.
    let mut map = long_line();
    map.elements.push(Element::Train(ParkedTrain {
        at: Vec2::new(40.0, 0.0),
        height: 0.0,
        cars: 1,
        kind: CarKind::Metro,
        dead: false,
    }));
    let (mut harness, a, peer, _, _) = aboard_in(Harness::with_map(map));
    let car = Car { train: 0, index: 0 };
    let place = place_of(&mut harness, None, car).unwrap();
    let (charger, _) = charger(&mut harness, None, place).unwrap();
    let seat = train::seat(place.kind, PropKind::Engine).unwrap();
    let engine = bring(&mut harness, PropKind::Engine, place.to_world(seat));
    harness.run_for(Duration::from_millis(300));
    let world = harness.server.world_mut();
    world.entity_mut(engine).insert(Lever(2));
    // Against it, on the side the train goes to.
    let at = place.to_local(pose(&harness, charger).0);
    let floor = place.kind.layout().floor();
    let shape = PropKind::Charger.definition().shape.size();
    let beside = at.x + shape.x.max(shape.z) / 2.0 + player::RADIUS + 0.01;
    put_aboard(&mut harness, peer, car, Vec3::new(beside, floor, at.z));
    harness.send(a, PlayerInput::new(Vec2::NEG_X * 0.2, Actions::NONE));
    harness.run_until_within(Duration::from_secs(20), "the train to be fast", |h| {
        place_of(h, None, car).unwrap().speed > motion::FULL_SPEED - 0.1
    });
    harness.run_for(Duration::from_secs(1));
    let feet = harness.player::<FramePosition>(None, peer).unwrap();
    assert!(
        feet.car == Some(car) && (feet.feet.x - beside).abs() < 0.3,
        "{feet:?}"
    );
    let health = harness.player::<Health>(None, peer).unwrap();
    assert_eq!(health, Health::full());
}

#[test]
fn a_battery_is_taken_out_of_a_charger_and_clipped_back_on() {
    let (mut harness, a, peer, car, place) = aboard();
    let loose = harness.props(None, PropKind::Battery);
    let (dock, _) = charger(&mut harness, None, place).unwrap();
    drain(&mut harness, place, 0.7);
    // From the aisle beside it.
    let (at, turn) = pose(&harness, dock);
    let aisle = place.to_local(at + turn * Vec3::new(0.9, 0.0, 0.0));
    let aisle = Vec3::new(aisle.x, CarKind::Metro.layout().floor(), -0.2);
    put_aboard(&mut harness, peer, car, aisle);
    harness.run_for(Duration::from_millis(300));
    let input = harness.aiming_at(a, peer, at);
    harness.press(a, input, Actions::PICK_UP);
    harness.run_until("A to see its train dark, a battery on its floor", |h| {
        is_dark(h, Some(a), car) && h.props(Some(a), PropKind::Battery).len() == loose.len() + 1
    });
    let world = harness.server.world_mut();
    let mut batteries = world.query::<(Entity, &Charge)>();
    let known = |battery: &Entity| loose.iter().any(|(other, _)| other == battery);
    let (battery, charge) = (batteries.iter(world))
        .find(|(battery, _)| !known(battery))
        .expect("the one taken out");
    assert!((0.65..=0.7).contains(&charge.0), "{charge:?}");
    // It lies in the car, clear of its walls.
    let lies = place.to_local(world.get::<Position>(battery).unwrap().0);
    assert!(lies.z.abs() < 1.0 && lies.x.abs() < 9.0, "{lies}");

    // Let go of against its back, it is clipped on it as it was, and the train is lit.
    let input = harness.aiming_at(a, peer, place.to_world(lies));
    harness.send(a, input.holding(Actions::USE));
    harness.run_until("A to hold it", |h| h.holder(battery) == Some(peer));
    harness.send(a, PlayerInput::default());
    harness.run_until("A to see its train lit", |h| {
        !is_dark(h, Some(a), car) && h.props(Some(a), PropKind::Battery).len() == loose.len()
    });
    let (_, left) = charger(&mut harness, Some(a), place).unwrap();
    assert!((0.6..=0.7).contains(&left), "{left}");
}

#[test]
fn a_flat_robot_dies_and_a_flat_train_ends_the_game() {
    let folder = folder("over");
    let game = Harness::with_save(long_line(), &folder);
    let (mut harness, a, peer, car, place) = aboard_in(game);
    let dead_of = |h: &mut Harness| Some(h.player::<Life>(Some(a), peer)?.death()?.cause);
    let delay = Duration::from_secs_f32(RESPAWN_DELAY as f32 / TICK_RATE_HZ as f32 + 0.3);

    // Alone, nobody gets it up: it dies, and its train brings it back with enough to go and charge.
    set_power(&mut harness, peer, 0.0);
    harness.run_until("A to run out of battery", |h| {
        dead_of(h) == Some(DeathCause::Drained)
    });
    harness.run_for(delay);
    let left = |h: &mut Harness| charger(h, None, place).unwrap().1;
    let before = left(&mut harness);
    come_back(&mut harness, a);
    harness.run_until("A to come back", |h| is_alive(h, Some(a), peer));
    let power = harness.player::<Power>(None, peer).unwrap().0;
    assert!(power <= REVIVED && power > REVIVED - 0.02, "{power}");
    // Which takes a little of the train's battery, once, and its lamps know what is left.
    harness.run_until("its train to pay for it", |h| left(h) <= before - REBIRTH);
    harness.run_for(Duration::from_millis(1500));
    let after = left(&mut harness);
    assert!(after > before - 1.5 * REBIRTH, "{before} to {after}");
    let world = harness.world_mut(Some(a));
    let supply = (world.query::<(&Car, &Supply)>().iter(world)).find(|(other, _)| **other == car);
    let supply = supply.unwrap().1.0;
    assert!((supply - after).abs() < 0.002, "{supply} of {after}");

    // Dead with its train flat, it stays dead, until the train gets a battery.
    drain(&mut harness, place, 0.0);
    let (player, _) = harness.server_player(peer).unwrap();
    let fall = |h: &mut Harness| {
        let world = h.server.world_mut();
        world.entity_mut(player).insert(Health::new(0.0));
    };
    fall(&mut harness);
    let is_stranded = |h: &mut Harness| h.player::<Stranded>(Some(a), peer).is_some();
    harness.run_until("A to know it is stranded", is_stranded);
    harness.run_for(delay);
    come_back(&mut harness, a);
    assert!(!is_alive(&mut harness, None, peer));
    drain(&mut harness, place, 0.5);
    harness.run_until("A not to be stranded any more", |h| !is_stranded(h));
    come_back(&mut harness, a);
    harness.run_until("A to come back again", |h| is_alive(h, Some(a), peer));

    // Again, and nobody comes: the server stops, for a new game.
    let floor =
        place.to_world(CarKind::Metro.layout().floor() * Vec3::Y + Vec3::new(3.0, 0.45, 0.3));
    let (_, waited) = harness.props(None, PropKind::Engine)[0];
    bring(&mut harness, PropKind::Engine, floor);
    drain(&mut harness, place, 0.0);
    fall(&mut harness);
    harness.run_until("A to be stranded for good", is_stranded);
    let wait = Duration::from_secs_f32(GAME_OVER + 5.0);
    harness.run_until_within(wait, "the game to be over", |h| {
        h.server.should_exit() == Some(AppExit::from_code(NEW_GAME))
    });

    // It joins that one by itself: it all starts over, the train and what was in it.
    harness.restart(long_line(), &folder);
    harness.run_until("A to wake in the train of a new game", |h| {
        let peer = h.peer_id(a);
        peer.is_some_and(|peer| {
            is_alive(h, Some(a), peer)
                && own_car(h, Some(a), peer) == Some(car)
                && (h.player::<Power>(None, peer)).is_some_and(|power| power.0 > 0.9)
        })
    });
    // Wherever it waits this time.
    let place = place_of(&mut harness, None, car).unwrap();
    assert!(charger(&mut harness, None, place).unwrap().1 > 0.9);
    let engines = harness.props(None, PropKind::Engine);
    assert!(engines.len() == 1 && engines[0].1.distance(waited) < 0.1);
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_robot_gives_its_battery_to_another_to_the_last_of_it() {
    let mut harness = Harness::with_map(long_line());
    let (a, peer_a) = harness.join();
    let (b, peer_b) = harness.join();
    // Face to face, on their feet.
    let spot = Vec3::new(-20.0, 0.0, -10.0);
    harness.teleport(a, peer_a, spot);
    harness.teleport(b, peer_b, spot + Vec3::Z * 1.5);
    let power = |h: &mut Harness, peer: PeerId| h.player::<Power>(None, peer).unwrap().0;
    let gives = |h: &mut Harness, client: Option<usize>| h.player::<Giving>(client, peer_b);
    let hold = |h: &mut Harness, at: Vec3| {
        let aim = h.aiming_at(b, peer_b, at).aim();
        PlayerInput::new(Vec2::ZERO, Actions::PICK_UP).with_aim(aim)
    };

    // A lacks some: B gives it, for as long as it holds on, and has as much less.
    set_power(&mut harness, peer_a, 0.5);
    set_power(&mut harness, peer_b, 0.9);
    let chest = spot + Vec3::Y * 1.1;
    let held = hold(&mut harness, chest);
    harness.send(b, held);
    harness.run_until("A to see B giving it power", |h| {
        gives(h, Some(a)) == Some(Giving(Some(peer_a)))
            && h.player::<Power>(Some(a), peer_a)
                .is_some_and(|power| power.0 > 0.6)
    });
    harness.send(b, PlayerInput::default());
    harness.run_until("A to see B stop", |h| {
        gives(h, Some(a)) == Some(Giving(None))
    });
    let (left, given) = (power(&mut harness, peer_b), power(&mut harness, peer_a));
    assert!((left + given - 1.4).abs() < 0.03, "{left} {given}");

    // They walk along meanwhile, wherever they look: nothing holds either in place.
    let walk = |h: &mut Harness, client: usize, direction: Vec2, actions: Actions| {
        let aim = PlayerInput::default().aim();
        h.send(client, PlayerInput::new(direction, actions).with_aim(aim));
    };
    set_power(&mut harness, peer_a, 0.2);
    set_power(&mut harness, peer_b, 0.9);
    harness.send(b, held);
    harness.run_until("B to give again", |h| {
        gives(h, None) == Some(Giving(Some(peer_a)))
    });
    walk(&mut harness, a, Vec2::NEG_X, Actions::NONE);
    walk(&mut harness, b, Vec2::NEG_X, Actions::PICK_UP);
    let far = |h: &mut Harness, peer: PeerId| h.server_player(peer).unwrap().1.distance(spot);
    harness.run_until("both to have walked", |h| {
        far(h, peer_a) > 4.0 && far(h, peer_b) > 4.0
    });
    assert_eq!(gives(&mut harness, None), Some(Giving(Some(peer_a))));
    assert!(power(&mut harness, peer_a) > 0.25);
    // A goes, B stays: it stops.
    walk(&mut harness, b, Vec2::ZERO, Actions::PICK_UP);
    harness.run_until("A to be too far", |h| gives(h, None) == Some(Giving(None)));
    for client in [a, b] {
        harness.send(client, PlayerInput::default());
    }
    harness.run_for(Duration::from_millis(100));
    harness.teleport(a, peer_a, spot);
    harness.teleport(b, peer_b, spot + Vec3::Z * 1.5);

    // Full, it takes nothing.
    let left = 0.5;
    set_power(&mut harness, peer_b, left);
    set_power(&mut harness, peer_a, 1.0);
    harness.send(b, held);
    harness.run_for(Duration::from_millis(500));
    assert_eq!(gives(&mut harness, None), Some(Giving(None)));
    assert!(power(&mut harness, peer_b) > left - 0.02);
    harness.send(b, PlayerInput::default());
    harness.run_for(Duration::from_millis(100));

    // Flat, A goes down. It can't be revived as it is: the same hold gives it enough, then revives it.
    set_power(&mut harness, peer_a, 0.0);
    set_power(&mut harness, peer_b, 0.5);
    let down = |h: &mut Harness| h.player::<Life>(None, peer_a)?.down().copied();
    harness.run_until("A to go down", |h| {
        down(h).is_some_and(|down| down.cause == DeathCause::Drained)
    });
    harness.run_for(Duration::from_secs(2));
    let id = down(&mut harness).unwrap().corpse;
    let world = harness.server.world_mut();
    let mut parts = world.query::<(&Corpse, &PropKind, &Position)>();
    let torso = PropKind::Body(BodyPart::Human(HumanPart::Torso));
    let lies = (parts.iter(world))
        .find(|(corpse, kind, _)| corpse.id == id && **kind == torso)
        .map(|(.., at)| at.0)
        .unwrap();
    harness.teleport(b, peer_b, lies.with_y(0.0) + Vec3::Z * 1.4);
    let held = hold(&mut harness, lies);
    harness.send(b, held);
    harness.run_until("B to give it power", |h| {
        gives(h, None) == Some(Giving(Some(peer_a)))
    });
    assert!(down(&mut harness).unwrap().revival.is_none());
    harness.run_until("B to revive it", |h| {
        down(h).is_some_and(|down| down.revival.is_some())
    });
    let given = power(&mut harness, peer_a);
    assert!((REVIVED..REVIVED + 0.02).contains(&given), "{given}");
    harness.run_until("A to get up", |h| is_alive(h, Some(a), peer_a));
    // Held on to, it gives no more: that takes a press of its own.
    harness.run_for(Duration::from_millis(500));
    assert_eq!(gives(&mut harness, None), Some(Giving(None)));
    assert!(power(&mut harness, peer_a) <= REVIVED + 0.02);
    harness.send(b, PlayerInput::default());
    harness.run_for(Duration::from_millis(100));

    // To the last of it: B goes down for A.
    set_power(&mut harness, peer_b, 0.05);
    let (_, feet) = harness.server_player(peer_a).unwrap();
    harness.teleport(b, peer_b, feet + Vec3::Z * 1.4);
    let held = hold(&mut harness, feet + Vec3::Y * 1.1);
    harness.send(b, held);
    harness.run_until("B to go down", |h| {
        (h.player::<Life>(Some(a), peer_b))
            .and_then(|life| life.down().copied())
            .is_some_and(|down| down.cause == DeathCause::Drained)
    });
    assert!(power(&mut harness, peer_a) > REVIVED + 0.03);
}

#[test]
fn nobody_runs_down_where_nothing_charges() {
    let mut harness = Harness::new();
    let (a, peer) = harness.join();
    harness.run_for(Duration::from_millis(2500));
    assert_eq!(harness.player(Some(a), peer), Some(Power(1.0)));
}

/// How much something drains at once, as the server counts it every second.
pub(crate) fn drained(h: &mut Harness, what: &str, left: impl Fn(&mut Harness) -> f32) -> f32 {
    let mut before = left(h);
    // The first one may have begun before what is measured did.
    for _ in 0..2 {
        let was = left(h);
        h.run_until(what, |h| left(h) < was);
        before = was;
    }
    before - left(h)
}

#[test]
fn who_runs_drains_twice_as_fast_and_so_does_a_train_twice_as_heavy() {
    let mut map = long_line();
    map.elements.push(Element::Train(ParkedTrain {
        at: Vec2::new(36.0, 0.0),
        height: 0.0,
        cars: 2,
        kind: CarKind::Metro,
        dead: false,
    }));
    let (mut harness, a, peer, _, own) = aboard_in(Harness::with_map(map));
    let power = |h: &mut Harness| h.player::<Power>(None, peer).unwrap().0;
    // Beside the line: on it, it would run into its own train, wherever that stands.
    harness.teleport(a, peer, Vec3::new(250.0, 0.0, 30.0));
    let still = drained(&mut harness, "A to drain", power);
    assert!((still - 1.0 / ROBOT).abs() < 1e-5, "{still}");
    harness.send(a, PlayerInput::new(Vec2::X, Actions::RUN));
    let running = drained(&mut harness, "A to drain as it runs", power);
    harness.send(a, PlayerInput::default());
    assert!(
        (running / still - EFFORT).abs() < 0.01,
        "{running}, {still}"
    );

    // Theirs, of a single car, has its lamps lit.
    let lit = drained(&mut harness, "their train to drain", |h| {
        charger(h, None, own).unwrap().1
    });
    assert!((lit - 1.0 / LIGHTS).abs() < 1e-5, "{lit}");
    // The map's, of two, goes slowly: what it takes is twice what it would alone, all its batteries together.
    let front = Car { train: 0, index: 0 };
    let place = place_of(&mut harness, None, front).unwrap();
    let seat = train::seat(CarKind::Metro, PropKind::Engine).unwrap();
    let engine = bring(&mut harness, PropKind::Engine, place.to_world(seat));
    harness.run_for(Duration::from_millis(300));
    let world = harness.server.world_mut();
    world.entity_mut(engine).insert(Lever(1));
    let both = |h: &mut Harness| -> f32 {
        let cars = [0, 1].map(|index| Car { train: 0, index });
        let places = cars.map(|car| place_of(h, None, car).unwrap());
        (places
            .into_iter()
            .filter_map(|place| charger(h, None, place)))
        .map(|(_, left)| left)
        .sum()
    };
    let driven = drained(&mut harness, "the map's train to drain", both);
    let alone = motion::SLOW_SPEED / motion::FULL_SPEED / DRIVE;
    assert!((driven / alone - 2.0).abs() < 0.02, "{driven}, {alone}");
}
