//! Body language: the emotes players make, and their head moving as they talk.
//!
//! Like what players hold (see [`super::held_items`]), gestures are posed over the clips: after
//! the animation, before the arm that holds an item is posed and the transforms are propagated.
//! An emote turns the upper body and points both arms; a talking player's head bobs with the
//! loudness of its voice, which is how the others see who speaks, without any icon. Giving its power to
//! another, or being given some, is shown the same way (see [`super::giving`]), and pumping a handcar, its hands
//! on the handle (see [`super::handcar`]), or on a charger's harness (see [`super::charger`]). Before them,
//! the heads of the others look up and down with their gaze.

use super::charger::Harnessed;
use super::giving::Flow;
use super::grips::{self, ELBOW_POLE};
use super::handcar::Grips;
use super::held_items::{Arm, ArmPoseSystems};
use super::players::{ArmBones, GestureBones};
use super::voice::Talking;
use crate::AppState;
use bevy::app::AnimationSystems;
use bevy::math::ops;
use bevy::prelude::*;
use core::f32::consts::TAU;
use lightyear::prelude::Controlled;
use sukid_shared::aim::Gaze;
use sukid_shared::emotes::{Emote, EmoteKind};

/// How high a player's shoulders are, in the space it is drawn in (see `player::SIZE`), in meters.
const SHOULDERS: f32 = 1.4;
/// How fast a gesture takes over the clip, and gives it back, per second.
const BLEND_SPEED: f32 = 9.0;
/// How fast the head follows the voice getting louder, and quieter, per second.
const TALK_ATTACK: f32 = 25.0;
const TALK_RELEASE: f32 = 6.0;
/// How much a talking head nods, in radians, at full loudness.
const TALK_NOD: f32 = 0.16;

/// How far the head goes up or down with the gaze, in radians: a neck doesn't bend further, the
/// eyes do the rest.
const MAX_HEAD_PITCH: f32 = 1.1;
/// How much of it the neck takes, the head turning on it with the rest.
const NECK_SHARE: f32 = 0.4;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        PostUpdate,
        (follow_gazes, pose_gestures)
            .chain()
            .after(AnimationSystems)
            .before(ArmPoseSystems)
            .run_if(in_state(AppState::InGame)),
    );
}

/// Raises or lowers the heads of the others with their gaze, over the clips: their body already
/// faces where they look. Ours is hidden from us, and the camera looks for it.
fn follow_gazes(
    players: Query<(&Gaze, &GestureBones), Without<Controlled>>,
    mut transforms: Query<&mut Transform>,
) {
    for (gaze, bones) in &players {
        let pitch = gaze.pitch().clamp(-MAX_HEAD_PITCH, MAX_HEAD_PITCH);
        if pitch == 0.0 {
            continue;
        }
        let mut arm = Arm {
            transforms: &mut transforms,
        };
        let Some(parent) = arm.compose(&bones.neck.parents) else {
            continue;
        };
        let neck_turn = Quat::from_rotation_x(pitch * NECK_SHARE);
        if let Some(neck) = arm.turn(&parent, bones.neck.bone, |current| neck_turn * current, 1.0) {
            let head_turn = Quat::from_rotation_x(pitch * (1.0 - NECK_SHARE));
            arm.turn(&neck, bones.head, |current| head_turn * current, 1.0);
        }
    }
}

/// What a player shows with its body.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    Emote(EmoteKind),
    /// Hands held out along this direction, in the space of the player, power going out of them...
    Give(Vec3),
    /// ...or into its chest.
    Take,
    /// Its right hand there and its left there, in the space of the player, whatever its body does; shaken by
    /// the power that goes through it, if it does.
    Hold([Vec3; 2], bool),
}

