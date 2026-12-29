//! The modules as a network meets them: each says where its track leads, opens on the standard
//! profile at every portal, joins any other with no gap, and lets a train through.

use bevy::math::{Vec2, Vec3};
use core::f32::consts::{PI, TAU};

use super::*;
use crate::arena::Arena;
use crate::city::{Element, Module, Part, PartShape, Solid, frame, turn_by};
use crate::map::Map;
use crate::player;

/// A map holding `modules` alone, wide enough for them.
fn map_of(modules: &[Module]) -> Map {
    let mut map = Map::empty(Vec2::splat(400.0));
    map.elements = modules.iter().copied().map(Element::Module).collect();
    map
}

fn alone(kind: ModuleKind) -> Module {
    Module {
        kind,
        at: Vec2::ZERO,
        height: 0.0,
        yaw: 0.0,
    }
}

/// An angle within `(-PI, PI]`.
fn wrapped(angle: f32) -> f32 {
    let a = angle.rem_euclid(TAU);
    if a > PI { a - TAU } else { a }
}

fn same_angle(a: f32, b: f32) -> bool {
    wrapped(a - b).abs() < 1e-3
}

#[test]
fn every_module_is_a_map_of_parts_with_a_shell_and_a_track() {
    for &kind in ModuleKind::ALL {
        let file =
            Map::from_ron(kind.file()).unwrap_or_else(|error| panic!("{}: {error}", kind.name()));
        assert!(
            file.elements.iter().all(|e| matches!(e, Element::Part(_))),
            "{kind:?} is made of parts only"
        );
        let shapes = || kind.parts().map(|part| part.shape);
        assert!(
            shapes().any(|s| matches!(s, PartShape::Bore { .. })),
            "{kind:?}"
        );
        assert!(!kind.rails().is_empty(), "{kind:?}");
        assert_eq!(ModuleKind::ALL[kind as usize], kind);
    }
}

#[test]
fn the_portals_say_where_the_track_leads() {
    for &kind in ModuleKind::ALL {
        let portals = kind.portals();
        let entry = portals
            .iter()
            .find(|portal| portal.at.length() < 1e-4)
            .unwrap_or_else(|| panic!("{kind:?} has no entry at its origin"));
        assert!(same_angle(entry.yaw, PI), "{kind:?}: its entry faces -x");
        let mut exits: Vec<f32> = portals
            .iter()
            .filter(|portal| portal.at.length() >= 1e-4)
            .map(|portal| wrapped(portal.yaw))
            .collect();
        let mut expected: Vec<f32> = kind.course().exits().to_vec();
        exits.sort_by(f32::total_cmp);
        expected.sort_by(f32::total_cmp);
        assert_eq!(exits.len(), expected.len(), "{kind:?}: {exits:?}");
        for (exit, want) in exits.iter().zip(&expected) {
            assert!(same_angle(*exit, *want), "{kind:?}: an exit faces {exit}");
        }
        for portal in &portals {
            assert!(
                portal.at.y.abs() < 1e-4,
                "{kind:?}: portals are on the floor"
            );
        }
    }
}

/// The rails of a module from where `from` (a point and a yaw) is, along every way it can go:
/// each path ends where no rail goes on.
fn paths(rails: &[Stretch], from: (Vec3, f32)) -> Vec<Vec<Stretch>> {
    let next: Vec<&Stretch> = rails
        .iter()
        .filter(|rail| rail.start.distance(from.0) < 0.01 && same_angle(rail.yaw, from.1))
        .collect();
    if next.is_empty() {
        return vec![Vec::new()];
    }
    next.into_iter()
        .flat_map(|rail| {
            paths(rails, rail.end()).into_iter().map(|mut rest| {
                rest.insert(0, *rail);
                rest
            })
        })
        .collect()
}

