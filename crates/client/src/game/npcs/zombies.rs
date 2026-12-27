//! How zombies move: the character's clips, slowed to a shamble, with the arms reaching forward,
//! the head lolling, and a lunge when they strike. On the windows of a train, their fists beat in turn, and
//! are heard as they land. Up a ledge, their arms leave off reaching to pull them up. The Listener walks and runs with the same clips,
//! its arms hanging but to strike, an ear always turned up.

use super::super::camera::Viewer;
use super::super::grips;
use super::super::held_items::{Arm, ArmPoseSystems};
use super::super::players::{ArmBones, CharacterAssets, Clip, GestureBones, Rig};
use super::super::title::{self, Title};
use super::NpcVisuals;
use crate::AppState;
use crate::audio::{PlaySound, SoundEffect, distance_volume};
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
/// How long the climb's clip lasts, in seconds, about as long as onto a platform, and how soon it shows.
const CLIMB_TIME: f32 = 0.5;
const CLIMB_BLEND: Duration = Duration::from_millis(80);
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
/// How long between two blows of the same fist on a window, in seconds, for the quickest zombie and the
/// slowest; as shares of it, when the fist is back, and when it lands.
const BEAT: (f32, f32) = (0.8, 1.1);
const BEAT_RAISED: f32 = 0.5;
const BEAT_LANDS: f32 = 0.62;
/// Where the right wrist is then, in the space of the zombie: back over its shoulder, and on the glass.
const FIST_RAISED: Vec3 = Vec3::new(0.27, 1.42, -0.1);
const FIST_LANDED: Vec3 = Vec3::new(0.17, 1.17, -0.32);
/// Which way its elbow goes, and how fast the arms take that pose (or the climb's) and leave it, per
/// second.
const ELBOW: Vec3 = Vec3::new(1.0, -0.7, 0.4);
const POUND_BLEND: f32 = 12.0;
/// How far a blow throws the back forward, in radians.
const POUND_LEAN: f32 = 0.14;
/// The recording's blow comes this long after its start, and two are at least this far apart, whoever
/// beats: a horde's would be dozens of sounds at once. In seconds.
const POUND_LEAD: f32 = 0.09;
const POUND_APART: f32 = 0.14;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (play_clips, pound).run_if(in_state(AppState::InGame).or_else(resource_exists::<Title>)),
    );
    app.add_systems(
        PostUpdate,
        reach_out
            .after(AnimationSystems)
            .before(ArmPoseSystems)
            .run_if(in_state(AppState::InGame).or_else(resource_exists::<Title>)),
    );
}

/// A zombie beating on a window.
#[derive(Component, Debug)]
struct Pounding {
    elapsed: f32,
    /// How long between two blows of the same fist, in seconds.
    beat: f32,
    /// How much its arms do so, from 0 to 1.
    weight: f32,
}

impl Pounding {
    /// How far along its beat a fist is, from 0 to 1: the left one (-1) half a beat behind the right one.
    fn phase(&self, side: f32) -> f32 {
        let late = if side < 0.0 { 0.5 } else { 0.0 };
        (self.elapsed / self.beat + late).fract()
    }

    /// How many blows are heard `elapsed` seconds in, both fists together.
    fn heard(&self, elapsed: f32) -> i32 {
        let half = self.beat / 2.0;
        ops::floor((elapsed + POUND_LEAD - (BEAT_LANDS - 0.5) * self.beat) / half) as i32
    }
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
    /// How much its arms do as the climb's clip says, from 0 to 1.
    climbing: f32,
}

