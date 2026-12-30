//! The sealed gate: a train stops at it, a fuse carried by hand from the board it feeds to one of the gate's, then the
//! two others, raise it for everyone, the train goes through, and it stays up in the team's save. And the flashlight
//! that lights the way there.

use avian3d::prelude::{AngularVelocity, LinearVelocity, Position as BodyPosition};
use bevy::prelude::*;
use core::time::Duration;
use sukid_shared::aim::Aim;
use sukid_shared::city::tunnel::{ModuleKind, PLATFORM_HEIGHT};
use sukid_shared::city::{Element, Module, ParkedTrain};
use sukid_shared::gate::{OPENING, Site, seat};
use sukid_shared::inventory::Inventory;
use sukid_shared::items::{ItemKind, Loaded};
use sukid_shared::map::{Map, Placement};
use sukid_shared::pose::Pose;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Actions, PlayerInput, Position};
use sukid_shared::train::{self, Car, CarKind, Lever};
use sukid_shared::uses::SwitchedOff;

use crate::harness::{Harness, HoldingButtons as _, folder};
use crate::train::place_of;

/// The train the map has before its gate, and where.
const TRAIN: Car = Car { train: 0, index: 0 };
const STANDS: f32 = 201.0;

/// A station and its gate, its line along `x`, as a network lays them.
fn map() -> Map {
    use ModuleKind::*;
    let mut map = Map::empty(Vec2::new(320.0, 60.0));
    let mut module = Module {
        kind: StationSide,
        at: Vec2::ZERO,
        height: 0.0,
        yaw: 0.0,
    };
    let mut place = |module| map.elements.push(Element::Module(module));
    place(module);
    let mut camp = module.portals()[1];
    for kind in [StraightLong, JunctionLeft, StraightShort, Gate] {
        module = Module::joined_to(kind, module.portals()[1]);
        camp = module.portals().get(2).copied().unwrap_or(camp);
        place(module);
    }
    place(Module::joined_to(DeadEndBricked, camp));
    for kind in [StraightWorn, DeadEndBuffer] {
        module = Module::joined_to(kind, module.portals()[1]);
        place(module);
    }
    map.elements.push(Element::Train(ParkedTrain {
        at: Vec2::new(STANDS, 0.0),
        height: 0.0,
        cars: 1,
        kind: CarKind::Metro,
        dead: false,
    }));
    map.props = vec![Placement::new(
        PropKind::Engine,
        Vec3::new(40.0, PLATFORM_HEIGHT + 0.6, 5.0),
        0.0,
    )];
    map.spawns = vec![Pose::at(Vec3::new(44.0, PLATFORM_HEIGHT, 5.0))];
    map
}

/// Puts a prop of the server's at `at`, at rest.
fn put(harness: &mut Harness, prop: Entity, at: Vec3) {
    let body = (
        BodyPosition(at),
        LinearVelocity::ZERO,
        AngularVelocity::ZERO,
    );
    harness.server.world_mut().entity_mut(prop).insert(body);
}

/// Whether the board at `at` has its fuse, as a world sees it.
fn is_fed(harness: &mut Harness, client: Option<usize>, at: Vec3) -> bool {
    let world = harness.world_mut(client);
    let mut boards = world.query::<(&PropKind, &Position, Has<SwitchedOff>)>();
    (boards.iter(world))
        .find(|(kind, board, _)| **kind == PropKind::FuseBoard && board.0.distance(at) < 0.2)
        .is_some_and(|(.., is_off)| !is_off)
}

/// How open a world sees the gate.
fn open(harness: &mut Harness, client: Option<usize>, site: &Site) -> f32 {
    (harness.props(client, PropKind::GateLeaf).into_iter())
        .find(|(_, at)| site.is_lower_leaf(*at))
        .map_or(-1.0, |(_, at)| site.openness(at))
}

