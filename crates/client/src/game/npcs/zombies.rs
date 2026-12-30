//! How zombies move: the character's clips, slowed to a shamble, with the arms reaching forward,
//! the head lolling, and a lunge when they strike. On the windows of a train, their fists beat in turn, and
//! are heard as they land. Up a ledge, their arms leave off reaching to pull them up. The Listener walks and runs with the same clips,
//! its arms hanging but to strike, an ear always turned up. Grandfather Frost strides, its staff in hand (see
//! [`super::frost`]).
//!
//! Whoever sleeps, in a store without power, stands as the mannequins do, its eyes out; whoever a flash dazzles
//! throws its arms before them, out too. One left in a station sits slumped, its eyes out as well, on the first frame
//! of the clip it gets up with. A Porter crouches behind its buffers to rush, and a Crawler, flat on its board, pulls
//! itself along with one arm after the other.

use super::super::camera::PlayerCamera;
use super::super::grips;
use super::super::held_items::{Arm, ArmPoseSystems};
use super::super::outfits::{Outfit, Wardrobe};
use super::super::players::{ArmBones, CharacterAssets, Clip, GestureBones, Rig};
use super::NpcVisuals;
use super::frost;
use crate::AppState;
use crate::audio::{PlaySound, SoundEffect, distance_volume};
use bevy::app::AnimationSystems;
use bevy::math::ops;
use bevy::prelude::*;
use core::time::Duration;
use sukid_shared::npc::{Activity, FROST_BLOW, Npc, NpcKind, RISE};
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
/// When an arm that strikes is up, down at the victim, and back, in seconds: the Listener's, and a zombie's, whose blow
/// has landed as soon as it touches.
const STRIKE: [f32; 3] = [0.35, 0.5, 0.9];
const SWAT: [f32; 3] = [0.09, 0.19, 0.6];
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
/// beats: a pack's would be dozens of sounds at once. In seconds.
const POUND_LEAD: f32 = 0.09;
const POUND_APART: f32 = 0.14;

/// How far a Porter bends behind its buffers to rush, in radians, how much it shakes as it braces itself, and how fast it
/// gets down there, per second.
const CROUCH: f32 = 0.62;
const TREMOR: f32 = 0.035;
const CROUCHES: f32 = 9.0;
/// How far a Crawler goes at each pull of an arm, in meters.
const PULL: f32 = 0.8;

/// How fast one falls asleep or wakes, and how fast its arms come up before its eyes and down again, per second.
const WAKING: f32 = 2.5;
const DAZZLING: f32 = 9.0;
/// How long one that is up takes to stoop and reach out, in seconds.
const DOWN_BLEND: f32 = 0.4;
/// How far the head hangs asleep, and is thrown back dazzled, in radians.
const NODDED: f32 = -0.55;
const FLINCH: f32 = 0.35;

