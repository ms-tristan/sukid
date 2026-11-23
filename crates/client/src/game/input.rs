//! Turns the keyboard state into the [`PlayerInput`] sent to the server, following the key
//! bindings and the run / crouch modes of the settings.

use super::GameState;
use super::camera::OrbitCamera;
use crate::AppState;
use crate::settings::{Action, ButtonMode, KeyBindings, Settings};
use bevy::input::InputSystems as BevyInputSystems;
use bevy::math::ops;
use bevy::prelude::*;
use lightyear::prelude::client::input::InputSystems;
use lightyear::prelude::input::native::{ActionState, InputMarker};
use sukid_shared::protocol::{Actions, PlayerInput};

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<ActionPresses>();
    app.add_systems(
        PreUpdate,
        record_presses
            .after(BevyInputSystems)
            .run_if(in_state(GameState::Playing)),
    );
    app.add_systems(OnExit(AppState::InGame), forget_presses);
    app.add_systems(
        FixedPreUpdate,
        write_input.in_set(InputSystems::WriteClientInputs),
    );
}

/// Key presses that last beyond the frame they happen in.
///
/// Inputs are written once per tick, but a frame may run several ticks or none at all. Toggles
/// and jumps react to presses, so they're recorded every frame, and read by the next tick: a quick
/// tap is never lost, and a press never counts twice.
#[derive(Resource, Default, Debug)]
struct ActionPresses {
    run_toggled: bool,
    crouch_toggled: bool,
    jump_requested: bool,
}

fn record_presses(
    keys: Res<ButtonInput<KeyCode>>,
    settings: Res<Settings>,
    mut presses: ResMut<ActionPresses>,
) {
    let bindings = &settings.bindings;
    let gameplay = &settings.gameplay;
    if gameplay.run_mode == ButtonMode::Toggle && bindings.just_pressed(Action::Run, &keys) {
        presses.run_toggled = !presses.run_toggled;
    }
    if gameplay.crouch_mode == ButtonMode::Toggle && bindings.just_pressed(Action::Crouch, &keys) {
        presses.crouch_toggled = !presses.crouch_toggled;
    }
    if bindings.just_pressed(Action::Jump, &keys) {
        presses.jump_requested = true;
    }
}

/// A new session starts standing and walking.
fn forget_presses(mut presses: ResMut<ActionPresses>) {
    *presses = ActionPresses::default();
}

/// Records this tick's input; Lightyear buffers it, sends it, and replays it on rollbacks.
fn write_input(
    keys: Res<ButtonInput<KeyCode>>,
    settings: Res<Settings>,
    state: Option<Res<State<GameState>>>,
    camera: Option<Single<&OrbitCamera>>,
    mut presses: ResMut<ActionPresses>,
    mut inputs: Query<&mut ActionState<PlayerInput>, With<InputMarker<PlayerInput>>>,
) {
    let playing = state.is_some_and(|state| *state.get() == GameState::Playing);
    let input = match camera {
        Some(camera) if playing => {
            let bindings = &settings.bindings;
            let gameplay = &settings.gameplay;
            let held = |action, mode, toggled| match mode {
                ButtonMode::Hold => bindings.pressed(action, &keys),
                ButtonMode::Toggle => toggled,
            };
            let actions = Actions::NONE
                .with(
                    Actions::RUN,
                    held(Action::Run, gameplay.run_mode, presses.run_toggled),
                )
                .with(
                    Actions::CROUCH,
                    held(Action::Crouch, gameplay.crouch_mode, presses.crouch_toggled),
                )
                .with(
                    Actions::JUMP,
                    presses.jump_requested || bindings.pressed(Action::Jump, &keys),
                );
            PlayerInput::new(movement_direction(bindings, &keys, camera.yaw), actions)
        }
        // Stop moving while paused.
        _ => PlayerInput::default(),
    };
    presses.jump_requested = false;
    // Write the input every tick, even when it's unchanged: a missing input is not "no movement".
    for mut action_state in &mut inputs {
        action_state.0 = input;
    }
}

/// The ground-plane direction (`x`, `z`) requested with the movement keys, relative to the camera.
fn movement_direction(
    bindings: &KeyBindings,
    keys: &ButtonInput<KeyCode>,
    camera_yaw: f32,
) -> Vec2 {
    let axis = |positive, negative| {
        f32::from(bindings.pressed(positive, keys)) - f32::from(bindings.pressed(negative, keys))
    };
    let forward = axis(Action::MoveForward, Action::MoveBackward);
    let right = axis(Action::MoveRight, Action::MoveLeft);
    let (sin, cos) = ops::sin_cos(camera_yaw);
    let camera_forward = Vec2::new(-sin, -cos);
    let camera_right = Vec2::new(cos, -sin);
    (camera_forward * forward + camera_right * right).normalize_or_zero()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(pressed: &[KeyCode]) -> ButtonInput<KeyCode> {
        let mut keys = ButtonInput::default();
        for key in pressed {
            keys.press(*key);
        }
        keys
    }

    #[test]
    fn movement_follows_bindings_and_camera() {
        let bindings = KeyBindings::default();
        // The camera looks towards -Z by default: forward is -Z.
        let forward = movement_direction(&bindings, &keys(&[KeyCode::KeyW]), 0.0);
        assert!(forward.distance(Vec2::NEG_Y) < 1e-6, "{forward}");
        // Secondary bindings work too, and opposite keys cancel out.
        let right = movement_direction(&bindings, &keys(&[KeyCode::ArrowRight]), 0.0);
        assert!(right.distance(Vec2::X) < 1e-6, "{right}");
        let none = movement_direction(&bindings, &keys(&[KeyCode::KeyA, KeyCode::KeyD]), 0.0);
        assert_eq!(none, Vec2::ZERO);
        let diagonal = movement_direction(&bindings, &keys(&[KeyCode::KeyW, KeyCode::KeyD]), 0.0);
        assert!((diagonal.length() - 1.0).abs() < 1e-6);
    }
}
