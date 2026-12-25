//! How zombies move: the character's clips, slowed to a shamble, with the arms reaching forward,
//! the head lolling, and a lunge when they strike. The Listener walks and runs with the same clips,
//! its arms hanging but to strike, an ear always turned up.

use super::super::held_items::{Arm, ArmPoseSystems};
use super::super::players::{ArmBones, CharacterAssets, Clip, GestureBones, Rig};
use super::NpcVisuals;
use crate::AppState;
use bevy::app::AnimationSystems;
use bevy::math::ops;
use bevy::prelude::*;
use core::time::Duration;
use sukid_shared::npc::{Activity, Npc, NpcKind};
use sukid_shared::player;

/// Below this speed, in meters per second, a zombie stands.
const STANDING: f32 = 0.3;
/// The walk clip plays this much faster than the zombie goes, compared to a walking player: its
/// feet drag.
const SHUFFLE: f32 = 1.6;
const MIN_CLIP_SPEED: f32 = 0.3;
const CLIP_BLEND: Duration = Duration::from_millis(300);
/// How fast the shown speed follows the measured one, per second.
const SPEED_SMOOTHING: f32 = 8.0;
/// How long a strike is shown, in seconds: arms up, then down at the victim.
const STRIKE_TIME: f32 = 0.9;
const STRIKE_RAISED: f32 = 0.35;
const STRIKE_DOWN: f32 = 0.5;
/// How far the head lolls to the side, the back bends forward and the neck up again, in radians;
/// and the back and the neck of the Listener when it doesn't run, whose clip leans enough.
const LOLL: f32 = 0.3;
const STOOP: f32 = 0.2;
const NECK: f32 = 0.15;
const LISTENER_STOOP: f32 = 0.5;
const LISTENER_NECK: f32 = 0.35;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Update, play_clips.run_if(in_state(AppState::InGame)));
    app.add_systems(
        PostUpdate,
        reach_out
            .after(AnimationSystems)
            .before(ArmPoseSystems)
            .run_if(in_state(AppState::InGame)),
    );
}

/// How a zombie is shown moving.
#[derive(Component, Debug, Default)]
struct Shamble {
    last: Option<Vec3>,
    speed: f32,
    /// How long the strike shown has lasted, in seconds.
    strike: Option<f32>,
    striking: bool,
    /// Whether its arms reach forward (a zombie's do, always) or hang until it strikes.
    reaches: bool,
    running: bool,
}

/// Walks, or stands, with the character's clips.
fn play_clips(
    time: Res<Time>,
    character: Res<CharacterAssets>,
    mut zombies: Query<
        (
            Entity,
            &Npc,
            &Activity,
            &Transform,
            &Rig,
            Option<&mut Shamble>,
        ),
        With<NpcVisuals>,
    >,
    mut players: Query<(&mut AnimationPlayer, &mut AnimationTransitions)>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    for (entity, npc, activity, transform, &Rig(rig), shamble) in &mut zombies {
        let zombie = match npc.kind {
            NpcKind::Zombie => true,
            NpcKind::Listener => false,
            NpcKind::Pigeon | NpcKind::Cat => continue,
        };
        let Some(mut shamble) = shamble else {
            commands.entity(entity).insert(Shamble {
                reaches: zombie,
                ..default()
            });
            continue;
        };
        let position = transform.translation;
        let moved = shamble
            .last
            .map_or(0.0, |last| (position - last).xz().length());
        shamble.last = Some(position);
        shamble.speed += (moved / dt - shamble.speed) * (1.0 - ops::exp(-SPEED_SMOOTHING * dt));
        // A strike starts over each time the server says so.
        let striking = *activity == Activity::Strike;
        if striking && !shamble.striking {
            shamble.strike = Some(0.0);
        }
        shamble.striking = striking;
        if let Some(elapsed) = &mut shamble.strike {
            *elapsed += dt;
            if *elapsed > STRIKE_TIME {
                shamble.strike = None;
            }
        }

        shamble.running = *activity == Activity::Run;
        let clip = if shamble.speed <= STANDING {
            Clip::Idle
        } else if *activity == Activity::Run {
            Clip::Run
        } else {
            Clip::Walk
        };
        let Some(node) = character.node(clip) else {
            continue;
        };
        let Ok((mut animation_player, mut transitions)) = players.get_mut(rig) else {
            continue;
        };
        if !animation_player.is_playing_animation(node) {
            transitions
                .play(&mut animation_player, node, CLIP_BLEND)
                .repeat();
        }
        if clip == Clip::Walk
            && let Some(active) = animation_player.animation_mut(node)
        {
            let speed = (shamble.speed / player::WALK_SPEED * SHUFFLE).clamp(MIN_CLIP_SPEED, 1.0);
            if (active.speed() - speed).abs() > 0.02 {
                active.set_speed(speed);
            }
        }
    }
}

