//! Where trains stand on the rails: a place along the track, and the cars it puts there.
//!
//! The map's rails are stretches (see [`Stretch`]), which the modules lay end to end: a place is a
//! stretch and a distance along it, and moving along the track goes on into the stretch that
//! starts where one ends (the first one listed at a switch: who chooses at a junction is for later).
//! A car stands on two points of the track, its bogies' pivots, [`car::BOGIES`] apart: its front
//! one leads through a bend.

use bevy::math::Vec3;

use super::CarPlace;
use crate::city::tunnel::{RAIL_TOP, Stretch, car};

/// Two stretches meet when one starts this close to where the other ends, in meters...
const JOINT: f32 = 0.05;
/// ...heading the same way within this, in radians.
const JOINT_TURN: f32 = 0.05;
/// How far from the track a train placed by a map may be and still stand on it, in meters.
pub const REACH: f32 = 4.0;
/// How finely the track is searched for the place nearest a point, in meters.
const SEARCH_STEP: f32 = 0.5;

/// A place on the track: a stretch of the map's rails (its index) and how far along it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RailPlace {
    pub stretch: usize,
    pub along: f32,
}

/// Where the track is at `place`, on the floor between the rails.
pub fn point(rails: &[Stretch], place: RailPlace) -> Vec3 {
    rails[place.stretch].point(place.along)
}

/// The place on the track nearest `point`, if one is within `reach` meters of it.
pub fn snap(rails: &[Stretch], point: Vec3, reach: f32) -> Option<RailPlace> {
    let distance = |stretch: &Stretch, s: f32| stretch.point(s).distance(point);
    rails
        .iter()
        .enumerate()
        .map(|(index, stretch)| {
            // Coarsely along it, then finely around the nearest step.
            let steps = (stretch.length / SEARCH_STEP).ceil().max(1.0) as usize;
            let coarse = (0..=steps)
                .map(|i| (i as f32 * stretch.length / steps as f32).min(stretch.length))
                .min_by(|&a, &b| distance(stretch, a).total_cmp(&distance(stretch, b)))
                .unwrap_or(0.0);
            let fine = (-50..=50)
                .map(|i| (coarse + i as f32 * SEARCH_STEP / 50.0).clamp(0.0, stretch.length))
                .min_by(|&a, &b| distance(stretch, a).total_cmp(&distance(stretch, b)))
                .unwrap_or(coarse);
            (
                RailPlace {
                    stretch: index,
                    along: fine,
                },
                distance(stretch, fine),
            )
        })
        .filter(|&(_, distance)| distance <= reach)
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(place, _)| place)
}

/// The rails, each turned to run on from the one it meets: a module laid with its entry on another's
/// entry (the first station's, which a network grows from both ways) has its track start where the
/// other's starts, and a train going from one to the other would find no way on.
pub fn end_to_end(mut rails: Vec<Stretch>) -> Vec<Stretch> {
    let meet = |a: (Vec3, f32), b: (Vec3, f32)| {
        a.0.distance(b.0) < JOINT && turn_between(a.1, b.1) < JOINT_TURN
    };
    let mut settled = vec![false; rails.len()];
    for root in 0..rails.len() {
        if settled[root] {
            continue;
        }
        settled[root] = true;
        let mut reached = vec![root];
        while let Some(a) = reached.pop() {
            let start = (rails[a].start, rails[a].yaw);
            let end = rails[a].end();
            let back = |(at, yaw): (Vec3, f32)| (at, yaw + core::f32::consts::PI);
            for b in 0..rails.len() {
                if settled[b] {
                    continue;
                }
                let (b_start, b_end) = ((rails[b].start, rails[b].yaw), rails[b].end());
                let backwards = meet(b_end, back(end)) || meet(b_start, back(start));
                if backwards {
                    rails[b] = rails[b].reversed();
                }
                if backwards || meet(b_start, end) || meet(b_end, start) {
                    settled[b] = true;
                    reached.push(b);
                }
            }
        }
    }
    rails
}

/// The stretch that goes on from where `stretch` ends, if any.
fn next(rails: &[Stretch], stretch: usize) -> Option<usize> {
    let (end, yaw) = rails[stretch].end();
    rails.iter().position(|other| {
        other.start.distance(end) < JOINT && turn_between(other.yaw, yaw) < JOINT_TURN
    })
}

