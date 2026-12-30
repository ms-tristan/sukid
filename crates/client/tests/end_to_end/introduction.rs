//! The introduction: new players wake on their cradles, come back at its camps, pull its levers, load the
//! handcar that stands there with what they find, and leave on it, through what bars the line: that is the train of them all
//! from then on. Who joins later wakes in it, and a game saved meanwhile goes on where it was.

use avian3d::prelude::{LinearVelocity, Position as BodyPosition};
use bevy::prelude::*;
use core::time::Duration;
use lightyear::prelude::{LocalTimeline, PeerId, Tick};
use sukid_client::connection::LeaveServer;
use sukid_server::Population;
use sukid_shared::battery::{Power, stands_at};
use sukid_shared::city::tunnel::ModuleKind;
use sukid_shared::city::{Element, Module, ParkedTrain};
use sukid_shared::doors::{Door, DoorSwing};
use sukid_shared::introduction::{
    CAMPS, CHARGER, CRADLES, CROSS, HANDCAR, HOIST, HOIST_LEVER, Hooks, LEVERS, Levers, PUMP, Site,
};
use sukid_shared::life::{Death, DeathCause, Life, RESPAWN_DELAY};
use sukid_shared::map::Map;
use sukid_shared::npc::NpcKind;
use sukid_shared::pack::MapPack;
use sukid_shared::paint::Splat;
use sukid_shared::player;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Actions, FramePosition, PlayerInput, Position, Traversal};
use sukid_shared::train::{self, Car, CarKind, CarPlace};

use crate::battery::{clip, pose, set_power};
use crate::handcar::{aboard, lay, place_of, pumping};
use crate::harness::{Harness, HoldingButtons, folder};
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