impl Act {
    fn pose(self, t: f32) -> Pose {
        // Current makes the hands shake.
        let shake = 0.05 * ops::sin(TAU * 13.0 * t);
        match self {
            Self::Emote(kind) => pose(kind, t),
            Self::Give(way) => {
                // A little over it: whoever gives sees its own hands.
                let way = way + Vec3::Y * 0.3;
                let side = Vec3::new(0.14, 0.03 + shake, 0.0);
                Pose {
                    right: Some((way + side, way + mirrored(side) * 0.5)),
                    left: Some((way + mirrored(side), way + side * 0.5)),
                    nod: 0.05,
                    ..default()
                }
            }
            // Its arms reach once its shoulders are where they will be (see `pose_gestures`).
            Self::Hold(_, false) => Pose::default(),
            Self::Hold(_, true) => Pose {
                nod: 0.18 + 1.6 * shake * ops::sin(TAU * 0.9 * t),
                tilt: 0.05 * ops::sin(TAU * 1.7 * t),
                ..default()
            },
            // The chest out, the arms thrown back, the head up.
            Self::Take => {
                let (right, left) = both(
                    Vec3::new(0.55, -1.0, 0.35 + shake),
                    Vec3::new(0.5, -0.8, -0.15 - shake),
                );
                Pose {
                    right,
                    left,
                    nod: 0.3 + shake,
                    ..default()
                }
            }
        }
    }

    /// Whether `self` goes on from `before`: hands held out follow whom they give to, or what they hold.
    fn follows(self, before: Self) -> bool {
        self == before
            || matches!(
                (self, before),
                (Self::Give(_), Self::Give(_)) | (Self::Hold(..), Self::Hold(..))
            )
    }
}

/// How a player's gesture is shown.
#[derive(Component, Default)]
struct Gesture {
    /// What is shown, and for how long, in seconds. It stays once over, while the arms go back.
    shown: Option<(Act, f32)>,
    /// How much the pose wins over the clip, from 0 to 1.
    weight: f32,
    /// How loud the player's voice is, smoothed, from 0 to 1.
    talk: f32,
    /// Runs while talking, for the nods.
    talk_clock: f32,
}

/// Where the bones point, in the space of the player (which faces `-Z`, its right is `+X`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Pose {
    /// Directions of the upper arm and the forearm.
    right: Option<(Vec3, Vec3)>,
    left: Option<(Vec3, Vec3)>,
    /// Turns the upper body around the vertical, in radians.
    twist: f32,
    /// Raises (positive) or lowers the head, and tilts it to the side, in radians.
    nod: f32,
    tilt: f32,
}

/// Mirrors a direction from one arm to the other.
fn mirrored(direction: Vec3) -> Vec3 {
    Vec3::new(-direction.x, direction.y, direction.z)
}

fn both(upper: Vec3, forearm: Vec3) -> (Option<(Vec3, Vec3)>, Option<(Vec3, Vec3)>) {
    (
        Some((upper, forearm)),
        Some((mirrored(upper), mirrored(forearm))),
    )
}

/// How far into a gesture of `duration` seconds `elapsed` is, rising from 0 to 1 within `ramp`
/// seconds and falling back at the end.
fn envelope(elapsed: f32, duration: f32, ramp: f32) -> f32 {
    (elapsed / ramp)
        .min((duration - elapsed) / ramp)
        .clamp(0.0, 1.0)
}

