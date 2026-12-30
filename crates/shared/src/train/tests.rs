//! A car fits the room the tunnels leave a train, players fit through its doors and stand in it,
//! shut doors keep them out, and trains stand on the rails as their bogies put them.

use super::rail::{self, RailPlace, Track};
use super::*;
use crate::battery;
use crate::city::tunnel::{
    self, GAUGE, ModuleKind, PLATFORM_EDGE, PLATFORM_HEIGHT, RAIL_TOP, Stretch,
};
use crate::city::{Element, Module, ParkedTrain};
use crate::map::Map;
use crate::player::{GRAVITY, JUMP_SPEED, PlayerState, has_room, step};
use crate::protocol::{Actions, PlayerInput, Position, Stance};
use bevy::math::Vec2;
use core::f32::consts::FRAC_PI_2;

const DT: f32 = 1.0 / 64.0;
/// The car these are about, unless they say which.
const METRO: CarKind = CarKind::Metro;
const HALF: f32 = METRO.length() / 2.0;

fn layout() -> &'static CarLayout {
    METRO.layout()
}

#[test]
fn the_car_fits_the_room_the_tunnels_leave_it() {
    let layout = layout();
    let half = Vec3::new(car::LENGTH / 2.0, 0.0, car::WIDTH / 2.0);
    assert!(
        layout.min.cmpge(-half - Vec3::splat(1e-3)).all(),
        "{:?}",
        layout.min
    );
    assert!(layout.max.x <= half.x + 1e-3 && layout.max.z <= half.z + 1e-3);
    assert!(layout.max.y <= car::HEIGHT + 1e-3, "{:?}", layout.max);
    // On the rails, and level with a platform.
    assert!(layout.min.y >= 0.0);
    assert!((layout.floor() - car::FLOOR).abs() < 1e-3);
    // Everything that stops a body is within the room too, its leaves riding outside its sides.
    for obstacle in obstacles(CarPlace::default(), CarDoors::sides([1.0, 1.0])) {
        let half_size = obstacle.collider.shape().as_cuboid().unwrap().half_extents;
        let (low, high) = (obstacle.position - half_size, obstacle.position + half_size);
        assert!(
            low.x >= -half.x - 1e-3 && high.x <= half.x + 1e-3,
            "{low} {high}"
        );
        assert!(
            low.z >= -half.z - 1e-3 && high.z <= half.z + 1e-3,
            "{low} {high}"
        );
    }
    // A coupler at each end, where the next car's meets it.
    assert_eq!(layout.couplers.len(), 2);
    assert!(
        layout
            .couplers
            .iter()
            .all(|c| (c.x.abs() - car::LENGTH / 2.0).abs() < 1e-3)
    );
    assert!(layout.couplers[0].x < 0.0 && layout.couplers[1].x > 0.0);
}

#[test]
fn its_windows_stop_players_until_they_break_and_never_shots() {
    let place = CarPlace::default();
    let arena = crate::arena::Arena::new(&Map::empty(Vec2::splat(50.0)));
    for (index, pane) in panes(METRO, CarDoors::default()).take(layout().panes.len()) {
        let side = pane.center.z.signum();
        let outside = Vec3::new(pane.center.x, pane.center.y, side * 5.0);
        let inwards = Vec3::NEG_Z * side;
        // A shot goes in by the window, out by the other side, and breaks both.
        let cars = [((), &place, &CarDoors::default())];
        assert_eq!(stops_shot(cars, outside, inwards, 10.0), None);
        let broken = broken_along(place, CarDoors::default(), outside, inwards, 10.0);
        assert!(broken & (1 << index) != 0 && broken.count_ones() == 2);
        // A blow stops at it.
        assert!(nearest(cars, outside, inwards, 10.0).is_some());
        let inside_with = |broken: u32| {
            let doors = CarDoors {
                broken,
                ..default()
            };
            let mut state = PlayerState {
                position: Position(Vec3::new(outside.x, car::FLOOR, side * 1.9)),
                ..default()
            };
            let input = PlayerInput::new(Vec2::new(0.0, -side), Actions::JUMP);
            for _ in 0..64 {
                state = step(input, state, &arena, obstacles(place, doors), DT);
            }
            inside(METRO, state.position.0 + Vec3::Y * 0.1)
        };
        assert!(!inside_with(0), "through whole glass {index}");
        assert!(inside_with(1 << index), "not through broken glass {index}");
    }
    // Open onto the next car, an end's leaves are away, and their glass with them.
    let (shut, open) = (
        CarDoors::default(),
        CarDoors {
            ends: [true, false],
            ..default()
        },
    );
    assert_eq!(panes(METRO, open).count(), panes(METRO, shut).count() - 2);
    assert_eq!(panes(METRO, open).last(), panes(METRO, shut).last());
    // Nor do its floor and its roof let one through, along them.
    let cars = [((), &place, &CarDoors::default())];
    let low = Vec3::new(0.0, car::FLOOR - 0.1, 5.0);
    assert!(stops_shot(cars, low, Vec3::NEG_Z, 10.0).is_some());
}

#[test]
fn players_fit_through_its_doors_and_stand_in_it() {
    let layout = layout();
    assert!(!layout.doors.is_empty());
    for side in Side::BOTH {
        assert!(
            layout.doors.iter().any(|door| door.side == side),
            "{side:?}"
        );
    }
    for door in &layout.doors {
        assert!(door.width > 2.0 * player::RADIUS + 0.2, "{door:?}");
        assert!(door.height > player::HEIGHT + 0.1, "{door:?}");
        assert!((door.at.y - layout.floor()).abs() < 1e-3);
    }
    let (low, high) = layout.inside;
    assert!(high.y - low.y > player::HEIGHT + 0.3, "headroom");
    assert!(high.z - low.z > 4.0 * player::RADIUS, "its aisle");
    // Any kind of part has its place.
    for kind in [
        MountKind::Engine,
        MountKind::Charger,
        MountKind::Pump,
        MountKind::Cargo,
        MountKind::Horn,
        MountKind::Headlamp,
    ] {
        assert!(layout.mounts.iter().any(|mount| mount.kind == kind));
    }
    let on_the_front = |mount: &&Mount| matches!(mount.kind, MountKind::Horn | MountKind::Headlamp);
    for mount in (layout.mounts.iter()).filter(|mount| !on_the_front(mount)) {
        let (a, b) = (
            mount.center - mount.size / 2.0,
            mount.center + mount.size / 2.0,
        );
        assert!(a.xz().cmpge(low.xz()).all() && b.xz().cmple(high.xz()).all());
        // Clear of the lane between the gangways: what is mounted never stops who walks through.
        let lane = layout.gangway.unwrap().width / 2.0;
        assert!(a.z >= lane || b.z <= -lane, "{mount:?} stands in the lane");
        // Nor who charges.
        let there = seats(METRO, PropKind::Charger).next().unwrap();
        let feet = battery::stands_at((there.translation, there.rotation)).unwrap();
        assert!((feet.y - layout.floor()).abs() < 1e-3);
        let (feet, room) = (feet.xz(), Vec2::splat(player::RADIUS));
        let apart = (feet + room).cmple(a.xz()) | (feet - room).cmpge(b.xz());
        assert!(apart.any(), "{mount:?} is in the way of the charger");
    }
}

