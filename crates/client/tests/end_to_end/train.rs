//! The trains: a map's train reaches every client where the server stands it, a player opens its
//! doors from the platform, everyone sees them slide, it walks in and stands on its floor, and
//! shuts them behind it. A player pulls a train along the track by hand while another walks in it
//! over a bad network, never corrected, and steps out once it stopped.

use bevy::prelude::*;
use core::time::Duration;
use lightyear::prediction::prelude::PredictionMetrics;
use lightyear::prelude::{LinkConditionerConfig, PeerId};
use sukid_shared::city::tunnel::{ModuleKind, PLATFORM_HEIGHT};
use sukid_shared::city::{Element, Module, ParkedTrain};
use sukid_shared::map::{Map, Placement};
use sukid_shared::player::RADIUS;
use sukid_shared::pose::Pose;
use sukid_shared::props::Grabbed;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Actions, FramePosition, PlayerInput, Position};
use sukid_shared::train::{Car, CarDoors, CarPlace, Side, layout, rail};

use crate::harness::Harness;

/// A side platform's station, a train of two cars standing at its middle, players appearing on its
/// platform.
fn station() -> Map {
    let mut map = Map::empty(Vec2::new(100.0, 40.0));
    map.elements.push(Element::Module(Module {
        kind: ModuleKind::StationSide,
        at: Vec2::ZERO,
        height: 0.0,
        yaw: 0.0,
    }));
    map.elements.push(Element::Train(ParkedTrain {
        at: Vec2::new(40.0, 0.0),
        height: 0.0,
        cars: 2,
    }));
    map.spawns = vec![Pose::at(Vec3::new(40.0, PLATFORM_HEIGHT, 5.0))];
    map
}

/// The cars a world knows, front first: where each is, and how open its doors are.
fn cars(harness: &mut Harness, client: Option<usize>) -> Vec<(CarPlace, CarDoors)> {
    let world = harness.world_mut(client);
    let mut query = world.query::<(&Car, &CarPlace, &CarDoors)>();
    let mut cars: Vec<_> = query.iter(world).collect();
    cars.sort_by_key(|(car, ..)| car.index);
    cars.into_iter()
        .map(|(_, place, doors)| (*place, *doors))
        .collect()
}

#[test]
fn players_open_a_trains_doors_and_walk_in() {
    let mut harness = Harness::with_map(station());
    let (a, peer_a) = harness.join();
    let (b, _) = harness.join();
    harness.run_until("everyone to see the train", |h| {
        [None, Some(a), Some(b)]
            .into_iter()
            .all(|world| cars(h, world).len() == 2)
    });
    // Every client sees it where the server stands it: each car a frame of its own.
    let train = cars(&mut harness, None);
    let (middle, count) = harness.arena().trains()[0];
    let stood: Vec<_> = rail::train_places(harness.arena().rails(), middle, count)
        .into_iter()
        .map(|place| (place, CarDoors::default()))
        .collect();
    assert_eq!(train, stood);
    for client in [a, b] {
        for ((seen, _), (place, _)) in cars(&mut harness, Some(client)).iter().zip(&train) {
            assert!(seen.position.distance(place.position) < 1e-3, "{seen:?}");
        }
    }
    let (place, _) = train[0];

    // On the platform before a doorway of the front car, A walks into its shut doors.
    let door = *layout()
        .doors
        .iter()
        .find(|door| door.side == Side::Right)
        .unwrap();
    let outside = place.to_world(Vec3::new(door.at.x, 0.0, door.at.z + 1.2));
    harness.teleport(a, peer_a, outside.with_y(PLATFORM_HEIGHT + 0.5));
    harness.set_input(a, Vec2::NEG_Y);
    harness.run_for(Duration::from_secs(1));
    harness.set_input(a, Vec2::ZERO);
    let stopped: Position = harness.player(None, peer_a).unwrap();
    assert!(
        !place.holds(stopped.0 + Vec3::Y),
        "walked through shut doors: {stopped:?}"
    );

    // A uses them: that side's doors slide open, and everyone sees them open.
    harness.run_for(Duration::from_millis(300));
    let leaf = place.to_world(door.leaves(0.0)[1]);
    let input = harness.aiming_at(a, peer_a, leaf);
    harness.press(a, input, Actions::PICK_UP);
    harness.run_until("everyone to see the doors open", |h| {
        [None, Some(a), Some(b)].into_iter().all(|world| {
            cars(h, world)
                .first()
                .is_some_and(|(_, doors)| doors.side(Side::Right) == 1.0)
        })
    });
    assert_eq!(cars(&mut harness, None)[0].1.side(Side::Left), 0.0);

    // A walks in, and stands on the car's floor, level with the platform; B sees it there.
    harness.set_input(a, Vec2::NEG_Y);
    harness.run_until("A to walk into the car", |h| {
        h.player::<Position>(None, peer_a)
            .is_some_and(|feet| place.holds(feet.0 + Vec3::Y) && place.to_local(feet.0).z < 0.3)
    });
    harness.set_input(a, Vec2::ZERO);
    harness.run_for(Duration::from_millis(500));
    let inside: Position = harness.player(None, peer_a).unwrap();
    assert!((inside.0.y - PLATFORM_HEIGHT).abs() < 0.05, "{inside:?}");
    harness.run_until("B to see A in the car", |h| {
        h.player::<Position>(Some(b), peer_a)
            .is_some_and(|feet| place.holds(feet.0 + Vec3::Y))
    });

    // From inside, A shuts them, aiming at a leaf where it slid; they keep it in.
    let open_leaf = place.to_world(door.leaves(1.0)[1]);
    let input = harness.aiming_at(a, peer_a, open_leaf);
    harness.press(a, input, Actions::PICK_UP);
    harness.run_until("everyone to see the doors shut", |h| {
        [None, Some(a), Some(b)].into_iter().all(|world| {
            cars(h, world)
                .first()
                .is_some_and(|(_, doors)| doors.side(Side::Right) == 0.0)
        })
    });
    harness.set_input(a, Vec2::Y);
    harness.run_for(Duration::from_secs(1));
    harness.set_input(a, Vec2::ZERO);
    let kept: Position = harness.player(None, peer_a).unwrap();
    assert!(
        place.holds(kept.0 + Vec3::Y),
        "walked out through shut doors: {kept:?}"
    );
}

