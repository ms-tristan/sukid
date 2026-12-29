//! Puts climbing players' hands on the ledge they climb.
//!
//! The climb's clip is the same for every wall, so its hands only meet the ledge at one height.
//! Over the clip, the arms are bent by inverse kinematics (two bones: the upper arm and the
//! forearm) so that the wrists hold the edge wherever it is. The edge stays still while the body
//! rises: the arms reach up, pull, then push down by the hips, as the body passes the ledge.

use super::PresentationSystems;
use super::held_items::{Arm, ArmPoseSystems};
use super::players::{ArmBones, GestureBones};
use crate::AppState;
use bevy::app::AnimationSystems;
use bevy::prelude::*;
use sukid_shared::protocol::{Heading, Position, Traversal};

/// How far apart the hands hold the edge, from the middle, in meters: about the shoulders' width.
const HAND_SPREAD: f32 = 0.22;
/// How high the wrists are above the top, in meters: the palms lie on it.
const WRIST_ABOVE: f32 = 0.05;
/// Where the elbows point, in the space of the player (which faces `-Z`, its right is `+X`), for
/// the right arm (the left one is mirrored): outwards, down and back.
pub(super) const ELBOW_POLE: Vec3 = Vec3::new(1.0, -0.6, 0.6);
/// When the hands hold the ledge, as shares of the climb: they reach it as the body springs
/// ([`HOLD_START`] to [`HOLD_FULL`]), and leave it as the body gets up on the top ([`LET_GO`] to
/// [`HOLD_END`]), in step with the clip.
const HOLD_START: f32 = 0.0;
const HOLD_FULL: f32 = 0.15;
const LET_GO: f32 = 0.6;
const HOLD_END: f32 = 0.8;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        PostUpdate,
        grip_ledges
            .after(AnimationSystems)
            .after(PresentationSystems::SyncTransforms)
            .before(ArmPoseSystems)
            .run_if(in_state(AppState::InGame)),
    );
}

