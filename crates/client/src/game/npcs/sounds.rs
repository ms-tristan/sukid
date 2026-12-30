//! What creatures sound like: pigeons coo and clatter off, cats meow and hiss, zombies groan,
//! drag their feet and snarl as they strike, the Listener clicks and shrieks once it hears someone, Grandfather Frost
//! laughs, a Porter whistles before it rushes, and the bells of its sleigh ring at each of its steps. Like props' knocks, they're heard from what the
//! client sees them do: the server sends nothing more.
//!
//! Calls come now and then, at random: each client hears its own, which is all ambience needs.

use super::super::camera::PlayerCamera;
use super::NpcVisuals;
use crate::AppState;
use crate::audio::{PlaySound, SoundEffect, distance_volume};
use bevy::prelude::*;
use sukid_shared::city::rng::Rng;
use sukid_shared::life::Life;
use sukid_shared::npc::{Activity, Npc, NpcKind};

/// How long between two calls of a creature, in seconds.
const PIGEON_CALLS: (f32, f32) = (5.0, 14.0);
const CAT_CALLS: (f32, f32) = (20.0, 45.0);
const ZOMBIE_CALLS: (f32, f32) = (4.0, 10.0);
/// Often: it is heard before it is met.
const LISTENER_CALLS: (f32, f32) = (1.5, 4.5);
/// A zombie's feet scrape the ground this often, in meters, and the Listener's claws.
const ZOMBIE_STRIDE: f32 = 0.9;
const LISTENER_STRIDE: f32 = 1.6;
/// A Porter's, which shake the ground.
const PORTER_STRIDE: f32 = 1.1;
/// Grandfather Frost's strides, whose bells are heard as often, and between two peals of them while it stands.
const FROST_STRIDE: f32 = 1.25;
const FROST_CALLS: (f32, f32) = (3.0, 7.0);

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (give_voices, speak)
            .chain()
            .run_if(in_state(AppState::InGame)),
    );
}

/// What a creature last sounded like, to hear what changed.
#[derive(Component, Debug)]
struct Voice {
    rng: Rng,
    /// Seconds until its next call.
    next_call: f32,
    activity: Activity,
    alive: bool,
    last: Vec3,
    walked: f32,
}

fn give_voices(
    creatures: Query<(Entity, &Activity, &Transform), (With<NpcVisuals>, Without<Voice>)>,
    mut commands: Commands,
) {
    for (entity, activity, transform) in &creatures {
        let mut rng = Rng::new(entity.to_bits());
        commands.entity(entity).insert(Voice {
            next_call: rng.range(0.0, 10.0),
            rng,
            activity: *activity,
            alive: true,
            last: transform.translation,
            walked: 0.0,
        });
    }
}

fn speak(
    time: Res<Time>,
    camera: Option<Single<&Transform, With<PlayerCamera>>>,
    mut creatures: Query<(&Npc, &Activity, &Life, &Transform, &mut Voice), With<NpcVisuals>>,
    mut commands: Commands,
) {
    let Some(camera) = camera else {
        return;
    };
    let listener = camera.translation;
    let dt = time.delta_secs();
    for (npc, activity, life, transform, mut voice) in &mut creatures {
        let at = transform.translation;
        let volume = distance_volume(listener, at);
        let mut play = |effect: SoundEffect, loudness: f32, speed: f32| {
            if volume > 0.0 {
                commands.trigger(
                    PlaySound::new(effect)
                        .with_volume(volume * loudness)
                        .with_speed(speed)
                        .at(at),
                );
            }
        };
        let pitch = voice.rng.range(0.92, 1.08) * voice_of(npc.kind);
        if voice.alive && !life.is_alive() {
            voice.alive = false;
            let (effect, speed) = death_cry(npc.kind);
            play(effect, 1.0, speed);
        }
        if !voice.alive {
            continue;
        }
        if *activity != voice.activity {
            let before = core::mem::replace(&mut voice.activity, *activity);
            if let Some(effect) = reaction(npc.kind, before, *activity) {
                play(effect, 1.0, pitch);
            }
        }
        voice.next_call -= dt;
        if voice.next_call <= 0.0 {
            let (min, max) = match npc.kind {
                NpcKind::Pigeon => PIGEON_CALLS,
                NpcKind::Cat => CAT_CALLS,
                NpcKind::Zombie | NpcKind::Porter | NpcKind::Leech | NpcKind::Crawler => {
                    ZOMBIE_CALLS
                }
                NpcKind::Listener => LISTENER_CALLS,
                NpcKind::Frost => FROST_CALLS,
            };
            voice.next_call = voice.rng.range(min, max);
            if let Some(effect) = call(npc.kind, *activity) {
                play(effect, 0.7, pitch);
            }
        }
        let stride = match npc.kind {
            NpcKind::Zombie | NpcKind::Leech => Some((ZOMBIE_STRIDE, 0.5)),
            NpcKind::Porter => Some((PORTER_STRIDE, 1.0)),
            NpcKind::Listener => Some((LISTENER_STRIDE, 0.9)),
            NpcKind::Frost => Some((FROST_STRIDE, 1.0)),
            // It rolls.
            NpcKind::Pigeon | NpcKind::Cat | NpcKind::Crawler => None,
        };
        if let Some((stride, loudness)) = stride {
            voice.walked += (at - voice.last).xz().length().min(1.0);
            if voice.walked > stride {
                voice.walked = 0.0;
                let speed = if npc.kind == NpcKind::Frost { 0.6 } else { 0.8 };
                play(SoundEffect::Footstep, loudness, speed * pitch);
                if npc.kind == NpcKind::Porter {
                    play(SoundEffect::ImpactMetal, 0.5, 0.6);
                }
                if npc.kind == NpcKind::Frost {
                    play(SoundEffect::FrostBells, 0.6, pitch);
                }
            }
        }
        voice.last = at;
    }
}

