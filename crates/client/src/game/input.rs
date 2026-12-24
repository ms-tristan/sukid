//! Turns the keyboard, mouse and gamepad state into the [`PlayerInput`] sent to the server,
//! following the bindings and the run / crouch modes of the settings.

use super::GameState;
use super::aiming::Aiming;
use super::camera::PlayerCamera;
use super::hotbar::WantedSlot;
use super::players::LocalPlayer;
use super::trains::ridden;
use crate::AppState;
use crate::gamepad;
use crate::settings::{Action, ButtonMode, InputButton, InputButtonSystems, KeyBindings, Settings};
use bevy::math::ops;
use bevy::prelude::*;
use lightyear::core::timeline::is_in_rollback;
use lightyear::prelude::client::input::InputSystems;
use lightyear::prelude::input::native::{ActionState, InputMarker};
use sukid_shared::arena::Arena;
use sukid_shared::life::Life;
use sukid_shared::protocol::{Actions, FramePosition, PlayerInput};
use sukid_shared::train::{Car, CarPlace};

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<ActionPresses>();
    app.add_systems(
        PreUpdate,
        record_presses
            .after(InputButtonSystems)
            .run_if(in_state(GameState::Playing)),
    );
    app.add_systems(OnExit(AppState::InGame), forget_presses);
    app.add_systems(OnEnter(GameState::Playing), ignore_held_pad_buttons);
    app.add_systems(
        FixedPreUpdate,
        // The aim looks for props in the arena, which only a map gives: not in the menus. A
        // rollback replays the inputs Lightyear buffered: writing new ones would only cost an aim
        // per replayed tick, and spend presses meant for the next real tick.
        (
            stand_up_the_dead,
            write_input.run_if(resource_exists::<Arena>),
        )
            .chain()
            .in_set(InputSystems::WriteClientInputs)
            .run_if(not(is_in_rollback)),
    );
}

/// The actions that start when their button is pressed, and the bit that sends them.
const TAPPED_ACTIONS: [(Action, Actions); 6] = [
    (Action::Jump, Actions::JUMP),
    (Action::Use, Actions::USE),
    (Action::PickUp, Actions::PICK_UP),
    (Action::Throw, Actions::THROW),
    (Action::Reload, Actions::RELOAD),
    (Action::Strike, Actions::STRIKE),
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
    pad: PadStance,
}

/// Running and crouching with a gamepad, as most games do it: a click of the stick runs until the
/// player stops, and crouching is toggled, so that no thumb has to stay on a button.
#[derive(Default, Debug)]
struct PadStance {
    running: bool,
    crouching: bool,
    /// Crouching ended a run (to slide): standing up again runs on, until the player stops.
    run_after_crouch: bool,
}

impl PadStance {
    /// Takes the buttons just pressed. Running stands the player up; jumping doesn't, as crouched
    /// players can jump.
    fn press(&mut self, run: bool, crouch: bool) {
        if crouch {
            self.crouching = !self.crouching;
            if self.crouching {
                self.run_after_crouch = self.running;
            } else {
                self.running |= self.run_after_crouch;
                self.run_after_crouch = false;
            }
            self.running &= !self.crouching;
        }
        if run {
            self.running = !self.running;
            self.crouching &= !self.running;
        }
    }
}

/// A button pressed in a menu isn't one pressed in game: still held when the menu closes (the one
/// that validated or went back), it does nothing until pressed again.
fn ignore_held_pad_buttons(mut buttons: ResMut<ButtonInput<InputButton>>) {
    let held: Vec<_> = (buttons.get_pressed().copied())
        .filter(|button| matches!(button, InputButton::Pad(_)))
        .collect();
    for button in held {
        buttons.reset(button);
    }
}

fn record_presses(
    buttons: Res<ButtonInput<InputButton>>,
    settings: Res<Settings>,
    mut presses: ResMut<ActionPresses>,
) {
    let bindings = &settings.bindings;
    let gameplay = &settings.gameplay;
    let pad = |action| bindings.pad_just_pressed(action, &buttons);
    presses.pad.press(pad(Action::Run), pad(Action::Crouch));
    if gameplay.run_mode == ButtonMode::Toggle && bindings.keys_just_pressed(Action::Run, &buttons)
    {
        presses.run_toggled = !presses.run_toggled;
    }
    if gameplay.crouch_mode == ButtonMode::Toggle
        && bindings.keys_just_pressed(Action::Crouch, &buttons)
    {
        presses.crouch_toggled = !presses.crouch_toggled;
    }
    for (action, bit) in TAPPED_ACTIONS {
        if bindings.just_pressed(action, &buttons) {
            presses.tapped = presses.tapped | bit;
        }
    }
}

impl ActionPresses {
    /// Forgets that crouching was toggled, on the keyboard or on the gamepad.
    fn stand_up(&mut self) {
        self.crouch_toggled = false;
        self.pad.crouching = false;
    }
}

