//! Sounds of the local player's movement: footsteps, jumps, landings, slides and climbs.
//!
//! Footsteps follow the clip the legs play: one plays each time a foot lands in it, so the steps
//! keep the clip's pace, walking, running or crouching, forwards or backwards. They sound of what
//! the feet land on: a car's steel, lying snow, loose ground, or concrete. The rest follows
//! the predicted state, so it plays as soon as the player acts instead of a round trip later. When
//! a rollback corrects that state, a sound may rarely be added or skipped.

use super::atmosphere::Atmosphere;
use super::players::{CharacterAssets, Clip, LocalPlayer, Motion, Rig};
use crate::AppState;
use crate::audio::{PlaySound, SoundEffect};
use bevy::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::protocol::{FramePosition, Position, Stance, Traversal, VerticalVelocity};
use sukid_shared::terrain::Surface;
use sukid_shared::upgrades::Upgrades;

/// Crouching players step quietly.
const CROUCHED_STEP_VOLUME: f32 = 0.45;
/// And so do felt soles.
const FELT_STEP_VOLUME: f32 = 0.5;
/// Successive footsteps cycle through these playback speeds, so that they don't sound identical.
const FOOTSTEP_SPEEDS: [f32; 4] = [1.0, 0.93, 1.06, 0.97];

/// What the last frame's movement looked like, to detect what changed.
#[derive(Component, Debug, Default)]
struct MovementSounds {
    airborne: bool,
    sliding: bool,
    climbing: bool,
    /// The walking clip the legs played, and how far along its cycle (0 to 1).
    gait: Option<(Clip, f32)>,
    steps: usize,
}

pub(super) fn plugin(app: &mut App) {
    // After the clips advanced, which happens in `PostUpdate`: this frame's steps are heard on the
    // next one, as they're seen.
    app.add_systems(
        Update,
        (track_local_player, play_movement_sounds)
            .chain()
            .run_if(in_state(AppState::InGame)),
    );
}

/// Where the feet land in each walking clip, as shares of its cycle: read from the height of the
/// character's toes along the clips (`tools/blender` made the crouched walk from the walk).
fn footfalls(clip: Clip) -> &'static [f32] {
    match clip {
        Clip::Walk => &[0.32, 0.82],
        Clip::Run => &[0.36, 0.86],
        Clip::CrouchWalk => &[0.31, 0.81],
        _ => &[],
    }
}

/// What a step sounds of: a car's steel when riding one (in it or on its roof), the snow where it
/// lies in the open, loose ground where the bare terrain is earth, or anything else built or hard.
fn step_sound(riding: bool, snow: bool, surface: Option<Surface>) -> SoundEffect {
    match (riding, snow, surface) {
        (true, ..) => SoundEffect::FootstepMetal,
        (_, true, _) => SoundEffect::FootstepSnow,
        (_, _, Some(Surface::Grass | Surface::Dirt | Surface::Sand)) => SoundEffect::FootstepGravel,
        _ => SoundEffect::Footstep,
    }
}

/// Whether a cycle going from `from` to `to` (shares of it, `forwards` or not) went past `mark`,
/// across its end too.
fn passes(from: f32, to: f32, forwards: bool, mark: f32) -> bool {
    let (start, end) = if forwards { (from, to) } else { (to, from) };
    if start <= end {
        start < mark && mark <= end
    } else {
        // Around the end of the cycle.
        mark > start || mark <= end
    }
}

fn track_local_player(
    players: Query<Entity, (LocalPlayer, Without<MovementSounds>)>,
    mut commands: Commands,
) {
    for player in &players {
        commands.entity(player).insert(MovementSounds::default());
    }
}

