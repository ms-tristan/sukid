//! The junctions' switches: where the track parts in two, its blades lead trains one way or the
//! other, and players set them by hand, by a lever on a stand beside the track (as they use a door:
//! see [`used_switch`]). They stop their train before it, step off and pull it.
//!
//! The server alone sets them ([`Points`]): never under a train, which rolls on two of the ways at
//! once. A train coming out of a way its switch isn't set to pushes it over.

use avian3d::prelude::Collider;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

use super::{CarDoors, CarPlace, nearest};
use crate::arena::Arena;
use crate::city::Solid;
use crate::city::tunnel::{BLADE, GAUGE, Stretch, heading, right_of};
use crate::player;

/// How far before its switch a stand is, in meters: in sight of who stops a train there...
const BEFORE: f32 = 1.0;
/// ...and how far from the middle of the track, by the wall: a player walks between it and a train.
const ASIDE: f32 = 3.05;
/// The size of a stand, which stops bodies.
pub const STAND: Vec3 = Vec3::new(0.3, 1.0, 0.3);
/// How much bigger than its stand a lever is to whoever aims at it, on every side, in meters.
const USE_MARGIN: f32 = 0.2;

/// Which switches are set onto their branch, in the order of [`super::rail::Track::switches`]: one
/// component for all of them.
#[derive(Component, Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, Reflect)]
pub struct Points(pub Vec<bool>);

impl Points {
    pub fn is_set(&self, switch: usize) -> bool {
        self.0.get(switch).copied().unwrap_or_default()
    }
}

/// Where a stretch of the track parts in two ways.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Switch {
    /// Where they part, on the floor between the rails.
    pub at: Vec3,
    /// Where the track heads there, towards them.
    pub yaw: f32,
    /// Which side of the way straight on its branch leaves to: 1 to the right, -1 to the left.
    pub side: f32,
    /// The blade of each way, straight on then the branch: its heel, which it turns around, and its
    /// tip when the switch is set that way, on the floor.
    pub blades: [[Vec3; 2]; 2],
    pub(super) stem: usize,
    /// Straight on, then the branch.
    pub(super) ways: [usize; 2],
    /// Whether they start where the stem ends, or end where it starts.
    pub(super) forwards: bool,
}

impl Switch {
    pub(super) fn new(rails: &[Stretch], stem: usize, ways: [usize; 2], forwards: bool) -> Self {
        let (at, yaw) = match forwards {
            true => rails[stem].end(),
            false => (rails[stem].start, rails[stem].yaw + core::f32::consts::PI),
        };
        let [straight, branch] = ways.map(|way| match forwards {
            true => rails[way],
            false => rails[way].reversed(),
        });
        let side = (branch.point(BLADE) - straight.point(BLADE))
            .dot(right_of(yaw))
            .signum();
        // Each way's rail on the side of the other.
        let blade =
            |way: Stretch, side: f32| [BLADE, 0.0].map(|s| way.beside(s, side * GAUGE / 2.0, 0.0));
        Self {
            at,
            yaw,
            side,
            blades: [blade(straight, side), blade(branch, -side)],
            stem,
            ways,
            forwards,
        }
    }

    /// Where its stand is: its foot, on the side its branch doesn't leave to, `x` towards the ways.
    pub fn stand(&self) -> Transform {
        let foot = self.at - heading(self.yaw) * BEFORE - right_of(self.yaw) * self.side * ASIDE;
        Transform::from_translation(foot).with_rotation(Quat::from_rotation_y(self.yaw))
    }

    /// Its stand, as what stops bodies.
    pub(crate) fn solid(&self) -> Solid {
        Solid::Block {
            center: self.stand().translation + Vec3::Y * STAND.y / 2.0,
            size: STAND,
            yaw: self.yaw,
        }
    }
}

/// The switch whose lever a player whose eyes are at `eye`, aiming along `direction` (a unit
/// vector), pulls when it picks up what it aims at: within reach, unless the city, one of `cars`, or
/// whatever else it aims at (`other` meters away) is nearer.
pub fn used_switch<'a>(
    arena: &Arena,
    cars: impl IntoIterator<Item = (&'a CarPlace, &'a CarDoors)>,
    eye: Vec3,
    direction: Vec3,
    other: Option<f32>,
) -> Option<usize> {
    let stands = arena.rails().switches().iter().map(Switch::stand);
    aimed_stand(arena, stands.enumerate(), cars, eye, direction, other)
}

/// The lever a player pulls so, among those on `stands` (their feet).
pub(crate) fn aimed_stand<'a>(
    arena: &Arena,
    stands: impl Iterator<Item = (usize, Transform)>,
    cars: impl IntoIterator<Item = (&'a CarPlace, &'a CarDoors)>,
    eye: Vec3,
    direction: Vec3,
    other: Option<f32>,
) -> Option<usize> {
    static HANDLE: LazyLock<Collider> = LazyLock::new(|| {
        let size = STAND + Vec3::splat(2.0 * USE_MARGIN);
        Collider::cuboid(size.x, size.y, size.z)
    });
    let (lever, distance) = stands
        .filter_map(|(index, stand)| {
            let middle = stand.translation + Vec3::Y * (STAND.y / 2.0 + USE_MARGIN);
            let reach = player::REACH;
            let (distance, _) =
                HANDLE.cast_ray(middle, stand.rotation, eye, direction, reach, true)?;
            Some((index, distance))
        })
        .min_by(|(_, a), (_, b)| a.total_cmp(b))?;
    let cars = cars.into_iter().map(|(place, doors)| ((), place, doors));
    let hidden = other.is_some_and(|other| other < distance)
        || arena.raycast(eye, direction, distance).is_some()
        || nearest(cars, eye, direction, distance).is_some();
    (!hidden).then_some(lever)
}
