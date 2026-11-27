//! Playing with a gamepad: a fixed layout, added to the key bindings, the two sticks, and the menus.
//!
//! The menus already work with the keyboard alone: rather than teaching every widget about
//! gamepads, the pad types the keys they listen to.

use crate::game::GameState;
use crate::settings::Action;
use crate::settings_menu::BindingCapture;
use bevy::input::ButtonState;
use bevy::input::InputSystems;
use bevy::input::gamepad::gamepad_event_processing_system;
use bevy::input::keyboard::{Key, KeyboardInput, keyboard_input_system};
use bevy::input_focus::InputFocusVisible;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

/// Sticks don't rest exactly at their center: below this tilt, they're not touched.
const DEADZONE: f32 = 0.2;

/// The button that triggers an action. Movement is on the left stick, and chatting needs a
/// keyboard anyway.
///
/// East (back, in the menus) does nothing in game: still held when a menu closes, it would act.
pub(crate) fn button(action: Action) -> Option<GamepadButton> {
    use GamepadButton as Pad;
    Some(match action {
        Action::Run => Pad::South,
        Action::Jump => Pad::West,
        Action::Throw => Pad::DPadDown,
        Action::PickUp => Pad::North,
        Action::Aim => Pad::LeftTrigger2,
        Action::Use => Pad::RightTrigger2,
        Action::PreviousSlot => Pad::LeftTrigger,
        Action::NextSlot => Pad::RightTrigger,
        Action::Crouch => Pad::LeftThumb,
        Action::PushToTalk => Pad::RightThumb,
        Action::Emotes => Pad::DPadRight,
        Action::MoveForward
        | Action::MoveBackward
        | Action::MoveLeft
        | Action::MoveRight
        | Action::SelectSlot1
        | Action::SelectSlot2
        | Action::SelectSlot3
        | Action::SelectSlot4
        | Action::SelectSlot5
        | Action::Chat => return None,
    })
}

/// How far a stick is tilted (a length of at most 1), ignoring the dead zone around its center.
fn tilt(raw: Vec2) -> Vec2 {
    let length = raw.length();
    if length <= DEADZONE {
        return Vec2::ZERO;
    }
    raw / length * ((length - DEADZONE) / (1.0 - DEADZONE)).min(1.0)
}

/// The tilt of a stick on whichever gamepad pushes it the furthest.
pub(crate) fn stick<'a>(
    gamepads: impl IntoIterator<Item = &'a Gamepad>,
    read: fn(&Gamepad) -> Vec2,
) -> Vec2 {
    gamepads
        .into_iter()
        .map(|gamepad| tilt(read(gamepad)))
        .max_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
        .unwrap_or_default()
}

/// What a button types in the menus. The D-pad moves the focus with (Shift+)Tab: text fields
/// keep the up and down arrows for themselves.
const MENU_KEYS: [(GamepadButton, &[(KeyCode, Key)]); 6] = [
    (GamepadButton::DPadUp, &[(KeyCode::ShiftLeft, Key::Shift), (KeyCode::Tab, Key::Tab)]),
    (GamepadButton::DPadDown, &[(KeyCode::Tab, Key::Tab)]),
    (GamepadButton::DPadLeft, &[(KeyCode::ArrowLeft, Key::ArrowLeft)]),
    (GamepadButton::DPadRight, &[(KeyCode::ArrowRight, Key::ArrowRight)]),
    (GamepadButton::South, &[(KeyCode::Enter, Key::Enter)]),
    (GamepadButton::East, &[(KeyCode::Escape, Key::Escape)]),
];

/// Pauses and resumes, like Escape, in game as in the menus.
const PAUSE_KEY: (GamepadButton, &[(KeyCode, Key)]) =
    (GamepadButton::Start, &[(KeyCode::Escape, Key::Escape)]);

pub(crate) fn plugin(app: &mut App) {
    // Between the two: the keys are typed on the frame the button is pressed.
    app.add_systems(
        PreUpdate,
        type_keys
            .in_set(InputSystems)
            .after(gamepad_event_processing_system)
            .before(keyboard_input_system),
    );
}

