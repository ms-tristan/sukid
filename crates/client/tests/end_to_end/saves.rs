//! Saves: a team finds its game again as it left it, after everyone left and after the server stopped: the
//! train with what is on its mounts and in it, the paint, the doors, who carried what and stood where, and the
//! zombie as near and as hurt as it was. Nothing of it is there twice, and it all stands still while nobody
//! plays. Leaving saves nobody from dying.

use avian3d::prelude::{LinearVelocity, Position as BodyPosition};
use bevy::prelude::*;
use core::time::Duration;
use lightyear::prelude::PeerId;
use sukid_client::connection::{ConnectionStatus, LeaveServer};
use sukid_shared::battery::{Charge, Power};
use sukid_shared::city::tunnel::PLATFORM_HEIGHT;
use sukid_shared::decorations::DecorationKind;
use sukid_shared::doors::{Door, DoorSwing};
use sukid_shared::inventory::Inventory;
use sukid_shared::items::ItemKind;
use sukid_shared::life::Life;
use sukid_shared::map::{Creature, Map, Placement};
use sukid_shared::npc::NpcKind;
use sukid_shared::paint::{Paint, Splat};
use sukid_shared::pose::Pose;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Actions, FramePosition, Health, PlayerInput, Position};
use sukid_shared::train::{self, Car, CarKind, CarPlace};
use sukid_shared::uses::SwitchedOff;

use crate::harness::{Harness, folder, slot};
use crate::train::long_line;

const GNOME: PropKind = PropKind::Decoration(DecorationKind::Gnome);
const LAMP: PropKind = PropKind::Decoration(DecorationKind::StandingLamp);
/// Where a zombie is at first, and where it is as they all leave: too far to notice anyone.
const ZOMBIE: Vec3 = Vec3::new(-150.0, 0.0, -10.0);
const CAME: Vec3 = Vec3::new(-120.0, 0.0, 10.0);

/// The long line, a gnome and a lamp on its platform, and a zombie far from it.
fn map() -> Map {
    let mut map = long_line();
    let at = Vec3::new(30.0, PLATFORM_HEIGHT + 0.25, 4.0);
    map.props.push(Placement::new(GNOME, at, 0.0));
    let at = at + Vec3::new(2.0, 0.6, 0.0);
    map.props.push(Placement::new(LAMP, at, 0.0));
    map.creatures.push(Creature {
        kind: NpcKind::Zombie,
        pose: Pose::at(ZOMBIE),
    });
    map
}

/// The only car a world knows, and its place.
fn car(h: &mut Harness, client: Option<usize>) -> Option<(Entity, CarPlace)> {
    let world = h.world_mut(client);
    let mut cars = world.query_filtered::<(Entity, &CarPlace), With<Car>>();
    cars.single(world).ok().map(|(car, place)| (car, *place))
}

/// The paint on an entity, as a world sees it.
fn paint_on(h: &mut Harness, client: Option<usize>, on: Entity) -> Vec<(Vec3, Paint)> {
    let world = h.world_mut(client);
    let mut splats = world.query::<&Splat>();
    splats
        .iter(world)
        .filter(|splat| splat.on == on)
        .map(|splat| (splat.at, splat.paint))
        .collect()
}

/// Whether a door of the map stands open, as a world sees it.
fn is_a_door_open(h: &mut Harness, client: Option<usize>) -> bool {
    let world = h.world_mut(client);
    let mut doors = world.query_filtered::<&DoorSwing, With<Door>>();
    doors.iter(world).any(|swing| swing.0.abs() > 1.0)
}