/// The sound of a creature starting to do something, `before` which it did something else, if any.
fn reaction(kind: NpcKind, before: Activity, activity: Activity) -> Option<SoundEffect> {
    match (kind, activity) {
        // As it wakes, and as it finds somebody, not each time it goes on after them.
        (NpcKind::Frost, Activity::Run) if before == Activity::Strike => None,
        (NpcKind::Frost, Activity::Run) => Some(SoundEffect::FrostLaugh),
        (NpcKind::Frost, _) if before == Activity::Sleep => Some(SoundEffect::FrostLaugh),
        (NpcKind::Pigeon, Activity::Fly) => Some(SoundEffect::PigeonWings),
        (NpcKind::Cat, Activity::Run) => Some(SoundEffect::CatHiss),
        (NpcKind::Porter, Activity::Brace) => Some(SoundEffect::PorterWhistle),
        // Into a wall.
        (NpcKind::Porter, Activity::Dazzled) if before == Activity::Rush => {
            Some(SoundEffect::GateSlam)
        }
        (_, Activity::Strike) if kind != NpcKind::Frost => Some(SoundEffect::ZombieStrike),
        (NpcKind::Listener, Activity::Run) => Some(SoundEffect::ListenerScream),
        (_, Activity::Rising) => Some(SoundEffect::ZombieGroan),
        (NpcKind::Crawler, _) if before == Activity::Slumped => Some(SoundEffect::ZombieGroan),
        _ => None,
    }
}

/// A creature's call, unless what it's doing keeps it quiet.
fn call(kind: NpcKind, activity: Activity) -> Option<SoundEffect> {
    match (kind, activity) {
        (NpcKind::Pigeon, Activity::Fly)
        | (NpcKind::Cat, Activity::Run)
        | (NpcKind::Listener, Activity::Run)
        | (_, Activity::Sleep | Activity::Slumped) => None,
        (NpcKind::Pigeon, _) => Some(SoundEffect::PigeonCoo),
        (NpcKind::Cat, _) => Some(SoundEffect::CatMeow),
        (NpcKind::Zombie | NpcKind::Porter | NpcKind::Leech | NpcKind::Crawler, _) => {
            Some(SoundEffect::ZombieGroan)
        }
        (NpcKind::Listener, _) => Some(SoundEffect::ListenerClick),
        (NpcKind::Frost, _) => Some(SoundEffect::FrostBells),
    }
}

/// How high its voice is, compared to a zombie's: the Porter's is as deep as it is big.
fn voice_of(kind: NpcKind) -> f32 {
    match kind {
        NpcKind::Porter => 0.68,
        NpcKind::Leech => 1.4,
        NpcKind::Crawler => 1.2,
        _ => 1.0,
    }
}

/// The last sound of a creature, and how fast it plays.
fn death_cry(kind: NpcKind) -> (SoundEffect, f32) {
    match kind {
        NpcKind::Pigeon => (SoundEffect::PigeonWings, 1.4),
        NpcKind::Cat => (SoundEffect::CatMeow, 0.75),
        NpcKind::Zombie => (SoundEffect::ZombieGroan, 0.7),
        // What it drank goes out of it.
        NpcKind::Leech => (SoundEffect::PowerDown, 1.5),
        NpcKind::Porter | NpcKind::Crawler => (SoundEffect::ZombieGroan, 0.7 * voice_of(kind)),
        NpcKind::Listener => (SoundEffect::ListenerScream, 0.6),
        NpcKind::Frost => (SoundEffect::FrostLaugh, 0.5),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_creature_calls_and_cries() {
        for kind in NpcKind::ALL {
            assert!(call(kind, Activity::Idle).is_some(), "{kind:?}");
        }
        assert_eq!(call(NpcKind::Cat, Activity::Sleep), None);
        assert_eq!(
            reaction(NpcKind::Pigeon, Activity::Idle, Activity::Fly),
            Some(SoundEffect::PigeonWings)
        );
        let laughs = |before| reaction(NpcKind::Frost, before, Activity::Run).is_some();
        assert!(laughs(Activity::Walk) && !laughs(Activity::Strike));
    }
}