/// Walks, or stands, with the character's clips.
fn play_clips(
    time: Res<Time>,
    character: Res<CharacterAssets>,
    clips: Res<Assets<AnimationClip>>,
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
        let climbs = *activity == Activity::Climb;
        let wanted = if climbs { 1.0 } else { 0.0 };
        shamble.climbing += (wanted - shamble.climbing) * (1.0 - ops::exp(-POUND_BLEND * dt));
        let clip = if climbs {
            Clip::Climb
        } else if shamble.speed <= STANDING {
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
            if climbs {
                let length = character
                    .clip(clip)
                    .and_then(|climb| clips.get(climb))
                    .map_or(CLIMB_TIME, |climb| climb.duration());
                transitions
                    .play(&mut animation_player, node, CLIMB_BLEND)
                    .set_speed(length / CLIMB_TIME);
            } else {
                transitions
                    .play(&mut animation_player, node, CLIP_BLEND)
                    .repeat();
            }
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

/// Beats on the windows, heard from where the fists land.
fn pound(
    time: Res<Time>,
    camera: Option<Single<&Transform, With<Viewer>>>,
    mut zombies: Query<
        (Entity, &Activity, &Transform, Option<&mut Pounding>),
        (With<NpcVisuals>, With<Shamble>),
    >,
    title: Option<Res<Title>>,
    mut quiet: Local<f32>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    *quiet -= dt;
    for (entity, activity, transform, pounding) in &mut zombies {
        let beats = *activity == Activity::Pound;
        let Some(mut pounding) = pounding else {
            if beats {
                // Each at its own pace.
                let pace = (entity.index_u32() as f32 * 0.618).fract();
                commands.entity(entity).insert(Pounding {
                    elapsed: 0.0,
                    beat: BEAT.0.lerp(BEAT.1, pace) * title.as_ref().map_or(1.0, |_| title::SLOWER),
                    weight: 0.0,
                });
            }
            continue;
        };
        let wanted = if beats { 1.0 } else { 0.0 };
        pounding.weight += (wanted - pounding.weight) * (1.0 - ops::exp(-POUND_BLEND * dt));
        if !beats && pounding.weight < 0.01 {
            commands.entity(entity).remove::<Pounding>();
            continue;
        }
        let before = pounding.elapsed;
        pounding.elapsed += dt;
        let landed = pounding.heard(pounding.elapsed) > pounding.heard(before);
        let at = transform.transform_point(FIST_LANDED.with_x(0.0));
        let volume = (camera.as_ref()).map_or(0.0, |ears| distance_volume(ears.translation, at));
        if beats && landed && volume > 0.0 && *quiet <= 0.0 {
            *quiet = POUND_APART;
            // Not two alike.
            let speed = 0.88 + 0.24 * (pounding.elapsed * 7.3).fract();
            let (effect, volume) = match title {
                Some(_) => (
                    SoundEffect::TitleBlow,
                    title::blow(pounding.heard(pounding.elapsed)),
                ),
                None => (SoundEffect::ZombiePound, volume),
            };
            commands.trigger(
                PlaySound::new(effect)
                    .with_volume(volume)
                    .with_speed(speed)
                    .at(at),
            );
        }
    }
}

/// Poses the arms, the back and the head over the clips.
fn reach_out(
    zombies: Query<(&Shamble, Option<&Pounding>, &ArmBones, &GestureBones)>,
    mut transforms: Query<&mut Transform>,
) {
    for (shamble, pounding, right_arm, bones) in &zombies {
        let mut arm = Arm {
            transforms: &mut transforms,
        };
        let (stoop, neck) = if shamble.reaches || shamble.running {
            (STOOP, NECK)
        } else {
            (LISTENER_STOOP, LISTENER_NECK)
        };
        // Thrown at the glass by each blow.
        let stoop = pounding.map_or(stoop, |pounding| {
            let thrown = [1.0, -1.0].map(|side| thrown(pounding.phase(side)));
            stoop + POUND_LEAN * thrown[0].max(thrown[1]) * pounding.weight
        });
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
            let reaching = 1.0 - shamble.climbing;
            if let Some(elbow) = arm.point(&shoulder, bones.upper_arm, upper, reaching) {
                arm.point(&elbow, bones.forearm, forearm, reaching);
            }
            let Some(pounding) = pounding else {
                continue;
            };
            let (wrist, back) = fist(pounding.phase(side));
            let mirrored = Vec3::new(side, 1.0, 1.0);
            let weight = pounding.weight;
            grips::reach(&mut arm, bones, wrist * mirrored, ELBOW * mirrored, weight);
            if let Some([_, _, forearm]) = arm.joints(bones) {
                // Its palm to the glass, its fingers up.
                let hand = Quat::from_rotation_z(-0.25 * side) * Quat::from_rotation_x(back);
                arm.turn(&forearm, bones.hand, |_| hand, weight);
            }
        }
    }
}

/// Where a right wrist beating on a window is at `phase` (0 to 1) of its beat, in the space of the zombie,
/// and how far back its hand leans, in radians: it leaves the glass, slowly, comes down on it at once, and
/// stays there.
fn fist(phase: f32) -> (Vec3, f32) {
    let raised = if phase < BEAT_RAISED {
        let t = phase / BEAT_RAISED;
        t * t * (3.0 - 2.0 * t)
    } else {
        let t = ((phase - BEAT_RAISED) / (BEAT_LANDS - BEAT_RAISED)).min(1.0);
        1.0 - t * t
    };
    (FIST_LANDED.lerp(FIST_RAISED, raised), 0.7 * raised)
}

/// How much the body is thrown forward at `phase` of a fist's beat, from 0 to 1.
fn thrown(phase: f32) -> f32 {
    if phase < BEAT_LANDS {
        ((phase - BEAT_RAISED) / (BEAT_LANDS - BEAT_RAISED)).max(0.0)
    } else {
        1.0 - (phase - BEAT_LANDS) / (1.0 - BEAT_LANDS)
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

    #[test]
    fn fists_beat_in_turn_and_are_heard_as_they_land() {
        assert!(fist(BEAT_RAISED).0.distance(FIST_RAISED) < 1e-4);
        assert!(fist(BEAT_LANDS).0.distance(FIST_LANDED) < 1e-4);
        assert!(fist(0.999).0.distance(fist(0.0).0) < 1e-2);
        let mut pounding = Pounding {
            elapsed: 0.0,
            beat: 1.0,
            weight: 1.0,
        };
        let (mut heard, mut apart) = (0, 0.0_f32);
        for _ in 0..600 {
            let before = pounding.elapsed;
            pounding.elapsed += 0.01;
            if pounding.heard(pounding.elapsed) > pounding.heard(before) {
                heard += 1;
                // The recording's blow comes as a fist lands.
                pounding.elapsed += POUND_LEAD;
                let off = |side| (pounding.phase(side) - BEAT_LANDS).abs();
                apart = apart.max(off(1.0).min(off(-1.0)));
                pounding.elapsed -= POUND_LEAD;
            }
        }
        assert_eq!(heard, 12);
        assert!(apart < 0.02, "{apart}");
    }
}