#[test]
fn the_track_runs_from_the_entry_to_every_exit() {
    for &kind in ModuleKind::ALL {
        let rails = kind.rails();
        let ways = paths(&rails, (Vec3::ZERO, 0.0));
        let used: usize = rails
            .iter()
            .filter(|rail| ways.iter().any(|way| way.contains(rail)))
            .count();
        assert_eq!(
            used,
            rails.len(),
            "{kind:?}: a rail leads nowhere from the entry"
        );
        let exits: Vec<Portal> = kind
            .portals()
            .into_iter()
            .filter(|portal| portal.at.length() >= 1e-4)
            .collect();
        for exit in &exits {
            let reached = ways.iter().any(|way| {
                way.last().is_some_and(|rail| {
                    let (end, yaw) = rail.end();
                    end.distance(exit.at) < 0.01 && same_angle(yaw, exit.yaw)
                })
            });
            assert!(reached, "{kind:?}: no track out through {exit:?}");
        }
        // A way that ends at no exit ends at a dead end's stop.
        for way in &ways {
            let (end, _) = way.last().map_or((Vec3::ZERO, 0.0), Stretch::end);
            let at_exit = exits.iter().any(|exit| exit.at.distance(end) < 0.01);
            assert!(at_exit || kind.course().exits().is_empty(), "{kind:?}");
        }
    }
}

/// The corners of a box turned by `yaw`.
fn corners(center: Vec3, size: Vec3, yaw: f32) -> impl Iterator<Item = Vec3> {
    let half = size / 2.0;
    (0..8).map(move |i| {
        let local = Vec3::new(
            if i & 1 == 0 { -half.x } else { half.x },
            if i & 2 == 0 { -half.y } else { half.y },
            if i & 4 == 0 { -half.z } else { half.z },
        );
        let flat = turn_by(Vec2::new(local.x, local.z), yaw);
        center + Vec3::new(flat.x, local.y, flat.y)
    })
}

/// How far `point` is beyond the plane of `portal`, out of its module.
fn beyond(portal: &Portal, point: Vec3) -> f32 {
    (point - portal.at).dot(portal.out())
}

/// What a module draws, in the world.
#[derive(Default)]
struct Faces(Vec<[Vec3; 4]>);

impl crate::city::Canvas for Faces {
    fn quad(&mut self, _material: crate::city::Material, corners: [Vec3; 4]) {
        self.0.push(corners);
    }
}

#[test]
fn nothing_of_a_module_reaches_past_its_portals() {
    for &kind in ModuleKind::ALL {
        let map = map_of(&[alone(kind)]);
        let mut faces = Faces::default();
        let frame = crate::city::build(&map, &mut faces);
        for portal in kind.portals() {
            for quad in &faces.0 {
                for corner in quad {
                    // A thin box laid along a bend's chord strays by its thickness and the turn.
                    let past = beyond(&portal, *corner);
                    assert!(past < 5e-3, "{kind:?}: a face {past} m past {portal:?}");
                }
            }
            // A bent piece's box may stray a few centimeters past its end, where the next
            // module's shell is as thick.
            for solid in &frame.solids {
                let Solid::Block { center, size, yaw } = *solid else {
                    continue;
                };
                for corner in corners(center, size, yaw) {
                    let past = beyond(&portal, corner);
                    assert!(past < 0.3, "{kind:?}: a box {past} m past {portal:?}");
                }
            }
        }
    }
}

/// A standing body's feet `side` meters to the right of `portal` and `inward` meters into its
/// module, on its floor.
fn feet_at(portal: &Portal, side: f32, inward: f32) -> Vec3 {
    portal.at - portal.out() * inward + right_of(portal.yaw + PI) * side
}