/// Where the thing left under the hoist is, as a world knows it.
fn under_the_hoist(harness: &mut Harness, client: Option<usize>) -> (Entity, Vec3) {
    let hoist = site(harness).at(Vec3::X * HOIST).xz();
    let crates = harness.props(client, PropKind::HeavyCrate);
    let mut crates = crates.into_iter();
    crates
        .find(|(_, at)| at.xz().distance(hoist) < 1.0)
        .expect("a crate")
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
fn players_wake_in_the_introduction_and_come_back_at_its_camps() {
    let mut harness = Harness::with_map(line());
    let site = site(&harness);
    let (a, ada) = harness.join_as("Ada");

    // On its cradle; the handcar stands bare on its track, not theirs yet, and the first robot's cross is there.
    let woke = feet(&mut harness, Some(a), ada);
    assert_eq!(woke.car, None);
    let cradle = site.at(CRADLES[0]);
    assert!(woke.feet.distance(cradle) < 0.1, "{woke:?}, not {cradle}");
    harness.run_until("A to see the handcar and the cross", |h| {
        let world = h.world_mut(Some(a));
        let marks = world.query::<&Splat>().iter(world).count();
        marks == CROSS.len() && cars(h, Some(a)).len() == 1
    });
    let (_, place) = cars(&mut harness, Some(a))[0];
    assert_eq!(place.kind, CarKind::Handcar);
    let stands = site.at(Vec3::X * HANDCAR).xz();
    assert!(place.position.xz().distance(stands) < 0.1, "{place:?}");

    // A robot like any other, it goes on its battery already.
    let power = |h: &mut Harness| h.player::<Power>(Some(a), ada).unwrap().0;
    harness.run_until("A to see its battery drain", |h| {
        (0.9..1.0).contains(&power(h))
    });

    // It comes back in an old charger, then at the last camp it came to, its battery full: nothing charges there.
    set_power(&mut harness, ada, 0.1);
    harness.run_until("A to see its battery low", |h| power(h) <= 0.1);
    let back = dies_and_comes_back(&mut harness, a, ada);
    let in_one = |cradle: &Vec3| back.distance(site.at(*cradle)) < 0.5;
    assert!(CRADLES.iter().any(in_one), "{back}");
    harness.run_until("A to see its battery full again", |h| power(h) > 0.9);
    harness.teleport(a, ada, site.at(CAMPS[1]));
    harness.run_for(Duration::from_millis(100));
    harness.teleport(a, ada, site.at(CAMPS[0] + Vec3::X * 6.0));
    let back = dies_and_comes_back(&mut harness, a, ada);
    assert!(back.distance(site.at(CAMPS[1])) < 0.5, "{back}");

    // The first lever opens the way up.
    let inside = LEVERS[0].0 + Vec3::new(1.4, 0.0, 1.1);
    pulls(&mut harness, a, ada, 0, inside);
    harness.run_until("the way up to open", |h| swing(h, a, 0) > 1.0);
}

#[test]
fn the_hoist_lifts_what_is_under_it_and_sets_it_down_on_nobody() {
    let mut harness = Harness::with_map(line());
    let site = site(&harness);
    let (a, ada) = harness.join_as("Ada");
    let (b, bob) = harness.join_as("Bob");
    let up = |h: &mut Harness, client: usize| under_the_hoist(h, Some(client)).1.y;
    let at_the_lever = LEVERS[HOIST_LEVER].0 + Vec3::new(-0.6, 0.0, 1.0);
    let lies = under_the_hoist(&mut harness, None).1.y;
    pulls(&mut harness, a, ada, HOIST_LEVER, at_the_lever);
    harness.run_until_within(Duration::from_secs(16), "both to see it lifted", |h| {
        [a, b].into_iter().all(|client| up(h, client) > lies + 2.8)
    });

    // Pulled back, it waits for B to be out from under it.
    harness.teleport(b, bob, site.at(Vec3::X * HOIST));
    let input = {
        let handle = site.at(LEVERS[HOIST_LEVER].0 + Vec3::Y * 0.6);
        harness.aiming_at(a, ada, handle)
    };
    harness.press(a, input, Actions::PICK_UP);
    harness.run_for(Duration::from_secs(1));
    assert!(up(&mut harness, a) > lies + 2.8);
    harness.teleport(b, bob, site.at(CAMPS[2]));
    harness.run_until_within(Duration::from_secs(14), "it to land", |h| {
        up(h, a) < lies + 0.05
    });
    harness.run_until("A to hear it land", |h| !h.crashes(a).is_empty());
    let life = harness.player::<Life>(None, bob);
    assert_eq!(life, Some(Life::Alive));

    // Nothing left there, the hooks go down and up again, and the lever springs back.
    let (left, _) = under_the_hoist(&mut harness, None);
    lay(&mut harness, left, site.at(Vec3::new(72.0, 0.6, -5.0)));
    harness.press(a, input, Actions::PICK_UP);
    let hooks = |h: &mut Harness| {
        let world = h.world_mut(Some(a));
        let mut hoist = world.query::<(&Hooks, &Levers)>();
        let (hooks, levers) = hoist.single(world).unwrap();
        (hooks.at.y, levers.is_pulled(HOIST_LEVER))
    };
    harness.run_until("the hooks to come down", |h| hooks(h).0 < 3.0);
    harness.run_until_within(Duration::from_secs(12), "them to be up again", |h| {
        hooks(h) == (Hooks::default().at.y, false)
    });
}

#[test]
fn the_hoist_lifts_a_handcar_with_who_stands_on_it() {
    let mut map = line();
    let site = Site::of(&map).unwrap();
    let under = site.at(Vec3::X * HOIST);
    map.elements.push(Element::Train(ParkedTrain {
        at: under.xz(),
        height: under.y,
        cars: 1,
        kind: CarKind::Handcar,
        dead: false,
    }));
    let mut harness = Harness::with_map(map);
    let (a, ada) = harness.join_as("Ada");
    let (b, bob) = harness.join_as("Bob");
    let (left, _) = under_the_hoist(&mut harness, None);
    lay(&mut harness, left, site.at(Vec3::new(72.0, 0.6, -5.0)));
    let all = cars(&mut harness, None);
    let there = |(_, place): &&(Car, CarPlace)| place.position.distance(under) < 1.0;
    let &(car, place) = all.iter().find(there).expect("a handcar");
    let deck = Vec3::new(0.0, place.kind.layout().floor(), 0.9);
    aboard(&mut harness, bob, car, deck);
    let at_the_lever = LEVERS[HOIST_LEVER].0 + Vec3::new(-0.6, 0.0, 1.0);
    pulls(&mut harness, a, ada, HOIST_LEVER, at_the_lever);
    harness.run_until_within(Duration::from_secs(16), "B to see itself go up", |h| {
        let feet = h.player::<Position>(Some(b), bob).unwrap().0;
        place_of(h, Some(b), car).position.y > place.position.y + 2.0 && feet.y > under.y + 2.8
    });
    let input = harness.aiming_at(a, ada, site.at(LEVERS[HOIST_LEVER].0 + Vec3::Y * 0.6));
    harness.press(a, input, Actions::PICK_UP);
    harness.run_until_within(Duration::from_secs(14), "it to be on its rails", |h| {
        place_of(h, Some(b), car).position.distance(place.position) < 0.01
    });
    assert_eq!(feet(&mut harness, None, bob).car, Some(car));
}

#[test]
fn players_leave_the_introduction_on_its_handcar_which_is_their_train_from_then_on() {
    let folder = folder("introduction");
    let mut harness = Harness::with_save(line(), &folder);
    let site = site(&harness);
    let (a, ada) = harness.join_as("Ada");
    let (b, bob) = harness.join_as("Bob");
    // Who leaves before they have a train is back where it was.
    let (eve, peer) = harness.join_as("Eve");
    let left = feet(&mut harness, None, peer).feet;
    harness.clients[eve].world_mut().trigger(LeaveServer);
    harness.run_until("Eve to go", |h| h.server_player(peer).is_none());
    let (eve, peer) = harness.join_as("Eve");
    let back = feet(&mut harness, Some(eve), peer);
    assert!(back.car.is_none() && back.feet.distance(left) < 0.1);
    harness.clients[eve].world_mut().trigger(LeaveServer);
    let [(car, place)] = cars(&mut harness, None)[..] else {
        panic!("not one car");
    };
    assert_eq!(place.kind, CarKind::Handcar);

    // The depot's charger is empty: the battery let go of against its back, whoever dies comes back in it.
    let chargers = harness.props(None, PropKind::Charger);
    let (charger, at) = chargers[0];
    assert!(at.distance(site.at(CHARGER)) < 0.1, "{at}");
    let battery = harness.props(None, PropKind::Battery);
    let near = |(_, at): &&(Entity, Vec3)| site.contains(*at);
    let battery = battery.iter().find(near).expect("a battery").0;
    clip(&mut harness, (a, ada), battery, charger);
    let back = dies_and_comes_back(&mut harness, b, bob);
    let stands = stands_at(pose(&harness, charger)).unwrap();
    assert!(back.distance(stands) < 0.3, "{back}, not {stands}");
    harness.run_until("B to see itself in its harness", |h| {
        matches!(h.player(Some(b), bob), Some(Traversal::Undocking(_)))
    });

    // On the handcar, it charges who stands against it.
    let on = |kind| place.to_world(train::seat(CarKind::Handcar, kind).unwrap());
    lay(&mut harness, charger, on(PropKind::Charger));
    harness.run_for(Duration::from_millis(300));
    set_power(&mut harness, ada, 0.3);
    let stands = stands_at(pose(&harness, charger)).unwrap();
    aboard(&mut harness, ada, car, place.to_local(stands));
    harness.run_until("A to charge aboard", |h| {
        h.player::<Power>(Some(a), ada).unwrap().0 > 0.4
    });

    // The pump on it, A drives it out through the barricade, by hand.
    let (pump, _) = harness.props(None, PropKind::Pump)[0];
    lay(&mut harness, pump, on(PropKind::Pump));
    let out = (place.rotation() * Vec3::X)
        .dot(site.along(Vec3::NEG_X))
        .signum();
    harness.run_for(Duration::from_millis(200));
    pumping(&mut harness, (a, ada), car, out);
    // B helps it on its way, and stays behind.
    pumping(&mut harness, (b, bob), car, -out);
    harness.run_until_within(Duration::from_secs(40), "it to come near", |h| {
        cars(h, None)[0].1.position.distance(site.at(Vec3::ZERO)) < 30.0
    });
    harness.send(b, PlayerInput::default());
    harness.teleport(b, bob, site.at(CAMPS[2]));
    harness.run_until_within(Duration::from_secs(40), "the train to leave", |h| {
        cars(h, Some(a))
            .iter()
            .any(|(other, at)| *other == car && !site.contains(at.position))
    });
    assert_eq!(feet(&mut harness, None, ada).car, Some(car));
    harness.send(a, PlayerInput::default());

    // It is the train of them all: B, still in the introduction, comes back in it once dead.
    harness.run_until_within(Duration::from_secs(20), "it to stand", |h| {
        cars(h, None)[0].1.speed == 0.0
    });
    let fits = |h: &mut Harness, client, peer| {
        assert_eq!(cars(h, Some(client)).len(), 1);
        // Standing by a platform, it has them beside its charger, on the platform.
        let charger = h.props(None, PropKind::Charger)[0].1;
        let feet = h.server_player(peer).unwrap().1;
        assert!(feet.xz().distance(charger.xz()) < 1.3, "{feet}, {charger}");
    };
    assert_eq!(feet(&mut harness, None, bob).car, None);
    dies_and_comes_back(&mut harness, b, bob);
    fits(&mut harness, b, bob);

    // Who joins from now on wakes in it.
    let (c, cleo) = harness.join_as("Cleo");
    fits(&mut harness, c, cleo);

    // The server stops, and goes on with the game later: A is still in the train, its pump on it, and nobody
    // wakes here again.
    harness.server.world_mut().write_message(AppExit::Success);
    harness.server.update();
    drop(harness);
    let mut harness = Harness::with_save(line(), &folder);
    let (a, ada) = harness.join_as("Ada");
    fits(&mut harness, a, ada);
    harness.run_until("A to find the pump", |h| {
        let (_, place) = cars(h, Some(a))[0];
        let pumps = h.props(Some(a), PropKind::Pump);
        !site.contains(place.position)
            && (pumps.iter())
                .any(|(_, at)| train::is_seated(place.kind, PropKind::Pump, place.to_local(*at)))
    });
    let (d, dan) = harness.join_as("Dan");
    fits(&mut harness, d, dan);
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_game_saved_before_the_handcar_stood_ready_finds_it_there() {
    let folder = folder("unmade");
    // Another crew's, out on the line, isn't theirs.
    let mut map = line();
    map.elements.push(Element::Train(ParkedTrain {
        at: Vec2::new(120.0, 0.0),
        height: 0.0,
        cars: 1,
        kind: CarKind::Handcar,
        dead: true,
    }));
    let mut harness = Harness::with_save(map.clone(), &folder);
    harness.run_for(Duration::from_millis(300));
    harness.server.world_mut().write_message(AppExit::Success);
    harness.server.update();
    drop(harness);

    // As it was written then: no handcar there, and what to make one with.
    let file = folder.join("world.ron");
    let text = std::fs::read_to_string(&file).unwrap();
    let from = text.find("(trains:[(id:1,").expect("the introduction's");
    let to = from + text[from..].find("hung:0.0)").unwrap() + "hung:0.0)".len();
    let text = [text[..from].trim_end_matches(','), &text[to..]].concat();
    assert!(text.contains("kind:HeavyCrate"));
    std::fs::write(&file, text.replace("kind:HeavyCrate", "kind:Pallet")).unwrap();

    let mut harness = Harness::with_save(map, &folder);
    harness.run_for(Duration::from_millis(300));
    let there = site(&harness).at(Vec3::X * HANDCAR).xz();
    let all = cars(&mut harness, None);
    let ready = |(_, place): &&(Car, CarPlace)| place.position.xz().distance(there) < 0.1;
    assert_eq!((all.len(), all.iter().filter(ready).count()), (2, 1));
    assert!(harness.props(None, PropKind::Pallet).is_empty());
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_new_player_leaves_its_charger_and_what_lies_there_stays_put() {
    let mut harness = Harness::with_map(line());
    let site = site(&harness);
    let (a, peer) = harness.join_waking();
    harness.run_until("A to get up", |h| {
        matches!(h.player(Some(a), peer), Some(Traversal::Undocking(_)))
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
fn a_player_alone_hauls_the_pump_back_up_from_the_track() {
    let mut harness = Harness::with_map(line());
    let site = site(&harness);
    let (a, peer) = harness.join();
    let pumps = harness.props(None, PropKind::Pump);
    let mut pumps = pumps.into_iter();
    let (pump, _) = pumps.find(|(_, at)| site.contains(*at)).unwrap();
    // At the foot of the platform's ramp, where whoever dragged it off brings it back.
    let fallen = site.at(Vec3::new(56.0, 0.56, -2.6));
    let world = harness.server.world_mut();
    let still = (BodyPosition(fallen), Position(fallen), LinearVelocity::ZERO);
    world.entity_mut(pump).insert(still);
    harness.teleport(a, peer, site.at(Vec3::new(53.7, 0.1, -2.6)));
    let input = harness.aiming_at(a, peer, fallen);
    harness.press(a, input, Actions::NONE);
    let up = site.along(Vec3::NEG_X);
    harness.send(a, input.holding(Actions::USE));
    harness.run_until("A to hold the pump", |h| h.holder(pump) == Some(peer));
    harness.run_until_within(Duration::from_secs(30), "the pump to be up", |h| {
        let at = h.server_prop(pump);
        let (_, feet) = h.server_player(peer).unwrap();
        assert_eq!(h.holder(pump), Some(peer), "it slipped at {at}");
        // Walking backwards, no faster than it follows.
        let pace = if feet.distance(at) > 3.0 { 0.05 } else { 0.4 };
        let aim = h.aiming_at(a, peer, at).aim();
        let walk = Vec2::new(up.x, up.z) * pace;
        h.send(a, PlayerInput::new(walk, Actions::USE).with_aim(aim));
        h.run_for(Duration::from_millis(30));
        at.y > site.at(PUMP).y - 0.1
    });
}

#[test]
fn the_handcars_first_roll_lets_out_whoever_was_shut_in() {
    let npcs = Population::none().with(NpcKind::Zombie, 1);
    let mut harness = Harness::with(None, npcs, MapPack::of(line()));
    let site = site(&harness);
    let (a, ada) = harness.join();
    let inside = |h: &mut Harness, client| {
        let zombies = h.creatures(client, NpcKind::Zombie);
        zombies.iter().filter(|(_, at)| site.contains(*at)).count()
    };
    harness.run_for(Duration::from_millis(500));
    assert_eq!(
        (inside(&mut harness, None), swing(&mut harness, a, 1)),
        (0, 0.0)
    );
    let (car, place) = cars(&mut harness, None)[0];
    let (pump, _) = harness.props(None, PropKind::Pump)[0];
    let seat = train::seat(place.kind, PropKind::Pump).unwrap();
    lay(&mut harness, pump, place.to_world(seat));
    harness.run_for(Duration::from_millis(200));
    pumping(&mut harness, (a, ada), car, 1.0);
    // One, and one more for each player.
    harness.run_until_within(Duration::from_secs(16), "two of them to come out", |h| {
        swing(h, a, 1) > 0.5 && inside(h, None) == 2 && inside(h, Some(a)) == 2
    });
    // Only once.
    harness.run_for(Duration::from_secs(1));
    assert_eq!(inside(&mut harness, None), 2);
}
