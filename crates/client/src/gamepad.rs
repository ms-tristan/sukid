//! Playing with a gamepad: its sticks, the names of its buttons, and the menus. Which button does
//! what is in the bindings, with the keys.
//!
//! The menus already work with the keyboard alone: rather than teaching every widget about
//! gamepads, the pad types the keys they listen to.

use crate::game::GameState;
use crate::settings_menu::BindingCapture;
use bevy::input::ButtonState;
use bevy::input::InputSystems;
use bevy::input::gamepad::gamepad_event_processing_system;
use bevy::input::keyboard::{Key, KeyboardInput, keyboard_input_system};
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::input_focus::InputFocusVisible;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

/// Sticks don't rest exactly at their center: below this tilt, they're not touched.
const DEADZONE: f32 = 0.2;

/// What is printed on the buttons.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PadStyle {
    #[default]
    PlayStation,
    /// Xbox pads, and most of the others.
    Xbox,
}

/// The USB vendor id of Sony.
const SONY: u16 = 0x054c;

impl PadStyle {
    fn of(gamepad: &Gamepad) -> Self {
        if gamepad.vendor_id() == Some(SONY) {
            Self::PlayStation
        } else {
            Self::Xbox
        }
    }

    pub fn name(self, button: GamepadButton) -> String {
        use GamepadButton as Pad;
        let ps = self == Self::PlayStation;
        let pick = |playstation, xbox| if ps { playstation } else { xbox };
        match button {
            Pad::South => pick("Cross", "A"),
            Pad::East => pick("Circle", "B"),
            Pad::West => pick("Square", "X"),
            Pad::North => pick("Triangle", "Y"),
            Pad::LeftTrigger => pick("L1", "LB"),
            Pad::RightTrigger => pick("R1", "RB"),
            Pad::LeftTrigger2 => pick("L2", "LT"),
            Pad::RightTrigger2 => pick("R2", "RT"),
            Pad::LeftThumb => pick("L3", "LS"),
            Pad::RightThumb => pick("R3", "RS"),
            Pad::Select => pick("Select", "View"),
            Pad::Start => pick("Start", "Menu"),
            Pad::DPadUp => "D-pad up",
            Pad::DPadDown => "D-pad down",
            Pad::DPadLeft => "D-pad left",
            Pad::DPadRight => "D-pad right",
            other => return format!("Pad {other:?}"),
        }
        .to_owned()
    }
}

/// The gamepad the player is using, if the last thing they touched is one: the interface then
/// names its buttons rather than keys.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ActiveGamepad(pub Option<PadStyle>);

fn follow_device(
    gamepads: Query<&Gamepad>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    mut active: ResMut<ActiveGamepad>,
) {
    let used = gamepads.iter().find(|pad| {
        pad.get_just_pressed().next().is_some()
            || tilt(pad.left_stick()) != Vec2::ZERO
            || tilt(pad.right_stick()) != Vec2::ZERO
    });
    // The gamepad first: in menus, it types keys on the same frame (see `type_keys`).
    if let Some(pad) = used {
        active.set_if_neq(ActiveGamepad(Some(PadStyle::of(pad))));
    } else if keys.get_just_pressed().next().is_some()
        || mouse.get_just_pressed().next().is_some()
        || motion.delta != Vec2::ZERO
        || scroll.delta != Vec2::ZERO
        || gamepads.is_empty()
    {
        active.set_if_neq(ActiveGamepad(None));
    }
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
const MENU_KEYS: [(GamepadButton, &[(KeyCode, Key)]); 7] = [
    (GamepadButton::DPadUp, &[(KeyCode::ShiftLeft, Key::Shift), (KeyCode::Tab, Key::Tab)]),
    (GamepadButton::DPadDown, &[(KeyCode::Tab, Key::Tab)]),
    (GamepadButton::DPadLeft, &[(KeyCode::ArrowLeft, Key::ArrowLeft)]),
    (GamepadButton::DPadRight, &[(KeyCode::ArrowRight, Key::ArrowRight)]),
    (GamepadButton::South, &[(KeyCode::Enter, Key::Enter)]),
    (GamepadButton::East, &[(KeyCode::Escape, Key::Escape)]),
    // Unbinds, in the bindings.
    (GamepadButton::North, &[(KeyCode::Delete, Key::Delete)]),
];

/// Pauses and resumes, like Escape, in game as in the menus.
const PAUSE_KEY: (GamepadButton, &[(KeyCode, Key)]) =
    (GamepadButton::Start, &[(KeyCode::Escape, Key::Escape)]);

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<ActiveGamepad>();
    // Between the two: the keys are typed on the frame the button is pressed.
    app.add_systems(
        PreUpdate,
        type_keys
            .in_set(InputSystems)
            .after(gamepad_event_processing_system)
            .before(keyboard_input_system),
    );
    app.add_systems(PreUpdate, follow_device.after(InputSystems));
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

    #[test]
    fn sticks_have_a_dead_zone_and_reach_full_tilt() {
        assert_eq!(tilt(Vec2::splat(0.1)), Vec2::ZERO);
        assert!(tilt(Vec2::X * 0.21).x < 0.02);
        assert_eq!(tilt(Vec2::X), Vec2::X);
        // Square gates report more than 1 in diagonals.
        assert!((tilt(Vec2::ONE).length() - 1.0).abs() < 1e-6);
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