/// Checks the opening of the tunnel around `portal`, `inward` meters in (negative: beyond it, in
/// the next module): its floor, its walls and its ceiling are where the profile has them.
fn check_opening(arena: &Arena, portal: &Portal, inward: f32, what: &str) {
    let floor = portal.at.y;
    let reach = HALF_WIDTH - player::RADIUS - 0.05;
    for i in 0..=8 {
        let side = -reach + 2.0 * reach * i as f32 / 8.0;
        let feet = feet_at(portal, side, inward);
        assert!(
            (arena.ground(feet + Vec3::Y * 0.1) - floor).abs() < 1e-3,
            "{what}: no floor at {side} m"
        );
        assert!(
            arena.has_room(feet, player::HEIGHT),
            "{what}: no room at {side} m"
        );
    }
    for side in [-1.0, 1.0] {
        // Feet pressed into a wall are pushed back to the profile's wall.
        let pressed = feet_at(portal, side * (HALF_WIDTH - 0.1), inward);
        let back = arena.clamp(pressed);
        let from_middle = (back - feet_at(portal, 0.0, inward)).length();
        assert!(
            (from_middle - (HALF_WIDTH - player::RADIUS)).abs() < 0.08,
            "{what}: the wall on side {side} is {from_middle} m from the middle"
        );
    }
    let middle = feet_at(portal, 0.0, inward);
    let ceiling = arena.ceiling(Vec2::new(middle.x, middle.z), floor, player::HEIGHT);
    assert!(
        ceiling.is_some_and(|c| (c - floor - HEIGHT).abs() < 1e-3),
        "{what}: the ceiling is at {ceiling:?}"
    );
}

#[test]
fn every_portal_opens_on_the_standard_profile() {
    for &kind in ModuleKind::ALL {
        let arena = Arena::new(&map_of(&[alone(kind)]));
        for portal in kind.portals() {
            for inward in [0.3, 1.0] {
                check_opening(&arena, &portal, inward, &format!("{kind:?} at {portal:?}"));
            }
        }
    }
}

#[test]
fn any_two_modules_join_with_no_gap() {
    for &a in ModuleKind::ALL {
        let first = alone(a);
        for (n, exit) in first.portals().into_iter().enumerate().skip(1) {
            for &b in ModuleKind::ALL {
                let second = Module::joined_to(b, exit);
                // The second's entry is the first's exit, facing it.
                let entry = second.portals()[0];
                assert!(entry.at.distance(exit.at) < 1e-3);
                assert!(same_angle(entry.yaw, exit.yaw + PI));
                let arena = Arena::new(&map_of(&[first, second]));
                let what = format!("{a:?} (exit {n}) then {b:?}");
                for inward in [0.6, 0.0, -0.6] {
                    check_opening(&arena, &exit, inward, &what);
                }
            }
        }
    }
}

/// A car's box in the world: its middle, size and yaw.
struct Car {
    center: Vec3,
    size: Vec3,
    yaw: f32,
}

/// Where `s` meters along `way` is, and which way it heads (beyond its ends, straight on).
fn along(way: &[Stretch], mut s: f32) -> (Vec3, f32) {
    for rail in way {
        if s <= rail.length {
            return (
                rail.point(s.max(0.0).min(rail.length)),
                rail.yaw_at(s.max(0.0)),
            );
        }
        s -= rail.length;
    }
    let (end, yaw) = way.last().map_or((Vec3::ZERO, 0.0), Stretch::end);
    (end + heading(yaw) * s, yaw)
}

/// The car whose front bogie is `s` meters along `way`: its axis runs between its bogies, which
/// are on the rails, so that it cuts inside a bend at its middle and overhangs at its ends.
fn car_at(way: &[Stretch], s: f32) -> Car {
    let (front, _) = along(way, s);
    let (rear, _) = along(way, s - car::BOGIES);
    let axis = (front - rear).normalize();
    let middle = (front + rear) / 2.0;
    Car {
        center: middle + Vec3::Y * (RAIL_TOP + car::HEIGHT / 2.0 + 0.05),
        size: Vec3::new(car::LENGTH, car::HEIGHT - 0.1, car::WIDTH),
        yaw: (-axis.z).atan2(axis.x),
    }
}

/// Whether two boxes turned around the vertical axis overlap (by more than `margin` meters).
fn overlap(a: (Vec3, Vec3, f32), b: (Vec3, Vec3, f32), margin: f32) -> bool {
    let (ca, ha, ya) = a;
    let (cb, hb, yb) = b;
    if (ca.y - cb.y).abs() >= ha.y + hb.y - margin {
        return false;
    }
    let axes = [ya, ya + PI / 2.0, yb, yb + PI / 2.0].map(|yaw| turn_by(Vec2::X, yaw));
    let offset = Vec2::new(cb.x - ca.x, cb.z - ca.z);
    let extent = |half: Vec3, yaw: f32, axis: Vec2| {
        let (x, z) = (turn_by(Vec2::X, yaw), turn_by(Vec2::Y, yaw));
        half.x * x.dot(axis).abs() + half.z * z.dot(axis).abs()
    };
    axes.iter()
        .all(|&axis| offset.dot(axis).abs() < extent(ha, ya, axis) + extent(hb, yb, axis) - margin)
}

