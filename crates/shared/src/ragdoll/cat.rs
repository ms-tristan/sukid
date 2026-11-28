//! A cat's body: a trunk, a head, four legs and a tail, about 6.5 kg: a big tomcat, drawn a size
//! up so that it reads at the picture's 448 lines.

use super::BodyJoint;
use crate::props::{PropDefinition, PropShape};
use bevy::math::Isometry3d;
use bevy::prelude::*;
use core::f32::consts::FRAC_PI_2;
use serde::{Deserialize, Serialize};

/// How much bigger than a common cat it is. Everything below, and the cat's model, is drawn for a
/// common cat, then scaled: lengths by this, masses by its square (a heavy, not a fat, cat).
pub const SCALE: f32 = 1.35;
/// The trunk, lying along `Z`, and where it meets the neck, the legs and the tail.
const TRUNK: Vec3 = scaled(0.0, 0.20, 0.0);
const TRUNK_RADIUS: f32 = 0.085 * SCALE;
const TRUNK_LENGTH: f32 = 0.24 * SCALE;
const NECK: Vec3 = scaled(0.0, 0.26, -0.17);
const HEAD: Vec3 = scaled(0.0, 0.29, -0.23);
const HEAD_RADIUS: f32 = 0.075 * SCALE;
/// Where the legs hang from: the shoulders at the front, the hips at the back.
const SHOULDER: Vec3 = scaled(0.05, 0.15, -0.12);
const HIP: Vec3 = scaled(0.05, 0.15, 0.12);
const LEG_RADIUS: f32 = 0.028 * SCALE;
const LEG_LENGTH: f32 = 0.1 * SCALE;
const TAIL_BASE: Vec3 = scaled(0.0, 0.22, 0.19);
const TAIL_LENGTH: f32 = 0.2 * SCALE;
const TAIL_RADIUS: f32 = 0.022 * SCALE;
const MASS: f32 = SCALE * SCALE;

/// A point of a common cat, on this one.
const fn scaled(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x * SCALE, y * SCALE, z * SCALE)
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
pub enum CatPart {
    Trunk,
    Head,
    FrontLeftLeg,
    FrontRightLeg,
    HindLeftLeg,
    HindRightLeg,
    Tail,
}

impl CatPart {
    pub const ALL: [Self; 7] = [
        Self::Trunk,
        Self::Head,
        Self::FrontLeftLeg,
        Self::FrontRightLeg,
        Self::HindLeftLeg,
        Self::HindRightLeg,
        Self::Tail,
    ];

    pub const fn definition(self) -> PropDefinition {
        let (shape, mass) = match self {
            Self::Trunk => (
                PropShape::Capsule {
                    radius: TRUNK_RADIUS,
                    length: TRUNK_LENGTH,
                },
                2.4 * MASS,
            ),
            Self::Head => (
                PropShape::Sphere {
                    radius: HEAD_RADIUS,
                },
                0.5 * MASS,
            ),
            Self::FrontLeftLeg | Self::FrontRightLeg | Self::HindLeftLeg | Self::HindRightLeg => (
                PropShape::Capsule {
                    radius: LEG_RADIUS,
                    length: LEG_LENGTH,
                },
                0.15 * MASS,
            ),
            Self::Tail => (
                PropShape::Capsule {
                    radius: TAIL_RADIUS,
                    length: TAIL_LENGTH,
                },
                0.12 * MASS,
            ),
        };
        PropDefinition {
            label: "Cat",
            shape,
            mass,
            friction: 0.8,
            restitution: 0.0,
        }
    }

    /// Where the leg hangs from, if it's a leg.
    const fn root_of_leg(self) -> Option<Vec3> {
        match self {
            Self::FrontLeftLeg => Some(Vec3::new(-SHOULDER.x, SHOULDER.y, SHOULDER.z)),
            Self::FrontRightLeg => Some(SHOULDER),
            Self::HindLeftLeg => Some(Vec3::new(-HIP.x, HIP.y, HIP.z)),
            Self::HindRightLeg => Some(HIP),
            Self::Trunk | Self::Head | Self::Tail => None,
        }
    }

    /// Which way the tail goes from its base: back and up.
    fn tail_direction() -> Vec3 {
        Vec3::new(0.0, 0.77, 0.64).normalize()
    }

    /// Standing, the tail up. Capsules lie along their `Y` axis.
    pub fn rest(self) -> Isometry3d {
        if let Some(top) = self.root_of_leg() {
            let half = LEG_LENGTH / 2.0 + LEG_RADIUS;
            return Isometry3d::from_translation(top.with_y(half));
        }
        match self {
            Self::Trunk => Isometry3d::new(TRUNK, Quat::from_rotation_x(FRAC_PI_2)),
            Self::Head => Isometry3d::from_translation(HEAD),
            _ => {
                let direction = Self::tail_direction();
                let center = TAIL_BASE + direction * (TAIL_LENGTH / 2.0 + TAIL_RADIUS);
                Isometry3d::new(center, Quat::from_rotation_arc(Vec3::Y, direction))
            }
        }
    }

    pub fn parent(self) -> Option<(Self, Vec3, BodyJoint)> {
        if let Some(top) = self.root_of_leg() {
            let leg = BodyJoint::Ball {
                axis: Vec3::NEG_Y,
                swing: 0.9,
                twist: 0.3,
            };
            return Some((Self::Trunk, top, leg));
        }
        match self {
            Self::Trunk => None,
            Self::Head => Some((
                Self::Trunk,
                NECK,
                BodyJoint::Ball {
                    axis: Vec3::NEG_Z,
                    swing: 0.7,
                    twist: 0.5,
                },
            )),
            _ => Some((
                Self::Trunk,
                TAIL_BASE,
                BodyJoint::Ball {
                    axis: Self::tail_direction(),
                    swing: 1.1,
                    twist: 0.4,
                },
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cat_weighs_a_few_kilograms() {
        let mass: f32 = CatPart::ALL.iter().map(|part| part.definition().mass).sum();
        assert!((5.0..8.0).contains(&mass), "{mass} kg");
    }
}
