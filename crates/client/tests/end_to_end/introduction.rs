//! The introduction: new players wake on their cradles, come back at its camps, pull its levers,
//! and leave it with the car they found there, through what bars the line. Another car hangs there
//! then for the others, and who comes once they all left finds it as they did; who walks out gets a
//! train. Who played before wakes in its own.

use avian3d::prelude::{LinearVelocity, Position as BodyPosition};
use bevy::prelude::*;
use core::time::Duration;
use lightyear::prelude::{LocalTimeline, PeerId, Tick};
use sukid_client::connection::LeaveServer;
use sukid_server::Population;
use sukid_shared::arena::Arena;
use sukid_shared::city::tunnel::ModuleKind;
use sukid_shared::city::{Element, Module};
use sukid_shared::doors::{Door, DoorSwing};
use sukid_shared::glass::BrokenPanes;
use sukid_shared::introduction::{
    CAMPS, CAR, CRADLES, CROSS, ENGINE, FIRST_ROBOT, HUNG, LEVERS, Levers, Site,
};
use sukid_shared::life::{Death, DeathCause, Life, RESPAWN_DELAY};
use sukid_shared::map::Map;
use sukid_shared::npc::NpcKind;
use sukid_shared::pack::MapPack;
use sukid_shared::paint::Splat;
use sukid_shared::player;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Actions, FramePosition, PlayerInput, Position, Traversal};
use sukid_shared::train::{self, Car, CarPlace, Lever};

use crate::harness::{Harness, HoldingButtons};
use crate::train::long_line;

/// The long line, its station's near end led to by the introduction.
pub(crate) fn line() -> Map {
    let mut map = long_line();
    let station = map.elements.iter().find_map(|element| match element {
        Element::Module(module) => Some(*module),
        _ => None,
    });
    let entry = station.unwrap().portals()[0];
    let introduction = Module::joined_to(ModuleKind::Introduction, entry);
    map.elements.push(Element::Module(introduction));
    map
}

pub(crate) fn site(harness: &Harness) -> Site {
    harness.arena().introduction().expect("an introduction")
}

fn feet(harness: &mut Harness, client: Option<usize>, peer: PeerId) -> FramePosition {
    harness.player::<FramePosition>(client, peer).unwrap()
}

/// The cars a world knows, by how far along `x`.
fn cars(harness: &mut Harness, client: Option<usize>) -> Vec<(Car, CarPlace)> {
    let world = harness.world_mut(client);
    let mut query = world.query::<(&Car, &CarPlace)>();
    let mut cars: Vec<_> = query.iter(world).map(|(car, at)| (*car, *at)).collect();
    cars.sort_by(|(_, a), (_, b)| a.position.x.total_cmp(&b.position.x));
    cars
}

/// How high over the track the only car a world knows is.
fn height(harness: &mut Harness, client: Option<usize>) -> f32 {
    let [(_, place)] = cars(harness, client)[..] else {
        panic!("not one car");
    };
    place.position.y - sukid_shared::city::tunnel::RAIL_TOP
}

/// How high over its track the car under the introduction's hoist is, if there is one.
fn hoisted(harness: &mut Harness, client: Option<usize>) -> Option<f32> {
    let under = site(harness).at(Vec3::new(CAR, sukid_shared::city::tunnel::RAIL_TOP, 0.0));
    let cars = cars(harness, client).into_iter();
    let mut over = cars.map(|(_, place)| place.position - under);
    over.find(|over| over.xz().length() < 1.0)
        .map(|over| over.y)
}

/// Pulls the introduction's hoist's lever, whoever is there.
fn pull_hoist(harness: &mut Harness) {
    let world = harness.server.world_mut();
    let mut levers = world.query::<&mut Levers>();
    levers.single_mut(world).unwrap().pull(1);
}

/// How open the `index`th of the introduction's doors is, as a client sees it.
fn swing(harness: &mut Harness, client: usize, index: usize) -> f32 {
    let door = site(harness).door(harness.arena(), index).unwrap();
    let world = harness.world_mut(Some(client));
    let mut doors = world.query::<(&Door, &DoorSwing)>();
    let mut doors = doors.iter(world);
    let swing = doors.find(|(other, _)| usize::from(other.0) == door);
    swing.map_or(0.0, |(_, swing)| swing.0.abs())
}