#[test]
fn shut_doors_meet_and_open_ones_leave_the_doorway_clear() {
    let door = layout().doors[0];
    let [rear, front] = door.leaves(0.0);
    let leaf = layout().leaf;
    // Shut, the two leaves meet in the middle of the doorway and fill it.
    assert!((front.x - rear.x - leaf.x).abs() < 1e-4);
    assert!((front.x + rear.x) / 2.0 - door.at.x < 1e-4);
    // Open, each one is past the doorway's edge.
    let [rear, front] = door.leaves(1.0);
    assert!(front.x - leaf.x / 2.0 >= door.at.x + door.width / 2.0 - 1e-4);
    assert!(rear.x + leaf.x / 2.0 <= door.at.x - door.width / 2.0 + 1e-4);
}

#[test]
fn doors_slide_open_in_their_time_without_overshooting() {
    let mut doors = CarDoors::default();
    let mut ticks = 0_usize;
    while doors.side(Side::Right) < 1.0 {
        doors.sides[Side::Right as usize] = doors.slid(Side::Right, 1.0, DT);
        ticks += 1;
        assert!(doors.side(Side::Right) <= 1.0);
    }
    assert!(
        ticks.abs_diff((DOOR_TIME / DT).ceil() as usize) <= 1,
        "{ticks}"
    );
    assert_eq!(doors.side(Side::Left), 0.0, "the other side stays shut");
    assert_eq!(doors.slid(Side::Right, 0.0, 10.0), 0.0);
}

#[test]
fn a_car_turns_the_shortest_way_between_two_places() {
    let a = CarPlace {
        position: Vec3::ZERO,
        yaw: core::f32::consts::PI - 0.1,
        speed: 0.0,
        ..default()
    };
    let b = CarPlace {
        position: Vec3::X,
        yaw: -core::f32::consts::PI + 0.1,
        speed: 0.0,
        ..default()
    };
    let middle = CarPlace::interpolating_curve_unbounded(a, b).sample_unchecked(0.5);
    assert!(
        (middle.yaw.abs() - core::f32::consts::PI).abs() < 1e-4,
        "{middle:?}"
    );
    assert_eq!(middle.position, Vec3::new(0.5, 0.0, 0.0));
}

#[test]
fn a_cars_frame_carries_its_layout() {
    let place = CarPlace {
        position: Vec3::new(10.0, 2.0, -4.0),
        yaw: FRAC_PI_2,
        speed: 0.0,
        ..default()
    };
    // Turned a quarter, its front (+x) points to -z, its right side (+z) to +x.
    let front = place.to_world(Vec3::X);
    assert!(front.distance(Vec3::new(10.0, 2.0, -5.0)) < 1e-5, "{front}");
    let right = place.to_world(Vec3::Z);
    assert!(right.distance(Vec3::new(11.0, 2.0, -4.0)) < 1e-5, "{right}");
    let point = Vec3::new(3.0, 1.5, -0.5);
    assert!(place.to_local(place.to_world(point)).distance(point) < 1e-5);
    assert!(place.holds(place.to_world(Vec3::new(0.0, 1.5, 0.0))));
    assert!(!place.holds(place.to_world(Vec3::new(0.0, 1.5, 2.0))));
    assert!(
        !place.holds(place.to_world(Vec3::new(0.0, 0.5, 0.0))),
        "under its floor"
    );
}

/// A side platform's station, a train of two cars standing at its middle.
fn station() -> Map {
    let mut map = Map::empty(Vec2::new(100.0, 40.0));
    map.elements.push(Element::Module(Module {
        kind: ModuleKind::StationSide,
        at: Vec2::ZERO,
        height: 0.0,
        yaw: 0.0,
    }));
    map.elements.push(Element::Train(ParkedTrain {
        at: Vec2::new(40.0, 0.3),
        height: 0.0,
        cars: 2,
        kind: CarKind::Metro,
        dead: false,
    }));
    map
}

/// The cars of the arena's first train, where it stands them.
fn first_train(arena: &Arena) -> Vec<CarPlace> {
    let train = arena.trains()[0];
    rail::train_places(arena.rails(), train.middle, &vec![METRO; train.cars.into()])
}

fn walk(
    arena: &Arena,
    cars: &[(CarPlace, CarDoors)],
    mut state: PlayerState,
    direction: Vec2,
    ticks: usize,
) -> PlayerState {
    let input = PlayerInput::new(direction, Actions::NONE);
    for _ in 0..ticks {
        let feet = state.position.0;
        let obstacles: Vec<_> =
            blocking_cars(cars.iter().map(|(place, doors)| (place, doors)), feet).collect();
        state = step(input, state, arena, obstacles.iter().copied(), DT);
    }
    state
}

#[test]
fn a_map_stands_its_train_on_the_rails_by_the_platform() {
    let arena = Arena::new(&station());
    assert_eq!(arena.trains().len(), 1, "{:?}", arena.trains());
    let train = first_train(&arena);
    assert_eq!(train.len(), 2);
    for place in &train {
        // On the track, along it, at the rail tops.
        assert!(place.position.z.abs() < 1e-3, "{place:?}");
        assert!(place.yaw.abs() < 1e-4);
        assert!((place.position.y - RAIL_TOP).abs() < 1e-4);
    }
    // Its middle where it was put, its cars coupled: the front one ahead.
    assert!(((train[0].position.x + train[1].position.x) / 2.0 - 40.0).abs() < 0.6);
    let gap = train[0].to_world(layout().couplers[0]) - train[1].to_world(layout().couplers[1]);
    assert!(gap.length() < 1e-3, "{gap}");
    // Its floor is level with the platform.
    let floor = train[0].to_world(Vec3::Y * layout().floor());
    assert!((floor.y - PLATFORM_HEIGHT).abs() < 1e-3, "{floor}");
    // A map's train far from any rail stands nowhere.
    let mut far = station();
    far.elements.push(Element::Train(ParkedTrain {
        at: Vec2::new(40.0, 30.0),
        height: 0.0,
        cars: 1,
        kind: CarKind::Metro,
        dead: false,
    }));
    assert_eq!(Arena::new(&far).trains().len(), 1);
}

#[test]
fn players_step_in_through_open_doors_only() {
    let arena = Arena::new(&station());
    let place = first_train(&arena)[0];
    // On the platform, facing a doorway on the car's right side.
    let door = layout()
        .doors
        .iter()
        .find(|door| door.side == Side::Right)
        .copied()
        .unwrap();
    let outside = place
        .to_world(Vec3::new(door.at.x, 0.0, 0.0))
        .with_y(PLATFORM_HEIGHT)
        + Vec3::Z * (PLATFORM_EDGE + 1.0);
    let on_platform = PlayerState {
        position: Position(outside),
        ..default()
    };
    let into_car = Vec2::NEG_Y;

    let shut = [(place, CarDoors::default())];
    let stopped = walk(&arena, &shut, on_platform, into_car, 128);
    assert!(
        stopped.position.z > door.at.z + player::RADIUS - 0.05,
        "walked through shut doors: {:?}",
        stopped.position
    );

    let open = [(place, CarDoors::sides([0.0, 1.0]))];
    let inside = walk(&arena, &open, on_platform, into_car, 128);
    assert!(
        place.holds(inside.position.0 + Vec3::Y),
        "{:?}",
        inside.position
    );
    assert!(
        (inside.position.y - PLATFORM_HEIGHT).abs() < 0.02,
        "on its floor"
    );
    assert!(inside.is_grounded());
    // Inside, a standing player fits and walks along the car, between its walls.
    assert!(has_room(
        &arena,
        inside.position.0,
        Stance::Standing,
        blocking_cars(open.iter().map(|(p, d)| (p, d)), inside.position.0)
    ));
    let along = walk(&arena, &open, inside, Vec2::X, 96);
    assert!(
        along.position.x > inside.position.x + 4.0,
        "{:?}",
        along.position
    );
    assert!(place.holds(along.position.0 + Vec3::Y));
    // Into the far side's shut doors, it stays in.
    let pressed = walk(&arena, &open, along, Vec2::Y, 96);
    assert!(
        place.holds(pressed.position.0 + Vec3::Y),
        "{:?}",
        pressed.position
    );
}