/// Where `point` is across the shell `bore`, if it is within the shell's reach (along it, and no
/// further aside than its walls) but outside the profile drawn inside it.
fn outside_the_profile(bore: &Stretch, point: Vec3) -> Option<Vec2> {
    let pieces = 200;
    let (s, _) = (0..=pieces)
        .map(|i| bore.length * i as f32 / pieces as f32)
        .map(|s| (s, bore.point(s).with_y(0.0).distance(point.with_y(0.0))))
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    if s <= 0.0 || s >= bore.length {
        return None;
    }
    let side = (point - bore.point(s)).dot(right_of(bore.yaw_at(s)));
    if side.abs() > HALF_WIDTH + LINING {
        // Beside this shell: in another.
        return None;
    }
    let up = point.y - bore.start.y;
    let local = Vec2::new(side, up);
    // Inside a convex profile: on the inner side of every edge (counter-clockwise from the left
    // wall's foot, round the vault, the inside is to the right of each edge going round).
    let mut edges: Vec<(Vec2, Vec2)> = PROFILE.windows(2).map(|w| (w[0], w[1])).collect();
    edges.push((PROFILE[5], PROFILE[0]));
    let inside = edges.iter().all(|&(a, b)| {
        let edge = b - a;
        let to = local - a;
        edge.perp_dot(to) <= 0.0
    });
    (!inside).then_some(local)
}

#[test]
fn a_train_clears_every_module() {
    for &kind in ModuleKind::ALL {
        let parts: Vec<Part> = kind.parts().copied().collect();
        let solids = frame(&map_of(&[alone(kind)])).solids;
        let bores: Vec<Stretch> = parts
            .iter()
            .filter(|part| matches!(part.shape, PartShape::Bore { .. }))
            .filter_map(Part::stretch)
            .collect();
        for way in paths(&kind.rails(), (Vec3::ZERO, 0.0)) {
            let length: f32 = way.iter().map(|rail| rail.length).sum();
            // From the car's rear bogie at the entry to its front at the end of the track: past
            // an exit, into the next module; at a dead end, until its coupler meets the stop, as
            // a train does (see `rail::rolled`).
            let end = if kind.course().exits().is_empty() {
                length - (car::LENGTH - car::BOGIES) / 2.0
            } else {
                length
            };
            let mut s = car::BOGIES;
            while s <= end {
                let car = car_at(&way, s);
                let body = (car.center, car.size / 2.0, car.yaw);
                for solid in &solids {
                    if let Solid::Block { center, size, yaw } = *solid {
                        assert!(
                            !overlap(body, (center, size / 2.0, yaw), 0.02),
                            "{kind:?}: a car {s} m in meets {solid:?}"
                        );
                    }
                }
                for part in &parts {
                    let solid_or_drawn = matches!(
                        part.shape,
                        PartShape::Box { .. }
                            | PartShape::Collider { .. }
                            | PartShape::Model { .. }
                            | PartShape::Slope { .. }
                    );
                    if solid_or_drawn {
                        assert!(
                            !overlap(body, part.bounds(), 0.02),
                            "{kind:?}: a car {s} m in meets {part:?}"
                        );
                    }
                }
                for corner in corners(car.center, car.size, car.yaw) {
                    for bore in &bores {
                        if let Some(local) = outside_the_profile(bore, corner) {
                            panic!("{kind:?}: a car {s} m in leaves the profile at {local}");
                        }
                    }
                }
                s += 0.5;
            }
        }
    }
}

