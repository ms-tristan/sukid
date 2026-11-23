//! Turns the keyboard state into the [`PlayerInput`] sent to the server.

use super::GameState;
use super::camera::OrbitCamera;
use bevy::math::ops;
use bevy::prelude::*;
use lightyear::prelude::client::input::InputSystems;
use lightyear::prelude::input::native::{ActionState, InputMarker};
use sukid_shared::protocol::PlayerInput;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        FixedPreUpdate,
        write_input.in_set(InputSystems::WriteClientInputs),
    );
}

/// Records this tick's input; Lightyear buffers it, sends it, and replays it on rollbacks.
fn write_input(
    keys: Res<ButtonInput<KeyCode>>,
    state: Option<Res<State<GameState>>>,
    camera: Option<Single<&OrbitCamera>>,
    mut inputs: Query<&mut ActionState<PlayerInput>, With<InputMarker<PlayerInput>>>,
) {
    let playing = state.is_some_and(|state| *state.get() == GameState::Playing);
    let input = match camera {
        Some(camera) if playing => PlayerInput::from_direction(movement_direction(&keys, camera.yaw)),
        // Stop moving while paused.
        _ => PlayerInput::default(),
    };
    // Write the input every tick, even when it's unchanged: a missing input is not "no movement".
    for mut action_state in &mut inputs {
        action_state.0 = input;
    }
}

/// The ground-plane direction (`x`, `z`) requested with WASD or the arrow keys, relative to the
/// camera. Physical key codes are used, so that it works with any keyboard layout.
fn movement_direction(keys: &ButtonInput<KeyCode>, camera_yaw: f32) -> Vec2 {
    let axis = |positive: [KeyCode; 2], negative: [KeyCode; 2]| {
        f32::from(keys.any_pressed(positive)) - f32::from(keys.any_pressed(negative))
    };
    let forward = axis([KeyCode::KeyW, KeyCode::ArrowUp], [KeyCode::KeyS, KeyCode::ArrowDown]);
    let right = axis([KeyCode::KeyD, KeyCode::ArrowRight], [KeyCode::KeyA, KeyCode::ArrowLeft]);
    let (sin, cos) = ops::sin_cos(camera_yaw);
    let camera_forward = Vec2::new(-sin, -cos);
    let camera_right = Vec2::new(cos, -sin);
    (camera_forward * forward + camera_right * right).normalize_or_zero()
}
