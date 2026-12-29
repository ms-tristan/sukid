//! The trains: a map's train reaches every client where the server stands it, a player opens its
//! doors from the platform, everyone sees them slide, it walks in and stands on its floor, and
//! shuts them behind it. A player pulls a train along the track by hand while another walks in it
//! over a bad network, never corrected, opens its doors on the move, and steps out once it stopped. All players wake in
//! the same train, and come back in it. It couples to a train it runs into: they walk from one to the other
//! through the gangway, and it all rolls as one. An engine set on a car's mount
//! drives its train as its lever says, and comes off in the hands of who grabs it; it waits in the
//! station's technical room, behind a door. Dragged by an end, it turns and comes in through a doorway. A train
//! runs with its doors open; who steps off it keeps its speed, who rides its roof rides it, until a
//! tunnel's mouth smashes it. At a junction, a player sets the switch by its lever, not under a
//! train, which goes that way, and pushes the switch over coming back. A zombie beats on the windows of the
//! car its prey is shut in, until its doors open.

use bevy::prelude::*;
use core::time::Duration;
use lightyear::prediction::prelude::PredictionMetrics;
use lightyear::prelude::{LinkConditionerConfig, PeerId};
use sukid_shared::city::tunnel::{ModuleKind, PLATFORM_HEIGHT};
use sukid_shared::city::{Element, Module, ParkedTrain};
use sukid_shared::doors::{Door, DoorSwing, Doorway};
use sukid_shared::inventory::Inventory;
use sukid_shared::items::ItemKind;
use sukid_shared::map::{Map, Placement};
use sukid_shared::npc::{Activity, NpcKind};
use sukid_shared::player::MAX_HEALTH;
use sukid_shared::player::RADIUS;
use sukid_shared::pose::Pose;
use sukid_shared::props::Grabbed;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Actions, FramePosition, Health, Orientation, PlayerInput, Position};
use sukid_shared::train::{
    self, Car, CarDoors, CarKind, CarPlace, Lever, Points, Side, motion, rail,
};