/// The stretch that ends where `stretch` starts, if any.
fn previous(rails: &[Stretch], stretch: usize) -> Option<usize> {
    let start = rails[stretch].start;
    rails.iter().position(|other| {
        let (end, yaw) = other.end();
        end.distance(start) < JOINT && turn_between(rails[stretch].yaw, yaw) < JOINT_TURN
    })
}

/// How far apart two headings are, in radians, the shortest way round.
fn turn_between(a: f32, b: f32) -> f32 {
    let turn = (a - b).rem_euclid(core::f32::consts::TAU);
    turn.min(core::f32::consts::TAU - turn)
}

/// The place `by` meters further along the track from `place` (backwards if negative), stopping at
/// the end of the track.
pub fn moved(rails: &[Stretch], place: RailPlace, by: f32) -> RailPlace {
    travel(rails, place, by).0
}

/// The place `by` meters further along the track from `place`, stopping at the end of the track,
/// and how far short of it that left it, in meters.
fn travel(rails: &[Stretch], place: RailPlace, by: f32) -> (RailPlace, f32) {
    let RailPlace {
        mut stretch,
        mut along,
    } = place;
    along += by;
    // Every stretch at most once each way: a loop of the track can't hold it for ever.
    for _ in 0..=rails.len() {
        let length = rails[stretch].length;
        if along > length {
            let Some(after) = next(rails, stretch) else {
                break;
            };
            along -= length;
            stretch = after;
        } else if along < 0.0 {
            let Some(before) = previous(rails, stretch) else {
                break;
            };
            stretch = before;
            along += rails[stretch].length;
        } else {
            break;
        }
    }
    let length = rails[stretch].length;
    let clamped = along.clamp(0.0, length);
    (
        RailPlace {
            stretch,
            along: clamped,
        },
        (along - clamped).abs(),
    )
}

/// Where a train of `cars` cars whose middle is at `middle` has it after rolling `by` meters, if
/// the track goes on that far: its leading coupler never leaves it (a dead end's rail ends where a
/// front stops).
pub fn rolled(rails: &[Stretch], middle: RailPlace, cars: u8, by: f32) -> Option<RailPlace> {
    let next = moved(rails, middle, by);
    let leading = (f32::from(cars) * car::LENGTH / 2.0).copysign(by);
    (travel(rails, next, leading).1 < 1e-4).then_some(next)
}

/// The place `by` meters further along the track from `place`, if the track goes on that far.
pub fn reached(rails: &[Stretch], place: RailPlace, by: f32) -> Option<RailPlace> {
    let (place, short) = travel(rails, place, by);
    (short < 1e-4).then_some(place)
}

/// Whether a train of `cars` cars whose middle is at `middle` stands whole on the track: both its
/// couplers on it.
pub fn fits(rails: &[Stretch], middle: RailPlace, cars: u8) -> bool {
    let half = f32::from(cars) * car::LENGTH / 2.0;
    [half, -half]
        .into_iter()
        .all(|by| travel(rails, middle, by).1 < 1e-4)
}

/// Where a car whose middle is at `middle` on the track stands: between its bogies' pivots, half
/// [`car::BOGIES`] ahead and behind, on the rail tops, turned from the rear one to the front one.
pub fn car_place(rails: &[Stretch], middle: RailPlace) -> CarPlace {
    let front = point(rails, moved(rails, middle, car::BOGIES / 2.0));
    let rear = point(rails, moved(rails, middle, -car::BOGIES / 2.0));
    let along = front - rear;
    let yaw = if along.length_squared() > 1e-6 {
        f32::atan2(-along.z, along.x)
    } else {
        rails[middle.stretch].yaw_at(middle.along)
    };
    CarPlace {
        position: (front + rear) / 2.0 + Vec3::Y * RAIL_TOP,
        yaw,
        speed: 0.0,
    }
}

/// The places of a train of `cars` cars whose middle is at `middle`: its front car first, along
/// the track, each [`car::LENGTH`] behind the one before.
pub fn train_places(rails: &[Stretch], middle: RailPlace, cars: u8) -> Vec<CarPlace> {
    let first = (f32::from(cars) - 1.0) * car::LENGTH / 2.0;
    (0..cars)
        .map(|index| {
            let along = first - f32::from(index) * car::LENGTH;
            car_place(rails, moved(rails, middle, along))
        })
        .collect()
}
