//! The metro's tunnels, made of hand-made modules (see [`ModuleKind`]) that a network is assembled
//! from.
//!
//! A module is a small map of parts (`tunnels/<name>.ron` in this crate), made and edited with the
//! map editor like any map. Three kinds of parts make it a module:
//! - a [`PartShape::Bore`](crate::city::PartShape::Bore): the shell of the tunnel, the standard
//!   profile swept along a straight line or an arc (see [`bore`]);
//! - a [`PartShape::Rail`](crate::city::PartShape::Rail): the path a train follows, a
//!   [`Stretch`], drawn as a track;
//! - a [`PartShape::Portal`](crate::city::PartShape::Portal): where the module meets the next, at
//!   the middle of the opening on the floor, facing out.
//!
//! Every module's entry portal is at its origin, facing `-x`: its track leaves along `+x`. Every
//! portal opens on the same profile, so any portal meets any other, and a module stands where a
//! map places it whatever the ground (see [`crate::city::Module`]).

mod bore;
mod catalog;
pub mod dressing;
mod stretch;
mod track;

pub use bore::{Block, FLOOR, MAX_TURN, PROFILE, Shell, shell};
pub use catalog::{BRANCH_OFFSET, Course, ModuleKind};
pub use stretch::{Stretch, heading, right_of};
pub use track::{BLADE, parting, track};

pub mod network;

use bevy::math::Vec3;

/// Half the width of a tunnel inside, from the middle of its track to a wall.
pub const HALF_WIDTH: f32 = 3.5;
/// The height of a tunnel's ceiling above its floor.
pub const HEIGHT: f32 = 5.0;
/// The height where its walls end and the chamfers up to the ceiling start.
pub const SPRING: f32 = 3.8;
/// How far the chamfers reach in from the walls (and down from the ceiling).
pub const CHAMFER: f32 = HEIGHT - SPRING;
/// The thickness of its walls, floor and ceiling.
pub const LINING: f32 = 0.5;
/// The height of the top of the rails above the floor: where a train's wheels run.
pub const RAIL_TOP: f32 = 0.2;
/// The distance between the rails (the Russian gauge).
pub const GAUGE: f32 = 1.52;

/// The room a car of a train needs (ticket 9 builds the train within it): a box riding on two
/// bogies on the rail, `BOGIES` apart, its floor and roof measured from the top of the rails.
pub mod car {
    /// Its length, buffers included.
    pub const LENGTH: f32 = 20.0;
    pub const WIDTH: f32 = 3.1;
    /// The height of its roof above the top of the rails.
    pub const HEIGHT: f32 = 4.0;
    /// The distance between its bogies' pivots, around its middle.
    pub const BOGIES: f32 = 14.0;
    /// The height of its floor above the top of the rails, which a platform meets.
    pub const FLOOR: f32 = 1.1;
}

/// The height of a platform above the floor of the tunnel: level with a car's floor.
pub const PLATFORM_HEIGHT: f32 = RAIL_TOP + car::FLOOR;
/// How far a platform's edge is from the middle of the track: a car's half width and a gap.
pub const PLATFORM_EDGE: f32 = car::WIDTH / 2.0 + 0.1;

/// Where a module meets the next one: the middle of the opening on the floor, and the yaw it
/// faces, out of the module.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Portal {
    pub at: Vec3,
    pub yaw: f32,
}

impl Portal {
    /// The unit vector it faces, out of its module.
    pub fn out(&self) -> Vec3 {
        heading(self.yaw)
    }
}

#[cfg(test)]
mod tests;