use crate::harness::{Harness, slot};
use lightyear::prelude::{LocalTimeline, Tick};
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
        kind: CarKind::Metro,
        dead: false,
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
    let standing = harness.arena().trains()[0];
    let stood: Vec<_> = rail::train_places(
        harness.arena().rails(),
        standing.middle,
        &vec![CarKind::Metro; standing.cars.into()],
    )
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
    let door = *CarKind::Metro
        .layout()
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
    // Room for the players' own train, away from where they pull this one.
    let further = Module::joined_to(ModuleKind::StraightLong, on.portals()[1]);
    map.elements.extend([
        Element::Module(station),
        Element::Module(on),
        Element::Module(further),
        Element::Train(ParkedTrain {
            at: Vec2::new(40.0, 0.0),
            height: 0.0,
            cars: 1,
            kind: CarKind::Metro,
            dead: false,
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
    let seat = place.to_world(Vec3::new(-6.0, CarKind::Metro.layout().floor(), 0.0));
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
    let behind = place.to_world(Vec3::new(
        CarKind::Metro.layout().min.x - RADIUS - 0.6,
        0.0,
        0.0,
    ));
    harness.teleport(a, peer_a, behind);
    let rear = place.to_world(Vec3::new(CarKind::Metro.layout().min.x + 0.3, 1.8, 0.0));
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

    // Its doors open while it moves, for whoever uses them, and shut again.
    let door = *CarKind::Metro
        .layout()
        .doors
        .iter()
        .find(|door| door.side == Side::Right)
        .unwrap();
    let moving = cars(&mut harness, None)[0].0;
    let input = harness.aiming_at(b, peer_b, moving.to_world(door.leaves(0.0)[1]));
    harness.press(b, input, Actions::PICK_UP);
    harness.run_until("the doors to open on the move", |h| {
        cars(h, None)[0].1.side(Side::Right) == 1.0
    });
    // A pulls it on, its doors open.
    let opened = cars(&mut harness, None)[0].0;
    harness.run_for(Duration::from_millis(300));
    let moving = cars(&mut harness, None)[0].0;
    assert!(
        moving.position.x > opened.position.x + 0.1,
        "{opened:?} {moving:?}"
    );
    let input = harness.aiming_at(b, peer_b, moving.to_world(door.leaves(1.0)[1]));
    harness.press(b, input, Actions::PICK_UP);
    harness.run_until("the doors to shut", |h| {
        cars(h, None)[0].1 == CarDoors::default()
    });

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
        cars(&mut harness, None)[0].0.position,
        stopped.position,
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
    let to_door = stopped.to_world(Vec3::new(door.at.x, CarKind::Metro.layout().floor(), 0.0));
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
pub(crate) fn place_of(harness: &mut Harness, client: Option<usize>, car: Car) -> Option<CarPlace> {
    let world = harness.world_mut(client);
    let mut query = world.query::<(&Car, &CarPlace)>();
    query
        .iter(world)
        .find(|(other, _)| **other == car)
        .map(|(_, place)| *place)
}

#[test]
fn players_wake_in_the_same_train_and_come_back_in_it() {
    let mut harness = Harness::with_map(line());
    let (a, peer_a) = harness.join_as("Ada");
    let (b, peer_b) = harness.join_as("Bob");

    // Side by side in the only car that isn't the map's, on the track, away from that one.
    let players = [(a, peer_a), (b, peer_b)];
    harness.run_until("each to wake in a car, seen by everyone", |h| {
        players.into_iter().all(|(client, peer)| {
            let car = frame(h, Some(client), peer).and_then(|frame| frame.car);
            car.is_some_and(|car| {
                [None, Some(a), Some(b)]
                    .into_iter()
                    .all(|world| place_of(h, world, car).is_some())
            })
        })
    });
    let [woke_a, woke_b] = players.map(|(_, peer)| frame(&mut harness, None, peer).unwrap());
    let car = woke_a.car.unwrap();
    assert!(woke_b.car == Some(car) && car.train != 0, "{car:?}");
    assert!(woke_a.feet.distance(woke_b.feet) > 1.5);
    let world = harness.server.world_mut();
    assert_eq!(world.query::<&Car>().iter(world).count(), 2);
    let place = place_of(&mut harness, None, car).unwrap();
    let map_train = cars(&mut harness, None)[0].0;
    assert!(place.position.distance(map_train.position) > 20.0);

    // B walks away from it and dies there: it comes back in the train, not at a spawn point. It was dead for as
    // long as it waits: a server that just started counts no tick before its first.
    harness.run_until("the server to be old enough", |h| {
        h.server.world().resource::<LocalTimeline>().tick() > Tick(RESPAWN_DELAY)
    });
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
    harness.run_until("B to come back in the train", |h| {
        h.player::<Life>(None, peer_b) == Some(Life::Alive)
            && frame(h, Some(b), peer_b).is_some_and(|frame| frame.car == Some(car))
    });

    // They leave: it stays there for them.
    for (client, peer) in players {
        harness.clients[client].world_mut().trigger(LeaveServer);
        harness.run_until("the player to leave", |h| h.server_player(peer).is_none());
    }
    let (a, peer_a) = harness.join_as("Ada");
    let back = frame(&mut harness, Some(a), peer_a).unwrap();
    assert!(
        back.car == Some(car) && back.feet.distance(woke_a.feet) < 0.05,
        "{back:?}"
    );
}

/// A long straight line: a side platform's station and tunnels on from it, players appearing on its
/// platform, no train of the map's.
pub(crate) fn long_line() -> Map {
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
fn a_train_met_couples_to_the_players_and_rolls_with_it() {
    use avian3d::prelude::{AngularVelocity, LinearVelocity, Position as BodyPosition};
    let mut harness = Harness::with_map(line());
    let (a, peer_a) = harness.join_as("Ada");
    let (b, peer_b) = harness.join_as("Bob");
    let met = Car { train: 0, index: 0 };
    harness.run_until("everyone to see both trains, and the engine", |h| {
        [a, b].into_iter().all(|client| {
            let world = h.world_mut(Some(client));
            world.query::<&Car>().iter(world).count() == 2 && engine(h, Some(client)).is_some()
        })
    });
    let own = frame(&mut harness, None, peer_b).unwrap().car.unwrap();
    let place = place_of(&mut harness, None, own).unwrap();
    let stood = place_of(&mut harness, None, met).unwrap();

    // The engine on their car's mount, it runs to the map's.
    let towards = place.to_local(stood.position).x.signum();
    let (engine, ..) = engine(&mut harness, None).unwrap();
    let seat = place.to_world(train::seat(CarKind::Metro, PropKind::Engine).unwrap());
    harness.server.world_mut().entity_mut(engine).insert((
        BodyPosition(seat),
        LinearVelocity::ZERO,
        AngularVelocity::ZERO,
    ));
    harness.run_for(Duration::from_millis(300));
    let world = harness.server.world_mut();
    world.entity_mut(engine).insert(Lever(2 * towards as i8));
    let apart = |h: &mut Harness| {
        let [own, met] = [own, met].map(|car| place_of(h, None, car).unwrap().position);
        own.distance(met)
    };
    harness.run_until_within(Duration::from_secs(30), "it to come near", |h| {
        apart(h) < 45.0
    });
    let world = harness.server.world_mut();
    world.entity_mut(engine).insert(Lever(towards as i8));
    // Coupler to coupler: their end doors open onto the gangway, their side doors stay shut.
    harness.run_until_within(Duration::from_secs(30), "the trains to couple", |h| {
        [None, Some(a), Some(b)].into_iter().all(|world| {
            [own, met]
                .into_iter()
                .all(|car| doors_of(h, world, car).is_some_and(|doors| doors.ends.contains(&true)))
        })
    });
    harness
        .server
        .world_mut()
        .entity_mut(engine)
        .insert(Lever(0));
    harness.run_until("them to stand", |h| {
        place_of(h, None, met).is_some_and(|place| place.speed == 0.0)
    });
    assert!((apart(&mut harness) - 20.0).abs() < 0.05);
    let stood = place_of(&mut harness, None, met).unwrap();
    assert_eq!(doors_of(&mut harness, None, met).unwrap().sides, [0.0; 2]);
    assert_eq!(harness.server_health(peer_b), Some(MAX_HEALTH));

    // A, on the track at the free end of the players' car, grabs it and walks away down the track it came
    // along, pulling: the block rolls as one, its cars coupler to coupler.
    let coupled = place_of(&mut harness, None, own).unwrap();
    let (away, free_end) = (-towards, -towards * CarKind::Metro.layout().max.x);
    let behind = coupled.to_world(Vec3::new(free_end + away * (RADIUS + 0.6), 0.0, 0.0));
    harness.teleport(a, peer_a, behind);
    let end = coupled.to_world(Vec3::new(free_end - away * 0.3, 1.8, 0.0));
    let aim = harness.aiming_at(a, peer_a, end).aim();
    harness.send(a, PlayerInput::default().with_aim(aim));
    harness.run_for(Duration::from_millis(100));
    // Slowly: two cars are too heavy for one player to keep up with a walk.
    let walk = coupled.rotation() * Vec3::X * away * 0.1;
    let pulling = PlayerInput::new(Vec2::new(walk.x, walk.z), Actions::USE).with_aim(aim);
    harness.send(a, pulling);
    harness.run_until("A to hold the players' car", |h| car_grabbed_by(h, peer_a));
    harness.run_until_within(Duration::from_secs(20), "the block to roll", |h| {
        [None, Some(a), Some(b)].into_iter().all(|world| {
            place_of(h, world, met)
                .is_some_and(|place| place.position.distance(stood.position) > 1.0)
        })
    });
    let rolled = place_of(&mut harness, None, own).unwrap();
    assert!(rolled.position.distance(coupled.position) > 1.0);
    assert!((apart(&mut harness) - 20.0).abs() < 0.05);
    harness.send(a, PlayerInput::default());
    harness.run_until("A to let go", |h| !car_grabbed_by(h, peer_a));

    // B walks along its car, through the gangway: it rides the other.
    shut_in(&mut harness, peer_b, own);
    harness.set_input(b, Vec2::new(towards, 0.0));
    harness.run_until("B to walk into the car they met", |h| {
        [None, Some(b)]
            .into_iter()
            .all(|world| frame(h, world, peer_b).is_some_and(|frame| frame.car == Some(met)))
    });
    harness.set_input(b, Vec2::ZERO);
}

/// The engine a world knows (the station's), with its lever, if it has one yet.
fn engine(harness: &mut Harness, client: Option<usize>) -> Option<(Entity, Vec3, Lever)> {
    let world = harness.world_mut(client);
    let mut query = world.query::<(Entity, &PropKind, &Position, Option<&Lever>)>();
    query
        .iter(world)
        .find(|(_, kind, ..)| **kind == PropKind::Engine)
        .map(|(entity, _, position, lever)| {
            (entity, position.0, lever.copied().unwrap_or_default())
        })
}

#[test]
fn an_engine_set_on_its_mount_drives_the_train_as_its_lever_says() {
    use avian3d::prelude::{
        AngularVelocity, LinearVelocity, Position as BodyPosition, Rotation as BodyRotation,
    };
    let mut harness = Harness::with_map(long_line());
    let (a, peer_a) = harness.join();
    harness.run_until("A to wake in its car and see the station's engine", |h| {
        let car = frame(h, Some(a), peer_a).and_then(|frame| frame.car);
        car.is_some_and(|car| place_of(h, Some(a), car).is_some()) && engine(h, Some(a)).is_some()
    });
    let car = frame(&mut harness, None, peer_a).unwrap().car.unwrap();
    let place = place_of(&mut harness, None, car).unwrap();

    // The engine waits in the station's technical room (see `dressing`), behind its door: A opens
    // it from the platform, and sees it there.
    let (entity, waiting, _) = engine(&mut harness, None).unwrap();
    let height = PropKind::Engine.definition().shape.size().y;
    let (index, doorway) = harness
        .arena()
        .doors()
        .iter()
        .copied()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            let far = |door: &Doorway| door.hinge.distance(waiting);
            far(a).total_cmp(&far(b))
        })
        .expect("a room on the platform");
    let (leaf, _) = doorway.leaf(0.0);
    assert!(
        waiting.z > leaf.z && waiting.distance(leaf) < 3.0,
        "{waiting}"
    );
    let home = frame(&mut harness, None, peer_a).unwrap();
    harness.teleport(
        a,
        peer_a,
        (leaf - Vec3::Z * 1.4).with_y(PLATFORM_HEIGHT + 0.1),
    );
    harness.run_for(Duration::from_millis(300));
    let input = harness.aiming_at(a, peer_a, leaf);
    harness.press(a, input, Actions::PICK_UP);
    harness.run_until("A to see the door open, and the engine behind it", |h| {
        let world = h.world_mut(Some(a));
        let mut doors = world.query::<(&Door, &DoorSwing)>();
        let open = doors
            .iter(world)
            .any(|(door, swing)| usize::from(door.0) == index && swing.0.abs() > 1.0);
        open && engine(h, Some(a)).is_some_and(|(_, at, _)| at.distance(waiting) < 0.1)
    });
    harness.send(a, PlayerInput::default());
    let (player, _) = harness.server_player(peer_a).unwrap();
    let back = Position(place.to_world(home.feet));
    let world = harness.server.world_mut();
    world.entity_mut(player).insert((back, home));
    harness.run_until("A to be back in its car", |h| {
        frame(h, Some(a), peer_a).is_some_and(|frame| frame.car == Some(car))
    });

    // Brought into A's car, it lies in the aisle beside the mount. A walks to it, grabs it by the
    // middle of the side facing the mount (by its top, it would tip over) and drags it onto the
    // mount: it sits there, and A sees it.
    let seat = train::seat(CarKind::Metro, PropKind::Engine).unwrap();
    let aisle = seat.with_z(-0.6);
    let side = Vec3::Z * (PropKind::Engine.definition().shape.size().z / 2.0 - 0.01);
    harness.server.world_mut().entity_mut(entity).insert((
        BodyPosition(place.to_world(aisle)),
        BodyRotation(place.rotation()),
        LinearVelocity::ZERO,
        AngularVelocity::ZERO,
    ));
    harness.set_input(a, Vec2::NEG_X);
    harness.run_until("A to walk to the engine", |h| {
        frame(h, Some(a), peer_a).is_some_and(|frame| frame.feet.x < -6.0)
    });
    harness.set_input(a, Vec2::ZERO);
    harness.run_for(Duration::from_millis(300));
    let aim = harness
        .aiming_at(a, peer_a, place.to_world(aisle + side))
        .aim();
    harness.send(a, PlayerInput::new(Vec2::ZERO, Actions::USE).with_aim(aim));
    harness.run_until("A to hold the engine", |h| h.holder(entity) == Some(peer_a));
    let aim = harness
        .aiming_at(a, peer_a, place.to_world(seat + side))
        .aim();
    harness.send(a, PlayerInput::new(Vec2::ZERO, Actions::USE).with_aim(aim));
    harness.run_for(Duration::from_secs(2));
    harness.send(a, PlayerInput::default());
    harness.run_until("A to see the engine on its mount", |h| {
        h.holder(entity).is_none()
            && engine(h, Some(a)).is_some_and(|(_, at, _)| at.distance(place.to_world(seat)) < 0.02)
    });

    // A moves its lever a notch towards the station: everyone sees it, and the train drives off
    // with A riding it, the engine on its mount.
    let ahead = (place.rotation() * Vec3::X).x < 0.0;
    let towards = if ahead { 1.0 } else { -1.0 };
    let half = |sign: f32| place.to_world(seat + Vec3::new(sign * 0.3, height / 2.0, 0.0));
    let input = harness.aiming_at(a, peer_a, half(towards));
    harness.press(a, input, Actions::PICK_UP);
    let notch = Lever(towards as i8);
    harness.run_until("everyone to see the lever moved", |h| {
        [None, Some(a)]
            .into_iter()
            .all(|world| engine(h, world).is_some_and(|(.., lever)| lever == notch))
    });
    harness.run_until_within(Duration::from_secs(10), "the train to drive off", |h| {
        [None, Some(a)].into_iter().all(|world| {
            place_of(h, world, car).is_some_and(|now| now.position.x < place.position.x - 3.0)
        })
    });
    assert_eq!(frame(&mut harness, None, peer_a).unwrap().car, Some(car));
    let driving = place_of(&mut harness, None, car).unwrap();
    let (_, sitting, _) = engine(&mut harness, None).unwrap();
    assert!(sitting.distance(driving.to_world(seat)) < 0.2, "{sitting}");

    // Back to stop, it brakes and stands.
    let input = harness.aiming_at(
        a,
        peer_a,
        driving.to_world(seat + Vec3::new(-towards * 0.3, height / 2.0, 0.0)),
    );
    harness.press(a, input, Actions::PICK_UP);
    harness.run_until("the lever to stop", |h| {
        engine(h, None).is_some_and(|(.., lever)| lever == Lever::default())
    });
    harness.run_for(Duration::from_secs(4));
    let stopped = place_of(&mut harness, None, car).unwrap();
    // Held on its mount, the engine at rest isn't sent again.
    let sent = |h: &mut Harness| {
        h.server
            .world_mut()
            .entity(entity)
            .get_ref::<Position>()
            .unwrap()
            .last_changed()
    };
    let before = sent(&mut harness);
    harness.run_for(Duration::from_millis(500));
    assert_eq!(place_of(&mut harness, None, car), Some(stopped));
    assert_eq!(sent(&mut harness), before, "the engine still moves");

    // A grabs it, and it comes off its mount in A's hold.
    let at = stopped.to_world(seat + Vec3::Y * height / 2.0);
    let aim = harness.aiming_at(a, peer_a, at).aim();
    harness.send(a, PlayerInput::new(Vec2::ZERO, Actions::USE).with_aim(aim));
    harness.run_until("A to hold the engine", |h| h.holder(entity) == Some(peer_a));
    harness.send(a, PlayerInput::default());
}

#[test]
fn an_engine_dragged_by_its_end_turns_through_a_doorway() {
    use avian3d::prelude::{
        AngularVelocity, LinearVelocity, Position as BodyPosition, Rotation as BodyRotation,
    };
    let mut harness = Harness::with_map(line());
    let (a, peer_a) = harness.join();
    harness.run_until("A to see the train and the station's engine", |h| {
        cars(h, Some(a)).len() == 1 && engine(h, Some(a)).is_some()
    });
    let (place, _) = cars(&mut harness, None)[0];
    let (entity, waiting, _) = engine(&mut harness, None).unwrap();

    // A opens the doorway nearest the engine from the platform and walks into the car.
    let beside = place.to_local(waiting).x;
    let door = *CarKind::Metro
        .layout()
        .doors
        .iter()
        .filter(|door| door.side == Side::Right)
        .min_by(|d, e| (d.at.x - beside).abs().total_cmp(&(e.at.x - beside).abs()))
        .unwrap();
    let outside = place.to_world(Vec3::new(door.at.x, 0.0, door.at.z + 1.2));
    harness.teleport(a, peer_a, outside.with_y(PLATFORM_HEIGHT + 0.5));
    harness.run_for(Duration::from_millis(300));
    let input = harness.aiming_at(a, peer_a, place.to_world(door.leaves(0.0)[1]));
    harness.press(a, input, Actions::PICK_UP);
    harness.run_until("the doors to open", |h| {
        cars(h, None)[0].1.side(Side::Right) == 1.0
    });
    harness.set_input(a, Vec2::NEG_Y);
    harness.run_until("A to walk into the car", |h| {
        frame(h, None, peer_a).is_some_and(|frame| frame.car.is_some() && frame.feet.z < 0.0)
    });
    harness.set_input(a, Vec2::ZERO);

    // The engine lies on the platform before the doorway, along the car. A grabs it by an end and
    // walks down the aisle, pulling that end in: it turns and comes in through the doorway.
    let before = place.to_world(Vec3::new(door.at.x, 0.0, door.at.z + 1.1));
    harness.server.world_mut().entity_mut(entity).insert((
        BodyPosition(before.with_y(waiting.y)),
        BodyRotation(place.rotation()),
        LinearVelocity::ZERO,
        AngularVelocity::ZERO,
    ));
    harness.run_for(Duration::from_millis(500));
    let turn = |h: &mut Harness, client| {
        let prop = engine(h, client).unwrap().0;
        h.world_mut(client).get::<Orientation>(prop).unwrap().0
    };
    let lying = turn(&mut harness, None);
    let end = harness.server_prop(entity) + lying * Vec3::new(0.45, 0.2, 0.0);
    let aim = harness.aiming_at(a, peer_a, end).aim();
    harness.send(a, PlayerInput::new(Vec2::ZERO, Actions::USE).with_aim(aim));
    harness.run_until("A to hold the engine", |h| h.holder(entity) == Some(peer_a));
    let inside = place.to_world(Vec3::new(
        door.at.x + 0.2,
        CarKind::Metro.layout().floor() + 0.45,
        door.at.z - 1.6,
    ));
    let is_in = |h: &mut Harness, turned: Quat| {
        let at = h.server_prop(entity);
        [-0.55, 0.55].map(|end| place.holds(at + turned * Vec3::X * end)) == [true; 2]
    };
    // A few centimetres decide whether it catches on the doorway: A then eases it back out and
    // pulls again from another place.
    let mut most_turned = 0.0_f32;
    for step in 0..320 {
        let stand = door.at.x + if step / 40 % 2 == 0 { 2.5 } else { 1.0 };
        let left = stand - frame(&mut harness, None, peer_a).unwrap().feet.x;
        let direction = Vec2::X * if left.abs() > 0.3 { left.signum() } else { 0.0 };
        let towards = if step % 40 < 33 { inside } else { before };
        let aim = harness.aiming_at(a, peer_a, towards).aim();
        harness.send(a, PlayerInput::new(direction, Actions::USE).with_aim(aim));
        harness.run_for(Duration::from_millis(100));
        let turned = turn(&mut harness, None);
        most_turned = most_turned.max(turned.angle_between(lying));
        if step % 40 == 32 && is_in(&mut harness, turned) {
            break;
        }
    }
    harness.send(a, PlayerInput::default());
    harness.run_for(Duration::from_millis(500));
    let brought = harness.server_prop(entity);
    let turned = turn(&mut harness, None);
    let local = place.to_local(brought);
    assert!(is_in(&mut harness, turned), "{local} in the car's frame");
    assert!(most_turned > 0.3, "{most_turned}");
    harness.run_until("A to see it in the car, as it lies", |h| {
        let seen = engine(h, Some(a)).unwrap().1;
        seen.distance(brought) < 0.05 && turn(h, Some(a)).angle_between(turned) < 0.05
    });
}

/// A map's car at the back of the long line's station, room ahead to reach full speed before the
/// tunnel, the station's engine on its mount; A seeing it. And the engine.
pub(crate) fn car_at_the_back_of_the_station() -> (Harness, usize, PeerId, Car, Entity) {
    use avian3d::prelude::{AngularVelocity, LinearVelocity, Position as BodyPosition};
    let mut map = long_line();
    map.elements.push(Element::Train(ParkedTrain {
        at: Vec2::new(11.0, 0.0),
        height: 0.0,
        cars: 1,
        kind: CarKind::Metro,
        dead: false,
    }));
    let mut harness = Harness::with_map(map);
    let (a, peer_a) = harness.join();
    let car = Car { train: 0, index: 0 };
    harness.run_until("A to see the map's car and the engine", |h| {
        place_of(h, Some(a), car).is_some() && engine(h, Some(a)).is_some()
    });
    let place = place_of(&mut harness, None, car).unwrap();
    let (entity, ..) = engine(&mut harness, None).unwrap();
    harness.server.world_mut().entity_mut(entity).insert((
        BodyPosition(place.to_world(train::seat(CarKind::Metro, PropKind::Engine).unwrap())),
        LinearVelocity::ZERO,
        AngularVelocity::ZERO,
    ));
    (harness, a, peer_a, car, entity)
}

/// Puts a player on a car's roof, `along` its length from its middle, where it rides it.
fn onto_the_roof(harness: &mut Harness, client: usize, peer: PeerId, car: Car, along: f32) {
    use sukid_shared::city::tunnel::car;
    let roof = Vec3::new(along, car::HEIGHT, 0.0);
    let now = place_of(harness, None, car).unwrap();
    let (player, _) = harness.server_player(peer).unwrap();
    harness.server.world_mut().entity_mut(player).insert((
        Position(now.to_world(roof)),
        FramePosition {
            car: Some(car),
            feet: roof,
        },
    ));
    harness.run_until("the player to ride the roof", |h| {
        [None, Some(client)].into_iter().all(|world| {
            frame(h, world, peer)
                .is_some_and(|frame| frame.car == Some(car) && frame.feet.y > car::HEIGHT - 0.5)
        })
    });
}

#[test]
fn a_train_runs_with_its_doors_open_and_carries_who_rides_it_until_a_tunnel_smashes_its_roof() {
    use sukid_shared::protocol::Momentum;
    let (mut harness, a, peer_a, car, entity) = car_at_the_back_of_the_station();
    let place = place_of(&mut harness, None, car).unwrap();

    // A opens its doors from the platform and walks in.
    let door = *CarKind::Metro
        .layout()
        .doors
        .iter()
        .filter(|door| door.side == Side::Right)
        .min_by(|d, e| d.at.x.abs().total_cmp(&e.at.x.abs()))
        .unwrap();
    let outside = place.to_world(Vec3::new(door.at.x, 0.0, door.at.z + 1.2));
    harness.teleport(a, peer_a, outside.with_y(PLATFORM_HEIGHT + 0.5));
    harness.run_for(Duration::from_millis(300));
    let input = harness.aiming_at(a, peer_a, place.to_world(door.leaves(0.0)[1]));
    harness.press(a, input, Actions::PICK_UP);
    let open = |h: &mut Harness| {
        doors_of(h, None, car).is_some_and(|doors| doors.side(Side::Right) == 1.0)
    };
    harness.run_until("the doors to open", open);
    harness.set_input(a, Vec2::NEG_Y);
    harness.run_until("A to walk in", |h| {
        frame(h, None, peer_a).is_some_and(|frame| frame.car == Some(car) && frame.feet.z < 0.0)
    });
    harness.set_input(a, Vec2::ZERO);

    // Its lever at slow, it drives off, doors open, A riding it.
    harness
        .server
        .world_mut()
        .entity_mut(entity)
        .insert(Lever(1));
    harness.run_until_within(Duration::from_secs(10), "the car to drive off", |h| {
        place_of(h, None, car).is_some_and(|now| now.speed > motion::SLOW_SPEED - 0.1)
    });
    assert!(open(&mut harness));
    assert_eq!(frame(&mut harness, None, peer_a).unwrap().car, Some(car));

    // A steps off onto the platform at its speed, and slides on along it before it stops.
    let mut carried = 0.0_f32;
    harness.set_input(a, Vec2::Y);
    harness.run_until("A to step off", |h| {
        let momentum: Momentum = h.player(None, peer_a).unwrap();
        carried = carried.max(momentum.velocity.x);
        frame(h, None, peer_a).is_some_and(|frame| frame.car.is_none())
    });
    harness.set_input(a, Vec2::ZERO);
    assert!(carried > motion::SLOW_SPEED - 0.5, "{carried}");
    let off: Position = harness.player(None, peer_a).unwrap();
    harness.run_for(Duration::from_secs(1));
    let stopped: Position = harness.player(None, peer_a).unwrap();
    assert!(stopped.0.x > off.0.x + 0.2, "{off:?} -> {stopped:?}");
    assert_eq!(
        harness.player::<Momentum>(None, peer_a).unwrap().velocity,
        Vec2::ZERO
    );
    harness.run_until("A to see itself on the platform", |h| {
        frame(h, Some(a), peer_a).is_some_and(|frame| frame.car.is_none())
    });

    // On the rear of its roof, A rides it as it speeds up through the station, and A sees it so.
    onto_the_roof(&mut harness, a, peer_a, car, -9.0);
    harness
        .server
        .world_mut()
        .entity_mut(entity)
        .insert(Lever(2));
    harness.run_for(Duration::from_secs(3));
    let riding = frame(&mut harness, None, peer_a).unwrap();
    assert_eq!(riding.car, Some(car), "{riding:?}");

    // At the tunnel's mouth, at full speed, it smashes A off the roof: A sees itself dead of it.
    harness.run_until_within(Duration::from_secs(20), "the tunnel to smash A", |h| {
        [None, Some(a)].into_iter().all(|world| {
            h.player::<Life>(world, peer_a).is_some_and(|life| {
                life.death()
                    .is_some_and(|death| death.cause == DeathCause::Smashed)
            })
        })
    });
}

#[test]
fn a_tunnel_hurts_who_rides_a_slow_trains_roof_and_leaves_it_behind() {
    let (mut harness, a, peer_a, car, entity) = car_at_the_back_of_the_station();
    // In its middle: its rear end stands under the shell at the back of the station, where a
    // body on the roof has no room either.
    onto_the_roof(&mut harness, a, peer_a, car, 0.0);
    harness
        .server
        .world_mut()
        .entity_mut(entity)
        .insert(Lever(1));
    // At the tunnel's mouth, slowly, it knocks A off, hurt but alive: A stands there as the roof
    // slides away under it, and drops onto the track as the train goes on into the tunnel.
    harness.run_until_within(Duration::from_secs(40), "the tunnel to hurt A", |h| {
        h.server_health(peer_a)
            .is_some_and(|health| health < MAX_HEALTH)
    });
    harness.run_until_within(Duration::from_secs(10), "A to drop onto the track", |h| {
        frame(h, None, peer_a).is_some_and(|frame| frame.car.is_none() && frame.feet.y < 0.5)
    });
    harness.run_for(Duration::from_millis(500));
    let health = harness.server_health(peer_a).unwrap();
    assert!(health > MAX_HEALTH / 2.0, "{health}");
    assert!(harness.player::<Life>(None, peer_a).unwrap().is_alive());
    let left = frame(&mut harness, None, peer_a).unwrap();
    assert_eq!(left.car, None, "{left:?}");
    assert!(left.feet.y < 0.5, "{left:?}");
    let gone = place_of(&mut harness, None, car).unwrap();
    assert!(gone.position.x > left.feet.x + 10.0, "{gone:?} {left:?}");
    harness.run_until("A to see itself hurt, off the train", |h| {
        frame(h, Some(a), peer_a).is_some_and(|frame| frame.car.is_none())
            && h.player::<Health>(Some(a), peer_a)
                .is_some_and(|seen| (seen.current() - health).abs() < 1e-3)
    });
}

/// Which switches a world sees set onto their branch.
fn points(harness: &mut Harness, client: Option<usize>) -> Option<Points> {
    let world = harness.world_mut(client);
    let mut query = world.query::<&Points>();
    query.iter(world).next().cloned()
}

#[test]
fn a_train_goes_the_way_a_player_sets_the_switch_and_pushes_it_over_coming_back() {
    use avian3d::prelude::{AngularVelocity, LinearVelocity, Position as BodyPosition};
    // A station, then a junction, its branch to the right.
    let mut map = Map::empty(Vec2::new(250.0, 60.0));
    let station = Module {
        kind: ModuleKind::StationSide,
        at: Vec2::ZERO,
        height: 0.0,
        yaw: 0.0,
    };
    let junction = Module::joined_to(ModuleKind::JunctionRight, station.portals()[1]);
    map.elements.push(Element::Module(station));
    map.elements.push(Element::Module(junction));
    for way in &junction.portals()[1..] {
        let on = Module::joined_to(ModuleKind::StraightLong, *way);
        map.elements.push(Element::Module(on));
    }
    // Away from the platform's middle, where A's own train stands.
    map.spawns = vec![Pose::at(Vec3::new(10.0, PLATFORM_HEIGHT, 5.0))];
    let mut harness = Harness::with_map(map);
    let (a, peer_a) = harness.join();
    let set = |h: &mut Harness, branch: bool| {
        [None, Some(a)]
            .into_iter()
            .all(|world| points(h, world) == Some(Points(vec![branch])))
    };
    harness.run_until("A to wake at the platform and see the switch", |h| {
        let car = frame(h, Some(a), peer_a).and_then(|frame| frame.car);
        car.is_some_and(|car| place_of(h, Some(a), car).is_some())
            && engine(h, Some(a)).is_some()
            && set(h, false)
    });
    let car = frame(&mut harness, None, peer_a).unwrap().car.unwrap();
    let place = place_of(&mut harness, None, car).unwrap();
    let (entity, ..) = engine(&mut harness, None).unwrap();
    harness.server.world_mut().entity_mut(entity).insert((
        BodyPosition(place.to_world(train::seat(CarKind::Metro, PropKind::Engine).unwrap())),
        LinearVelocity::ZERO,
        AngularVelocity::ZERO,
    ));
    let drive = |h: &mut Harness, lever| {
        let world = h.server.world_mut();
        world.entity_mut(entity).insert(Lever(lever));
    };

    // On foot at its stand, A pulls the switch's lever: it is set onto the branch, for everyone.
    let switch = harness.arena().rails().switches()[0];
    let stand = switch.stand();
    harness.teleport(a, peer_a, stand.transform_point(Vec3::new(-0.7, 0.05, 0.4)));
    harness.run_for(Duration::from_millis(300));
    let pull = |h: &mut Harness| {
        let input = h.aiming_at(a, peer_a, stand.transform_point(Vec3::Y * 0.8));
        h.press(a, input, Actions::PICK_UP);
    };
    pull(&mut harness);
    harness.run_until("everyone to see the switch set", |h| set(h, true));

    // Its train stands over it: it can't be set.
    drive(&mut harness, 2);
    harness.run_until_within(Duration::from_secs(20), "the train to get there", |h| {
        place_of(h, None, car).unwrap().position.x > switch.at.x - 18.0
    });
    drive(&mut harness, 0);
    harness.run_until_within(Duration::from_secs(10), "the train to stop", |h| {
        place_of(h, None, car).unwrap().speed == 0.0
    });
    let over = place_of(&mut harness, None, car).unwrap().position;
    assert!(over.distance(switch.at) < 9.0, "{over} {}", switch.at);
    pull(&mut harness);
    harness.run_for(Duration::from_millis(500));
    assert!(set(&mut harness, true));

    // On it goes, onto the branch, as A sees it.
    drive(&mut harness, 2);
    harness.run_until_within(Duration::from_secs(20), "the train to take it", |h| {
        place_of(h, Some(a), car).unwrap().position.x > switch.at.x + 14.0
    });
    drive(&mut harness, 0);
    harness.run_until_within(Duration::from_secs(10), "the train to stop", |h| {
        place_of(h, None, car).unwrap().speed == 0.0
    });
    let taken = place_of(&mut harness, None, car).unwrap().position;
    assert!(taken.z > 2.0, "{taken}");

    // A sets it back behind the train, which pushes it over as it comes back.
    pull(&mut harness);
    harness.run_until("everyone to see the switch set back", |h| set(h, false));
    drive(&mut harness, -1);
    harness.run_until_within(Duration::from_secs(20), "the train to push it over", |h| {
        set(h, true)
    });
    harness.run_until_within(Duration::from_secs(20), "the train to come back", |h| {
        place_of(h, Some(a), car).unwrap().position.x < switch.at.x - 11.0
    });
}

#[test]
fn a_shot_breaks_a_cars_windows_and_goes_through() {
    let (mut harness, a, peer_a, car, _) = car_at_the_back_of_the_station();
    let place = place_of(&mut harness, None, car).unwrap();
    // From the platform, through a window of the near side and one of the far side.
    let pane = (CarKind::Metro.layout().panes.iter())
        // Not the last one, which the car's charger stands behind.
        .filter(|pane| pane.center.z > 0.0 && pane.center.x < 6.0)
        .max_by(|a, b| a.center.x.total_cmp(&b.center.x))
        .unwrap();
    let outside = place.to_world(pane.center + Vec3::Z * 2.0);
    harness.teleport(a, peer_a, outside.with_y(PLATFORM_HEIGHT + 0.2));
    let mut inventory = Inventory::default();
    inventory.insert(ItemKind::Pistol, slot(0));
    harness.equip(a, peer_a, inventory);
    let input = harness.aiming_at(a, peer_a, place.to_world(pane.center));
    harness.press(a, input, Actions::USE);
    harness.run_until("everyone to see both windows broken", |h| {
        [None, Some(a)].into_iter().all(|world| {
            doors_of(h, world, car).is_some_and(|doors| doors.broken.count_ones() == 2)
        })
    });
    // By which A climbs in.
    harness.set_input_with_actions(a, Vec2::NEG_Y, Actions::JUMP);
    harness.run_until("A to be in the car", |h| {
        frame(h, Some(a), peer_a).is_some_and(|frame| frame.car == Some(car))
    });
}

/// Sets the engine on `car` and runs it back, towards the near end of the track.
fn back_up(harness: &mut Harness, car: Car) {
    use avian3d::prelude::Position as BodyPosition;
    let place = place_of(harness, None, car).unwrap();
    let (entity, ..) = engine(harness, None).unwrap();
    let front = place.to_world(Vec3::X).x - place.position.x;
    let back = Lever(if front > 0.0 { -2 } else { 2 });
    let seat = place.to_world(train::seat(CarKind::Metro, PropKind::Engine).unwrap());
    let world = harness.server.world_mut();
    world.entity_mut(entity).insert(BodyPosition(seat));
    harness.run_until("the engine to be on its mount", |h| {
        engine(h, None).is_some_and(|(_, at, _)| at.distance(seat) < 0.02)
    });
    harness.server.world_mut().entity_mut(entity).insert(back);
    harness.run_until("the train to run", |h| {
        place_of(h, None, car).is_some_and(|now| now.speed.abs() > 2.5)
    });
}

#[test]
fn a_train_runs_over_a_zombie_and_stops_dead_at_the_end_of_the_track_as_everyone_is_told() {
    use sukid_shared::npc::NpcKind;
    let mut map = line();
    map.creatures.push(sukid_shared::map::Creature {
        kind: NpcKind::Zombie,
        pose: Pose::at(Vec3::new(40.0, 0.0, 0.0)),
    });
    map.props = vec![Placement::new(
        PropKind::Crate,
        Vec3::new(12.0, 0.8, 0.0),
        0.0,
    )];
    let mut harness = Harness::with_map(map);
    let (a, _) = harness.join();
    let car = Car { train: 0, index: 0 };
    harness.run_until("A to see the train, the engine and the zombie", |h| {
        place_of(h, Some(a), car).is_some()
            && engine(h, Some(a)).is_some()
            && h.creatures(Some(a), NpcKind::Zombie).len() == 1
    });
    back_up(&mut harness, car);
    let now = place_of(&mut harness, None, car).unwrap().position;
    let (zombie, _) = harness.creatures(None, NpcKind::Zombie)[0];
    let track = Vec3::new(now.x - 12.0, now.y, now.z);
    harness
        .server
        .world_mut()
        .get_mut::<Position>(zombie)
        .unwrap()
        .0 = track;
    harness.run_until(
        "A to be told of the zombie run over, and see it dead",
        |h| {
            (h.crashes(a).iter()).any(|crash| crash.position.distance(track) < 2.0)
                && (h.creature::<Life>(Some(a), NpcKind::Zombie))
                    .is_none_or(|life| !life.is_alive())
        },
    );
    // Then a crate, which it throws ahead; then the end, dead.
    let hit = |h: &Harness, x: core::ops::Range<f32>| {
        let mut crashes = h.crashes(a).iter();
        crashes.any(|crash| x.contains(&crash.position.x) && crash.speed > 2.0)
    };
    harness.run_until("A to be told of the crate", |h| hit(h, 5.0..16.0));
    harness.run_until("A to be told the train hit the end", |h| hit(h, -1.0..1.0));
    // Its engine still pulling, it doesn't hit it again.
    let told = harness.crashes(a).len();
    harness.run_for(Duration::from_secs(1));
    assert_eq!(harness.crashes(a).len(), told);
}

#[test]
fn a_running_train_throws_and_hurts_the_player_it_hits() {
    use sukid_shared::protocol::Momentum;
    let mut harness = Harness::with_map(line());
    let (a, peer_a) = harness.join();
    let car = Car { train: 0, index: 0 };
    harness.run_until("A to see the train and the engine", |h| {
        place_of(h, Some(a), car).is_some() && engine(h, Some(a)).is_some()
    });
    back_up(&mut harness, car);
    let now = place_of(&mut harness, None, car).unwrap().position;
    let track = Vec3::new(now.x - 13.0, now.y, now.z);
    harness.teleport(a, peer_a, track);
    harness.run_until("A to be hurt, thrown and told of it", |h| {
        let thrown = h.player::<Momentum>(Some(a), peer_a);
        h.client_health(a, peer_a)
            .is_some_and(|health| health < MAX_HEALTH)
            && thrown.is_some_and(|thrown| thrown.velocity.x < -2.5)
            && h.crashes(a)
                .iter()
                .any(|crash| crash.position.distance(track) < 2.0)
    });
}

/// A player shut in the car standing at the platform, and a zombie of the map's.
fn shut_in_near_a_zombie() -> (Harness, usize, PeerId, Car, Entity) {
    let mut map = line();
    map.creatures.push(sukid_shared::map::Creature {
        kind: NpcKind::Zombie,
        pose: Pose::at(Vec3::new(60.0, 0.0, 0.0)),
    });
    let mut harness = Harness::with_map(map);
    let (a, peer_a) = harness.join();
    let car = Car { train: 0, index: 0 };
    harness.run_until("A to see the train", |h| {
        place_of(h, Some(a), car).is_some()
    });
    shut_in(&mut harness, peer_a, car);
    let (zombie, _) = harness.creatures(None, NpcKind::Zombie)[0];
    (harness, a, peer_a, car, zombie)
}

/// Puts a player in the middle of a car.
pub(crate) fn shut_in(harness: &mut Harness, peer: PeerId, car: Car) {
    let place = place_of(harness, None, car).unwrap();
    let aboard = FramePosition {
        car: Some(car),
        feet: Vec3::new(0.0, CarKind::Metro.layout().floor(), 0.0),
    };
    let (player, _) = harness.server_player(peer).unwrap();
    let mut player = harness.server.world_mut().entity_mut(player);
    player.insert((Position(place.to_world(aboard.feet)), aboard));
}

/// Changes a car's doors and windows, on the server.
fn set_doors(harness: &mut Harness, car: Car, change: impl FnOnce(&mut CarDoors)) {
    let world = harness.server.world_mut();
    let mut cars = world.query::<(&Car, &mut CarDoors)>();
    let mut cars = cars.iter_mut(world);
    let (_, mut doors) = cars.find(|(at, _)| **at == car).unwrap();
    change(&mut doors);
}

#[test]
fn a_zombie_climbs_off_the_track_and_in_by_a_broken_window() {
    let (mut harness, a, peer_a, car, zombie) = shut_in_near_a_zombie();
    set_doors(&mut harness, car, |doors| {
        doors.broken = (1 << CarKind::Metro.layout().panes.len()) - 1;
    });
    // A on the platform, past the end of the car, and the zombie down on the track.
    harness.teleport(a, peer_a, Vec3::new(54.0, PLATFORM_HEIGHT + 0.2, 4.5));
    harness.place(zombie, Vec3::new(54.0, 0.0, 0.5));
    let climbs = |h: &mut Harness, heights: core::ops::Range<f32>| {
        let (_, at) = h.creatures(Some(a), NpcKind::Zombie)[0];
        h.creature::<Activity>(Some(a), NpcKind::Zombie) == Some(Activity::Climb)
            && heights.contains(&at.y)
    };
    harness.run_until("A to see it climb onto the platform", |h| {
        climbs(h, 0.1..PLATFORM_HEIGHT - 0.1)
    });
    shut_in(&mut harness, peer_a, car);
    harness.run_until("A to see it climb in", |h| {
        climbs(h, PLATFORM_HEIGHT + 0.1..PLATFORM_HEIGHT + 1.0)
    });
    harness.run_until("it to strike A", |h| {
        h.client_health(a, peer_a)
            .is_some_and(|health| health < MAX_HEALTH)
    });
    let place = place_of(&mut harness, None, car).unwrap();
    let (_, at) = harness.creatures(None, NpcKind::Zombie)[0];
    assert!(place.holds(at + Vec3::Y), "{at}");
}

#[test]
fn a_zombie_beats_on_the_windows_of_the_train_its_prey_is_shut_in() {
    let (mut harness, a, peer_a, car, zombie) = shut_in_near_a_zombie();
    let place = place_of(&mut harness, None, car).unwrap();
    harness.place(zombie, Vec3::new(41.0, PLATFORM_HEIGHT, 3.5));
    let side = sukid_shared::city::tunnel::car::WIDTH / 2.0;
    harness.run_until("A to see the zombie beat on its car", |h| {
        let at = h.creatures(Some(a), NpcKind::Zombie);
        h.creature::<Activity>(Some(a), NpcKind::Zombie) == Some(Activity::Pound)
            && at
                .iter()
                .all(|(_, at)| (side..side + 0.8).contains(&place.to_local(*at).z.abs()))
    });
    harness.run_for(Duration::from_secs(1));
    assert_eq!(harness.client_health(a, peer_a), Some(MAX_HEALTH));

    set_doors(&mut harness, car, |doors| doors.sides = [1.0; 2]);
    harness.run_until("A to see it stop, and come for the doors", |h| {
        h.creature::<Activity>(Some(a), NpcKind::Zombie) == Some(Activity::Walk)
    });
}