#[test]
fn players_use_the_doors_they_aim_at() {
    let arena = Arena::new(&station());
    let place = first_train(&arena)[0];
    let doors = CarDoors::default();
    let door = layout()
        .doors
        .iter()
        .find(|door| door.side == Side::Right)
        .copied()
        .unwrap();
    let leaf = place.to_world(door.leaves(0.0)[1]);
    let eye = player::eye_position(
        leaf.with_y(PLATFORM_HEIGHT) + Vec3::Z * 1.5,
        Stance::Standing,
    );
    let aim = (leaf - eye).normalize();
    let (side, distance) = used_side(&arena, place, doors, eye, aim, None).unwrap();
    assert_eq!(side, Side::Right);
    assert!(distance < player::REACH);
    // Not past a prop nearer, nor past its own walls: a window beside the doors.
    assert_eq!(
        used_side(&arena, place, doors, eye, aim, Some(distance - 0.2)),
        None
    );
    let window = place.to_world(Vec3::new(door.at.x + 3.0, 2.4, door.at.z));
    let aim = (window - eye).normalize();
    assert_eq!(used_side(&arena, place, doors, eye, aim, None), None);
    // Too far, nothing.
    let far = eye + Vec3::Z * 3.0;
    assert_eq!(
        used_side(&arena, place, doors, far, (leaf - far).normalize(), None),
        None
    );
}

#[test]
fn shots_stop_at_its_walls_and_go_through_open_doors() {
    let place = CarPlace::default();
    let door = layout().doors[0];
    let origin = Vec3::new(door.at.x, 2.0, door.at.z.signum() * 5.0);
    let towards = Vec3::new(0.0, 0.0, -door.at.z.signum());
    let shut = cast(place, CarDoors::default(), origin, towards, 20.0).unwrap();
    assert!((shut - (5.0 - door.at.z.abs() - layout().leaf.z / 2.0)).abs() < 1e-3);
    // Open on its side, it goes through the doorway and meets the far side's shut doors.
    let mut doors = CarDoors::default();
    doors.sides[door.side as usize] = 1.0;
    let open = cast(place, doors, origin, towards, 20.0).unwrap();
    assert!(open > 5.0 + 1.0, "{open}");
    let (_, hit) = nearest([((), &place, &doors)], origin, towards, 20.0).unwrap();
    assert_eq!(hit, open);
}

#[test]
fn the_physics_knows_a_car_by_all_its_parts() {
    let doors = CarDoors::default();
    let body = body(METRO, doors);
    let parts = body
        .shape()
        .as_compound()
        .map(|compound| compound.shapes().len());
    assert_eq!(parts, Some(obstacles(CarPlace::default(), doors).count()));
}

/// A straight stretch of `length` meters along +x from `start`, then a quarter bend to the left.
fn straight_then_bend(start: Vec3, length: f32) -> Track {
    let straight = Stretch {
        start,
        yaw: 0.0,
        length,
        bend: 0.0,
    };
    let radius = 60.0;
    let bend = Stretch {
        start: straight.end().0,
        yaw: 0.0,
        length: radius * FRAC_PI_2,
        bend: FRAC_PI_2,
    };
    Track::new(vec![straight, bend])
}

#[test]
fn places_go_on_from_one_stretch_into_the_next() {
    let rails = straight_then_bend(Vec3::ZERO, 30.0);
    let start = RailPlace {
        stretch: 0,
        along: 25.0,
    };
    let on = rail::moved(&rails, start, 10.0);
    assert_eq!(on.stretch, 1);
    assert!((on.along - 5.0).abs() < 1e-3);
    assert_eq!(rail::moved(&rails, on, -10.0).stretch, 0);
    // The track ends: a place stops there.
    let end = rail::moved(&rails, start, 1_000.0);
    assert_eq!((end.stretch, end.along), (1, rails[1].length));
    assert_eq!(rail::moved(&rails, start, -1_000.0).along, 0.0);
    // The nearest place to a point beside the bend, on the bend.
    let beside = rails[1].beside(20.0, 1.0, 0.0);
    let snapped = rail::snap(&rails, beside, 2.0).unwrap();
    assert_eq!(snapped.stretch, 1);
    assert!((snapped.along - 20.0).abs() < 0.05, "{snapped:?}");
    assert_eq!(rail::snap(&rails, beside + Vec3::Z * 50.0, 2.0), None);
}

#[test]
fn a_car_in_a_bend_stands_on_both_its_bogies() {
    let rails = straight_then_bend(Vec3::ZERO, 30.0);
    // Its middle deep in the bend.
    let middle = RailPlace {
        stretch: 1,
        along: 40.0,
    };
    let place = rail::car_place(&rails, middle, METRO);
    for along in [car::BOGIES / 2.0, -car::BOGIES / 2.0] {
        let bogie = rail::point(&rails, rail::moved(&rails, middle, along));
        let local = place.to_local(bogie + Vec3::Y * RAIL_TOP);
        // Over the track's middle, its bogies on the car's axis, as far as they're apart.
        assert!(local.z.abs() < 1e-3, "{local}");
        assert!((local.x.abs() - car::BOGIES / 2.0).abs() < 0.05, "{local}");
    }
    // Its middle cuts inside the bend, within the gauge.
    let track = rail::point(&rails, middle);
    assert!(place.position.with_y(0.0).distance(track) < GAUGE / 2.0);
    // A train of two through the bend: the cars still meet at their couplers.
    let train = rail::train_places(&rails, middle, &[METRO; 2]);
    let layout = layout();
    let gap = train[0].to_world(layout.couplers[0]) - train[1].to_world(layout.couplers[1]);
    assert!(gap.length() < 0.3, "{gap}");
    // The tunnel's own rail profile fits it: its sides stay in the tunnel's half width.
    for place in &train {
        for corner in [
            Vec3::new(layout.max.x, 0.0, layout.max.z),
            Vec3::new(layout.min.x, 0.0, layout.min.z),
        ] {
            let world = place.to_world(corner);
            let snapped = rail::snap(&rails, world.with_y(0.0), 10.0).unwrap();
            let off = world.with_y(0.0).distance(rail::point(&rails, snapped));
            assert!(off < tunnel::HALF_WIDTH, "{off}");
        }
    }
}