/// A straight line: a side platform's station and a tunnel on from it, a car standing at the
/// platform's middle, a crate on its floor.
fn line() -> Map {
    let mut map = Map::empty(Vec2::new(200.0, 40.0));
    let station = Module {
        kind: ModuleKind::StationSide,
        at: Vec2::ZERO,
        height: 0.0,
        yaw: 0.0,
    };
    let on = Module::joined_to(ModuleKind::StraightShort, station.portals()[1]);
    map.elements.extend([
        Element::Module(station),
        Element::Module(on),
        Element::Train(ParkedTrain {
            at: Vec2::new(40.0, 0.0),
            height: 0.0,
            cars: 1,
        }),
    ]);
    map.props.push(Placement {
        kind: PropKind::Crate,
        pose: Pose::at(Vec3::new(47.0, PLATFORM_HEIGHT + 0.5, -0.9)),
    });
    map.spawns = vec![Pose::at(Vec3::new(40.0, PLATFORM_HEIGHT, 5.0))];
    map
}

/// How many times a client rolled its prediction back so far.
fn rollbacks(harness: &mut Harness, client: usize) -> u32 {
    harness.clients[client]
        .world()
        .resource::<PredictionMetrics>()
        .rollbacks
}

/// Whether the server says a player holds a car.
fn car_grabbed_by(harness: &mut Harness, peer: PeerId) -> bool {
    let world = harness.server.world_mut();
    let mut query = world.query_filtered::<&Grabbed, With<Car>>();
    query.iter(world).any(|grabbed| grabbed.by == peer)
}

/// Where a player stands in its frame, as a world sees it.
fn frame(harness: &mut Harness, client: Option<usize>, peer: PeerId) -> Option<FramePosition> {
    harness.player(client, peer)
}