/// The pose of an emote, `t` seconds into it.
fn pose(kind: EmoteKind, t: f32) -> Pose {
    let wave = |hertz: f32| ops::sin(TAU * hertz * t);
    match kind {
        // The right hand up, swinging from the elbow.
        EmoteKind::Wave => Pose {
            right: Some((
                Vec3::new(0.6, 0.7, -0.25),
                Vec3::new(0.45 * wave(2.2), 1.0, -0.15),
            )),
            nod: 0.08,
            ..default()
        },
        // Both fists up, pumping.
        EmoteKind::Cheer => {
            let pump = wave(2.4).max(0.0);
            let (right, left) = both(
                Vec3::new(0.4, 1.0, -0.1 - 0.3 * pump),
                Vec3::new(0.15, 1.0, -0.2 - 0.8 * pump),
            );
            Pose {
                right,
                left,
                nod: 0.3,
                ..default()
            }
        }
        // The arm straight out, ahead: over there!
        EmoteKind::Point => Pose {
            right: Some((Vec3::new(0.12, 0.12, -1.0), Vec3::new(0.05, 0.15, -1.0))),
            nod: 0.05,
            ..default()
        },
        // Elbows in, open hands out, head to the side: who knows?
        EmoteKind::Shrug => {
            let up = envelope(t, kind.duration(), 0.25);
            let (right, left) = both(
                Vec3::new(0.3, -1.0, 0.1).lerp(Vec3::new(0.35, -0.8, -0.1), up),
                Vec3::new(0.2, -1.0, -0.3).lerp(Vec3::new(0.9, 0.15, -0.7), up),
            );
            Pose {
                right,
                left,
                nod: 0.05 * up,
                tilt: 0.22 * up,
                ..default()
            }
        }
        // Arms out, forearms pumping in turns, the body swaying to a 120 bpm beat.
        EmoteKind::Dance => {
            let beat = wave(2.0);
            Pose {
                right: Some((
                    Vec3::new(1.0, 0.25 * beat, -0.35),
                    Vec3::new(0.35, beat, -0.8),
                )),
                left: Some((
                    Vec3::new(-1.0, -0.25 * beat, -0.35),
                    Vec3::new(-0.35, -beat, -0.8),
                )),
                twist: 0.3 * wave(1.0),
                nod: 0.12 * ops::abs(beat),
                tilt: 0.1 * wave(1.0),
            }
        }
    }
}

