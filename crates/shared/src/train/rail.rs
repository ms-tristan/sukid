//! Where trains stand on the rails: a place along the track, and the cars it puts there.
//!
//! The map's rails are stretches (see [`Stretch`]), which the modules lay end to end: a place is a
//! stretch and a distance along it, and moving along the track goes on into the stretch that
//! starts where one ends: at a junction, the one its [`Switch`] is set to (see [`Track`]).
//! A car stands on two points of the track, its bogies' pivots, [`CarKind::bogies`] apart: its front
//! one leads through a bend.

use bevy::math::Vec3;
use core::ops::Deref;
use serde::{Deserialize, Serialize};

use super::{CarKind, CarPlace, Switch};
use crate::city::tunnel::{RAIL_TOP, Stretch};

/// Two stretches meet when one starts this close to where the other ends, in meters...
const JOINT: f32 = 0.05;
/// ...heading the same way within this, in radians.
const JOINT_TURN: f32 = 0.05;
/// How far from the track a train placed by a map may be and still stand on it, in meters.
pub const REACH: f32 = 4.0;
/// How finely the track is searched for the place nearest a point, in meters.
const SEARCH_STEP: f32 = 0.5;

/// A place on the track: a stretch of the map's rails (its index) and how far along it.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct RailPlace {
    pub stretch: usize,
    pub along: f32,
}

/// The rails, each running on from the one it meets, and which one it goes on into: at a junction,
/// its switch says. The arena's is as the map lays it, every switch straight on; the server keeps
/// its own as players set it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    stretches: Vec<Stretch>,
    /// The stretch each one goes on into, and the one it comes from, if any.
    after: Vec<Option<usize>>,
    before: Vec<Option<usize>>,
    switches: Vec<Switch>,
}

impl Deref for Track {
    type Target = [Stretch];

    fn deref(&self) -> &[Stretch] {
        &self.stretches
    }
}

impl Track {
    /// The track `rails` make, every switch straight on: onto the first listed of its two ways.
    pub fn new(rails: Vec<Stretch>) -> Self {
        let rails = end_to_end(rails);
        let mut track = Self::default();
        for (index, stretch) in rails.iter().enumerate() {
            let after: Vec<usize> = (0..rails.len())
                .filter(|&other| goes_on(stretch, &rails[other]))
                .collect();
            let before: Vec<usize> = (0..rails.len())
                .filter(|&other| goes_on(&rails[other], stretch))
                .collect();
            track.after.push(after.first().copied());
            track.before.push(before.first().copied());
            for (ways, forwards) in [(after, true), (before, false)] {
                if let [straight, branch, ..] = ways[..] {
                    let switch = Switch::new(&rails, index, [straight, branch], forwards);
                    track.switches.push(switch);
                }
            }
        }
        track.stretches = rails;
        track
    }

    /// The junctions' switches, in an order that every machine shares.
    pub fn switches(&self) -> &[Switch] {
        &self.switches
    }

    /// Sets the `index`th switch onto its branch, or straight on.
    pub fn set(&mut self, index: usize, branch: bool) {
        if let Some(switch) = self.switches.get(index) {
            let way = Some(switch.ways[usize::from(branch)]);
            match switch.forwards {
                true => self.after[switch.stem] = way,
                false => self.before[switch.stem] = way,
            }
        }
    }

    /// Whether the `index`th switch is set onto its branch.
    pub fn is_set(&self, index: usize) -> bool {
        self.switches.get(index).is_some_and(|switch| {
            let way = match switch.forwards {
                true => self.after[switch.stem],
                false => self.before[switch.stem],
            };
            way == Some(switch.ways[1])
        })
    }

    /// The switches under a train reaching `half` from its middle, at `middle`, and whether it stands
    /// on their branch. One rolling out of a branch is on it whatever its switch says: its wheels
    /// push it over.
    pub fn switches_under(&self, middle: RailPlace, half: f32) -> Vec<(usize, bool)> {
        let mut joints = Vec::new();
        for (left, links) in [
            (self[middle.stretch].length - middle.along, &self.after),
            (middle.along, &self.before),
        ] {
            let (mut left, mut here) = (half - left, middle.stretch);
            while left > 0.0
                && let Some(next) = links[here]
                && joints.len() <= self.len()
            {
                joints.push([here, next]);
                left -= self[next].length;
                here = next;
            }
        }
        (self.switches.iter().enumerate())
            .filter_map(|(index, switch)| {
                let way = switch.ways.iter().position(|&way| {
                    joints.contains(&[switch.stem, way]) || joints.contains(&[way, switch.stem])
                })?;
                Some((index, way == 1))
            })
            .collect()
    }
}