/// Kills `peer`, alone in the world, and waits for it to come back.
fn dies_and_comes_back(harness: &mut Harness, client: usize, peer: PeerId) -> Vec3 {
    let (entity, _) = harness.server_player(peer).unwrap();
    // Dead for as long as it waits: a server that just started counts no tick before its first.
    harness.run_until("the server to be old enough", |h| {
        h.server.world().resource::<LocalTimeline>().tick() > Tick(RESPAWN_DELAY)
    });
    let tick = harness.server.world().resource::<LocalTimeline>().tick();
    let dead = Life::Dead(Death {
        cause: DeathCause::Fall,
        tick: tick - RESPAWN_DELAY,
        corpse: 0,
    });
    harness.server.world_mut().entity_mut(entity).insert(dead);
    harness.run_until("the player to see itself dead", |h| {
        h.player::<Life>(Some(client), peer)
            .is_some_and(|life| !life.is_alive())
    });
    harness.press(client, PlayerInput::default(), Actions::JUMP);
    harness.run_until("the player to come back", |h| {
        h.player::<Life>(None, peer) == Some(Life::Alive)
    });
    harness.server_player(peer).unwrap().1
}

/// Has `peer` pull the `index`th lever, from `from` in the introduction.
fn pulls(harness: &mut Harness, client: usize, peer: PeerId, index: usize, from: Vec3) {
    let site = site(harness);
    harness.teleport(client, peer, site.at(from));
    let handle = site.at(LEVERS[index].0 + Vec3::Y * 0.6);
    let input = harness.aiming_at(client, peer, handle);
    harness.press(client, input, Actions::PICK_UP);
    harness.run_until("the lever to be pulled, for its player too", |h| {
        [None, Some(client)].into_iter().all(|world| {
            let world = h.world_mut(world);
            let mut levers = world.query::<&Levers>();
            levers.single(world).is_ok_and(|l| l.is_pulled(index))
        })
    });
}

#[test]
fn players_wake_in_the_introduction_come_back_at_its_camps_and_set_its_car_down() {
    let mut harness = Harness::with_map(line());
    let site = site(&harness);
    let (a, ada) = harness.join_as("Ada");

    // On its cradle, without a train; the car hangs, and the first robot's cross is there.
    let woke = feet(&mut harness, Some(a), ada);
    assert_eq!(woke.car, None);
    let cradle = site.at(CRADLES[0]);
    assert!(woke.feet.distance(cradle) < 0.1, "{woke:?}, not {cradle}");
    harness.run_until("A to see the car hang and the cross", |h| {
        let world = h.world_mut(Some(a));
        let marks = world.query::<&Splat>().iter(world).count();
        marks == CROSS.len() && cars(h, Some(a)).len() == 1
    });
    assert!((height(&mut harness, Some(a)) - HUNG).abs() < 0.01);

    // It comes back where it was, then at the last camp it came to.
    let back = dies_and_comes_back(&mut harness, a, ada);
    assert!(back.distance(cradle) < 0.5, "{back}");
    harness.teleport(a, ada, site.at(CAMPS[1]));
    harness.run_for(Duration::from_millis(100));
    harness.teleport(a, ada, site.at(CAMPS[0] + Vec3::X * 6.0));
    let back = dies_and_comes_back(&mut harness, a, ada);
    assert!(back.distance(site.at(CAMPS[1])) < 0.5, "{back}");

    // The first lever opens the way up.
    let mut inside = LEVERS[0].0 + Vec3::new(1.4, 0.0, 1.1);
    pulls(&mut harness, a, ada, 0, inside);
    harness.run_until("the way up to open", |h| swing(h, a, 0) > 1.0);

    // The second sets the car down, not on B, who wakes there too and stands under it.
    let (b, bob) = harness.join_as("Bob");
    let cradle = site.at(CRADLES[1]);
    assert!(feet(&mut harness, Some(b), bob).feet.distance(cradle) < 0.1);
    harness.teleport(b, bob, site.at(Vec3::new(CAR, 0.0, 0.0)));
    inside = LEVERS[1].0 + Vec3::new(-0.6, 0.0, 1.0);
    pulls(&mut harness, a, ada, 1, inside);
    harness.run_for(Duration::from_secs(1));
    assert!((height(&mut harness, None) - HUNG).abs() < 0.01);
    assert_eq!(swing(&mut harness, a, 1), 0.0);
    harness.teleport(b, bob, site.at(CAMPS[2]));
    harness.run_until_within(Duration::from_secs(12), "the car to land", |h| {
        height(h, Some(a)).abs() < 0.001 && height(h, Some(b)).abs() < 0.001
    });
    harness.run_until("the door to come down", |h| swing(h, a, 1) > 0.5);
    assert!(!harness.crashes(a).is_empty(), "it lands in silence");
}