#[test]
fn three_fuses_raise_the_gate_for_everyone_and_for_good() {
    let folder = folder("gate");
    let mut harness = Harness::with_save(map(), &folder);
    let site = harness.arena().gate().expect("a gate");
    let (a, ada) = harness.join_as("Ada");
    let (b, _) = harness.join_as("Bob");
    let [hut, ..] = site.sources().map(|(_, board)| board);
    let panel = site.panel();
    harness.run_until("B to see the gate, its fuses and its dead boards", |h| {
        let is_dead = |board: &Placement| !is_fed(h, Some(b), board.pose.position);
        panel.iter().all(is_dead)
            && is_fed(h, Some(b), hut.pose.position)
            && h.props(Some(b), PropKind::Fuse).len() == 3
            && h.props(Some(b), PropKind::GateLeaf).len() == 2
    });

    // Driven on, the train runs into the gate and stops there.
    let (engine, _) = harness.props(None, PropKind::Engine)[0];
    let place = place_of(&mut harness, None, TRAIN).unwrap();
    let mount = train::seat(CarKind::Metro, PropKind::Engine).unwrap();
    put(&mut harness, engine, place.to_world(mount));
    harness.run_for(Duration::from_millis(300));
    let onwards = (place.rotation() * Vec3::X).x.signum();
    let drive = |h: &mut Harness, lever: f32| {
        let lever = Lever((lever * onwards) as i8);
        h.server.world_mut().entity_mut(engine).insert(lever);
    };
    drive(&mut harness, 2.0);
    let threshold = site.threshold().0;
    harness.run_until("A to see the train hit the gate", |h| {
        (h.crashes(a).iter()).any(|crash| crash.position.distance(threshold) < 3.0)
    });
    drive(&mut harness, 0.0);
    harness.run_for(Duration::from_millis(300));
    let stopped = place_of(&mut harness, None, TRAIN).unwrap();
    assert_eq!(stopped.speed, 0.0);
    // Out of the way of who brings a fuse, which is another matter.
    drive(&mut harness, -2.0);
    harness.run_until("the train to back off", |h| {
        place_of(h, None, TRAIN).unwrap().position.x < stopped.position.x - 1.0
    });
    drive(&mut harness, 0.0);

    // The hut's fuse, by hand: off its board, whose light goes, through the door, onto the gate's nearest one.
    let (fuse, at) = (harness.prop_near(None, PropKind::Fuse, hut.pose.position)).unwrap();
    harness.teleport(a, ada, at.with_y(0.1) + Vec3::X * 1.7);
    let takes = harness.aiming_at(a, ada, at);
    harness.send(a, takes);
    harness.run_for(Duration::from_millis(100));
    harness.send(a, takes.holding(Actions::USE));
    harness.run_until("A to hold the fuse", |h| h.holder(fuse) == Some(ada));
    let last = panel[2];
    let jaws = seat(last.pose.position, last.orientation());
    let ahead = Aim::from_direction(Vec3::new(1.0, -0.25, 0.0));
    let carries = |walk: Vec2| PlayerInput::new(walk, Actions::USE).with_aim(ahead);
    harness.send(a, carries(Vec2::ZERO));
    harness.run_until("B to see the hut's board without its fuse", |h| {
        !is_fed(h, Some(b), hut.pose.position)
    });
    harness.run_until_within(Duration::from_secs(20), "the fuse to be there", |h| {
        let (_, feet) = h.server_player(ada).unwrap();
        assert_eq!(h.holder(fuse), Some(ada), "it slipped at {feet}");
        let left = Vec2::new(jaws.x - 1.6 - feet.x, jaws.z - feet.z);
        h.send(a, carries((left * 2.0).clamp_length_max(0.5)));
        h.server_prop(fuse).distance(jaws) < 0.4
    });
    harness.send(a, PlayerInput::default().with_aim(ahead));
    harness.run_until("B to see it on the gate's board", |h| {
        is_fed(h, Some(b), last.pose.position)
            && (h.prop_near(Some(b), PropKind::Fuse, jaws))
                .is_some_and(|(_, at)| at.distance(jaws) < 0.05)
    });
    assert_eq!(open(&mut harness, None, &site), 0.0, "it takes all three");

    // The two others, brought there.
    let others = harness.props(None, PropKind::Fuse).into_iter();
    let others: Vec<_> = others.filter(|(other, _)| *other != fuse).collect();
    for (&(other, _), board) in others.iter().zip(panel) {
        let jaws = seat(board.pose.position, board.orientation());
        put(&mut harness, other, jaws + Vec3::Y * 0.1);
    }
    harness.run_until("everyone to see it rise", |h| {
        [a, b]
            .into_iter()
            .all(|client| open(h, Some(client), &site) > 0.05)
    });
    harness.run_until_within(Duration::from_secs(25), "the gate to be up", |h| {
        [a, b]
            .into_iter()
            .all(|client| open(h, Some(client), &site) > 0.999)
    });
    // The train goes on, through it.
    let front = CarKind::Metro.layout().max.x;
    drive(&mut harness, 2.0);
    harness.run_until("the train to go through", |h| {
        place_of(h, Some(b), TRAIN)
            .is_some_and(|place| place.position.x + front > threshold.x + 2.0)
    });
    drive(&mut harness, 0.0);

    // For good.
    harness.server.world_mut().write_message(AppExit::Success);
    harness.run_for(Duration::from_millis(300));
    harness.restart(map(), &folder);
    harness.update();
    assert_eq!(harness.props(None, PropKind::Fuse).len(), 3);
    assert_eq!(harness.props(None, PropKind::GateLeaf).len(), 2);
    for (_, leaf) in harness.props(None, PropKind::GateLeaf) {
        let foot = leaf.y - PropKind::GateLeaf.definition().shape.size().y / 2.0;
        assert!(foot > OPENING.y, "{leaf}");
    }
    drop(harness);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_flashlight_is_found_on_turned_off_and_put_down_so() {
    let kind = PropKind::Item(ItemKind::Flashlight);
    let mut map = Map::empty(Vec2::splat(40.0));
    let at = Vec3::new(3.0, 0.1, 0.0);
    map.props = vec![Placement::new(kind, at, 0.0)];
    let mut harness = Harness::with_map(map);
    let (a, ada) = harness.join();
    let (b, _) = harness.join();
    let is_lit = |h: &mut Harness| {
        let known = h.player::<Inventory>(Some(b), ada);
        known.is_some_and(|inventory| inventory.is_lit())
    };
    harness.teleport(a, ada, at - Vec3::X * 1.4);
    let takes = harness.aiming_at(a, ada, at);
    harness.press(a, takes, Actions::PICK_UP);
    harness.run_until("B to see A light their way", |h| {
        h.held_item(Some(b), ada) == Some(ItemKind::Flashlight) && is_lit(h)
    });
    let presses = |h: &mut Harness| {
        h.press(a, takes, Actions::USE);
        h.run_for(Duration::from_millis(300));
    };
    presses(&mut harness);
    harness.run_until("B to see it off", |h| !is_lit(h));
    presses(&mut harness);
    harness.run_until("B to see it on again", is_lit);
    presses(&mut harness);

    // Thrown while it is off, it lies there off.
    harness.press(a, takes, Actions::THROW);
    harness.run_until("B to see it on the ground, off", |h| {
        let world = h.world_mut(Some(b));
        let mut props = world.query::<(&PropKind, &Loaded)>();
        (props.iter(world)).any(|(prop, loaded)| *prop == kind && loaded.0 == 0)
    });
}