/// `ticks` ticks of a train of `cars` cars, pulled by `force` newtons all along.
fn roll(
    rails: &Track,
    stops: &[RailPlace],
    cars: u8,
    run: motion::Run,
    force: f32,
    ticks: usize,
) -> motion::Run {
    let cars = vec![METRO; cars.into()];
    (0..ticks).fold(run, |run, _| {
        motion::advanced(rails, stops, &cars, run, force, DT)
    })
}

#[test]
fn a_train_pulled_by_hand_rolls_on_slowly_then_stops() {
    let rails = straight_then_bend(Vec3::ZERO, 200.0);
    let start = motion::Run {
        middle: RailPlace {
            stretch: 0,
            along: 100.0,
        },
        speed: 0.0,
    };
    let one = player::STRENGTH;
    // At rest, it stays; a feeble pull doesn't get it going.
    assert_eq!(roll(&rails, &[], 1, start, 0.0, 64), start);
    assert_eq!(roll(&rails, &[], 2, start, one / 10.0, 64), start);
    // A player alone gets a car going, slowly; two cars slower, two players faster.
    let car = roll(&rails, &[], 1, start, one, 64).speed;
    let train = roll(&rails, &[], 2, start, one, 64).speed;
    let both = roll(&rails, &[], 2, start, 2.0 * one, 64).speed;
    assert!(
        car > train && both > train && train > 0.0,
        "{car} {train} {both}"
    );
    assert!(car < 0.5, "{car}");
    // Pulled long enough, it reaches a walk's pace, never faster.
    let rolling = roll(&rails, &[], 1, start, one, 64 * 30);
    assert_eq!(rolling.speed, motion::PUSH_SPEED);
    assert!(rolling.middle.along > start.middle.along + 10.0);
    // Pulled the other way, it goes back.
    assert!(roll(&rails, &[], 1, start, -one, 64).speed < 0.0);
    // Left alone, it rolls on a while, slows down and stops.
    let left = roll(&rails, &[], 1, rolling, 0.0, 64 * 30);
    assert_eq!(left.speed, 0.0);
    assert!(left.middle.along > rolling.middle.along + 5.0);
}

#[test]
fn an_engine_drives_its_train_as_its_lever_says_and_brakes_it() {
    let rails = straight_then_bend(Vec3::ZERO, 2000.0);
    let start = motion::Run {
        middle: RailPlace {
            stretch: 0,
            along: 1000.0,
        },
        speed: 0.0,
    };
    let drive = |cars: usize, engines, run, lever: i8, ticks| {
        let cars = vec![METRO; cars];
        (0..ticks).fold(run, |run, _| {
            motion::driven(&rails, &cars, engines, run, Lever(lever).speed(), DT)
        })
    };
    // At full, faster than any hand; a longer train takes longer to get there, two engines less.
    let alone = drive(1, 1, start, 2, 64 * 5).speed;
    let long = drive(4, 1, start, 2, 64 * 5).speed;
    let helped = drive(4, 2, start, 2, 64 * 5).speed;
    assert!(alone > long && helped > long, "{alone} {long} {helped}");
    let full = drive(1, 1, start, 2, 64 * 30);
    assert_eq!(full.speed, motion::FULL_SPEED);
    assert!(full.speed > motion::PUSH_SPEED);
    // Back to stop, it brakes as hard however long it is, and stands.
    let braked = drive(4, 1, full, 0, 64 * 7);
    assert_eq!(braked.speed, 0.0);
    assert!(braked.middle.along - full.middle.along < 45.0);
    // Its engine gone, it brakes, never stops dead.
    let lost = motion::driven(&rails, &[METRO], 0, full, 0.0, DT);
    assert!((full.speed - lost.speed - motion::BRAKING * DT).abs() < 1e-4);
    // In reverse, it backs slowly.
    assert_eq!(drive(1, 1, start, -1, 64 * 30).speed, -motion::SLOW_SPEED);
    // The lever stops at its ends.
    assert_eq!(Lever(2).moved(true), Lever(2));
    assert_eq!(Lever(-1).moved(false), Lever(-1));
}

#[test]
fn an_engine_set_on_its_mount_sits_there_clear_of_the_lane() {
    let seat = seat(METRO, PropKind::Engine).unwrap();
    assert!(is_seated(METRO, PropKind::Engine, seat));
    // Its box stands on the floor, out of the lane between the gangways.
    let half = PropKind::Engine.definition().shape.size() / 2.0;
    assert!((seat.y - half.y - layout().floor()).abs() < 1e-4);
    assert!(seat.z - half.z >= layout().gangway.unwrap().width / 2.0);
    // Off the mount, in the aisle, it is just lying there.
    assert!(!is_seated(METRO, PropKind::Engine, seat.with_z(0.0)));
    // Nothing else goes there.
    assert!(!is_seated(METRO, PropKind::Crate, seat) && !is_seated(METRO, PropKind::Horn, seat));
}

#[test]
fn a_horn_sits_on_its_bracket_between_its_car_and_the_next() {
    let seat = seat(METRO, PropKind::Horn).unwrap();
    assert!(is_seated(METRO, PropKind::Horn, seat) && !inside(METRO, seat));
    let half = PropKind::Horn.definition().shape.size() / 2.0;
    // Held against the edge of the bracket, it is taken; inside, against the wall behind it, it isn't.
    assert!(is_seated(
        METRO,
        PropKind::Horn,
        seat + Vec3::new(0.4, -0.25, 0.0)
    ));
    let behind = seat.with_x(layout().inside.1.x - half.x);
    assert!(!is_seated(METRO, PropKind::Horn, behind), "{behind}");
    // Out of the car's front, short of its coupler's face, where the next car starts.
    assert!(seat.x - half.x >= layout().inside.1.x + 0.08);
    assert!(seat.x + half.x < layout().couplers[1].x);
    // On the bracket: nothing of the car is in it, and something is right under it.
    let meets = |low: Vec3, high: Vec3| {
        (layout().solids.iter()).any(|solid| {
            let half = solid.size / 2.0;
            (solid.center - half).cmplt(high).all() && (solid.center + half).cmpgt(low).all()
        })
    };
    assert!(!meets(seat - half + 1e-3, seat + half - 1e-3));
    assert!(meets(seat - half - Vec3::Y * 0.01, seat + half));
}

#[test]
fn a_driver_works_what_it_aims_at_from_inside_the_car() {
    let arena = Arena::new(&crate::map::Map::empty(Vec2::splat(100.0)));
    let place = CarPlace {
        position: Vec3::new(5.0, 1.0, -3.0),
        yaw: 0.7,
        speed: 0.0,
        ..default()
    };
    let used = |from: Vec3, at: Vec3, doors, nearer| {
        let (eye, at) = (place.to_world(from), place.to_world(at));
        let worked = (doors, [true, false]);
        used_control(&arena, place, worked, eye, (at - eye).normalize(), nearer)
            .map(|(control, _)| control)
    };
    let shut = CarDoors::default();
    for (end, way) in [(0, -1.0), (1, 1.0)] {
        let eye = Vec3::new(way * 8.0, 2.6, 0.2);
        let (brake, button) = (layout().brakes[end], layout().buttons[end]);
        assert_eq!(used(eye, brake, shut, None), Some(Control::Brake(end)));
        // Its grip too, up.
        let grip = brake + Vec3::Y * 0.4;
        assert_eq!(used(eye, grip, shut, None), Some(Control::Brake(end)));
        assert_eq!(used(eye, button, shut, None), Some(Control::Button(end)));
        let door = layout().end_leaves(end).unwrap()[0];
        assert_eq!(used(eye, door, shut, None), Some(Control::EndDoor(end)));
        // Open onto the next car, there is nothing to try.
        let open = CarDoors {
            ends: [true; 2],
            ..shut
        };
        assert_eq!(used(eye, door, open, None), None);
        // Behind a prop, from the middle of the car, or through its wall from the track.
        assert_eq!(used(eye, brake, shut, Some(0.5)), None);
        assert_eq!(used(eye.with_x(0.0), brake, shut, None), None);
        assert_eq!(used(brake + Vec3::X * way * 1.5, brake, shut, None), None);
    }
}

