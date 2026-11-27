//! The menus already work with the keyboard alone: rather than teaching every widget about
//! gamepads, the pad types the keys they listen to.

use super::style::{PadStyle, style_of};
use crate::game::GameState;
use crate::settings_menu::BindingCapture;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input_focus::{InputFocus, InputFocusVisible};
use bevy::prelude::*;
use bevy::text::EditableText;
use bevy::window::PrimaryWindow;

/// How the interface shows moving through a menu: with the D-pad or the left stick.
pub(crate) const MOVE_SYMBOLS: &str = "✚ / ◉";

/// Keys typed together, in order.
type Keys = &'static [(KeyCode, Key)];

/// What a button types in the menus, named as on an Xbox pad (see [`in_menus`]).
const MENU_KEYS: [(GamepadButton, Keys); 9] = [
    (GamepadButton::DPadUp, &[(KeyCode::ArrowUp, Key::ArrowUp)]),
    (
        GamepadButton::DPadDown,
        &[(KeyCode::ArrowDown, Key::ArrowDown)],
    ),
    (
        GamepadButton::DPadLeft,
        &[(KeyCode::ArrowLeft, Key::ArrowLeft)],
    ),
    (
        GamepadButton::DPadRight,
        &[(KeyCode::ArrowRight, Key::ArrowRight)],
    ),
    (GamepadButton::South, &[(KeyCode::Enter, Key::Enter)]),
    (GamepadButton::East, &[(KeyCode::Escape, Key::Escape)]),
    // The previous and next tab, in the settings.
    (
        GamepadButton::LeftTrigger,
        &[(KeyCode::PageUp, Key::PageUp)],
    ),
    (
        GamepadButton::RightTrigger,
        &[(KeyCode::PageDown, Key::PageDown)],
    ),
    // Unbinds, in the bindings.
    (GamepadButton::North, &[(KeyCode::Delete, Key::Delete)]),
];

/// While a binding waits for a button, this one unbinds it (and Start cancels).
const UNBIND_KEY: (GamepadButton, Keys) =
    (GamepadButton::Select, &[(KeyCode::Delete, Key::Delete)]);

/// Text fields keep the up and down arrows for themselves: (Shift+)Tab leaves them.
const LEAVE_UPWARDS: Keys = &[(KeyCode::ShiftLeft, Key::Shift), (KeyCode::Tab, Key::Tab)];

const LEAVE_DOWNWARDS: Keys = &[(KeyCode::Tab, Key::Tab)];

/// In the menus, the left stick works like the D-pad, tilted at least this far.
const MENU_TILT: f32 = 0.6;

/// A direction held this long, in seconds, repeats, this often.
const REPEAT_DELAY: f32 = 0.4;

const REPEAT_INTERVAL: f32 = 0.09;

/// The D-pad button the left stick stands for, if it's tilted: only the main direction.
fn stick_direction(stick: Vec2) -> Option<GamepadButton> {
    if stick.length() < MENU_TILT {
        None
    } else if stick.x.abs() > stick.y.abs() {
        Some(if stick.x > 0.0 {
            GamepadButton::DPadRight
        } else {
            GamepadButton::DPadLeft
        })
    } else {
        Some(if stick.y > 0.0 {
            GamepadButton::DPadUp
        } else {
            GamepadButton::DPadDown
        })
    }
}

fn is_direction(button: GamepadButton) -> bool {
    use GamepadButton as Pad;
    matches!(
        button,
        Pad::DPadUp | Pad::DPadDown | Pad::DPadLeft | Pad::DPadRight
    )
}

/// What the pad does with a button of the menus, from frame to frame.
#[derive(Default)]
pub(super) struct MenuButton {
    was_down: bool,
    /// The keys it holds down.
    typed: Option<Keys>,
    /// For how long, in seconds, before the next repeat.
    repeat_in: f32,
}

/// Pauses and resumes, like Escape, in game as in the menus.
const PAUSE_KEY: (GamepadButton, Keys) = (GamepadButton::Start, &[(KeyCode::Escape, Key::Escape)]);

/// The button of a pad doing what `button` of an Xbox pad does in the menus.
fn in_menus(button: GamepadButton, style: PadStyle) -> GamepadButton {
    match button {
        GamepadButton::South => style.confirm(),
        GamepadButton::East => style.back(),
        other => other,
    }
}