fn play_movement_sounds(
    mut players: Query<
        (
            &VerticalVelocity,
            &Stance,
            &Traversal,
            &Motion,
            Option<&Rig>,
            (&Position, &FramePosition, &Upgrades),
            &mut MovementSounds,
        ),
        LocalPlayer,
    >,
    arena: Option<Res<Arena>>,
    atmosphere: Res<Atmosphere>,
    animation_players: Query<&AnimationPlayer>,
    character: Res<CharacterAssets>,
    clips: Res<Assets<AnimationClip>>,
    mut commands: Commands,
) {
    for (
        vertical_velocity,
        stance,
        traversal,
        motion,
        rig,
        (position, frame, upgrades),
        mut sounds,
    ) in &mut players
    {
        // Players also walk on top of props: they're only in the air while rising or falling.
        let airborne = vertical_velocity.0 != 0.0;
        // Neither climbing nor flying makes steps, nor lands.
        let climbing = matches!(traversal, Traversal::Climb(_));
        let flying = *traversal == Traversal::Flying;
        let sliding = *stance == Stance::Sliding;
        match (sounds.airborne, airborne) {
            (false, true) if vertical_velocity.0 > 0.0 => {
                commands.trigger(PlaySound::new(SoundEffect::Jump));
            }
            // Catching a ledge stops a fall too, but it's no landing.
            (true, false) if !climbing => {
                commands.trigger(PlaySound::new(SoundEffect::Land));
            }
            _ => {}
        }
        if climbing && !sounds.climbing {
            commands.trigger(PlaySound::new(SoundEffect::Climb));
        }
        if sliding && !sounds.sliding {
            commands.trigger(PlaySound::new(SoundEffect::Slide));
        }
        sounds.airborne = airborne;
        sounds.climbing = climbing;
        sounds.sliding = sliding;

        // Where the legs are in their cycle: no steps in the air, up a wall, or on one's back.
        let clip = motion.clip();
        let gait = (!airborne && !climbing && !sliding && !flying)
            .then(|| {
                let rig = animation_players.get(rig?.0).ok()?;
                let active = rig.animation(character.node(clip)?)?;
                let length = clips.get(character.clip(clip)?)?.duration();
                (length > 0.0).then(|| (active.seek_time() / length, active.speed() >= 0.0))
            })
            .flatten();
        let last = sounds.gait.take();
        let Some((cycle, forwards)) = gait else {
            continue;
        };
        sounds.gait = Some((clip, cycle));
        // A clip that just started is no step: its feet were already down.
        let Some((last_clip, last_cycle)) = last.filter(|(last_clip, _)| *last_clip == clip) else {
            continue;
        };
        let _ = last_clip;
        let steps = footfalls(clip)
            .iter()
            .filter(|mark| passes(last_cycle, cycle, forwards, **mark))
            .count();
        for _ in 0..steps.min(1) {
            let volume = if clip == Clip::CrouchWalk {
                CROUCHED_STEP_VOLUME
            } else if upgrades.quiet_feet {
                FELT_STEP_VOLUME
            } else {
                1.0
            };
            let speed = FOOTSTEP_SPEEDS[sounds.steps % FOOTSTEP_SPEEDS.len()];
            let feet = position.0;
            let snow = atmosphere.snow_cover > 0.5
                && arena.as_ref().is_none_or(|arena| arena.is_open_sky(feet));
            let surface = arena.as_ref().and_then(|arena| arena.surface_under(feet));
            sounds.steps += 1;
            commands.trigger(
                PlaySound::new(step_sound(frame.car.is_some(), snow, surface))
                    .with_volume(volume)
                    .with_speed(speed),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_sound_of_what_they_land_on() {
        assert_eq!(
            step_sound(true, true, Some(Surface::Dirt)),
            SoundEffect::FootstepMetal
        );
        assert_eq!(step_sound(false, true, None), SoundEffect::FootstepSnow);
        assert_eq!(
            step_sound(false, false, Some(Surface::Sand)),
            SoundEffect::FootstepGravel
        );
        assert_eq!(
            step_sound(false, false, Some(Surface::Cobbles)),
            SoundEffect::Footstep
        );
        assert_eq!(step_sound(false, false, None), SoundEffect::Footstep);
    }

    #[test]
    fn steps_are_heard_where_the_feet_land_in_the_cycle() {
        assert!(passes(0.3, 0.34, true, 0.32));
        assert!(!passes(0.33, 0.4, true, 0.32));
        // Across the end of the cycle.
        assert!(passes(0.9, 0.05, true, 0.95));
        assert!(passes(0.9, 0.05, true, 0.02));
        assert!(!passes(0.9, 0.05, true, 0.5));
        // Walking backwards plays the cycle the other way.
        assert!(passes(0.34, 0.3, false, 0.32));
        assert!(passes(0.05, 0.9, false, 0.95));
        assert!(!passes(0.3, 0.34, false, 0.32));
    }

    #[test]
    fn each_walking_clip_lands_both_feet_once_per_cycle() {
        for clip in [Clip::Walk, Clip::Run, Clip::CrouchWalk] {
            let marks = footfalls(clip);
            assert_eq!(marks.len(), 2, "{clip:?}");
            assert!((marks[1] - marks[0] - 0.5).abs() < 0.05, "{clip:?}");
        }
        assert!(footfalls(Clip::Idle).is_empty());
    }
}