#[test]
fn a_module_placed_anywhere_is_the_same_module() {
    let kind = ModuleKind::ALL[0];
    let here = alone(kind);
    let there = Module {
        at: Vec2::new(30.0, -12.0),
        height: 4.0,
        yaw: 0.9,
        ..here
    };
    let (a, b) = (
        frame(&map_of(&[here])).rails,
        frame(&map_of(&[there])).rails,
    );
    assert_eq!(a.len(), b.len());
    for (a, b) in a.iter().zip(&b) {
        let moved = a.placed(there.pivot(), there.yaw);
        assert!(moved.start.distance(b.start) < 1e-4 && same_angle(moved.yaw, b.yaw));
    }
    assert_eq!(there.rails(), b);
}

#[test]
fn the_floor_holds_a_body_up_everywhere_along_the_track() {
    // Raised off the map's flat floor: only the module's own floor holds anyone up.
    let lift = 3.0;
    for &kind in ModuleKind::ALL {
        let module = Module {
            height: lift,
            ..alone(kind)
        };
        let arena = Arena::new(&map_of(&[module]));
        for way in paths(&module.rails(), (module.pivot(), 0.0)) {
            for rail in &way {
                let steps = (rail.length / 0.5).ceil() as usize;
                for i in 0..=steps {
                    // Not on the end's plane itself, where the next module's floor takes over.
                    let s = 0.02 + (rail.length - 0.04) * i as f32 / steps as f32;
                    for k in 0..=12 {
                        let side = -3.0 + 0.5 * k as f32;
                        let feet = rail.beside(s, side, 0.05);
                        let ground = arena.ground(feet);
                        assert!(
                            ground >= lift - 1e-3,
                            "{kind:?}: no floor {s} m along, {side} m aside ({ground})"
                        );
                    }
                }
            }
        }
    }
}

/// The pace the legs of [`walk`] are timed at, in meters per second.
const TIMED_AT: f32 = 6.0;

/// Walks a player from `feet` towards each of `legs` in turn (a direction on the ground plane and
/// how long, at [`TIMED_AT`]), in `arena`.
fn walk(arena: &Arena, feet: Vec3, legs: &[(Vec2, f32)]) -> Vec3 {
    use crate::player::{PlayerState, step};
    use crate::protocol::{Actions, PlayerInput, Position};
    let dt = 1.0 / 64.0;
    let mut state = PlayerState {
        position: Position(feet),
        ..Default::default()
    };
    for &(direction, seconds) in legs {
        let input = PlayerInput::new(direction.normalize(), Actions::NONE);
        for _ in 0..(seconds * TIMED_AT / crate::player::WALK_SPEED / dt) as usize {
            state = step(input, state, arena, core::iter::empty(), dt);
        }
    }
    state.position.0
}

#[test]
fn the_stairs_of_a_station_lead_from_the_track_onto_the_platform_and_back() {
    for kind in [ModuleKind::StationSide, ModuleKind::StationAbandoned] {
        let arena = Arena::new(&map_of(&[alone(kind)]));
        let stairs = kind
            .parts()
            .filter(|part| matches!(part.shape, PartShape::Slope { .. }))
            .count();
        assert_eq!(stairs, 2, "{kind:?}: a flight at each end of the platform");
        // From the track bed at the near end, up the flight along the back wall.
        let up = walk(&arena, Vec3::new(6.8, 0.0, 7.2), &[(Vec2::X, 1.0)]);
        assert!(
            (up.y - PLATFORM_HEIGHT).abs() < 0.05 && up.x > 10.0,
            "{kind:?}: stopped at {up} on the way up"
        );
        // Along the platform, away from the back wall and what lies by it.
        let along = walk(&arena, up, &[(Vec2::new(0.5, -1.0), 0.65), (Vec2::X, 6.0)]);
        assert!(
            (along.y - PLATFORM_HEIGHT).abs() < 0.05 && along.x > 45.0,
            "{kind:?}: stopped at {along} along the platform"
        );
        // Down the far flight, back onto the track bed.
        // Past the rubble and the rooms by the wall, then behind them to the flight.
        let down = walk(
            &arena,
            along,
            &[(Vec2::X, 3.0), (Vec2::Y, 0.7), (Vec2::X, 1.5)],
        );
        assert!(
            down.y.abs() < 0.05 && down.x > 72.0,
            "{kind:?}: stopped at {down} on the way down"
        );
    }
}