pub(super) fn type_keys(
    time: Res<Time>,
    gamepads: Query<(&Gamepad, Option<&Name>)>,
    window: Query<Entity, With<PrimaryWindow>>,
    state: Option<Res<State<GameState>>>,
    capture: Option<Res<BindingCapture>>,
    focus: Option<Res<InputFocus>>,
    text_fields: Query<(), With<EditableText>>,
    focus_ring: Option<ResMut<InputFocusVisible>>,
    mut buttons: Local<[MenuButton; MENU_KEYS.len() + 2]>,
    mut keyboard: MessageWriter<KeyboardInput>,
) {
    let Ok(window) = window.single() else {
        return;
    };
    // Outside of a game, there is no state: that is the main menu.
    let playing = state.is_some_and(|state| *state.get() == GameState::Playing);
    // While a button is being rebound, any can be chosen: only Start and Select do something else.
    let capturing = capture.is_some_and(|capture| capture.is_capturing());
    let in_text_field = focus
        .and_then(|focus| focus.get())
        .is_some_and(|focused| text_fields.contains(focused));
    let mut write = |keys: Keys, state: ButtonState| {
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
    };
    let mut navigated = false;
    let mappings = MENU_KEYS.into_iter().chain([PAUSE_KEY, UNBIND_KEY]);
    for ((button, keys), held) in mappings.zip(buttons.iter_mut()) {
        let allowed = match button {
            button if button == PAUSE_KEY.0 => true,
            button if button == UNBIND_KEY.0 => capturing,
            _ => !playing && !capturing,
        };
        let down = gamepads.iter().any(|(pad, name)| {
            let physical = in_menus(button, style_of(pad, name));
            pad.pressed(physical)
                || pad.just_pressed(physical)
                || stick_direction(pad.left_stick()) == Some(button)
        });
        // Followed even when not allowed: what is already held when a menu opens isn't typed.
        let pressed_now = down && !core::mem::replace(&mut held.was_down, down);
        held.was_down = down;
        let repeats = is_direction(button) && held.typed.is_some() && down && {
            held.repeat_in -= time.delta_secs();
            held.repeat_in <= 0.0
        };
        if allowed && (pressed_now || repeats) {
            if let Some(keys) = held.typed.take() {
                write(keys, ButtonState::Released);
            }
            let keys = match button {
                GamepadButton::DPadUp if in_text_field => LEAVE_UPWARDS,
                GamepadButton::DPadDown if in_text_field => LEAVE_DOWNWARDS,
                _ => keys,
            };
            write(keys, ButtonState::Pressed);
            held.typed = Some(keys);
            held.repeat_in = if repeats {
                REPEAT_INTERVAL
            } else {
                REPEAT_DELAY
            };
            navigated = !playing;
        // Also when the gamepad was unplugged, or the menu closed: no key stays down. The very
        // keys pressed are released, wherever the focus went.
        } else if !down && let Some(keys) = held.typed.take() {
            write(keys, ButtonState::Released);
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
    use crate::gamepad::{ActiveGamepad, plugin};
    use crate::settings::Settings;
    use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};

    #[test]
    fn nintendo_pads_validate_with_their_a() {
        let confirm = in_menus(GamepadButton::South, PadStyle::Nintendo);
        assert_eq!(PadStyle::Nintendo.name(confirm), "A");
        assert_eq!(
            in_menus(GamepadButton::East, PadStyle::Nintendo),
            GamepadButton::South
        );
        assert_eq!(
            in_menus(GamepadButton::South, PadStyle::Xbox),
            GamepadButton::South
        );
        assert_eq!(
            in_menus(GamepadButton::DPadUp, PadStyle::Nintendo),
            GamepadButton::DPadUp
        );
    }

    #[test]
    fn the_left_stick_navigates_in_its_main_direction() {
        assert_eq!(
            stick_direction(Vec2::new(0.1, -0.9)),
            Some(GamepadButton::DPadDown)
        );
        assert_eq!(
            stick_direction(Vec2::new(-0.9, 0.3)),
            Some(GamepadButton::DPadLeft)
        );
        assert_eq!(stick_direction(Vec2::Y * 0.4), None);
    }

    #[test]
    fn menus_receive_the_pad_as_keys_on_the_same_frame() {
        use bevy::input::gamepad::{
            GamepadConnection, GamepadConnectionEvent, RawGamepadButtonChangedEvent,
            RawGamepadEvent,
        };

        let mut app = App::new();
        app.add_plugins(bevy::input::InputPlugin);
        app.init_resource::<Time>();
        app.init_resource::<Settings>();
        app.init_resource::<AccumulatedMouseMotion>();
        app.init_resource::<AccumulatedMouseScroll>();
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
        assert_eq!(set(GamepadButton::DPadUp, 1.0), [KeyCode::ArrowUp]);
        assert_eq!(set(GamepadButton::DPadUp, 0.0), []);

        // A direction held long enough is typed again, and the interface stays the gamepad's.
        set(GamepadButton::DPadDown, 1.0);
        for _ in 0..3 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(core::time::Duration::from_secs_f32(REPEAT_DELAY));
            app.update();
            let keys = app.world().resource::<ButtonInput<KeyCode>>();
            assert!(keys.just_pressed(KeyCode::ArrowDown));
            assert!(app.world().resource::<ActiveGamepad>().0.is_some());
        }
    }
}