/// Poses the arms, the back and the head over the clips.
fn reach_out(
    zombies: Query<(&Shamble, &ArmBones, &GestureBones)>,
    mut transforms: Query<&mut Transform>,
) {
    for (shamble, right_arm, bones) in &zombies {
        let mut arm = Arm {
            transforms: &mut transforms,
        };
        let (stoop, neck) = if shamble.reaches || shamble.running {
            (STOOP, NECK)
        } else {
            (LISTENER_STOOP, LISTENER_NECK)
        };
        if let Some(parent) = arm.compose(&bones.spine.parents) {
            let stoop = Quat::from_rotation_x(-stoop);
            arm.turn(&parent, bones.spine.bone, |current| stoop * current, 1.0);
        }
        if let Some(parent) = arm.compose(&bones.neck.parents) {
            let loll = Quat::from_rotation_z(LOLL) * Quat::from_rotation_x(neck);
            arm.turn(&parent, bones.neck.bone, |current| loll * current, 1.0);
        }
        if !shamble.reaches && shamble.strike.is_none() {
            continue;
        }
        for (bones, side) in [(right_arm, 1.0), (&bones.left_arm, -1.0)] {
            let (upper, forearm) = arm_directions(side, shamble.strike);
            let Some(shoulder) = arm.compose(&bones.chain) else {
                continue;
            };
            if let Some(elbow) = arm.point(&shoulder, bones.upper_arm, upper, 1.0) {
                arm.point(&elbow, bones.forearm, forearm, 1.0);
            }
        }
    }
}

/// Where a zombie's arm points, in its space (facing `-Z`, its right towards `+X`): reaching
/// forward, or striking (`strike` seconds into the blow).
fn arm_directions(side: f32, strike: Option<f32>) -> (Vec3, Vec3) {
    let reaching = (
        Vec3::new(0.12 * side, 0.1, -1.0).normalize(),
        Vec3::new(0.04 * side, 0.08, -1.0).normalize(),
    );
    let raised = (
        Vec3::new(0.2 * side, 0.9, -0.4).normalize(),
        Vec3::new(0.05 * side, 1.0, 0.1).normalize(),
    );
    let struck = (
        Vec3::new(0.05 * side, -0.35, -1.0).normalize(),
        Vec3::new(0.0, -0.6, -1.0).normalize(),
    );
    let Some(elapsed) = strike else {
        return reaching;
    };
    let blend = |a: (Vec3, Vec3), b: (Vec3, Vec3), t: f32| {
        let t = t.clamp(0.0, 1.0);
        let t = t * t * (3.0 - 2.0 * t);
        (a.0.lerp(b.0, t).normalize(), a.1.lerp(b.1, t).normalize())
    };
    if elapsed < STRIKE_RAISED {
        blend(reaching, raised, elapsed / STRIKE_RAISED)
    } else if elapsed < STRIKE_DOWN {
        blend(
            raised,
            struck,
            (elapsed - STRIKE_RAISED) / (STRIKE_DOWN - STRIKE_RAISED),
        )
    } else {
        blend(
            struck,
            reaching,
            (elapsed - STRIKE_DOWN) / (STRIKE_TIME - STRIKE_DOWN),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arms_reach_forward_and_strike_down() {
        let (upper, _) = arm_directions(1.0, None);
        assert!(upper.z < -0.9);
        let (raised, _) = arm_directions(1.0, Some(STRIKE_RAISED));
        assert!(raised.y > 0.8, "{raised}");
        let (struck, _) = arm_directions(-1.0, Some(STRIKE_DOWN));
        assert!(struck.y < -0.2 && struck.z < -0.8, "{struck}");
        let (back, _) = arm_directions(1.0, Some(STRIKE_TIME));
        assert!(back.distance(upper) < 1e-4);
    }
}
