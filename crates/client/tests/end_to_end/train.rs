//! The trains: a map's train reaches every client where the server stands it, a player opens its
//! doors from the platform, everyone sees them slide, it walks in and stands on its floor, and
//! shuts them behind it. A player pulls a train along the track by hand while another walks in it
//! over a bad network, never corrected, and steps out once it stopped. Every player wakes in a
//! train of its own, which leaves with it: a newcomer's arrives through the tunnels and couples to
//! the others', and it walks into theirs through the gangway.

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
use lightyear::prelude::LocalTimeline;
use sukid_client::connection::LeaveServer;
use sukid_shared::life::{Death, DeathCause, Life, RESPAWN_DELAY};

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

/// The cars of the map's train a world knows, front first: where each is, and how open its doors
/// are.
fn cars(harness: &mut Harness, client: Option<usize>) -> Vec<(CarPlace, CarDoors)> {
    let world = harness.world_mut(client);
    let mut query = world.query::<(&Car, &CarPlace, &CarDoors)>();
    let mut cars: Vec<_> = query
        .iter(world)
        .filter(|(car, ..)| car.train == 0)
        .collect();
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
    // Every client sees it where the server stands it: each car a frame of its own, its end doors
    // open onto the gangway between them.
    let train = cars(&mut harness, None);
    let (middle, count) = harness.arena().trains()[0];
    let stood: Vec<_> = rail::train_places(harness.arena().rails(), middle, count)
        .into_iter()
        .zip([[true, false], [false, true]])
        .map(|(place, ends)| (place, CarDoors { ends, ..default() }))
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
    // Room for the players' own trains, away from where they pull this one.
    let further = Module::joined_to(ModuleKind::StraightLong, on.portals()[1]);
    map.elements.extend([
        Element::Module(station),
        Element::Module(on),
        Element::Module(further),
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
        .entity_mut(entity)
        .insert((Position(seat), FramePosition::world(seat)));
    harness.run_until("B to ride the car", |h| {
        frame(h, Some(b), peer_b).is_some_and(|frame| frame.car.is_some_and(|car| car.train == 0))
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

/// Where a car stands, as a world sees it, if it knows it.
fn place_of(harness: &mut Harness, client: Option<usize>, car: Car) -> Option<CarPlace> {
    let world = harness.world_mut(client);
    let mut query = world.query::<(&Car, &CarPlace)>();
    query
        .iter(world)
        .find(|(other, _)| **other == car)
        .map(|(_, place)| *place)
}

#[test]
fn players_wake_in_trains_of_their_own_come_back_in_them_and_take_them_away() {
    let mut harness = Harness::with_map(line());
    let (a, peer_a) = harness.join();
    let (b, peer_b) = harness.join();

    // Each wakes standing in a car of its own, on the track, apart from the other's and the map's:
    // everyone sees both.
    let players = [(a, peer_a), (b, peer_b)];
    harness.run_until("each to wake in its car, seen by everyone", |h| {
        players.into_iter().all(|(client, peer)| {
            let car = frame(h, Some(client), peer).and_then(|frame| frame.car);
            car.is_some_and(|car| {
                [None, Some(a), Some(b)]
                    .into_iter()
                    .all(|world| place_of(h, world, car).is_some())
            })
        })
    });
    let [car_a, car_b] =
        players.map(|(_, peer)| frame(&mut harness, None, peer).unwrap().car.unwrap());
    assert!(car_a.train != car_b.train && car_a.train != 0 && car_b.train != 0);
    let [place_a, place_b] = [car_a, car_b].map(|car| place_of(&mut harness, None, car).unwrap());
    let map_train = cars(&mut harness, None)[0].0;
    for (place, peer) in [(place_a, peer_a), (place_b, peer_b)] {
        let (_, feet) = harness.server_player(peer).unwrap();
        assert!(place.holds(feet + Vec3::Y * 0.5), "{feet} not in {place:?}");
        for other in [map_train, if peer == peer_a { place_b } else { place_a }] {
            assert!(
                place.position.distance(other.position) > 20.0,
                "{place:?} {other:?}"
            );
        }
    }

    // A leaves: its train goes with it, on the server and for B, who stays in its own.
    harness.clients[a].world_mut().trigger(LeaveServer);
    harness.run_until("A's train to go", |h| {
        place_of(h, None, car_a).is_none() && place_of(h, Some(b), car_a).is_none()
    });
    assert_eq!(frame(&mut harness, None, peer_b).unwrap().car, Some(car_b));
    assert!(place_of(&mut harness, Some(b), car_b).is_some());

    // B walks away from it and dies there: it comes back in its train, not at a spawn point.
    let spawn = harness.arena().spawn_points().next().unwrap();
    harness.teleport(b, peer_b, spawn);
    let (entity, _) = harness.server_player(peer_b).unwrap();
    let tick = harness.server.world().resource::<LocalTimeline>().tick();
    harness
        .server
        .world_mut()
        .entity_mut(entity)
        .insert(Life::Dead(Death {
            cause: DeathCause::Fall,
            tick: tick - RESPAWN_DELAY,
            corpse: 0,
        }));
    harness.run_until("B to see itself dead", |h| {
        h.player::<Life>(Some(b), peer_b)
            .is_some_and(|life| !life.is_alive())
    });
    harness.press(b, PlayerInput::default(), Actions::JUMP);
    harness.run_until("B to come back in its train", |h| {
        h.player::<Life>(None, peer_b) == Some(Life::Alive)
            && frame(h, Some(b), peer_b).is_some_and(|frame| frame.car == Some(car_b))
    });
    assert_eq!(frame(&mut harness, None, peer_b).unwrap().car, Some(car_b));
}

/// A long straight line: a side platform's station and tunnels on from it, players appearing on its
/// platform, no train of the map's.
fn long_line() -> Map {
    let mut map = Map::empty(Vec2::new(400.0, 40.0));
    let mut module = Module {
        kind: ModuleKind::StationSide,
        at: Vec2::ZERO,
        height: 0.0,
        yaw: 0.0,
    };
    map.elements.push(Element::Module(module));
    for _ in 0..6 {
        module = Module::joined_to(ModuleKind::StraightLong, module.portals()[1]);
        map.elements.push(Element::Module(module));
    }
    map.spawns = vec![Pose::at(Vec3::new(40.0, PLATFORM_HEIGHT, 5.0))];
    map
}

/// A car's doors, as a world sees them, if it knows the car.
fn doors_of(harness: &mut Harness, client: Option<usize>, car: Car) -> Option<CarDoors> {
    let world = harness.world_mut(client);
    let mut query = world.query::<(&Car, &CarDoors)>();
    query
        .iter(world)
        .find(|(other, _)| **other == car)
        .map(|(_, doors)| *doors)
}

#[test]
fn a_newcomers_train_arrives_couples_and_lets_it_walk_through() {
    let mut harness = Harness::with_map(long_line());
    let (a, peer_a) = harness.join();
    harness.run_until("A to wake in its car", |h| {
        frame(h, Some(a), peer_a)
            .and_then(|frame| frame.car)
            .is_some_and(|car| place_of(h, Some(a), car).is_some())
    });
    let car_a = frame(&mut harness, None, peer_a).unwrap().car.unwrap();
    let (b, peer_b) = harness.join();

    // B's train appears far down the tunnel, B in it, and runs towards A's: A sees it come.
    harness.run_until("B to be on its way", |h| {
        frame(h, None, peer_b)
            .and_then(|frame| frame.car)
            .is_some_and(|car| place_of(h, Some(a), car).is_some())
    });
    let car_b = frame(&mut harness, None, peer_b).unwrap().car.unwrap();
    assert_ne!(car_a.train, car_b.train);
    let place_a = place_of(&mut harness, None, car_a).unwrap();
    let start = place_of(&mut harness, None, car_b).unwrap();
    assert!(
        start.position.distance(place_a.position) > 100.0,
        "{start:?}"
    );

    // It couples to A's, coupler to coupler: their end doors open onto the gangway, B's side doors
    // open, A's car didn't move nor open.
    harness.run_until_within(Duration::from_secs(40), "B's train to couple", |h| {
        [None, Some(a), Some(b)].into_iter().all(|world| {
            [car_a, car_b]
                .into_iter()
                .all(|car| doors_of(h, world, car).is_some_and(|doors| doors.ends.contains(&true)))
        })
    });
    harness.run_until("B's doors to open", |h| {
        doors_of(h, Some(a), car_b).is_some_and(|doors| doors.sides == [1.0; 2])
    });
    let coupled = place_of(&mut harness, None, car_b).unwrap();
    assert!((coupled.position.distance(place_a.position) - 20.0).abs() < 0.05);
    assert_eq!(place_of(&mut harness, None, car_a), Some(place_a));
    assert_eq!(doors_of(&mut harness, None, car_a).unwrap().sides, [0.0; 2]);

    // B shuts its doors, one side then the other; A, on the track at the free end of B's car,
    // grabs it and walks away down the track B came along, pulling: the block rolls as one, its
    // cars coupler to coupler.
    let towards = coupled.to_local(place_a.position).x.signum();
    for side in Side::BOTH {
        // The middle doorway, beside where B stands.
        let door = layout()
            .doors
            .iter()
            .find(|door| door.side == side && door.at.x == 0.0)
            .unwrap();
        let input = harness.aiming_at(b, peer_b, coupled.to_world(door.leaves(1.0)[1]));
        harness.press(b, input, Actions::PICK_UP);
    }
    harness.run_until("B's doors to shut", |h| {
        doors_of(h, None, car_b).is_some_and(|doors| doors.sides == [0.0; 2])
    });
    let (away, free_end) = (-towards, -towards * layout().max.x);
    let behind = coupled.to_world(Vec3::new(free_end + away * (RADIUS + 0.6), 0.0, 0.0));
    harness.teleport(a, peer_a, behind);
    let end = coupled.to_world(Vec3::new(free_end - away * 0.3, 1.8, 0.0));
    let aim = harness.aiming_at(a, peer_a, end).aim();
    harness.send(a, PlayerInput::default().with_aim(aim));
    harness.run_for(Duration::from_millis(100));
    // Slowly: two cars are too heavy for one player to keep up with a walk.
    let pulling = PlayerInput::new(Vec2::new(away * 0.1, 0.0), Actions::USE).with_aim(aim);
    harness.send(a, pulling);
    harness.run_until("A to hold B's car", |h| car_grabbed_by(h, peer_a));
    harness.run_until_within(Duration::from_secs(20), "the block to roll", |h| {
        [None, Some(a), Some(b)].into_iter().all(|world| {
            place_of(h, world, car_a)
                .is_some_and(|place| (place.position - place_a.position).x * away > 1.0)
        })
    });
    let [rolled_a, rolled_b] = [car_a, car_b].map(|car| place_of(&mut harness, None, car).unwrap());
    assert!((rolled_a.position.distance(rolled_b.position) - 20.0).abs() < 0.05);
    let by = |rolled: CarPlace, was: CarPlace| (rolled.position - was.position).x;
    assert!((by(rolled_a, place_a) - by(rolled_b, coupled)).abs() < 1e-3);
    harness.send(a, PlayerInput::default());
    harness.run_until("A to let go", |h| !car_grabbed_by(h, peer_a));

    // B walks along its car towards A's, through the gangway: it rides A's.
    harness.set_input(b, Vec2::new(towards, 0.0));
    harness.run_until("B to walk into A's car", |h| {
        [None, Some(b)]
            .into_iter()
            .all(|world| frame(h, world, peer_b).is_some_and(|frame| frame.car == Some(car_a)))
    });
    harness.set_input(b, Vec2::ZERO);

    // B leaves, standing in A's car: its train goes, A's stays, its end door shut.
    harness.clients[b].world_mut().trigger(LeaveServer);
    harness.run_until("B's train to go", |h| {
        place_of(h, None, car_b).is_none() && place_of(h, Some(a), car_b).is_none()
    });
    harness.run_until("A's end door to shut", |h| {
        doors_of(h, Some(a), car_a).is_some_and(|doors| doors.ends == [false; 2])
    });
}
