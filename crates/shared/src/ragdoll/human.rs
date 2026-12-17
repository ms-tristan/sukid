//! The human body, a player's or a zombie's: eleven parts laid out on the character's skeleton.

use super::BodyJoint;
use crate::player::SIZE;
use crate::props::{PropDefinition, PropShape};
use bevy::math::Isometry3d;
use bevy::prelude::*;
use core::f32::consts::FRAC_PI_2;
use serde::{Deserialize, Serialize};

/// How far the arms hang down from the character's T-pose when a body is left, in radians: not
/// quite along the sides, so that the hands don't start inside the hips.
const ARMS_DOWN: f32 = 1.2;

/// A part of a human body: a player's, or a zombie's.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
pub enum HumanPart {
    Pelvis,
    Torso,
    Head,
    LeftUpperArm,
    LeftForearm,
    RightUpperArm,
    RightForearm,
    LeftThigh,
    LeftShin,
    RightThigh,
    RightShin,
}

/// Where the shoulders, elbows, hips and knees are, in the space of the character's model. Taken
/// from its skeleton (sukid_client's character.glb), standing in its T-pose: a body is
/// [`SIZE`] times that.
const NECK: Vec3 = Vec3::new(0.0, 1.637, 0.049);
const WAIST: Vec3 = Vec3::new(0.0, 1.222, 0.014);
const SHOULDER: Vec3 = Vec3::new(0.175, 1.547, 0.041);
const ELBOW: Vec3 = Vec3::new(0.434, 1.547, 0.041);
const FINGERTIPS: f32 = 0.93;
const HIP: Vec3 = Vec3::new(0.124, 1.061, 0.003);
const KNEE: Vec3 = Vec3::new(0.110, 0.595, 0.030);
/// How high the bottom of the feet is.
const SOLE: f32 = 0.04;

impl HumanPart {
    pub const ALL: [Self; 11] = [
        Self::Pelvis,
        Self::Torso,
        Self::Head,
        Self::LeftUpperArm,
        Self::LeftForearm,
        Self::RightUpperArm,
        Self::RightForearm,
        Self::LeftThigh,
        Self::LeftShin,
        Self::RightThigh,
        Self::RightShin,
    ];

    pub const fn definition(self) -> PropDefinition {
        let (shape, mass) = match self {
            // Round shapes, boxes rest on many points: a box lying flat, jointed to limbs lying on
            // the ground too, is held in more ways than it can move, and its contacts and joints
            // fight forever instead of letting the body come to rest.
            Self::Pelvis => (
                PropShape::Capsule {
                    radius: 0.12,
                    length: 0.1,
                },
                12.0,
            ),
            Self::Torso => (
                PropShape::Capsule {
                    radius: 0.15,
                    length: 0.14,
                },
                26.0,
            ),
            Self::Head => (PropShape::Sphere { radius: 0.13 }, 5.0),
            Self::LeftUpperArm | Self::RightUpperArm => (
                PropShape::Capsule {
                    radius: 0.06,
                    length: ELBOW.x - SHOULDER.x - 0.12,
                },
                2.5,
            ),
            Self::LeftForearm | Self::RightForearm => (
                PropShape::Capsule {
                    radius: 0.05,
                    length: FINGERTIPS - ELBOW.x - 0.10,
                },
                2.0,
            ),
            Self::LeftThigh | Self::RightThigh => (
                PropShape::Capsule {
                    radius: 0.08,
                    length: HIP.y - KNEE.y - 0.16,
                },
                8.0,
            ),
            Self::LeftShin | Self::RightShin => (
                PropShape::Capsule {
                    radius: 0.065,
                    length: KNEE.y - SOLE - 0.13,
                },
                5.0,
            ),
        };
        PropDefinition {
            label: "Body",
            shape: shape.scaled(SIZE),
            mass,
            friction: 0.8,
            restitution: 0.0,
        }
    }

    /// -1 on the left of the body, 1 on its right, 0 in the middle.
    const fn side(self) -> f32 {
        match self {
            Self::LeftUpperArm | Self::LeftForearm | Self::LeftThigh | Self::LeftShin => -1.0,
            Self::RightUpperArm | Self::RightForearm | Self::RightThigh | Self::RightShin => 1.0,
            Self::Pelvis | Self::Torso | Self::Head => 0.0,
        }
    }