#[test]
fn brakes_stop_a_train_shorter_than_its_engine_does_and_hold_it() {
    let rails = straight_then_bend(Vec3::ZERO, 200.0);
    let full = motion::Run {
        middle: RailPlace {
            stretch: 0,
            along: 40.0,
        },
        speed: motion::FULL_SPEED,
    };
    let after = |step: &dyn Fn(motion::Run) -> motion::Run| {
        let mut run = full;
        while run.speed > 0.0 {
            run = step(run);
        }
        run.middle.along - full.middle.along
    };
    let braked = after(&|run| motion::braked(&rails, &[METRO; 4], run, DT));
    let eased = after(&|run| motion::driven(&rails, &[METRO; 4], 1, run, 0.0, DT));
    assert!((18.0..24.0).contains(&braked), "{braked}");
    assert!(braked < eased / 2.0 + 1.0, "{braked}, {eased}");
    let still = motion::Run { speed: 0.0, ..full };
    assert_eq!(motion::braked(&rails, &[METRO], still, DT), still);
}

#[test]
fn a_train_stops_short_of_the_end_of_the_track() {
    let rails = straight_then_bend(Vec3::ZERO, 100.0);
    let start = motion::Run {
        middle: RailPlace {
            stretch: 0,
            along: 30.0,
        },
        speed: 0.0,
    };
    // Pulled back to where the track starts, its rear coupler stops there, its cars whole.
    let back = roll(&rails, &[], 2, start, -2.0 * player::STRENGTH, 64 * 60);
    assert_eq!(back.speed, 0.0);
    let rear =
        rail::train_places(&rails, back.middle, &[METRO; 2])[1].to_world(layout().couplers[0]);
    assert!(rear.x > -0.1 && rear.x < 0.1, "{rear}");
    for place in rail::train_places(&rails, back.middle, &[METRO; 2]) {
        let bogies = [car::BOGIES / 2.0, -car::BOGIES / 2.0].map(|x| place.to_world(Vec3::X * x));
        assert!((bogies[0].distance(bogies[1]) - car::BOGIES).abs() < 1e-3);
    }
}

#[test]
fn a_train_rolling_into_a_station_stops_at_the_middle_of_its_platform() {
    let arena = Arena::new(&station());
    let [stop] = arena.stops() else {
        panic!("{:?}", arena.stops());
    };
    // The platform's middle, half the station's length along it.
    let at = rail::point(arena.rails(), *stop);
    assert!((at - Vec3::new(40.0, 0.0, 0.0)).length() < 0.05, "{at}");
    // Rolling towards it, left two meters short, it eases onto it and stops there exactly.
    let short = motion::Run {
        middle: rail::moved(arena.rails(), *stop, -2.0),
        speed: motion::PUSH_SPEED,
    };
    let stopped = roll(arena.rails(), arena.stops(), 2, short, 0.0, 64 * 10);
    assert_eq!(
        stopped,
        motion::Run {
            middle: *stop,
            speed: 0.0
        }
    );
    // Left past it, it comes back to it.
    let past = motion::Run {
        middle: rail::moved(arena.rails(), *stop, 1.0),
        speed: 0.5,
    };
    assert_eq!(
        roll(arena.rails(), arena.stops(), 2, past, 0.0, 64 * 10).middle,
        *stop
    );
    // Pulled on, it rolls through.
    let through = roll(
        arena.rails(),
        arena.stops(),
        2,
        short,
        player::STRENGTH,
        64 * 4,
    );
    assert!(rail::point(arena.rails(), through.middle).x > at.x + 1.0);
}

#[test]
fn a_passenger_walks_alike_wherever_its_car_is() {
    // The same steps in a car standing still and in the same car elsewhere, turned, moving on: its
    // feet in the car go the same way, which is what its client predicts.
    let doors = CarDoors::default();
    let start = PlayerState {
        position: Position(Vec3::new(-6.0, layout().floor(), 0.0)),
        ..default()
    };
    let walk = |place: &dyn Fn(usize) -> CarPlace| {
        let mut state = start;
        (0..128)
            .map(|tick| {
                let input = PlayerInput::new(Vec2::new(1.0, 0.2), Actions::RUN);
                state = crate::player::step_aboard(
                    input,
                    state,
                    &place(tick),
                    doors,
                    core::iter::empty(),
                    DT,
                );
                state.position.0
            })
            .collect::<Vec<_>>()
    };
    let still = walk(&|_| CarPlace::default());
    let moving = walk(&|tick| CarPlace {
        position: Vec3::new(120.0, 0.2, -40.0) + Vec3::X * tick as f32 * 0.03,
        yaw: 0.7 + tick as f32 * 1e-3,
        speed: 0.0,
        ..default()
    });
    assert_eq!(still, moving);
    // It walked along the car, on its floor, between its walls.
    let end = still.last().unwrap();
    assert!(end.x > 3.0 && inside(METRO, *end + Vec3::Y), "{end}");
    assert!((end.y - layout().floor()).abs() < 1e-3);
}

#[test]
fn a_car_stood_mid_tunnel_lets_its_players_out_and_back_in() {
    // Where a player's own train may wake it: a tunnel, no platform; its right doors open.
    let mut map = Map::empty(Vec2::new(100.0, 40.0));
    map.elements.push(Element::Module(Module {
        kind: ModuleKind::StraightLong,
        at: Vec2::ZERO,
        height: 0.0,
        yaw: 0.0,
    }));
    let arena = Arena::new(&map);
    let place = rail::car_place(
        arena.rails(),
        RailPlace {
            stretch: 0,
            along: 20.0,
        },
        METRO,
    );
    let door = layout()
        .doors
        .iter()
        .find(|door| door.side == Side::Right)
        .copied()
        .unwrap();
    let open = [(place, CarDoors::sides([0.0, 1.0]))];
    let in_car = PlayerState {
        position: Position(place.to_world(Vec3::new(door.at.x, layout().floor(), 0.0))),
        ..default()
    };

    // Out through the doorway, it drops onto the tunnel's floor, between the car and the wall.
    let out = walk(&arena, &open, in_car, Vec2::Y, 128);
    assert!(!place.holds(out.position.0 + Vec3::Y * 0.5), "{out:?}");
    assert!(out.is_grounded() && out.position.y.abs() < 0.05, "{out:?}");
    assert!(
        out.position.z < tunnel::HALF_WIDTH - player::RADIUS + 0.05,
        "{out:?}"
    );
    // It walks along the car, beside it.
    let along = walk(&arena, &open, out, Vec2::X, 64);
    assert!(along.position.x > out.position.x + 2.0, "{along:?}");
    // Back at the doorway, it climbs in, onto the car's floor.
    let mut back = out;
    let jump = PlayerInput::new(Vec2::NEG_Y, Actions::JUMP);
    for _ in 0..96 {
        let obstacles: Vec<_> = blocking_cars(
            open.iter().map(|(place, doors)| (place, doors)),
            back.position.0,
        )
        .collect();
        back = step(jump, back, &arena, obstacles.iter().copied(), DT);
    }
    let back = walk(&arena, &open, back, Vec2::ZERO, 64);
    assert!(place.holds(back.position.0 + Vec3::Y * 0.5), "{back:?}");
    assert!((back.position.y - PLATFORM_HEIGHT).abs() < 0.05, "{back:?}");
}