/// Waits for a client to see the game they left: one engine and no other, on its mount, one horn on its
/// bracket, one painted gnome at `gnome`, a lamp switched off, all in the train, its battery as far gone, the
/// station's where it was, the paint on the train, a door open, and one zombie, hurt.
fn finds_the_game(h: &mut Harness, client: usize, gnome: Vec3) {
    h.run_until("the player to find the game as it was left", |h| {
        let world = Some(client);
        let Some((car, place)) = car(h, world) else {
            return false;
        };
        let all = [PropKind::Engine, PropKind::Horn, GNOME, LAMP].map(|kind| h.props(world, kind));
        let [[engine], [horn], [painted], [lamp]] = all.each_ref().map(Vec::as_slice) else {
            return false;
        };
        let is_seated = |kind, at| train::is_seated(CarKind::Metro, kind, place.to_local(at));
        let (on, off): (Vec<_>, Vec<_>) = (h.props(world, PropKind::Battery).into_iter())
            .partition(|(_, at)| is_seated(PropKind::Battery, *at));
        let ([battery], [_]) = (&on[..], &off[..]) else {
            return false;
        };
        let charge = h.world_mut(world).get::<Charge>(battery.0).copied();
        let zombies = h.creatures(world, NpcKind::Zombie);
        let hurt = h.creature::<Health>(world, NpcKind::Zombie);
        is_seated(PropKind::Engine, engine.1)
            && is_seated(PropKind::Horn, horn.1)
            && charge.is_some_and(|charge| (0.35..=0.4).contains(&charge.0))
            && place.to_local(painted.1).distance(gnome) < 0.05
            && h.world_mut(world).get::<SwitchedOff>(lamp.0).is_some()
            && paint_on(h, world, painted.0) == [(Vec3::Y * 0.2, Paint::Blue)]
            && paint_on(h, world, car) == [(Vec3::new(1.0, 2.0, 1.4), Paint::Red)]
            && is_a_door_open(h, world)
            && zombies.len() == 1
            && hurt.is_some_and(|health| health.current() == 40.0)
    });
}

/// Where a client's own player is, and what it holds.
fn stands(h: &mut Harness, client: usize) -> (FramePosition, Option<ItemKind>) {
    let peer = h.peer_id(client).unwrap();
    let at = h.player::<FramePosition>(Some(client), peer).unwrap();
    (at, h.held_item(Some(client), peer))
}

/// Has a client leave, and waits for the server to see it gone.
fn leaves(h: &mut Harness, client: usize, peer: PeerId) {
    h.clients[client].world_mut().trigger(LeaveServer);
    h.run_until("the player to leave", |h| h.server_player(peer).is_none());
}