/// Whether `b` starts where `a` ends, heading the same way.
fn goes_on(a: &Stretch, b: &Stretch) -> bool {
    let (end, yaw) = a.end();
    b.start.distance(end) < JOINT && turn_between(b.yaw, yaw) < JOINT_TURN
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
fn end_to_end(mut rails: Vec<Stretch>) -> Vec<Stretch> {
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

/// How far apart two headings are, in radians, the shortest way round.
fn turn_between(a: f32, b: f32) -> f32 {
    let turn = (a - b).rem_euclid(core::f32::consts::TAU);
    turn.min(core::f32::consts::TAU - turn)
}

/// The place `by` meters further along the track from `place` (backwards if negative), stopping at
/// the end of the track.
pub fn moved(rails: &Track, place: RailPlace, by: f32) -> RailPlace {
    travel(rails, place, by).0
}

/// The place `by` meters further along the track from `place`, stopping at the end of the track,
/// and how far short of it that left it, in meters.
fn travel(rails: &Track, place: RailPlace, by: f32) -> (RailPlace, f32) {
    let RailPlace {
        mut stretch,
        mut along,
    } = place;
    along += by;
    // Every stretch at most once each way: a loop of the track can't hold it for ever.
    for _ in 0..=rails.len() {
        let length = rails[stretch].length;
        if along > length {
            let Some(after) = rails.after[stretch] else {
                break;
            };
            along -= length;
            stretch = after;
        } else if along < 0.0 {
            let Some(before) = rails.before[stretch] else {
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

/// How far a train of `cars` reaches from its middle, in meters.
pub fn half_length(cars: &[CarKind]) -> f32 {
    cars.iter().map(|car| car.length()).sum::<f32>() / 2.0
}

/// Where a train reaching `half` from its middle, at `middle`, has it after rolling `by` meters, if
/// the track goes on that far: its leading coupler never leaves it (a dead end's rail ends where a
/// front stops).
pub fn rolled(rails: &Track, middle: RailPlace, half: f32, by: f32) -> Option<RailPlace> {
    let next = moved(rails, middle, by);
    let leading = half.copysign(by);
    (travel(rails, next, leading).1 < 1e-4).then_some(next)
}

/// The place `by` meters further along the track from `place`, if the track goes on that far.
pub fn reached(rails: &Track, place: RailPlace, by: f32) -> Option<RailPlace> {
    let (place, short) = travel(rails, place, by);
    (short < 1e-4).then_some(place)
}

/// Whether a train reaching `half` from its middle, at `middle`, stands whole on the track: both its
/// couplers on it.
pub fn fits(rails: &Track, middle: RailPlace, half: f32) -> bool {
    [half, -half]
        .into_iter()
        .all(|by| travel(rails, middle, by).1 < 1e-4)
}

/// Where a car of a `kind` whose middle is at `middle` on the track stands: between its bogies' pivots, half
/// [`CarKind::bogies`] ahead and behind, on the rail tops, turned from the rear one to the front one.
pub fn car_place(rails: &Track, middle: RailPlace, kind: CarKind) -> CarPlace {
    let half = kind.bogies() / 2.0;
    let front = point(rails, moved(rails, middle, half));
    let rear = point(rails, moved(rails, middle, -half));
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
        kind,
    }
}

/// The places of a train of `cars`, front first, whose middle is at `middle`: along the track, coupler to
/// coupler.
pub fn train_places(rails: &Track, middle: RailPlace, cars: &[CarKind]) -> Vec<CarPlace> {
    let mut front = half_length(cars);
    (cars.iter())
        .map(|&kind| {
            let along = front - kind.length() / 2.0;
            front -= kind.length();
            car_place(rails, moved(rails, middle, along), kind)
        })
        .collect()
}
