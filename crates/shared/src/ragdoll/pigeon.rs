//! A pigeon's body: a trunk, a head and two wings, about 0.35 kg. The legs and the tail are drawn
//! on the trunk.

use super::BodyJoint;
use crate::props::{PropDefinition, PropShape};
use bevy::math::Isometry3d;
use bevy::prelude::*;
use core::f32::consts::FRAC_PI_2;
use serde::{Deserialize, Serialize};

const TRUNK: Vec3 = Vec3::new(0.0, 0.10, 0.0);
const NECK: Vec3 = Vec3::new(0.0, 0.16, -0.06);
const HEAD: Vec3 = Vec3::new(0.0, 0.20, -0.08);
/// The right shoulder, where the wing is folded from.
const SHOULDER: Vec3 = Vec3::new(0.05, 0.14, -0.04);
/// The right wing, folded along the side, and its size.
const WING: Vec3 = Vec3::new(0.065, 0.11, 0.02);
const WING_SIZE: Vec3 = Vec3::new(0.02, 0.08, 0.17);

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
pub enum PigeonPart {
    Trunk,
    Head,
    LeftWing,
    RightWing,
}

impl PigeonPart {
    pub const ALL: [Self; 4] = [Self::Trunk, Self::Head, Self::LeftWing, Self::RightWing];

    pub const fn definition(self) -> PropDefinition {
        let (shape, mass) = match self {
            Self::Trunk => (
                PropShape::Capsule {
                    radius: 0.065,
                    length: 0.1,
                },
                0.26,
            ),
            Self::Head => (PropShape::Sphere { radius: 0.035 }, 0.03),
            Self::LeftWing | Self::RightWing => (PropShape::Cuboid { size: WING_SIZE }, 0.02),
        };
        PropDefinition {
            label: "Pigeon",
            shape,
            mass,
            friction: 0.7,
            restitution: 0.0,
        }
    }

    /// -1 on the left of the body, 1 on its right, 0 in the middle.
    const fn side(self) -> f32 {
        match self {
            Self::LeftWing => -1.0,
            Self::RightWing => 1.0,
            Self::Trunk | Self::Head => 0.0,
        }
    }

    /// Standing, wings folded. The trunk's capsule lies along `Z`.
    pub fn rest(self) -> Isometry3d {
        let mirror = Vec3::new(self.side(), 1.0, 1.0);
        match self {
            Self::Trunk => Isometry3d::new(TRUNK, Quat::from_rotation_x(FRAC_PI_2)),
            Self::Head => Isometry3d::from_translation(HEAD),
            Self::LeftWing | Self::RightWing => Isometry3d::from_translation(WING * mirror),
        }
    }

    pub fn parent(self) -> Option<(Self, Vec3, BodyJoint)> {
        let mirror = Vec3::new(self.side(), 1.0, 1.0);
        match self {
            Self::Trunk => None,
            Self::Head => Some((
                Self::Trunk,
                NECK,
                BodyJoint::Ball {
                    axis: Vec3::Y,
                    swing: 0.8,
                    twist: 0.6,
                },
            )),
            Self::LeftWing | Self::RightWing => Some((
                Self::Trunk,
                SHOULDER * mirror,
                BodyJoint::Ball {
                    axis: Vec3::Z,
                    swing: 1.3,
                    twist: 0.5,
                },
            )),
        }
    }
}