#[test]
fn players_walk_through_a_gangway_into_the_next_car_even_on_the_tightest_bend() {
    // The tightest bend of the modules, long enough for two cars.
    let radius = ModuleKind::ALL
        .iter()
        .flat_map(|&kind| {
            let mut map = Map::empty(Vec2::splat(400.0));
            map.elements.push(Element::Module(Module {
                kind,
                at: Vec2::ZERO,
                height: 0.0,
                yaw: 0.0,
            }));
            Arena::new(&map).rails().to_vec()
        })
        .filter(|stretch| !stretch.is_straight())
        .map(|stretch| stretch.length / stretch.bend.abs())
        .fold(f32::INFINITY, f32::min);
    assert!(radius.is_finite());
    let rails = Track::new(vec![Stretch {
        start: Vec3::ZERO,
        yaw: 0.0,
        length: 60.0,
        bend: 60.0 / radius,
    }]);
    let cars = rail::train_places(
        &rails,
        RailPlace {
            stretch: 0,
            along: 30.0,
        },
        &[METRO; 2],
    );
    let (front, rear) = (cars[0], cars[1]);
    let coupled = |ends| CarDoors { ends, ..default() };

    // From the rear car to the front one: it never leaves one without being in the other.
    let middle = Vec3::Y * 0.5;
    let (mut place, mut doors) = (rear, coupled([false, true]));
    let mut state = PlayerState {
        position: Position(Vec3::new(6.0, layout().floor(), 0.0)),
        ..default()
    };
    let mut crossed = false;
    for _ in 0..256 {
        let input = PlayerInput::new(Vec2::X, Actions::NONE);
        state = crate::player::step_aboard(input, state, &place, doors, core::iter::empty(), DT);
        if inside(METRO, state.position.0 + middle) {
            continue;
        }
        let world = place.to_world(state.position.0);
        assert!(
            !crossed && front.holds(world + middle),
            "out of the train at {world}"
        );
        state.position = Position(front.to_local(world));
        (place, doors, crossed) = (front, coupled([true, false]), true);
    }
    assert!(crossed);
    assert!(state.position.x > -6.0 && state.is_grounded(), "{state:?}");
    assert!(
        (state.position.y - layout().floor()).abs() < 1e-3,
        "{state:?}"
    );

    // At the end of a train, its end door is shut.
    let mut state = PlayerState {
        position: Position(Vec3::new(6.0, layout().floor(), 0.0)),
        ..default()
    };
    for _ in 0..256 {
        let input = PlayerInput::new(Vec2::X, Actions::NONE);
        state = crate::player::step_aboard(
            input,
            state,
            &front,
            coupled([true, false]),
            core::iter::empty(),
            DT,
        );
    }
    assert!(inside(METRO, state.position.0 + middle), "{state:?}");
    assert!(state.position.x < layout().inside.1.x, "{state:?}");
}

#[test]
fn an_end_door_shutting_on_a_player_in_its_gangway_lets_it_back_in() {
    // The car coupled there left: its end door shuts around whoever stood in the gangway.
    let mut state = PlayerState {
        position: Position(Vec3::new(9.8, layout().floor(), 0.0)),
        ..default()
    };
    for _ in 0..128 {
        let input = PlayerInput::new(Vec2::NEG_X, Actions::NONE);
        let place = CarPlace::default();
        state = crate::player::step_aboard(
            input,
            state,
            &place,
            CarDoors::default(),
            core::iter::empty(),
            DT,
        );
    }
    assert!(state.position.x < layout().inside.1.x - 1.0, "{state:?}");
    assert!(
        (state.position.y - layout().floor()).abs() < 1e-3,
        "{state:?}"
    );
}

#[test]
fn a_cars_roof_has_room_to_stand_at_a_station_not_in_a_tunnel() {
    let mut map = Map::empty(Vec2::new(200.0, 40.0));
    let station = Module {
        kind: ModuleKind::StationSide,
        at: Vec2::ZERO,
        height: 0.0,
        yaw: 0.0,
    };
    let tunnel = Module::joined_to(ModuleKind::StraightLong, station.portals()[1]);
    map.elements
        .extend([Element::Module(station), Element::Module(tunnel)]);
    let arena = Arena::new(&map);
    let [stop] = arena.stops() else {
        panic!("one station, one stop");
    };
    let roof = |along: f32| {
        let place = rail::reached(arena.rails(), *stop, along).unwrap();
        rail::point(arena.rails(), place) + Vec3::Y * car::HEIGHT
    };
    for along in [-10.0, 0.0, 10.0] {
        assert!(
            arena.has_room(roof(along), crate::player::HEIGHT),
            "{along}"
        );
    }
    // The tunnel mouth is 40 m on: past it, a body on the roof has its head in the ceiling.
    for along in [45.0, 60.0, 80.0] {
        assert!(
            !arena.has_room(roof(along), crate::player::HEIGHT),
            "{along}"
        );
    }
}

#[test]
fn a_car_carries_who_is_in_it_or_on_it_not_who_is_beside_or_under_it() {
    let floor = layout().floor();
    let roof = car::HEIGHT;
    let door = layout().doors[0].at;
    for feet in [
        Vec3::new(0.0, floor, 0.0),
        Vec3::new(door.x, floor, door.z),
        Vec3::new(-9.0, roof, 1.2),
        // At the top of a jump off its roof.
        Vec3::new(3.0, roof + JUMP_SPEED * JUMP_SPEED / (2.0 * GRAVITY), 0.0),
    ] {
        assert!(carries(METRO, feet), "{feet}");
    }
    for feet in [
        // On the platform, beside its doorway.
        Vec3::new(door.x, floor, door.z.signum() * (car::WIDTH / 2.0 + 0.3)),
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(car::LENGTH / 2.0 + 0.5, roof, 0.0),
        Vec3::new(0.0, roof + 3.0, 0.0),
    ] {
        assert!(!carries(METRO, feet), "{feet}");
    }
}