/// Players come back from the dead standing, however they died. A crouch button still held keeps
/// them down, as it's a new request.
fn stand_up_the_dead(player: Query<&Life, LocalPlayer>, mut presses: ResMut<ActionPresses>) {
    if player.single().is_ok_and(|life| !life.is_alive()) {
        presses.stand_up();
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
    camera: Option<Single<&PlayerCamera>>,
    wanted_slot: Res<WantedSlot>,
    aiming: Aiming,
    gamepads: Query<&Gamepad>,
    frame: Query<&FramePosition, LocalPlayer>,
    cars: Query<(&Car, &CarPlace)>,
    mut presses: ResMut<ActionPresses>,
    mut inputs: Query<&mut ActionState<PlayerInput>, With<InputMarker<PlayerInput>>>,
) {
    let playing = state.is_some_and(|state| *state.get() == GameState::Playing);
    let input = match camera {
        Some(camera) if playing => {
            let bindings = &settings.bindings;
            let gameplay = &settings.gameplay;
            let held = |action, mode, toggled| match mode {
                ButtonMode::Hold => bindings.keys_pressed(action, &buttons),
                ButtonMode::Toggle => toggled,
            };
            let stick = gamepad::stick(
                gamepads.iter(),
                Gamepad::left_stick,
                gameplay.stick_dead_zone,
            );
            // A passenger walks in its car: its direction is in the car's frame.
            let ride = frame.single().ok().and_then(|frame| ridden(frame, &cars));
            let yaw = camera.yaw - ride.map_or(0.0, |place| place.yaw);
            let direction = movement_direction(bindings, &buttons, stick, yaw);
            // Stopping ends the run started with the gamepad.
            presses.pad.running &= direction != Vec2::ZERO;
            presses.pad.run_after_crouch &= direction != Vec2::ZERO;
            let mut actions = presses
                .tapped
                .with(
                    Actions::RUN,
                    presses.pad.running
                        || held(Action::Run, gameplay.run_mode, presses.run_toggled),
                )
                .with(
                    Actions::CROUCH,
                    presses.pad.crouching
                        || held(Action::Crouch, gameplay.crouch_mode, presses.crouch_toggled),
                )
                .with(Actions::AIM, bindings.pressed(Action::Aim, &buttons));
            for (action, bit) in TAPPED_ACTIONS {
                actions = actions.with(bit, bindings.pressed(action, &buttons));
            }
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
        let none = movement_direction(
            &bindings,
            &keys(&[KeyCode::KeyA, KeyCode::KeyD]),
            Vec2::ZERO,
            0.0,
        );
        assert_eq!(none, Vec2::ZERO);
        let diagonal = movement_direction(
            &bindings,
            &keys(&[KeyCode::KeyW, KeyCode::KeyD]),
            Vec2::ZERO,
            0.0,
        );
        assert!((diagonal.length() - 1.0).abs() < 1e-6);
        // The stick is analog, and adds to the keys without going faster.
        let half = movement_direction(&bindings, &keys(&[]), Vec2::Y * 0.5, 0.0);
        assert!(half.distance(Vec2::NEG_Y * 0.5) < 1e-6, "{half}");
        let both = movement_direction(&bindings, &keys(&[KeyCode::KeyW]), Vec2::Y, 0.0);
        assert!((both.length() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn the_gamepad_toggles_running_and_crouching() {
        let mut stance = PadStance::default();
        stance.press(false, true);
        assert!(stance.crouching && !stance.running);
        stance.press(true, false);
        assert!(stance.running && !stance.crouching);
        stance.press(false, true);
        assert!(stance.crouching && !stance.running);
        // Standing up from the crouch that ended a run (a slide) runs on.
        stance.press(false, true);
        assert!(!stance.crouching && stance.running);
        // Not when the crouch didn't end a run.
        stance.press(true, false);
        stance.press(false, true);
        stance.press(false, true);
        assert!(!stance.crouching && !stance.running);
    }

    #[test]
    fn standing_up_forgets_both_crouch_toggles() {
        let mut presses = ActionPresses {
            crouch_toggled: true,
            run_toggled: true,
            ..default()
        };
        presses.pad.press(false, true);
        presses.stand_up();
        assert!(!presses.crouch_toggled && !presses.pad.crouching);
        assert!(presses.run_toggled);
    }

    #[test]
    fn buttons_held_through_a_menu_are_ignored_until_pressed_again() {
        let pad = InputButton::Pad(GamepadButton::East);
        let key = InputButton::Key(KeyCode::KeyW);
        let mut app = App::new();
        let mut buttons = ButtonInput::default();
        buttons.press(pad);
        buttons.press(key);
        app.insert_resource(buttons);
        app.add_systems(Update, ignore_held_pad_buttons);
        app.update();
        let buttons = app.world().resource::<ButtonInput<InputButton>>();
        assert!(!buttons.pressed(pad) && !buttons.just_pressed(pad));
        assert!(buttons.pressed(key));
    }
}
