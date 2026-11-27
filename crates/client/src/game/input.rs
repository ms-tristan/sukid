//! Turns the keyboard, mouse and gamepad state into the [`PlayerInput`] sent to the server, following the
//! bindings and the run / crouch modes of the settings.

use super::GameState;
use super::aiming::Aiming;
use super::camera::OrbitCamera;
use super::hotbar::WantedSlot;
use crate::AppState;
use crate::gamepad;
use crate::settings::{Action, ButtonMode, InputButton, InputButtonSystems, KeyBindings, Settings};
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
            .after(InputButtonSystems)
            .run_if(in_state(GameState::Playing)),
    );
    app.add_systems(OnExit(AppState::InGame), forget_presses);
    app.add_systems(
        FixedPreUpdate,
        write_input.in_set(InputSystems::WriteClientInputs),
    );
}

/// The actions that start when their button is pressed, and the bit that sends them.
const TAPPED_ACTIONS: [(Action, Actions); 4] = [
    (Action::Jump, Actions::JUMP),
    (Action::Use, Actions::USE),
    (Action::PickUp, Actions::PICK_UP),
    (Action::Throw, Actions::THROW),
];

/// Button presses that last beyond the frame they happen in.
///
/// Inputs are written once per tick, but a frame may run several ticks or none at all. Toggles
/// and taps react to presses, so they're recorded every frame, and read by the next tick: a quick
/// tap is never lost, and a press never counts twice.
#[derive(Resource, Default, Debug)]
struct ActionPresses {
    run_toggled: bool,
    crouch_toggled: bool,
    tapped: Actions,
}

fn record_presses(
    buttons: Res<ButtonInput<InputButton>>,
    settings: Res<Settings>,
    mut presses: ResMut<ActionPresses>,
) {
    let bindings = &settings.bindings;
    let gameplay = &settings.gameplay;
    if gameplay.run_mode == ButtonMode::Toggle && bindings.just_pressed(Action::Run, &buttons) {
        presses.run_toggled = !presses.run_toggled;
    }
    if gameplay.crouch_mode == ButtonMode::Toggle && bindings.just_pressed(Action::Crouch, &buttons)
    {
        presses.crouch_toggled = !presses.crouch_toggled;
    }
    for (action, bit) in TAPPED_ACTIONS {
        if bindings.just_pressed(action, &buttons) {
            presses.tapped = presses.tapped | bit;
        }
    }
}

/// A new session starts standing and walking.
fn forget_presses(mut presses: ResMut<ActionPresses>) {
    *presses = ActionPresses::default();
}

/// Records this tick's input; Lightyear buffers it, sends it, and replays it on rollbacks.
fn write_input(
    buttons: Res<ButtonInput<InputButton>>,
    settings: Res<Settings>,
    state: Option<Res<State<GameState>>>,
    camera: Option<Single<&OrbitCamera>>,
    wanted_slot: Res<WantedSlot>,
    aiming: Aiming,
    gamepads: Query<&Gamepad>,
    mut presses: ResMut<ActionPresses>,
    mut inputs: Query<&mut ActionState<PlayerInput>, With<InputMarker<PlayerInput>>>,
) {
    let playing = state.is_some_and(|state| *state.get() == GameState::Playing);
    let input = match camera {
        Some(camera) if playing => {
            let bindings = &settings.bindings;
            let gameplay = &settings.gameplay;
            let held = |action, mode, toggled| match mode {
                ButtonMode::Hold => bindings.pressed(action, &buttons),
                ButtonMode::Toggle => toggled,
            };
            let mut actions = presses
                .tapped
                .with(
                    Actions::RUN,
                    held(Action::Run, gameplay.run_mode, presses.run_toggled),
                )
                .with(
                    Actions::CROUCH,
                    held(Action::Crouch, gameplay.crouch_mode, presses.crouch_toggled),
                )
                .with(Actions::AIM, bindings.pressed(Action::Aim, &buttons));
            for (action, bit) in TAPPED_ACTIONS {
                actions = actions.with(bit, bindings.pressed(action, &buttons));
            }
            let stick = gamepad::stick(&gamepads, Gamepad::left_stick);
            let direction = movement_direction(bindings, &buttons, stick, camera.yaw);
            PlayerInput::new(direction, actions)
        }
        // Stop moving while paused.
        _ => PlayerInput::default(),
    };
    let input = input
        .with_slot(wanted_slot.0)
        .with_aim(aiming.aim().unwrap_or_default());
    presses.tapped = Actions::NONE;
    // Write the input every tick, even when it's unchanged: a missing input is not "no movement".
    for mut action_state in &mut inputs {
        action_state.0 = input;
    }
}

/// The ground-plane direction (`x`, `z`) requested with the movement keys and the left stick,
/// relative to the camera. A stick tilted halfway moves at half speed.
fn movement_direction(
    bindings: &KeyBindings,
    buttons: &ButtonInput<InputButton>,
    stick: Vec2,
    camera_yaw: f32,
) -> Vec2 {
    let axis = |positive, negative| {
        f32::from(bindings.pressed(positive, buttons))
            - f32::from(bindings.pressed(negative, buttons))
    };
    let forward = axis(Action::MoveForward, Action::MoveBackward);
    let right = axis(Action::MoveRight, Action::MoveLeft);
    let (sin, cos) = ops::sin_cos(camera_yaw);
    let camera_forward = Vec2::new(-sin, -cos);
    let camera_right = Vec2::new(cos, -sin);
    let keys = Vec2::new(right, forward).normalize_or_zero();
    let wanted = (keys + stick).clamp_length_max(1.0);
    camera_forward * wanted.y + camera_right * wanted.x
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(pressed: &[KeyCode]) -> ButtonInput<InputButton> {
        let mut buttons = ButtonInput::default();
        for key in pressed {
            buttons.press(InputButton::Key(*key));
        }
        buttons
    }

    #[test]
    fn movement_follows_bindings_and_camera() {
        let bindings = KeyBindings::default();
        // The camera looks towards -Z by default: forward is -Z.
        let forward = movement_direction(&bindings, &keys(&[KeyCode::KeyW]), Vec2::ZERO, 0.0);
        assert!(forward.distance(Vec2::NEG_Y) < 1e-6, "{forward}");
        // Secondary bindings work too, and opposite keys cancel out.
        let right = movement_direction(&bindings, &keys(&[KeyCode::ArrowRight]), Vec2::ZERO, 0.0);
        assert!(right.distance(Vec2::X) < 1e-6, "{right}");
        let none = movement_direction(&bindings, &keys(&[KeyCode::KeyA, KeyCode::KeyD]), Vec2::ZERO, 0.0);
        assert_eq!(none, Vec2::ZERO);
        let diagonal = movement_direction(&bindings, &keys(&[KeyCode::KeyW, KeyCode::KeyD]), Vec2::ZERO, 0.0);
        assert!((diagonal.length() - 1.0).abs() < 1e-6);
        // The stick is analog, and adds to the keys without going faster.
        let half = movement_direction(&bindings, &keys(&[]), Vec2::Y * 0.5, 0.0);
        assert!(half.distance(Vec2::NEG_Y * 0.5) < 1e-6, "{half}");
        let both = movement_direction(&bindings, &keys(&[KeyCode::KeyW]), Vec2::Y, 0.0);
        assert!((both.length() - 1.0).abs() < 1e-6);
    }
}