fn pose_gestures(
    time: Res<Time>,
    mut players: Query<(
        Entity,
        (&Emote, Option<&Flow>, Option<&Grips>, Option<&Harnessed>),
        Option<&Talking>,
        &ArmBones,
        &GestureBones,
        Option<&mut Gesture>,
    )>,
    mut transforms: Query<&mut Transform>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    for (player, (emote, flow, grips, harness), talking, right_arm, bones, gesture) in &mut players
    {
        let Some(mut gesture) = gesture else {
            commands.entity(player).insert(Gesture::default());
            continue;
        };
        let act = match flow {
            Some(Flow::To(at)) => (transforms.get(player).ok())
                .map(|space| space.to_matrix().inverse().transform_point3(*at))
                // From between its shoulders.
                .and_then(|at| (at - Vec3::Y * SHOULDERS).try_normalize())
                .map(Act::Give),
            Some(Flow::In) => Some(Act::Take),
            None => match (grips, harness) {
                (Some(grips), _) => (transforms.get(player).ok()).map(|space| {
                    let into = space.to_matrix().inverse();
                    Act::Hold(grips.0.map(|at| into.transform_point3(at)), false)
                }),
                (None, Some(harness)) => (transforms.get(player).ok()).map(|space| {
                    let into = space.rotation.inverse();
                    Act::Hold(harness.hands.map(|at| into * at), harness.charges)
                }),
                (None, None) => emote.0.map(Act::Emote),
            },
        };
        // Follow the server: a new one starts over, a finished one stays while the arms go back.
        match (act, gesture.shown) {
            (Some(act), Some((shown, elapsed))) if act.follows(shown) => {
                gesture.shown = Some((act, elapsed));
            }
            (Some(act), _) => gesture.shown = Some((act, 0.0)),
            (None, _) => {}
        }
        if let Some((_, elapsed)) = &mut gesture.shown {
            *elapsed += dt;
        }
        let wanted = if act.is_some() { 1.0 } else { 0.0 };
        gesture.weight += (wanted - gesture.weight) * (1.0 - ops::exp(-BLEND_SPEED * dt));
        let level = talking.map_or(0.0, |talking| talking.level);
        let speed = if level > gesture.talk {
            TALK_ATTACK
        } else {
            TALK_RELEASE
        };
        gesture.talk += (level - gesture.talk) * (1.0 - ops::exp(-speed * dt));
        gesture.talk_clock = if gesture.talk > 0.01 {
            gesture.talk_clock + dt
        } else {
            0.0
        };

        let weight = gesture.weight;
        let mut pose = match gesture.shown {
            Some((act, elapsed)) if weight > 1e-3 => act.pose(elapsed),
            _ => Pose::default(),
        };
        // Syllables: a quick nod, and a slower sway, both as loud as the voice.
        let syllables = ops::sin(TAU * 4.5 * gesture.talk_clock);
        let sway = ops::sin(TAU * 1.3 * gesture.talk_clock);
        let talk_nod = gesture.talk * TALK_NOD * syllables;
        let talk_tilt = gesture.talk * 0.4 * TALK_NOD * sway;
        if weight <= 1e-3 && gesture.talk <= 1e-3 {
            continue;
        }
        pose.nod = pose.nod * weight + talk_nod;
        pose.tilt = pose.tilt * weight + talk_tilt;
        pose.twist *= weight;

        let mut arm = Arm {
            transforms: &mut transforms,
        };
        // From the hips up: each bone is posed once those it hangs from are.
        if let Some(parent) = arm.compose(&bones.spine.parents) {
            let twist = Quat::from_rotation_y(pose.twist);
            arm.turn(&parent, bones.spine.bone, |current| twist * current, 1.0);
        }
        if let Some(parent) = arm.compose(&bones.neck.parents) {
            // Shared between the neck and the head, which turns from it.
            let turn =
                Quat::from_rotation_z(-pose.tilt * 0.5) * Quat::from_rotation_x(pose.nod * 0.4);
            if let Some(neck) = arm.turn(&parent, bones.neck.bone, |current| turn * current, 1.0) {
                let turn =
                    Quat::from_rotation_z(-pose.tilt * 0.5) * Quat::from_rotation_x(pose.nod * 0.6);
                arm.turn(&neck, bones.head, |current| turn * current, 1.0);
            }
        }
        let held = match gesture.shown {
            Some((Act::Hold(held, _), _)) => Some(held),
            _ => None,
        };
        for (index, (bones, directions)) in [(right_arm, pose.right), (&bones.left_arm, pose.left)]
            .into_iter()
            .enumerate()
        {
            if let Some(held) = held {
                let side = if index == 0 { 1.0 } else { -1.0 };
                let pole = ELBOW_POLE * Vec3::new(side, 1.0, 1.0);
                grips::reach(&mut arm, bones, held[index], pole, weight);
                continue;
            }
            let Some((upper, forearm)) = directions else {
                continue;
            };
            let Some(shoulder) = arm.compose(&bones.chain) else {
                continue;
            };
            if let Some(elbow) = arm.point(&shoulder, bones.upper_arm, upper.normalize(), weight) {
                arm.point(&elbow, bones.forearm, forearm.normalize(), weight);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_emote_has_a_pose_with_valid_directions() {
        for kind in EmoteKind::ALL {
            for step in 0..20 {
                let t = kind.duration() * step as f32 / 20.0;
                let pose = pose(kind, t);
                assert!(pose.right.is_some() || pose.left.is_some(), "{kind:?}");
                for (upper, forearm) in [pose.right, pose.left].into_iter().flatten() {
                    assert!(upper.length() > 0.1 && forearm.length() > 0.1, "{kind:?}");
                    assert!(upper.is_finite() && forearm.is_finite());
                }
            }
        }
    }

    #[test]
    fn waves_raise_the_right_hand_and_cheers_both() {
        let wave = pose(EmoteKind::Wave, 0.5);
        assert!(wave.right.unwrap().1.y > 0.5 && wave.left.is_none());
        let cheer = pose(EmoteKind::Cheer, 0.5);
        assert!(cheer.right.unwrap().0.y > 0.5 && cheer.left.unwrap().0.y > 0.5);
        // The left arm mirrors the right one.
        assert!(cheer.left.unwrap().0.x < 0.0 && cheer.right.unwrap().0.x > 0.0);
    }

    #[test]
    fn envelopes_rise_and_fall() {
        assert_eq!(envelope(0.0, 2.0, 0.5), 0.0);
        assert_eq!(envelope(1.0, 2.0, 0.5), 1.0);
        assert_eq!(envelope(1.75, 2.0, 0.5), 0.5);
        assert_eq!(envelope(3.0, 2.0, 0.5), 0.0);
    }
}
