//! Sounds of the local player's movement: footsteps, jumps, landings, slides and climbs.
//!
//! They follow the predicted state, so they play as soon as the player acts instead of a round
//! trip later. When a rollback corrects that state, a sound may rarely be added or skipped.

use super::players::LocalPlayer;
use crate::AppState;
use crate::audio::{PlaySound, SoundEffect};
use bevy::prelude::*;
use sukid_shared::protocol::{Position, Stance, Traversal, VerticalVelocity};

/// Ground distance between two footsteps, in meters. Running covers it faster, so steps come
/// quicker on their own.
const STRIDE: f32 = 2.2;
/// Crouching players step quietly.
const CROUCHED_STEP_VOLUME: f32 = 0.45;
/// A larger move in a single frame is a correction or a respawn, not walking.
const MAX_FRAME_DISTANCE: f32 = 1.0;
/// Successive footsteps cycle through these playback speeds, so that they don't sound identical.
const FOOTSTEP_SPEEDS: [f32; 4] = [1.0, 0.93, 1.06, 0.97];

/// What the last frame's movement looked like, to detect what changed.
#[derive(Component, Debug)]
struct MovementSounds {
    last_position: Vec3,
    airborne: bool,
    sliding: bool,
    climbing: bool,
    distance_since_step: f32,
    steps: usize,
}

pub(super) fn plugin(app: &mut App) {
    // In `Update`, `Position` holds the simulated value (frame interpolation only writes the
    // displayed one later, in `PostUpdate`).
    app.add_systems(
        Update,
        (track_local_player, play_movement_sounds)
            .chain()
            .run_if(in_state(AppState::InGame)),
    );
}

fn track_local_player(
    players: Query<(Entity, &Position), (LocalPlayer, Without<MovementSounds>)>,
    mut commands: Commands,
) {
    for (player, position) in &players {
        commands.entity(player).insert(MovementSounds {
            last_position: position.0,
            airborne: false,
            sliding: false,
            climbing: false,
            // The first step comes half a stride after starting to walk.
            distance_since_step: STRIDE / 2.0,
            steps: 0,
        });
    }
}

fn play_movement_sounds(
    mut players: Query<
        (
            &Position,
            &VerticalVelocity,
            &Stance,
            &Traversal,
            &mut MovementSounds,
        ),
        LocalPlayer,
    >,
    mut commands: Commands,
) {
    for (position, vertical_velocity, stance, traversal, mut sounds) in &mut players {
        // Players also walk on top of props: they're only in the air while rising or falling.
        let airborne = vertical_velocity.0 != 0.0;
        let climbing = matches!(traversal, Traversal::Climb(_));
        let sliding = *stance == Stance::Sliding;
        let moved = position.0 - sounds.last_position;
        sounds.last_position = position.0;
        match (sounds.airborne, airborne) {
            (false, true) if vertical_velocity.0 > 0.0 => {
                commands.trigger(PlaySound::new(SoundEffect::Jump));
            }
            // Catching a ledge stops a fall too, but it's no landing.
            (true, false) if !climbing => {
                commands.trigger(PlaySound::new(SoundEffect::Land));
                sounds.distance_since_step = STRIDE / 2.0;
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
        // No steps in the air, up a wall, or on one's back.
        if airborne || climbing || sliding {
            sounds.distance_since_step = STRIDE / 2.0;
            continue;
        }
        let ground_distance = Vec2::new(moved.x, moved.z).length();
        if ground_distance < MAX_FRAME_DISTANCE {
            sounds.distance_since_step += ground_distance;
        }
        if sounds.distance_since_step >= STRIDE {
            sounds.distance_since_step -= STRIDE;
            let volume = match stance {
                Stance::Standing => 1.0,
                Stance::Crouching | Stance::Sliding => CROUCHED_STEP_VOLUME,
            };
            let speed = FOOTSTEP_SPEEDS[sounds.steps % FOOTSTEP_SPEEDS.len()];
            sounds.steps += 1;
            commands.trigger(
                PlaySound::new(SoundEffect::Footstep)
                    .with_volume(volume)
                    .with_speed(speed),
            );
        }
    }
}