#[test]
fn a_team_finds_its_game_as_it_left_it() {
    let folder = folder("saves");
    let mut harness = Harness::with_save(map(), &folder);
    let (a, ada) = harness.join_as("Ada");
    let (b, bob) = harness.join_as("Bob");

    // The station's engine on its mount, its gnome on the floor, both painted, a bat in A's hand.
    let (train, place) = car(&mut harness, None).unwrap();
    let floor = Vec3::new(4.0, CarKind::Metro.layout().floor() + 0.25, 0.3);
    for (kind, at) in [
        (
            PropKind::Engine,
            train::seat(CarKind::Metro, PropKind::Engine).unwrap(),
        ),
        (
            PropKind::Horn,
            train::seat(CarKind::Metro, PropKind::Horn).unwrap(),
        ),
        (GNOME, floor),
        (LAMP, floor + Vec3::new(1.5, 0.55, 0.0)),
    ] {
        let (prop, _) = harness.props(None, kind)[0];
        let world = harness.server.world_mut();
        world.entity_mut(prop).insert((
            BodyPosition(place.to_world(at)),
            Position(place.to_world(at)),
            LinearVelocity::ZERO,
        ));
    }
    let batteries = harness.props(None, PropKind::Battery);
    let mut on_mounts = (batteries.iter())
        .filter(|(_, at)| train::is_seated(CarKind::Metro, PropKind::Battery, place.to_local(*at)));
    let (battery, _) = *on_mounts.next().expect("the train's battery");
    let (lamp, _) = harness.props(None, LAMP)[0];
    let world = harness.server.world_mut();
    world.entity_mut(battery).insert(Charge(0.4));
    world.entity_mut(lamp).insert(SwitchedOff);
    let (gnome, _) = harness.props(None, GNOME)[0];
    for (on, at, paint) in [
        (train, Vec3::new(1.0, 2.0, 1.4), Paint::Red),
        (gnome, Vec3::Y * 0.2, Paint::Blue),
    ] {
        harness.server.world_mut().spawn((
            Splat {
                on,
                at,
                direction: Vec3::Z,
                paint,
            },
            lightyear::prelude::Replicate::to_clients(lightyear::prelude::NetworkTarget::All),
        ));
    }
    let mut inventory = Inventory::default();
    inventory.insert(ItemKind::Bat, slot(0));
    harness.equip(a, ada, inventory);
    // The zombie hurt, and nearer than it was at first.
    let (zombie, _) = harness.creatures(None, NpcKind::Zombie)[0];
    harness.place(zombie, CAME);
    let world = harness.server.world_mut();
    world.entity_mut(zombie).insert(Health::new(40.0));
    // B opens a door of the platform, and stands there.
    let (leaf, _) = (harness.arena().doors().iter())
        .map(|door| door.leaf(0.0))
        .find(|(leaf, _)| leaf.y > PLATFORM_HEIGHT && leaf.z > 0.0)
        .expect("a room on the platform");
    let before = (leaf - Vec3::Z * 1.4).with_y(PLATFORM_HEIGHT + 0.1);
    harness.teleport(b, bob, before);
    harness.run_for(Duration::from_millis(300));
    let input = harness.aiming_at(b, bob, leaf);
    harness.press(b, input, Actions::PICK_UP);
    finds_the_game(&mut harness, a, floor);
    let (berth, bat) = stands(&mut harness, a);
    assert!(berth.car.is_some() && bat == Some(ItemKind::Bat));

    // B leaves, once the door it opened no longer pushes it, then A: nothing goes on without them.
    harness.run_for(Duration::from_secs(1));
    let (stood, _) = stands(&mut harness, b);
    leaves(&mut harness, b, bob);
    leaves(&mut harness, a, ada);
    let state = |h: &mut Harness| {
        let charge = h.server.world().get::<Charge>(battery).unwrap().0;
        (charge, h.creatures(None, NpcKind::Zombie))
    };
    harness.run_for(Duration::from_millis(200));
    let left = state(&mut harness);
    harness.run_for(Duration::from_millis(2500));
    assert_eq!(state(&mut harness), left);
    assert!(left.1[0].1.distance(ZOMBIE) > 5.0, "{left:?}");

    // A is back where it was, with what it had.
    let (a, _) = harness.join_as("Ada");
    finds_the_game(&mut harness, a, floor);
    let is_back = |h: &mut Harness, client: usize| {
        let (at, held) = stands(h, client);
        at.car == berth.car && at.feet.distance(berth.feet) < 0.05 && held == bat
    };
    assert!(is_back(&mut harness, a));

    // The server stops, and starts again: A joins again by itself, and B finds its place on the platform.
    harness.server.world_mut().write_message(AppExit::Success);
    harness.run_until("A to lose the server", |h| {
        h.status(a) == ConnectionStatus::Rejoining
    });
    let zombie = |h: &mut Harness| h.creatures(None, NpcKind::Zombie)[0].1;
    let was = zombie(&mut harness);
    harness.restart(map(), &folder);
    harness.update();
    let is = zombie(&mut harness);
    assert!(is.distance(was) < 0.1, "{is}, not {was}");
    harness.run_until("A to be in the game again", |h| {
        let peer = h.peer_id(a);
        peer.is_some_and(|peer| h.client_player(a, peer).is_some())
    });
    finds_the_game(&mut harness, a, floor);
    assert!(is_back(&mut harness, a));
    let (b, _) = harness.join_as("Bob");
    let (at, held) = stands(&mut harness, b);
    assert!(at.car.is_none() && held.is_none());
    assert!(at.feet.distance(stood.feet) < 0.05, "{at:?}, not {stood:?}");
    drop(harness);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn who_leaves_dying_comes_back_dead_what_it_carried_on_the_ground() {
    let mut harness = Harness::with_map(long_line());
    harness.join_as("Ada");
    let (b, bob) = harness.join_as("Bob");
    let spot = Vec3::new(40.0, PLATFORM_HEIGHT, 5.0);
    harness.teleport(b, bob, spot);
    let mut inventory = Inventory::default();
    inventory.insert(ItemKind::Bat, slot(0));
    harness.equip(b, bob, inventory);
    let (player, _) = harness.server_player(bob).unwrap();
    let world = harness.server.world_mut();
    world
        .entity_mut(player)
        .insert((Health::new(0.0), Power(0.5)));
    harness.run_until("B to go down", |h| {
        h.player::<Life>(None, bob)
            .is_some_and(|life| life.down().is_some())
    });
    leaves(&mut harness, b, bob);

    let (b, bob) = harness.join_as("Bob");
    let life = harness.player::<Life>(Some(b), bob);
    assert!(matches!(life, Some(Life::Dead(_))), "{life:?}");
    assert_eq!(harness.held_item(None, bob), None);
    harness.run_until("B to see its bat where it fell", |h| {
        let bats = h.props(Some(b), PropKind::Item(ItemKind::Bat));
        bats.len() == 1 && bats[0].1.distance(spot) < 3.0
    });
    // And from there, as anyone who died.
    harness.run_until("B to come back in the train", |h| {
        h.send(b, PlayerInput::new(Vec2::ZERO, Actions::JUMP));
        h.run_for(Duration::from_millis(100));
        h.send(b, PlayerInput::default());
        h.player::<Life>(None, bob) == Some(Life::Alive)
            && h.player::<FramePosition>(None, bob)
                .is_some_and(|at| at.car.is_some())
    });
}