#[test]
fn a_player_pulls_a_train_while_another_walks_in_it_uncorrected() {
    let mut harness = Harness::with_map(line());
    let (a, peer_a) = harness.join();
    let (b, peer_b) = harness.join_over(LinkConditionerConfig::poor_condition());
    harness.run_until("everyone to see the car", |h| {
        [None, Some(a), Some(b)]
            .into_iter()
            .all(|world| cars(h, world).len() == 1)
    });
    let (place, _) = cars(&mut harness, None)[0];

    // B stands in the car: it rides it, in its frame. The server moving it there is a correction
    // B's client sees, which says it counts them.
    let before = rollbacks(&mut harness, b);
    let seat = place.to_world(Vec3::new(-6.0, layout().floor(), 0.0));
    let (entity, _) = harness.server_player(peer_b).unwrap();
    harness
        .server
        .world_mut()
        .get_mut::<Position>(entity)
        .unwrap()
        .0 = seat;
    harness.run_until("B to ride the car", |h| {
        frame(h, Some(b), peer_b).is_some_and(|frame| frame.car.is_some())
    });
    assert!(rollbacks(&mut harness, b) > before);

    // On the track behind it, A grabs it by its rear, as it would a heavy prop, and walks on
    // pulling it: it rolls on, slowly, and everyone sees it go.
    let behind = place.to_world(Vec3::new(layout().min.x - RADIUS - 0.6, 0.0, 0.0));
    harness.teleport(a, peer_a, behind);
    let rear = place.to_world(Vec3::new(layout().min.x + 0.3, 1.8, 0.0));
    let aim = harness.aiming_at(a, peer_a, rear).aim();
    let holding = |direction| PlayerInput::new(direction, Actions::USE).with_aim(aim);
    harness.send(a, PlayerInput::default().with_aim(aim));
    harness.run_for(Duration::from_millis(100));
    harness.send(a, holding(Vec2::X));
    harness.run_until("A to hold the car", |h| car_grabbed_by(h, peer_a));
    harness.run_until("the train to roll on", |h| {
        [None, Some(a), Some(b)].into_iter().all(|world| {
            cars(h, world)
                .first()
                .is_some_and(|(seen, _)| seen.position.x > place.position.x + 2.0)
        })
    });

    // Its doors stay shut while it moves, whoever uses them.
    let door = *layout()
        .doors
        .iter()
        .find(|door| door.side == Side::Right)
        .unwrap();
    let moving = cars(&mut harness, None)[0].0;
    let input = harness.aiming_at(b, peer_b, moving.to_world(door.leaves(0.0)[1]));
    harness.press(b, input, Actions::PICK_UP);
    assert_eq!(cars(&mut harness, None)[0].1, CarDoors::default());

    // B walks down the aisle at a constant pace, its direction in the car's frame, under a bad
    // network: once it walks, its client never has to correct it, and it sees the car go on
    // steadily.
    harness.set_input(b, Vec2::X);
    harness.run_for(Duration::from_millis(400));
    let walking = rollbacks(&mut harness, b);
    let from = frame(&mut harness, None, peer_b).unwrap();
    let mut seen = cars(&mut harness, Some(b))[0].0.position.x;
    let deadline = std::time::Instant::now() + Duration::from_millis(1500);
    while std::time::Instant::now() < deadline {
        harness.update();
        let now = cars(&mut harness, Some(b))[0].0.position.x;
        assert!(now >= seen - 1e-4, "the car went back: {seen} then {now}");
        seen = now;
    }
    assert_eq!(
        rollbacks(&mut harness, b),
        walking,
        "B was corrected while walking"
    );
    let to = frame(&mut harness, None, peer_b).unwrap();
    harness.set_input(b, Vec2::ZERO);
    assert_eq!(to.car, from.car);
    assert!(to.feet.x > from.feet.x + 6.0, "{from:?} {to:?}");

    // A stands, holding on: it brakes the train, heavy as it is, which comes to rest where A holds
    // it; then it lets go. The crate on its floor is still in it.
    harness.send(a, holding(Vec2::ZERO));
    harness.run_for(Duration::from_secs(6));
    let mut last = cars(&mut harness, None)[0].0;
    let mut still = 0;
    harness.run_until("the train to stop", |h| {
        let now = cars(h, None)[0].0;
        still = if now == last { still + 1 } else { 0 };
        last = now;
        still > 10
    });
    let stopped = last;
    harness.send(a, PlayerInput::default());
    harness.run_until("A to let go", |h| !car_grabbed_by(h, peer_a));
    harness.run_for(Duration::from_millis(300));
    assert_eq!(
        cars(&mut harness, None)[0].0,
        stopped,
        "a train let go at rest stays"
    );
    assert!(stopped.position.x > moving.position.x);
    let (_, crate_at) = harness.props(None, PropKind::Crate)[0];
    assert!(
        stopped.holds(crate_at),
        "{crate_at} left the car at {stopped:?}"
    );

    // Stopped, B walks to a doorway, opens its doors and steps out onto the platform, without a
    // jump.
    let to_door = stopped.to_world(Vec3::new(door.at.x, layout().floor(), 0.0));
    let (_, mut at, _) = harness.client_player(b, peer_b).unwrap();
    let along = (to_door.x - at.x).signum();
    harness.set_input(b, Vec2::new(along, 0.0));
    harness.run_until("B to reach the doorway", |h| {
        h.client_player(b, peer_b)
            .is_some_and(|(_, feet, _)| (feet.x - to_door.x) * along > 0.0)
    });
    harness.set_input(b, Vec2::ZERO);
    harness.run_for(Duration::from_millis(300));
    let input = harness.aiming_at(b, peer_b, stopped.to_world(door.leaves(0.0)[1]));
    harness.press(b, input, Actions::PICK_UP);
    harness.run_until("the doors to open", |h| {
        cars(h, Some(b))[0].1.side(Side::Right) == 1.0
    });
    let (_, now, _) = harness.client_player(b, peer_b).unwrap();
    at = now;
    harness.set_input(b, Vec2::Y);
    harness.run_until("B to step out onto the platform", |h| {
        let (_, feet, _) = h.client_player(b, peer_b).unwrap();
        assert!(feet.distance(at) < 0.5, "B jumped from {at} to {feet}");
        at = feet;
        frame(h, None, peer_b).is_some_and(|frame| frame.car.is_none())
            && frame(h, Some(b), peer_b).is_some_and(|frame| frame.car.is_none())
    });
    harness.run_for(Duration::from_millis(500));
    harness.set_input(b, Vec2::ZERO);
    let (_, out) = harness.server_player(peer_b).unwrap();
    assert!(!stopped.holds(out + Vec3::Y), "{out}");
    assert!((out.y - PLATFORM_HEIGHT).abs() < 0.05, "{out}");
}
