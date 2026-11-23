//! The 3D game: arena, players, third-person camera, controls and HUD.

mod camera;
mod hud;
mod input;
mod players;
mod world;

use crate::AppState;
use bevy::prelude::*;
use bevy::transform::TransformSystems;
use bevy::window::WindowFocused;
use lightyear::frame_interpolation::{FrameInterpolationPlugin, FrameInterpolationSystems};
use lightyear::prelude::RollbackSystems;

/// Whether the player is playing or in the pause menu (where the cursor is released).
#[derive(SubStates, Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[source(AppState = AppState::InGame)]
enum GameState {
    #[default]
    Playing,
    Paused,
}

/// Order of the presentation systems, which turn the simulation state into what is rendered.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum PresentationSystems {
    /// Write the players' `Transform` from their (interpolated) simulation state.
    SyncTransforms,
    /// Place the camera behind the local player.
    Camera,
}

pub(crate) fn plugin(app: &mut App) {
    app.add_sub_state::<GameState>();
    // Smooths the predicted player between fixed ticks (rendering runs at the display rate).
    // Lightyear already adds it when the protocol registers a correction function.
    if !app.is_plugin_added::<FrameInterpolationPlugin>() {
        app.add_plugins(FrameInterpolationPlugin);
    }
    app.configure_sets(
        PostUpdate,
        (PresentationSystems::SyncTransforms, PresentationSystems::Camera)
            .chain()
            .after(FrameInterpolationSystems::Interpolate)
            .after(RollbackSystems::VisualCorrection)
            .before(TransformSystems::Propagate),
    );
    app.add_plugins((
        world::plugin,
        players::plugin,
        camera::plugin,
        input::plugin,
        hud::plugin,
    ));
    app.add_systems(
        Update,
        (toggle_pause, pause_when_unfocused).run_if(in_state(AppState::InGame)),
    );
}

fn toggle_pause(
    keys: Res<ButtonInput<KeyCode>>,
    state: Res<State<GameState>>,
    mut next_state: ResMut<NextState<GameState>>,
) {
    if keys.just_pressed(KeyCode::Escape) {
        next_state.set(match state.get() {
            GameState::Playing => GameState::Paused,
            GameState::Paused => GameState::Playing,
        });
    }
}

/// Release the cursor and stop moving when the window loses focus.
fn pause_when_unfocused(
    mut focus_events: MessageReader<WindowFocused>,
    mut next_state: ResMut<NextState<GameState>>,
) {
    if focus_events.read().any(|event| !event.focused) {
        next_state.set(GameState::Paused);
    }
}