#[test]
fn a_tunnels_mouth_smashes_to_death_who_rides_a_roof_at_full_speed_wherever_it_stands() {
    use crate::life::LETHAL_SMASH_SPEED;
    use crate::protocol::Momentum;
    let mut map = Map::empty(Vec2::new(200.0, 40.0));
    let station = Module {
        kind: ModuleKind::StationSide,
        at: Vec2::ZERO,
        height: 0.0,
        yaw: 0.0,
    };
    let tunnel = Module::joined_to(ModuleKind::StraightLong, station.portals()[1]);
    map.elements
        .extend([Element::Module(station), Element::Module(tunnel)]);
    let arena = Arena::new(&map);
    for across in [-1.2, 0.0, 1.2] {
        for along in [-9.0, 0.0, 9.0] {
            // The car stands where the rider's next step goes into the mouth: knocked off there, it
            // carries on at the car's speed, on the roof, into the mouth.
            let roof = |middle: f32| {
                let place = rail::car_place(
                    arena.rails(),
                    RailPlace {
                        stretch: 0,
                        along: middle,
                    },
                    METRO,
                );
                let feet = place.to_world(Vec3::new(along, car::HEIGHT + 0.5, across));
                (place, feet)
            };
            let mut middle = 40.0;
            while arena.has_room(roof(middle + 0.15).1, crate::player::HEIGHT) {
                middle += 0.01;
            }
            let (place, feet) = roof(middle);
            let cars = [(place, CarDoors::default())];
            // Landed on its roof first.
            let rider = walk(
                &arena,
                &cars,
                PlayerState {
                    position: Position(feet),
                    ..default()
                },
                Vec2::ZERO,
                32,
            );
            assert!(rider.is_grounded(), "{rider:?}");
            let mut rider = PlayerState {
                momentum: Momentum {
                    velocity: place.velocity() + Vec2::X * motion::FULL_SPEED,
                    struck: 0.0,
                },
                ..rider
            };
            let mut struck = 0.0_f32;
            for _ in 0..8 {
                rider = walk(&arena, &cars, rider, Vec2::ZERO, 1);
                struck = struck.max(rider.momentum.struck);
            }
            assert!(struck > LETHAL_SMASH_SPEED, "{along} {across}: {struck}");
        }
    }
}

#[test]
fn trains_go_on_where_two_modules_meet_entry_to_entry() {
    // Two tracks heading away from the same point, as a network grows from its first station both
    // ways: one is turned round to run on from the other, and a car rolls from one onto the other.
    let east = Stretch {
        start: Vec3::ZERO,
        yaw: 0.0,
        length: 40.0,
        bend: 0.0,
    };
    let west = Stretch {
        yaw: core::f32::consts::PI,
        bend: 0.4,
        ..east
    };
    let rails = Track::new(vec![east, west]);
    assert_eq!(rails[0], east);
    let start = RailPlace {
        stretch: 0,
        along: 20.0,
    };
    let back = rail::moved(&rails, start, -50.0);
    assert_eq!(back.stretch, 1);
    assert!(rail::point(&rails, back).distance(west.point(30.0)) < 1e-3);
    assert!(rail::rolled(&rails, start, HALF, -30.0).is_some());

    // The first station of a grown network: from its platform, a train goes both ways.
    let network = crate::city::tunnel::network::generate(3, &Default::default());
    let map = network.map();
    let arena = crate::arena::Arena::new(&map);
    let first = arena.stops()[0];
    for way in [1.0, -1.0] {
        let far = rail::rolled(arena.rails(), first, HALF, way * 150.0);
        assert!(far.is_some(), "no way on {way}");
    }
}

/// A junction, its branch to the right, and tunnels on from both its ways; a tunnel before it.
fn junction(yaw: f32) -> Map {
    let mut map = Map::empty(Vec2::splat(300.0));
    let before = Module {
        kind: ModuleKind::StraightLong,
        at: Vec2::ZERO,
        height: 0.0,
        yaw,
    };
    let junction = Module::joined_to(ModuleKind::JunctionRight, before.portals()[1]);
    map.elements.push(Element::Module(before));
    map.elements.push(Element::Module(junction));
    for way in &junction.portals()[1..] {
        let on = Module::joined_to(ModuleKind::StraightLong, *way);
        map.elements.push(Element::Module(on));
    }
    map
}

#[test]
fn a_train_goes_the_way_the_switch_is_set_and_pushes_it_over_coming_back() {
    let arena = Arena::new(&junction(0.0));
    let mut track = arena.rails().clone();
    let [switch] = track.switches() else {
        panic!("one junction, one switch");
    };
    let (at, side) = (switch.at, switch.side);
    assert_eq!((at.x, side), (46.0, 1.0));
    let start = RailPlace {
        stretch: 0,
        along: 20.0,
    };
    let run = |track: &Track, from, by| rail::rolled(track, from, HALF, by).unwrap();
    // Straight on, then onto the branch, nine meters to the right.
    let straight = run(&track, start, 90.0);
    assert!(rail::point(&track, straight).z.abs() < 1e-3);
    track.set(0, true);
    assert!(track.is_set(0));
    let branch = run(&track, start, 90.0);
    assert!((rail::point(&track, branch).z - tunnel::BRANCH_OFFSET).abs() < 1e-3);
    // Only a train over it is on it: not one stopped before it, nor past it.
    assert_eq!(track.switches_under(start, HALF), []);
    assert_eq!(track.switches_under(branch, HALF), []);
    let over = run(&track, start, 20.0);
    assert_eq!(track.switches_under(over, HALF), [(0, true)]);

    // Set straight on behind a train on the branch: coming back, it is on its branch as soon as
    // its end reaches it, whatever the switch says, and it goes back the way it came.
    track.set(0, false);
    let mut middle = branch;
    let mut last = rail::car_place(&track, middle, METRO).position;
    while middle.stretch != 0 {
        middle = run(&track, middle, -0.1);
        for (switch, branch) in track.switches_under(middle, HALF) {
            track.set(switch, branch);
        }
        let place = rail::car_place(&track, middle, METRO).position;
        assert!(place.distance(last) < 0.15, "it jumped: {last} {place}");
        last = place;
    }
    assert!(track.is_set(0));
}

#[test]
fn a_switchs_lever_is_beside_the_track_within_reach_whichever_way_it_is_met() {
    for yaw in [0.0, 2.5] {
        let map = junction(yaw);
        // And met from a track laid the other way: the junction's rails are turned round.
        let mut turned = map.clone();
        let entry = match &map.elements[0] {
            Element::Module(before) => before.portals()[0],
            _ => unreachable!(),
        };
        let station = Module::joined_to(ModuleKind::StraightShort, entry);
        turned.elements.insert(0, Element::Module(station));
        for map in [map, turned] {
            let arena = Arena::new(&map);
            let [switch] = arena.rails().switches() else {
                panic!("one junction, one switch");
            };
            assert_eq!(switch.side, 1.0);
            // Standing before the switch, clear of a train there, a player reaches it, not through
            // a car stopped there.
            let stand = switch.stand();
            let feet = stand.transform_point(Vec3::new(-0.8, 0.0, 0.6));
            assert!(arena.has_room(feet, player::HEIGHT));
            let eye = feet + Vec3::Y * 1.6;
            let aim = (stand.transform_point(Vec3::Y * 0.9) - eye).normalize();
            assert_eq!(used_switch(&arena, [], eye, aim, None), Some(0));
            assert_eq!(used_switch(&arena, [], eye, aim, Some(0.2)), None);
            assert_eq!(used_switch(&arena, [], eye, -aim, None), None);
            // From where a passenger stands: through its car's wall, no.
            let car = CarPlace {
                position: switch.at - tunnel::heading(switch.yaw) * 5.0 + Vec3::Y * RAIL_TOP,
                yaw: switch.yaw,
                speed: 0.0,
                ..default()
            };
            let eye = stand.transform_point(Vec3::new(0.0, 2.6, 1.8));
            let aim = (stand.transform_point(Vec3::Y * 0.9) - eye).normalize();
            let cars = [(&car, &CarDoors::default())];
            assert_eq!(used_switch(&arena, [], eye, aim, None), Some(0));
            assert_eq!(used_switch(&arena, cars, eye, aim, None), None);
        }
    }
}