    /// Where the part is in the character's T-pose, in the space of a player. Limbs lie along
    /// their capsule's axis, which is `Y`.
    pub fn rest(self) -> Isometry3d {
        let mirror = |p: Vec3| p * Vec3::new(self.side(), 1.0, 1.0);
        let along_arm = Quat::from_rotation_z(-FRAC_PI_2);
        let (center, rotation) = match self {
            // Across the hips.
            Self::Pelvis => (Vec3::new(0.0, 1.10, 0.0), along_arm),
            Self::Torso => (Vec3::new(0.0, 1.43, 0.03), Quat::IDENTITY),
            Self::Head => (Vec3::new(0.0, 1.82, 0.03), Quat::IDENTITY),
            Self::LeftUpperArm | Self::RightUpperArm => {
                (mirror(SHOULDER.midpoint(ELBOW)), along_arm)
            }
            Self::LeftForearm | Self::RightForearm => (
                mirror(ELBOW.with_x((ELBOW.x + FINGERTIPS) / 2.0)),
                along_arm,
            ),
            Self::LeftThigh | Self::RightThigh => (mirror(HIP.midpoint(KNEE)), Quat::IDENTITY),
            Self::LeftShin | Self::RightShin => {
                (mirror(KNEE.with_y((KNEE.y + SOLE) / 2.0)), Quat::IDENTITY)
            }
        };
        Isometry3d::new(center * SIZE, rotation)
    }

    /// The part it hangs from, where, and how; `None` for the pelvis, which holds everything.
    pub fn parent(self) -> Option<(Self, Vec3, BodyJoint)> {
        let mirror = |p: Vec3| p * Vec3::new(self.side(), 1.0, 1.0);
        let shoulder = BodyJoint::Ball {
            axis: Vec3::X,
            swing: 1.7,
            twist: 1.0,
        };
        let hip = BodyJoint::Ball {
            axis: Vec3::Y,
            swing: 1.4,
            twist: 0.5,
        };
        // Avian measures a hinge's angle as the turn of the child relative to its parent: knees
        // bend the shins backwards (towards +Z), a negative turn around +X; elbows bring the
        // forearms forwards (towards -Z), the right one with a positive turn around +Y.
        let knee = BodyJoint::Hinge {
            axis: Vec3::X,
            min: -2.4,
            max: 0.0,
        };
        let elbow = |side: f32| {
            let (min, max) = if side > 0.0 { (0.0, 2.4) } else { (-2.4, 0.0) };
            BodyJoint::Hinge {
                axis: Vec3::Y,
                min,
                max,
            }
        };
        let (parent, anchor, joint) = match self {
            Self::Pelvis => return None,
            Self::Torso => (
                Self::Pelvis,
                WAIST,
                BodyJoint::Ball {
                    axis: Vec3::Y,
                    swing: 0.5,
                    twist: 0.4,
                },
            ),
            Self::Head => (
                Self::Torso,
                NECK,
                BodyJoint::Ball {
                    axis: Vec3::Y,
                    swing: 0.7,
                    twist: 0.9,
                },
            ),
            Self::LeftUpperArm | Self::RightUpperArm => (Self::Torso, mirror(SHOULDER), shoulder),
            Self::LeftForearm => (Self::LeftUpperArm, mirror(ELBOW), elbow(-1.0)),
            Self::RightForearm => (Self::RightUpperArm, mirror(ELBOW), elbow(1.0)),
            Self::LeftThigh | Self::RightThigh => (Self::Pelvis, mirror(HIP), hip),
            Self::LeftShin => (Self::LeftThigh, mirror(KNEE), knee),
            Self::RightShin => (Self::RightThigh, mirror(KNEE), knee),
        };
        Some((parent, anchor * SIZE, joint))
    }

    /// Where the part is when a body is left, in the space of a player: standing, arms down.
    pub fn fallen(self) -> Isometry3d {
        let rest = self.rest();
        let arm = match self {
            Self::LeftUpperArm | Self::LeftForearm => ARMS_DOWN,
            Self::RightUpperArm | Self::RightForearm => -ARMS_DOWN,
            _ => return rest,
        };
        // Around the shoulder.
        let shoulder = SHOULDER * Vec3::new(self.side(), 1.0, 1.0) * SIZE;
        let turn = Quat::from_rotation_z(arm);
        Isometry3d::new(
            shoulder + turn * (Vec3::from(rest.translation) - shoulder),
            turn * rest.rotation,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_weighs_about_as_much_as_a_person() {
        let mass: f32 = HumanPart::ALL
            .iter()
            .map(|part| part.definition().mass)
            .sum();
        assert!((70.0..90.0).contains(&mass), "{mass} kg");
    }

    #[test]
    fn hanging_arms_stay_clear_of_the_torso_and_the_hips() {
        for arm in [HumanPart::LeftForearm, HumanPart::RightForearm] {
            let pose = arm.fallen();
            let collider = arm.definition().shape.collider();
            for other in [HumanPart::Torso, HumanPart::Pelvis, HumanPart::LeftThigh] {
                let rest = other.rest();
                let contact = avian3d::collision::collider::contact_query::contact(
                    &collider,
                    Vec3::from(pose.translation),
                    pose.rotation,
                    &other.definition().shape.collider(),
                    Vec3::from(rest.translation),
                    rest.rotation,
                    0.0,
                )
                .unwrap();
                assert!(contact.is_none(), "{arm:?} starts inside {other:?}");
            }
            assert!(
                pose.translation.y < SHOULDER.y - 0.3,
                "{arm:?} doesn't hang"
            );
        }
    }
}