/// How much the hands hold the ledge, from 0 (the clip's arms) to 1, at `progress` (0 to 1)
/// along the climb.
fn hold(progress: f32) -> f32 {
    let smooth = |t: f32| {
        let t = t.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    smooth((progress - HOLD_START) / (HOLD_FULL - HOLD_START))
        * (1.0 - smooth((progress - LET_GO) / (HOLD_END - LET_GO)))
}

/// Where the elbow and the wrist of an arm go for the wrist to reach `target`, the shoulder being
/// at `shoulder`, the upper arm `upper` long and the forearm `lower` long. The elbow bends towards
/// `pole`. Out of reach, the arm points straight at the target.
fn two_bones(shoulder: Vec3, upper: f32, lower: f32, target: Vec3, pole: Vec3) -> (Vec3, Vec3) {
    let offset = target - shoulder;
    let towards = offset.normalize_or(Vec3::NEG_Z);
    // Never quite straight nor quite folded: the bend's plane stays defined.
    let reach = offset
        .length()
        .clamp((upper - lower).abs() + 1e-3, upper + lower - 1e-3);
    // The triangle shoulder-elbow-wrist, by the law of cosines.
    let cos =
        ((upper * upper + reach * reach - lower * lower) / (2.0 * upper * reach)).clamp(-1.0, 1.0);
    let sin = (1.0 - cos * cos).max(0.0).sqrt();
    let bend = (pole - towards * pole.dot(towards)).normalize_or(towards.any_orthonormal_vector());
    let elbow = shoulder + towards * upper * cos + bend * upper * sin;
    (elbow, shoulder + towards * reach)
}

/// Bends the arms of climbing players so that their hands hold the edge of the ledge.
fn grip_ledges(
    players: Query<(
        &Position,
        &Heading,
        &Traversal,
        &ArmBones,
        Option<&GestureBones>,
    )>,
    mut transforms: Query<&mut Transform>,
) {
    for (position, heading, traversal, right_arm, gesture_bones) in &players {
        let Traversal::Climb(climb) = traversal else {
            continue;
        };
        let weight = hold(climb.progress());
        if weight <= 0.0 {
            continue;
        }
        let to_player = Transform::from_translation(position.0)
            .with_rotation(heading.to_quat())
            .compute_affine()
            .inverse();
        let forward = Vec3::new(climb.direction().x, 0.0, climb.direction().y);
        let right = forward.cross(Vec3::Y);
        let edge = climb.edge() + Vec3::Y * WRIST_ABOVE;
        let mut arm = Arm {
            transforms: &mut transforms,
        };
        let arms = [
            (Some(right_arm), 1.0),
            (gesture_bones.map(|bones| &bones.left_arm), -1.0),
        ];
        for (bones, side) in arms {
            let Some(bones) = bones else {
                continue;
            };
            let target = to_player.transform_point3(edge + right * HAND_SPREAD * side);
            let pole = ELBOW_POLE * Vec3::new(side, 1.0, 1.0);
            reach(&mut arm, bones, target, pole, weight);
        }
    }
}

/// Bends an arm, posed by its clip, towards its wrist reaching `target` (in the space of the
/// player), by `weight`. Its elbow bends towards `pole`.
pub(super) fn reach(
    arm: &mut Arm,
    bones: &ArmBones,
    target: Vec3,
    pole: Vec3,
    weight: f32,
) -> Option<()> {
    let shoulder = arm.compose(&bones.chain)?;
    let local = |arm: &Arm, bone| arm.transforms.get(bone).ok().copied();
    let upper_arm = shoulder.mul_transform(local(arm, bones.upper_arm)?);
    let forearm = upper_arm.mul_transform(local(arm, bones.forearm)?);
    let wrist = forearm.mul_transform(local(arm, bones.hand)?);
    let upper = upper_arm.translation.distance(forearm.translation);
    let lower = forearm.translation.distance(wrist.translation);
    let (elbow, hand) = two_bones(upper_arm.translation, upper, lower, target, pole);
    let posed = arm.point(
        &shoulder,
        bones.upper_arm,
        (elbow - upper_arm.translation).normalize(),
        weight,
    )?;
    // From where the elbow really is, the clip's pose blended in.
    let elbow = posed.mul_transform(local(arm, bones.forearm)?).translation;
    arm.point(&posed, bones.forearm, (hand - elbow).normalize(), weight)?;
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wrist_reaches_what_is_within_reach_and_bones_keep_their_length() {
        let shoulder = Vec3::new(0.2, 1.4, 0.0);
        let pole = ELBOW_POLE;
        for target in [
            Vec3::new(0.3, 1.75, -0.3),
            Vec3::new(0.25, 1.0, -0.3),
            Vec3::new(0.2, 1.4, -0.2),
        ] {
            let (elbow, wrist) = two_bones(shoulder, 0.27, 0.3, target, pole);
            assert!(wrist.distance(target) < 2e-3, "{target}: {wrist}");
            assert!((elbow.distance(shoulder) - 0.27).abs() < 1e-4);
            assert!((wrist.distance(elbow) - 0.3).abs() < 1e-4);
            // The elbow bends outwards, to the right of the right arm.
            let middle = (shoulder + wrist) / 2.0;
            assert!((elbow - middle).dot(pole) > 0.0, "{target}: {elbow}");
        }
    }

    #[test]
    fn out_of_reach_the_arm_points_at_the_target() {
        let shoulder = Vec3::new(0.2, 1.4, 0.0);
        let target = Vec3::new(0.2, 3.0, -0.5);
        let (elbow, wrist) = two_bones(shoulder, 0.27, 0.3, target, ELBOW_POLE);
        let towards = (target - shoulder).normalize();
        assert!((elbow - shoulder).normalize().distance(towards) < 0.1);
        assert!((wrist - shoulder).normalize().distance(towards) < 1e-4);
    }

    #[test]
    fn the_hands_take_the_ledge_then_let_it_go() {
        assert_eq!(hold(0.0), 0.0);
        assert_eq!(hold(HOLD_FULL), 1.0);
        assert_eq!(hold((HOLD_FULL + LET_GO) / 2.0), 1.0);
        assert_eq!(hold(HOLD_END), 0.0);
        assert_eq!(hold(1.0), 0.0);
        let (rising, falling) = (hold(HOLD_FULL / 2.0), hold((LET_GO + HOLD_END) / 2.0));
        assert!(rising > 0.0 && rising < 1.0 && falling > 0.0 && falling < 1.0);
    }
}