#[test]
fn the_introduction_has_a_train_for_each_player_and_is_whole_again_for_newcomers() {
    let folder = std::env::temp_dir().join(format!("sukid-introduction-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let mut harness = Harness::with_saves(line(), folder.clone());
    let site = site(&harness);
    let (a, ada) = harness.join_as("Ada");
    let (b, bob) = harness.join_as("Bob");
    // Who leaves before it has a train isn't saved: it wakes there again.
    let (eve, peer) = harness.join_as("Eve");
    harness.clients[eve].world_mut().trigger(LeaveServer);
    harness.run_until("Eve to go", |h| h.server_player(peer).is_none());
    let (eve, peer) = harness.join_as("Eve");
    let woke = feet(&mut harness, Some(eve), peer);
    assert!(woke.car.is_none() && site.contains(woke.feet), "{woke:?}");
    harness.clients[eve].world_mut().trigger(LeaveServer);
    pull_hoist(&mut harness);
    harness.run_until_within(Duration::from_secs(12), "the car to land", |h| {
        height(h, Some(a)).abs() < 0.001
    });

    // The engine on its mount, A aboard, it drives out through the barricade.
    let [(car, place)] = cars(&mut harness, None)[..] else {
        panic!("not one car");
    };
    let engine = |h: &mut Harness| {
        let engines = h.props(None, PropKind::Engine);
        let mut engines = engines.into_iter();
        engines.find(|(_, at)| site.contains(*at) || cars(h, None)[0].1.holds(*at))
    };
    let (engine, _) = engine(&mut harness).expect("an engine");
    let out = (place.rotation() * Vec3::X).dot(site.along(Vec3::NEG_X));
    let seat = place.to_world(train::seat(PropKind::Engine).unwrap());
    let (entity, _) = harness.server_player(ada).unwrap();
    let floor = Vec3::new(2.0, train::layout().floor(), 0.0);
    let world = harness.server.world_mut();
    world.entity_mut(entity).insert((
        Position(place.to_world(floor)),
        FramePosition {
            car: Some(car),
            feet: floor,
        },
    ));
    world.entity_mut(engine).insert((
        BodyPosition(seat),
        Position(seat),
        LinearVelocity::ZERO,
        Lever(2 * out.signum() as i8),
    ));
    // Through the barricade at its first notch, as whoever moves its lever once does.
    harness.run_until_within(Duration::from_secs(30), "it to come near", |h| {
        cars(h, None)[0].1.position.distance(site.at(Vec3::ZERO)) < 32.0
    });
    let slow = Lever(out.signum() as i8);
    harness.server.world_mut().entity_mut(engine).insert(slow);
    harness.run_until_within(Duration::from_secs(30), "the train to leave", |h| {
        cars(h, Some(a))
            .iter()
            .any(|(other, at)| *other == car && !site.contains(at.position))
    });
    assert_eq!(feet(&mut harness, None, ada).car, Some(car));
    let world = harness.server.world_mut();
    world.entity_mut(engine).insert(Lever::default());

    // It is A's own; B, still in there, finds another as A did, its lever up, an engine by it.
    harness.run_until("another car to hang for B, the lair shut", |h| {
        hoisted(h, Some(b)).is_some_and(|height| (height - HUNG).abs() < 0.01)
            && swing(h, b, 1) < 0.01
    });
    let engines = harness.props(None, PropKind::Engine).into_iter();
    let lies = engines.filter(|(_, at)| at.distance(site.at(ENGINE)) < 1.0);
    assert_eq!(lies.count(), 1);
    assert_eq!(feet(&mut harness, None, bob).car, None);
    pull_hoist(&mut harness);
    harness.run_until_within(Duration::from_secs(12), "B's car to land", |h| {
        hoisted(h, Some(b)).is_some_and(|height| height.abs() < 0.001)
    });

    // B breaks a window and walks out without it: a train comes for B, and couples to A's.
    let pane = (harness.arena().panes().iter()).position(|pane| site.contains(pane.center));
    let pane = pane.expect("a pane in the introduction");
    let world = harness.server.world_mut();
    let mut broken = world.query::<&mut BrokenPanes>();
    assert!(broken.single_mut(world).unwrap().break_pane(pane));
    let outside = harness.arena().spawn_points().next().unwrap();
    harness.teleport(b, bob, outside);
    harness.run_until_within(Duration::from_secs(60), "B's train to couple to A's", |h| {
        let mut cars = cars(h, Some(b));
        cars.retain(|(_, place)| !site.contains(place.position));
        let [(_, one), (_, other)] = &cars[..] else {
            return false;
        };
        let apart = one.position.distance(other.position);
        one.speed == 0.0 && (apart - sukid_shared::city::tunnel::car::LENGTH).abs() < 0.5
    });
    assert_eq!(feet(&mut harness, None, bob).car, None);

    // Nobody is in there anymore: a newcomer finds it as it was at first.
    let (c, cleo) = harness.join_as("Cleo");
    let woke = feet(&mut harness, Some(c), cleo);
    assert!(woke.car.is_none() && site.contains(woke.feet), "{woke:?}");
    let bar = site.at(Vec3::new(10.0, 1.0, 0.0));
    harness.run_until("the introduction to be whole again", |h| {
        let crates = h.props(None, PropKind::Crate).into_iter();
        let barred = crates.filter(|(_, at)| at.distance(bar) < 4.0).count() == 12;
        let robot = site.at(FIRST_ROBOT);
        let world = h.server.world_mut();
        let mut lying = world.query::<(&PropKind, &Position)>();
        let lies = (lying.iter(world))
            .any(|(kind, at)| matches!(kind, PropKind::Body(_)) && at.distance(robot) < 2.0);
        assert!(lies, "the first robot's body is gone");
        let whole = !(h.clients[c].world().resource::<Arena>().broken()).is_broken(pane);
        barred && whole && hoisted(h, Some(c)).is_some_and(|height| (height - HUNG).abs() < 0.01)
    });
    let world = harness.world_mut(Some(c));
    let mut levers = world.query::<&Levers>();
    assert_eq!(levers.single(world).unwrap(), &Levers::default());

    // A leaves, saved with its engine: on another server, it wakes in its train, not here again.
    harness.clients[a].world_mut().trigger(LeaveServer);
    harness.run_until("A's train to go", |h| {
        !cars(h, None).iter().any(|(other, _)| *other == car)
    });
    drop(harness);
    let mut harness = Harness::with_saves(line(), folder.clone());
    let (a, ada) = harness.join_as("Ada");
    let frame = feet(&mut harness, Some(a), ada);
    let own = frame.car.expect("A in its own train");
    harness.run_until("A to find its engine", |h| {
        let place = cars(h, Some(a)).into_iter().find(|(car, _)| *car == own);
        let engines = h.props(Some(a), PropKind::Engine);
        place.is_some_and(|(_, place)| {
            (engines.iter()).any(|(_, at)| train::is_seated(PropKind::Engine, place.to_local(*at)))
        })
    });
    // A newcomer has it all to do.
    let (d, dan) = harness.join_as("Dan");
    let woke = feet(&mut harness, Some(d), dan);
    assert!(woke.car.is_none() && site.contains(woke.feet), "{woke:?}");
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_new_player_sleeps_on_its_cradle_then_gets_up_and_what_lies_there_stays_put() {
    let mut harness = Harness::with_map(line());
    let site = site(&harness);
    let (a, peer) = harness.join_asleep();
    harness.run_until("A to get up", |h| {
        matches!(h.player(Some(a), peer), Some(Traversal::Waking(_)))
    });
    harness.run_until_within(Duration::from_secs(10), "A to be up", |h| {
        h.player(Some(a), peer) == Some(Traversal::Free)
    });
    let at = feet(&mut harness, Some(a), peer).feet;
    assert!(at.distance(site.at(CRADLES[0])) < 0.5, "{at}");
    assert!(harness.arena().has_room(at, player::HEIGHT));
    // Every prop rests where it was placed: none falls through a floor, nor bursts out of a wall.
    harness.run_for(Duration::from_secs(3));
    for placed in site.props() {
        let from = placed.pose.position;
        let props = harness.props(None, placed.kind);
        let nearest = props.iter().map(|(_, at)| at.distance(from));
        let moved = nearest.fold(f32::INFINITY, f32::min);
        assert!(
            moved < 0.35,
            "{:?} at {from} moved by {moved} m",
            placed.kind
        );
    }
}

#[test]
fn a_player_alone_hauls_the_engine_back_up_from_the_track() {
    let mut harness = Harness::with_map(line());
    let site = site(&harness);
    let (a, peer) = harness.join();
    let engines = harness.props(None, PropKind::Engine);
    let mut engines = engines.into_iter();
    let (engine, _) = engines.find(|(_, at)| site.contains(*at)).unwrap();
    // At the foot of the platform's ramp, where whoever dragged it off brings it back.
    let fallen = site.at(Vec3::new(56.0, 0.45, -2.6));
    let world = harness.server.world_mut();
    let still = (BodyPosition(fallen), Position(fallen), LinearVelocity::ZERO);
    world.entity_mut(engine).insert(still);
    harness.teleport(a, peer, site.at(Vec3::new(53.7, 0.1, -2.6)));
    let input = harness.aiming_at(a, peer, fallen);
    harness.press(a, input, Actions::NONE);
    let up = site.along(Vec3::NEG_X);
    harness.send(a, input.holding(Actions::USE));
    harness.run_until("A to hold the engine", |h| h.holder(engine) == Some(peer));
    harness.run_until_within(Duration::from_secs(30), "the engine to be up", |h| {
        let at = h.server_prop(engine);
        let (_, feet) = h.server_player(peer).unwrap();
        assert_eq!(h.holder(engine), Some(peer), "it slipped at {at}");
        // Walking backwards, no faster than it follows.
        let pace = if feet.distance(at) > 3.0 { 0.05 } else { 0.4 };
        let aim = h.aiming_at(a, peer, at).aim();
        let walk = Vec2::new(up.x, up.z) * pace;
        h.send(a, PlayerInput::new(walk, Actions::USE).with_aim(aim));
        h.run_for(Duration::from_millis(30));
        at.y > site.at(ENGINE).y - 0.1
    });
}

#[test]
fn the_car_landing_lets_out_whoever_was_shut_in() {
    let npcs = Population::none().with(NpcKind::Zombie, 1);
    let mut harness = Harness::with(None, npcs, MapPack::of(line()));
    let site = site(&harness);
    let (a, _) = harness.join();
    let inside = |h: &mut Harness, client| {
        let zombies = h.creatures(client, NpcKind::Zombie);
        zombies.iter().filter(|(_, at)| site.contains(*at)).count()
    };
    assert_eq!(inside(&mut harness, None), 0);
    let world = harness.server.world_mut();
    let mut levers = world.query::<&mut Levers>();
    levers.single_mut(world).unwrap().pull(1);
    // One, and one more for each player.
    harness.run_until_within(Duration::from_secs(12), "two of them to come out", |h| {
        swing(h, a, 1) > 0.5 && inside(h, None) == 2 && inside(h, Some(a)) == 2
    });
}
