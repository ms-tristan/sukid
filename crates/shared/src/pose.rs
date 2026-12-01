//! How something of the map stands: where, and turned and sized how. Every placed thing of a map
//! (a prop, a creature, a place to appear, a building) is described the same way, and what the
//! game's rules can honor of it is up to the kind of thing, not to the file.

use bevy::math::{EulerRot, Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::protocol::Heading;

/// How many times bigger than its definition a thing may be made, at most and at least.
pub const SCALES: core::ops::RangeInclusive<f32> = 0.05..=50.0;

fn one() -> f32 {
    1.0
}

fn is_zero(value: &f32) -> bool {
    *value == 0.0
}

fn is_one(value: &f32) -> bool {
    *value == 1.0
}

/// A thing's position, rotation and scale. The files leave out what is at rest.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// Where its center is. What stands on the ground has the ground under it: only `x` and `z`
    /// count.
    pub position: Vec3,
    /// How it is turned around the vertical axis, in radians (0 faces `-z`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub yaw: f32,
    /// How far it is tipped forward, around its own `x` axis, in radians.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub pitch: f32,
    /// How far it is rolled sideways, around its own `z` axis, in radians.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub roll: f32,
    /// How many times bigger than its definition it is (see [`SCALES`]).
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub scale: f32,
}

impl Pose {
    /// At rest at `position`: upright, facing `-z`, its normal size.
    pub fn at(position: Vec3) -> Self {
        Self {
            position,
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            scale: 1.0,
        }
    }

    /// At rest on the ground plane at `at`, at height 0.
    pub fn on_ground(at: Vec2) -> Self {
        Self::at(Vec3::new(at.x, 0.0, at.y))
    }

    /// The same, turned by `yaw`.
    pub fn facing(self, yaw: f32) -> Self {
        Self { yaw, ..self }
    }

    /// Where it stands on the ground plane.
    pub fn ground_position(&self) -> Vec2 {
        Vec2::new(self.position.x, self.position.z)
    }

    /// How it is turned, as a rotation: yaw, then pitch, then roll.
    pub fn rotation(&self) -> Quat {
        Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, self.roll)
    }

    /// Which way an upright body (a player, a creature) at this pose faces.
    pub fn heading(&self) -> Heading {
        Heading::new(self.yaw)
    }

    /// Whether every number of it is one a world can be made of.
    pub fn is_sound(&self) -> bool {
        self.position.is_finite()
            && self.yaw.is_finite()
            && self.pitch.is_finite()
            && self.roll.is_finite()
            && SCALES.contains(&self.scale)
    }
}

/// How a thing can be turned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turns {
    /// By any angle.
    Free,
    /// A quarter turn at a time: it is laid out along the axes.
    Quarters,
}

/// What can be changed of a thing's pose, which depends on what the thing is: a prop is a body in
/// space that can be put and turned anywhere; a building stands on the ground and turns around
/// the vertical axis; a block of houses is laid out along the axes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Freedom {
    /// Whether it can be put at any height (what stands on the ground has the ground's).
    pub height: bool,
    /// Whether it turns round the vertical axis, and how.
    pub turn: Option<Turns>,
    /// Whether it can be tipped and rolled too.
    pub tilt: bool,
    /// Whether it can be made bigger or smaller.
    pub scale: bool,
}

impl Freedom {
    /// A body in space: every axis, and the size.
    pub const BODY: Self = Self {
        height: true,
        turn: Some(Turns::Free),
        tilt: true,
        scale: true,
    };
    /// What stands on the ground: it turns round the vertical axis, and has a size.
    pub const STANDING: Self = Self {
        height: false,
        turn: Some(Turns::Free),
        tilt: false,
        scale: true,
    };
    /// What stands on the ground and is only turned, not sized: a creature, whose behavior is
    /// made for its size.
    pub const TURNING: Self = Self {
        height: false,
        turn: Some(Turns::Free),
        tilt: false,
        scale: false,
    };
    /// What can only be moved on the ground: a block of houses, a block of rooftops.
    pub const PLACED: Self = Self {
        height: false,
        turn: None,
        tilt: false,
        scale: false,
    };
}

impl Default for Pose {
    fn default() -> Self {
        Self::at(Vec3::ZERO)
    }
}