#[test]
fn a_slow_car_pushes_who_stands_on_its_track() {
    let arena = Arena::new(&crate::map::Map::empty(Vec2::splat(60.0)));
    let dt = 1.0 / 64.0;
    let mut place = CarPlace {
        speed: 1.0,
        ..default()
    };
    let nose = car::LENGTH / 2.0;
    let mut state = PlayerState {
        position: Position(Vec3::new(nose + 1.0, 0.0, 0.3)),
        ..default()
    };
    for _ in 0..64 * 5 {
        place.position.x += place.speed * dt;
        let doors = CarDoors::default();
        let near = blocking_cars([(&place, &doors)].into_iter(), state.position.0);
        let obstacles: Vec<_> = near.collect();
        let input = PlayerInput::default();
        state = step(input, state, &arena, obstacles.iter().copied(), dt);
    }
    let ahead = state.position.x - (place.position.x + nose);
    assert!((0.0..0.6).contains(&ahead), "{ahead}");
    assert_eq!(state.position.y, 0.0);
}

#[test]
fn the_handcar_is_as_its_layout_says_and_level_with_a_platform() {
    for kind in CarKind::ALL {
        let layout = kind.layout();
        let [rear, front] = layout.couplers[..] else {
            panic!("{kind:?}: {:?}", layout.couplers);
        };
        assert!((front.x - rear.x - kind.length()).abs() < 1e-4, "{kind:?}");
        assert_eq!(layout.floor(), METRO.layout().floor(), "{kind:?}");
        let half = Vec2::new(kind.length(), kind.width()) / 2.0 + 0.05;
        for corner in [layout.min, layout.max] {
            assert!(corner.xz().abs().cmple(half).all(), "{kind:?}: {corner}");
        }
        for mount in &layout.mounts {
            let foot = mount.center + Vec3::Y * 0.01;
            let on_the_front = matches!(mount.kind, MountKind::Horn | MountKind::Headlamp);
            let outside = kind.is_closed() && on_the_front;
            assert_ne!(inside(kind, foot), outside, "{kind:?}: {mount:?}");
        }
    }
    let handcar = CarKind::Handcar;
    assert!(METRO.is_closed() && !handcar.is_closed());
    // Whoever stands on it rides it, to its edge, and nobody beside it.
    let deck = |x: f32, z: f32| carries(handcar, Vec3::new(x, handcar.layout().floor(), z));
    assert!(deck(1.4, 1.1) && deck(-1.4, -1.1));
    assert!(!deck(0.0, 1.7) && !deck(2.0, 0.0));
    // What a pallet weighs and where its parts sit is told from the same places.
    let deck = PropKind::Pallet.definition().shape.size();
    assert_eq!(deck.x, handcar.length() - 0.2);
    for car in [handcar, METRO] {
        for part in [PropKind::Pump, PropKind::Charger, PropKind::Engine] {
            assert!(seat(car, part).is_some_and(|at| is_seated(car, part, at)));
        }
    }
    // Whoever charges on it stands on it, clear of the pump.
    let there = seats(handcar, PropKind::Charger).next().unwrap();
    let feet = battery::stands_at((there.translation, there.rotation)).unwrap();
    let pump = PropKind::Pump.definition().shape.size() / 2.0;
    assert!(carries(handcar, feet) && feet.z - player::RADIUS > pump.z);
}

#[test]
fn whoever_faces_the_pump_from_an_end_of_it_pushes_the_other_way() {
    let place = CarPlace {
        position: Vec3::new(4.0, 0.2, -9.0),
        yaw: 0.8,
        kind: CarKind::Handcar,
        ..default()
    };
    let floor = place.kind.layout().floor();
    let pushed = |place: &CarPlace, feet: Vec3, at: Vec3| {
        let eye = place.to_world(player::eye_position(feet, Stance::Standing));
        let aim = (place.to_world(at) - eye).normalize();
        pump::pushes(place, feet, eye, aim)
    };
    let (rear, front) = (Vec3::new(-1.2, floor, 0.0), Vec3::new(1.2, floor, 0.1));
    let handle = |side: f32| Vec3::new(0.8 * side, floor + 0.95, 0.0);
    assert_eq!(pushed(&place, rear, handle(-1.0)), Some(1.0));
    assert_eq!(pushed(&place, front, handle(1.0)), Some(-1.0));
    // Not looking away, nor from beside it, nor the metro's car, which has none.
    assert_eq!(pushed(&place, rear, rear + Vec3::new(-3.0, 1.0, 0.0)), None);
    let beside = Vec3::new(0.0, floor, -0.9);
    assert_eq!(pushed(&place, beside, handle(1.0)), None);
    let metro = CarPlace {
        kind: METRO,
        ..place
    };
    assert_eq!(pushed(&metro, rear, handle(-1.0)), None);
}

#[test]
fn two_pump_a_handcar_faster_than_one_and_it_stops_by_itself() {
    let rails = straight_then_bend(Vec3::ZERO, 2000.0);
    let start = motion::Run {
        middle: RailPlace {
            stretch: 0,
            along: 1000.0,
        },
        speed: 0.0,
    };
    let pumped = |cars: &[CarKind], hands, run, way, seconds: usize| {
        (0..64 * seconds).fold(run, |run, _| {
            motion::pumped(&rails, cars, hands, run, way, DT)
        })
    };
    let alone = &[CarKind::Handcar];
    let one = pumped(alone, 1, start, 1.0, 10);
    assert_eq!(one.speed, motion::PUMPED[0]);
    assert_eq!(pumped(alone, 2, one, -1.0, 10).speed, motion::PUMPED[1]);
    assert_eq!(pumped(alone, 1, start, -1.0, 10).speed, -motion::PUMPED[0]);
    // A metro car takes its time.
    let heavy = [1, 2].map(|hands| pumped(&[METRO], hands, start, 1.0, 5).speed);
    assert!(heavy[0] > 2.5 && heavy[0] < 4.5, "{heavy:?}");
    assert!(
        heavy[1] > heavy[0] && heavy[1] < motion::PUMPED[1],
        "{heavy:?}"
    );
    // Left alone, faster than a hand then slower, it stops within some ten seconds.
    let coasts = pumped(alone, 0, one, 0.0, 3);
    let still = (0..64 * 6).fold(coasts, |run, _| {
        motion::advanced(&rails, &[], alone, run, 0.0, DT)
    });
    assert!(coasts.speed < 2.5 && coasts.speed > 1.5, "{coasts:?}");
    assert_eq!(still.speed, 0.0);
}