/// Where whoever is dressed as a character is posed, over its clip.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct ShamblePoses;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (play_clips, pound, close_eyes)
            .chain()
            .run_if(in_state(AppState::InGame)),
    );
    app.add_systems(
        PostUpdate,
        reach_out
            .in_set(ShamblePoses)
            .after(AnimationSystems)
            .before(ArmPoseSystems)
            .run_if(in_state(AppState::InGame)),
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
#[derive(Component, Debug)]
pub(super) struct Shamble {
    kind: NpcKind,
    last: Option<Vec3>,
    pub speed: f32,
    /// How far it has gone, in meters.
    gone: f32,
    /// How long the strike shown has lasted, in seconds.
    pub strike: Option<f32>,
    striking: bool,
    running: bool,
    /// How much its arms do as the climb's clip says, from 0 to 1.
    climbing: f32,
    /// How much it sleeps, and is dazzled, from 0 to 1.
    pub asleep: f32,
    pub dazzled: f32,
    /// How far down behind its buffers it is, from 0 to 1, and how much it shakes there.
    crouched: f32,
    tremor: f32,
    /// How much of its pose is that of who gets up off the ground, from 0 to 1.
    down: f32,
    /// Whether its eyes were last shown shining.
    lit: bool,
}

impl Shamble {
    fn new(kind: NpcKind, activity: Activity) -> Self {
        Self {
            kind,
            last: None,
            speed: 0.0,
            gone: 0.0,
            strike: None,
            striking: false,
            running: false,
            climbing: 0.0,
            asleep: if matches!(activity, Activity::Sleep | Activity::Slumped) {
                1.0
            } else {
                0.0
            },
            dazzled: 0.0,
            crouched: 0.0,
            tremor: 0.0,
            down: 0.0,
            lit: true,
        }
    }

    /// Whether its arms reach forward (a zombie's do, always) or hang until it strikes.
    fn reaches(&self) -> bool {
        matches!(self.kind, NpcKind::Zombie | NpcKind::Leech)
    }

    /// When its arms are up, down and back as it strikes, in seconds.
    fn strike_times(&self) -> [f32; 3] {
        match self.kind {
            NpcKind::Zombie | NpcKind::Crawler => SWAT,
            _ => STRIKE,
        }
    }

    /// How long its strikes are shown, in seconds.
    fn strike_time(&self) -> f32 {
        match self.kind {
            NpcKind::Frost => FROST_BLOW,
            _ => self.strike_times()[2],
        }
    }

    /// Whether what shines on it does.
    pub fn is_lit(&self) -> bool {
        self.asleep < 0.5 && self.dazzled < 0.5
    }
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
        let size = match npc.kind {
            NpcKind::Zombie | NpcKind::Listener | NpcKind::Leech | NpcKind::Crawler => 1.0,
            // Its strides are as long as it is tall.
            NpcKind::Frost | NpcKind::Porter => npc.kind.definition().size,
            NpcKind::Pigeon | NpcKind::Cat => continue,
        };
        let Some(mut shamble) = shamble else {
            commands
                .entity(entity)
                .insert(Shamble::new(npc.kind, *activity));
            continue;
        };
        let position = transform.translation;
        let moved = shamble
            .last
            .map_or(0.0, |last| (position - last).xz().length());
        shamble.last = Some(position);
        // Not the way a car takes it.
        if *activity != Activity::Cling {
            shamble.gone += moved;
        }
        shamble.speed += (moved / dt - shamble.speed) * (1.0 - ops::exp(-SPEED_SMOOTHING * dt));
        // A strike starts over each time the server says so.
        let striking = *activity == Activity::Strike;
        if striking && !shamble.striking {
            shamble.strike = Some(0.0);
        }
        shamble.striking = striking;
        let time_shown = shamble.strike_time();
        if let Some(elapsed) = &mut shamble.strike {
            *elapsed += dt;
            if *elapsed > time_shown {
                shamble.strike = None;
            }
        }

        shamble.running = *activity == Activity::Run;
        let climbs = *activity == Activity::Climb;
        let sits = *activity == Activity::Slumped;
        let blend = |weight: &mut f32, shown: bool, pace: f32| {
            let wanted = if shown { 1.0 } else { 0.0 };
            *weight += (wanted - *weight) * (1.0 - ops::exp(-pace * dt));
        };
        blend(&mut shamble.climbing, climbs, POUND_BLEND);
        blend(
            &mut shamble.asleep,
            sits || *activity == Activity::Sleep,
            WAKING,
        );
        blend(
            &mut shamble.dazzled,
            *activity == Activity::Dazzled,
            DAZZLING,
        );
        let braces = *activity == Activity::Brace;
        blend(
            &mut shamble.crouched,
            braces || *activity == Activity::Rush,
            CROUCHES,
        );
        let shakes = if braces { TREMOR } else { 0.0 };
        shamble.tremor = shakes * ops::sin(time.elapsed_secs_wrapped() * 70.0);
        // Until it is up, its clip alone poses it. One without legs lies as it is.
        let has_legs = npc.kind != NpcKind::Crawler;
        let is_down = has_legs && (sits || *activity == Activity::Rising);
        shamble.down = match is_down {
            true => 1.0,
            false => (shamble.down - dt / DOWN_BLEND).max(0.0),
        };
        let clip = if climbs {
            Clip::Climb
        } else if is_down {
            Clip::Rise
        } else if shamble.speed <= STANDING || !has_legs {
            Clip::Idle
        } else if *activity == Activity::Rush
            || *activity == Activity::Run && !matches!(npc.kind, NpcKind::Frost | NpcKind::Porter)
        {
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
            if is_down {
                let length = (character.clip(clip).and_then(|rise| clips.get(rise)))
                    .map_or(RISE, |rise| rise.duration());
                transitions
                    .play(&mut animation_player, node, Duration::ZERO)
                    .set_speed(length / RISE);
            } else if climbs {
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
        if matches!(clip, Clip::Idle | Clip::Rise)
            && let Some(active) = animation_player.animation_mut(node)
        {
            // Nothing of a machine without power moves.
            let still = sits || *activity == Activity::Sleep;
            if active.is_paused() != still {
                match still {
                    true => active.pause(),
                    false => active.resume(),
                };
            }
        }
        let pace = match clip {
            Clip::Walk => Some(player::WALK_SPEED / SHUFFLE),
            Clip::Run => Some(player::RUN_SPEED),
            _ => None,
        };
        if let Some(pace) = pace
            && let Some(active) = animation_player.animation_mut(node)
        {
            let speed = (shamble.speed / size / pace).clamp(MIN_CLIP_SPEED, 1.2);
            if (active.speed() - speed).abs() > 0.02 {
                active.set_speed(speed);
            }
        }
    }
}

/// Puts out what shines on whoever sleeps or is dazzled, and lights it again.
fn close_eyes(
    mut creatures: Query<(Entity, &Npc, &mut Shamble)>,
    mut wardrobe: Wardrobe,
    mut commands: Commands,
) {
    for (entity, npc, mut shamble) in &mut creatures {
        let lit = shamble.is_lit();
        if lit != shamble.lit
            && wardrobe.light(entity, Outfit::of_creature(*npc), lit, &mut commands)
        {
            shamble.lit = lit;
        }
    }
}

/// Beats on the windows, heard from where the fists land.
fn pound(
    time: Res<Time>,
    camera: Option<Single<&Transform, With<PlayerCamera>>>,
    mut zombies: Query<
        (Entity, &Activity, &Transform, Option<&mut Pounding>),
        (With<NpcVisuals>, With<Shamble>),
    >,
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
                    beat: BEAT.0.lerp(BEAT.1, pace),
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
            commands.trigger(
                PlaySound::new(SoundEffect::ZombiePound)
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
        let (stoop, neck, loll) = match shamble.kind {
            NpcKind::Frost => (frost::stoop(shamble.strike), 0.0, 0.0),
            NpcKind::Listener if !shamble.running => (LISTENER_STOOP, LISTENER_NECK, LOLL),
            // Its board holds it straight, and its head is bent back already.
            NpcKind::Crawler => (0.0, 0.0, 0.0),
            // Its eye on who it is about to run down.
            NpcKind::Porter => {
                let bent = STOOP.lerp(CROUCH, shamble.crouched) + shamble.tremor;
                (bent, 0.8 * bent, 0.0)
            }
            _ => (STOOP, NECK, LOLL),
        };
        let up = 1.0 - shamble.down;
        let (stoop, neck, loll) = (stoop * up, neck * up, loll * up);
        let flinch = FLINCH * shamble.dazzled;
        let stoop = stoop * (1.0 - shamble.asleep) - flinch;
        let neck = neck.lerp(NODDED, shamble.asleep * up) + flinch;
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
            let loll = Quat::from_rotation_z(loll) * Quat::from_rotation_x(neck);
            arm.turn(&parent, bones.neck.bone, |current| loll * current, 1.0);
        }
        if shamble.kind == NpcKind::Frost {
            continue;
        }
        let dazzled = shamble.dazzled;
        let crawls = shamble.kind == NpcKind::Crawler;
        let poses = shamble.reaches() || crawls || shamble.strike.is_some();
        let crouched = shamble.crouched;
        if !poses && dazzled < 0.01 && crouched < 0.01 {
            continue;
        }
        for (bones, side) in [(right_arm, 1.0), (&bones.left_arm, -1.0)] {
            let (upper, forearm) = match shamble.strike {
                None if crawls => pulling(side, shamble.gone / PULL),
                strike => arm_directions(side, strike, shamble.strike_times()),
            };
            let (upper, forearm) = match poses {
                true => (upper, forearm),
                false => charging(side),
            };
            let shielding = shielding(side);
            let upper = upper.lerp(shielding.0, dazzled).normalize();
            let forearm = forearm.lerp(shielding.1, dazzled).normalize();
            let Some(shoulder) = arm.compose(&bones.chain) else {
                continue;
            };
            let reaching = match poses {
                true => (1.0 - shamble.climbing) * (1.0 - shamble.asleep) * up,
                false => dazzled.max(crouched),
            };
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

/// Where the arm of a Porter that rushes points, in its space: its elbows back, its fists by its buffers.
fn charging(side: f32) -> (Vec3, Vec3) {
    (
        Vec3::new(0.62 * side, -0.7, 0.35).normalize(),
        Vec3::new(-0.12 * side, -0.05, -1.0).normalize(),
    )
}

/// Where the arm of a Crawler points, in its space, `pulls` pulls of an arm along: reaching ahead on the ground, drawn
/// back past its shoulder, its elbow up, and thrown ahead again, one arm after the other.
fn pulling(side: f32, pulls: f32) -> (Vec3, Vec3) {
    let phase = (pulls / 2.0 + if side < 0.0 { 0.5 } else { 0.0 }).fract();
    // Slowly back, with its weight on it, and quickly ahead, over the ground.
    let (back, over) = if phase < 0.6 {
        (phase / 0.6, 0.0)
    } else {
        let t = (phase - 0.6) / 0.4;
        (1.0 - t, ops::sin(t * core::f32::consts::PI))
    };
    let back = back * back * (3.0 - 2.0 * back);
    let upper = Vec3::new(0.3, -0.16, -1.0).lerp(Vec3::new(0.95, 0.35, 0.25), back);
    let forearm = Vec3::new(0.05, -0.2, -1.0).lerp(Vec3::new(0.05, -0.75, -0.65), back);
    let lift = Vec3::Y * 0.3 * over;
    let mirrored = Vec3::new(side, 1.0, 1.0);
    (
        ((upper + lift) * mirrored).normalize(),
        ((forearm + lift) * mirrored).normalize(),
    )
}

/// Where an arm thrown before dazzled eyes points, in its space.
pub(super) fn shielding(side: f32) -> (Vec3, Vec3) {
    (
        Vec3::new(0.35 * side, 0.25, -0.9).normalize(),
        Vec3::new(-0.75 * side, 0.8, 0.0).normalize(),
    )
}

/// Where a zombie's arm points, in its space (facing `-Z`, its right towards `+X`): reaching
/// forward, or striking (`strike` seconds into the blow, which has it up, down and back at those times).
fn arm_directions(side: f32, strike: Option<f32>, [up, down, back]: [f32; 3]) -> (Vec3, Vec3) {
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
    if elapsed < up {
        blend(reaching, raised, elapsed / up)
    } else if elapsed < down {
        blend(raised, struck, (elapsed - up) / (down - up))
    } else {
        blend(struck, reaching, (elapsed - down) / (back - down))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arms_reach_forward_and_strike_down() {
        for times in [STRIKE, SWAT] {
            let [up, down, back] = times;
            let (upper, _) = arm_directions(1.0, None, times);
            assert!(upper.z < -0.9);
            let (raised, _) = arm_directions(1.0, Some(up), times);
            assert!(raised.y > 0.8, "{raised}");
            let (struck, _) = arm_directions(-1.0, Some(down), times);
            assert!(struck.y < -0.2 && struck.z < -0.8, "{struck}");
            let (back, _) = arm_directions(1.0, Some(back), times);
            assert!(back.distance(upper) < 1e-4);
        }
    }

    #[test]
    fn a_crawlers_arms_pull_in_turn_and_never_jump() {
        let mut before = pulling(1.0, 0.0);
        for step in 1..=200 {
            let pulls = step as f32 * 0.01;
            let (upper, forearm) = pulling(1.0, pulls);
            assert!(upper.distance(before.0) < 0.1 && forearm.distance(before.1) < 0.1);
            before = (upper, forearm);
            // One is ahead as the other comes back.
            let (other, _) = pulling(-1.0, pulls);
            assert!(upper.z < 0.0 || other.z < 0.0, "{pulls}");
        }
        assert!(before.0.distance(pulling(1.0, 0.0).0) < 1e-3);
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