fn type_keys(
    gamepads: Query<&Gamepad>,
    window: Query<Entity, With<PrimaryWindow>>,
    state: Option<Res<State<GameState>>>,
    capture: Option<Res<BindingCapture>>,
    focus_ring: Option<ResMut<InputFocusVisible>>,
    mut typed: Local<[bool; MENU_KEYS.len() + 1]>,
    mut keyboard: MessageWriter<KeyboardInput>,
) {
    let Ok(window) = window.single() else {
        return;
    };
    // Outside of a game, there is no state: that is the main menu.
    let playing = state.is_some_and(|state| *state.get() == GameState::Playing);
    // While a key is being rebound, the pad must not bind what it types: it can only cancel.
    let capturing = capture.is_some_and(|capture| capture.is_capturing());
    let mut navigated = false;
    let mappings = MENU_KEYS.into_iter().chain([PAUSE_KEY]);
    for ((button, keys), typed) in mappings.zip(typed.iter_mut()) {
        let allowed = button == PAUSE_KEY.0
            || (!playing && (!capturing || button == GamepadButton::East));
        let state = if !*typed && allowed && gamepads.iter().any(|pad| pad.just_pressed(button)) {
            navigated = !playing;
            ButtonState::Pressed
        // Also when the gamepad was unplugged, or the menu closed: no key stays down.
        } else if *typed && !gamepads.iter().any(|pad| pad.pressed(button)) {
            ButtonState::Released
        } else {
            continue;
        };
        *typed = state.is_pressed();
        for (key_code, logical_key) in keys {
            keyboard.write(KeyboardInput {
                key_code: *key_code,
                logical_key: logical_key.clone(),
                state,
                text: None,
                repeat: false,
                window,
            });
        }
    }
    // With a gamepad, only the ring shows where the focus is.
    if navigated && let Some(mut focus_ring) = focus_ring {
        focus_ring.0 = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::platform::collections::HashSet;

    #[test]
    fn sticks_have_a_dead_zone_and_reach_full_tilt() {
        assert_eq!(tilt(Vec2::splat(0.1)), Vec2::ZERO);
        assert!(tilt(Vec2::X * 0.21).x < 0.02);
        assert_eq!(tilt(Vec2::X), Vec2::X);
        // Square gates report more than 1 in diagonals.
        assert!((tilt(Vec2::ONE).length() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn each_button_triggers_one_action_and_start_none() {
        let buttons: Vec<_> = Action::ALL.into_iter().filter_map(button).collect();
        let distinct: HashSet<_> = buttons.iter().collect();
        assert_eq!(distinct.len(), buttons.len());
        assert!(!buttons.contains(&PAUSE_KEY.0));
        assert!(!buttons.contains(&GamepadButton::East));
    }

    #[test]
    fn menus_receive_the_pad_as_keys_on_the_same_frame() {
        use bevy::input::gamepad::{
            GamepadConnection, GamepadConnectionEvent, RawGamepadButtonChangedEvent,
            RawGamepadEvent,
        };

        let mut app = App::new();
        app.add_plugins(bevy::input::InputPlugin);
        plugin(&mut app);
        app.world_mut().spawn(PrimaryWindow);
        let pad = app.world_mut().spawn_empty().id();
        app.world_mut().write_message(GamepadConnectionEvent::new(
            pad,
            GamepadConnection::Connected {
                name: "Test pad".to_owned(),
                vendor_id: None,
                product_id: None,
            },
        ));
        app.update();
        let mut set = |button, value| {
            app.world_mut().write_message(RawGamepadEvent::Button(
                RawGamepadButtonChangedEvent::new(pad, button, value),
            ));
            app.update();
            let keys = app.world().resource::<ButtonInput<KeyCode>>();
            let mut pressed: Vec<_> = keys.get_pressed().copied().collect();
            pressed.sort_by_key(|key| format!("{key:?}"));
            pressed
        };
        assert_eq!(set(GamepadButton::South, 1.0), [KeyCode::Enter]);
        assert_eq!(set(GamepadButton::South, 0.0), []);
        assert_eq!(
            set(GamepadButton::DPadUp, 1.0),
            [KeyCode::ShiftLeft, KeyCode::Tab]
        );
        assert_eq!(set(GamepadButton::DPadUp, 0.0), []);
    }
}
