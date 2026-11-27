//! What triggers an action: keys, mouse buttons, the mouse wheel and gamepad buttons.

use crate::gamepad::PadStyle;
use bevy::input::InputSystems;
use bevy::input::keyboard::NativeKeyCode;
use bevy::input::mouse::{AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;
use core::fmt;
use serde::de::{Deserializer, EnumAccess, VariantAccess, Visitor, value::StrDeserializer};
use serde::{Deserialize, Serialize, Serializer};

/// Something the player can press.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum InputButton {
    Key(KeyCode),
    Mouse(MouseButton),
    /// A notch of the mouse wheel. It's pressed and released at once: it can't be held.
    Wheel(WheelDirection),
    /// A button of the gamepad. Bound to the gamepad slot of an action, which saves it on its own.
    Pad(GamepadButton),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum WheelDirection {
    Up,
    Down,
}

/// Trackpads scroll by pixels: this many are a notch.
const PIXELS_PER_NOTCH: f32 = 40.0;
/// Scrolling this many notches in a frame is enough to go through any list.
const MAX_NOTCHES: f32 = 10.0;

/// When [`ButtonInput<InputButton>`] is updated, in `PreUpdate`.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct InputButtonSystems;

/// How far the mouse wheel turned on this frame, in whole notches (upwards if positive).
///
/// [`ButtonInput`] only tells whether a button was pressed: this tells how many times.
#[derive(Resource, Default, Debug)]
pub(crate) struct WheelNotches {
    pub this_frame: i32,
    /// What trackpads scrolled since the last whole notch.
    remainder: f32,
}

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<ButtonInput<InputButton>>()
        .init_resource::<WheelNotches>();
    app.add_systems(
        PreUpdate,
        (count_notches, gather_buttons)
            .chain()
            .in_set(InputButtonSystems)
            .after(InputSystems),
    );
}

fn count_notches(scroll: Res<AccumulatedMouseScroll>, mut notches: ResMut<WheelNotches>) {
    let turned = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / PIXELS_PER_NOTCH,
    };
    notches.add(turned);
}

impl WheelNotches {
    fn add(&mut self, turned: f32) {
        // Changing direction starts over, instead of undoing what is left of the last notch.
        if turned * self.remainder < 0.0 {
            self.remainder = 0.0;
        }
        self.remainder = (self.remainder + turned).clamp(-MAX_NOTCHES, MAX_NOTCHES);
        self.this_frame = self.remainder.trunc() as i32;
        self.remainder = self.remainder.fract();
    }

    /// How many times a button was pressed on this frame, if it's the wheel.
    fn presses(&self, direction: WheelDirection) -> u32 {
        let notches = match direction {
            WheelDirection::Up => self.this_frame,
            WheelDirection::Down => -self.this_frame,
        };
        notches.max(0).unsigned_abs()
    }
}

/// Brings every kind of button together, so that the rest of the game doesn't tell them apart.
fn gather_buttons(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    notches: Res<WheelNotches>,
    gamepads: Query<&Gamepad>,
    mut buttons: ResMut<ButtonInput<InputButton>>,
) {
    buttons.bypass_change_detection().clear();
    let pressed = (keys.get_just_pressed().copied().map(InputButton::Key))
        .chain(mouse.get_just_pressed().copied().map(InputButton::Mouse));
    for button in pressed {
        buttons.press(button);
    }
    let released = (keys.get_just_released().copied().map(InputButton::Key))
        .chain(mouse.get_just_released().copied().map(InputButton::Mouse));
    for button in released {
        buttons.release(button);
    }
    for gamepad in &gamepads {
        for button in gamepad.get_just_pressed() {
            buttons.press(InputButton::Pad(*button));
        }
    }
    // Checked against what is held, so that unplugging a gamepad releases its buttons.
    let released: Vec<_> = (buttons.get_pressed().copied())
        .filter(|button| match button {
            InputButton::Pad(pad) => !gamepads.iter().any(|gamepad| gamepad.pressed(*pad)),
            _ => false,
        })
        .collect();
    for button in released {
        buttons.release(button);
    }
    for direction in [WheelDirection::Up, WheelDirection::Down] {
        if notches.presses(direction) > 0 {
            buttons.press(InputButton::Wheel(direction));
            buttons.release(InputButton::Wheel(direction));
        }
    }
}

/// How many times `button` was pressed on this frame.
pub(super) fn presses(
    button: InputButton,
    buttons: &ButtonInput<InputButton>,
    notches: &WheelNotches,
) -> u32 {
    match button {
        InputButton::Wheel(direction) => notches.presses(direction),
        button => buttons.just_pressed(button).into(),
    }
}

/// The buttons that aren't keys, and how they're named in the settings file.
const NAMED_BUTTONS: [(&str, InputButton); 7] = [
    ("MouseLeft", InputButton::Mouse(MouseButton::Left)),
    ("MouseRight", InputButton::Mouse(MouseButton::Right)),
    ("MouseMiddle", InputButton::Mouse(MouseButton::Middle)),
    ("MouseBack", InputButton::Mouse(MouseButton::Back)),
    ("MouseForward", InputButton::Mouse(MouseButton::Forward)),
    ("WheelUp", InputButton::Wheel(WheelDirection::Up)),
    ("WheelDown", InputButton::Wheel(WheelDirection::Down)),
];

impl InputButton {
    /// Whether the settings file can represent it: mice may have buttons without a name.
    pub fn is_bindable(self) -> bool {
        matches!(self, Self::Key(_)) || self.name().is_some()
    }

    fn name(self) -> Option<&'static str> {
        NAMED_BUTTONS
            .iter()
            .find(|(_, button)| *button == self)
            .map(|(name, _)| *name)
    }

    /// A short, readable name, as printed on a US keyboard or on the player's gamepad.
    pub fn label(self, pad: PadStyle) -> String {
        match self {
            Self::Key(key) => key_name(key),
            Self::Mouse(MouseButton::Left) => "Left click".to_owned(),
            Self::Mouse(MouseButton::Right) => "Right click".to_owned(),
            Self::Mouse(MouseButton::Middle) => "Middle click".to_owned(),
            Self::Mouse(MouseButton::Back) => "Mouse back".to_owned(),
            Self::Mouse(MouseButton::Forward) => "Mouse forward".to_owned(),
            Self::Mouse(MouseButton::Other(number)) => format!("Mouse {number}"),
            Self::Wheel(WheelDirection::Up) => "Wheel up".to_owned(),
            Self::Wheel(WheelDirection::Down) => "Wheel down".to_owned(),
            Self::Pad(button) => pad.name(button),
        }
    }
}

/// Keys are written exactly like [`KeyCode`]s, as they were before other buttons could be bound:
/// existing settings files still load.
impl Serialize for InputButton {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match (self, self.name()) {
            (Self::Key(key), _) => key.serialize(serializer),
            (_, Some(name)) => serializer.serialize_unit_variant("InputButton", 0, name),
            _ => Err(serde::ser::Error::custom(format!(
                "{self:?} can't be saved"
            ))),
        }
    }
}

impl<'de> Deserialize<'de> for InputButton {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Key codes aren't listed: the variants are only a hint for error messages.
        deserializer.deserialize_enum("InputButton", &[], InputButtonVisitor)
    }
}

struct InputButtonVisitor;

impl<'de> Visitor<'de> for InputButtonVisitor {
    type Value = InputButton;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a key, a mouse button or a mouse wheel direction")
    }

    fn visit_enum<A: EnumAccess<'de>>(self, data: A) -> Result<Self::Value, A::Error> {
        let (VariantName(name), variant) = data.variant()?;
        // The only key code with a value: keys the OS reports without a standard code.
        if name == "Unidentified" {
            return variant
                .newtype_variant::<NativeKeyCode>()
                .map(|code| InputButton::Key(KeyCode::Unidentified(code)));
        }
        variant.unit_variant()?;
        if let Some((_, button)) = NAMED_BUTTONS.iter().find(|(named, _)| *named == name) {
            return Ok(*button);
        }
        let key: StrDeserializer<A::Error> = StrDeserializer::new(&name);
        KeyCode::deserialize(key).map(InputButton::Key)
    }
}

/// The name of an enum variant, which some formats don't write like a string.
struct VariantName(String);

impl<'de> Deserialize<'de> for VariantName {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct NameVisitor;

        impl Visitor<'_> for NameVisitor {
            type Value = VariantName;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a name")
            }

            fn visit_str<E: serde::de::Error>(self, name: &str) -> Result<Self::Value, E> {
                Ok(VariantName(name.to_owned()))
            }
        }

        deserializer.deserialize_identifier(NameVisitor)
    }
}

/// A short, readable name for a key, as printed on a US keyboard.
fn key_name(key: KeyCode) -> String {
    let debug = format!("{key:?}");
    let name = match key {
        KeyCode::Space => "Space",
        KeyCode::Enter => "Enter",
        KeyCode::Tab => "Tab",
        KeyCode::Backspace => "Backspace",
        KeyCode::ShiftLeft => "Left Shift",
        KeyCode::ShiftRight => "Right Shift",
        KeyCode::ControlLeft => "Left Ctrl",
        KeyCode::ControlRight => "Right Ctrl",
        KeyCode::AltLeft => "Left Alt",
        KeyCode::AltRight => "Right Alt",
        KeyCode::SuperLeft => "Left Super",
        KeyCode::SuperRight => "Right Super",
        KeyCode::ArrowUp => "Up",
        KeyCode::ArrowDown => "Down",
        KeyCode::ArrowLeft => "Left",
        KeyCode::ArrowRight => "Right",
        KeyCode::CapsLock => "Caps Lock",
        KeyCode::Backquote => "`",
        KeyCode::Minus => "-",
        KeyCode::Equal => "=",
        KeyCode::BracketLeft => "[",
        KeyCode::BracketRight => "]",
        KeyCode::Backslash => "\\",
        KeyCode::Semicolon => ";",
        KeyCode::Quote => "'",
        KeyCode::Comma => ",",
        KeyCode::Period => ".",
        KeyCode::Slash => "/",
        // `KeyA` → `A`, `Digit1` → `1`, `Numpad1` → `Numpad 1`, `F1` → `F1`.
        _ => {
            if let Some(letter) = debug.strip_prefix("Key") {
                return letter.to_owned();
            }
            if let Some(digit) = debug.strip_prefix("Digit") {
                return digit.to_owned();
            }
            if let Some(numpad) = debug.strip_prefix("Numpad") {
                return format!("Numpad {numpad}");
            }
            return debug;
        }
    };
    name.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_have_readable_names() {
        let key = |key| InputButton::Key(key).label(PadStyle::Xbox);
        assert_eq!(key(KeyCode::KeyW), "W");
        assert_eq!(key(KeyCode::Digit3), "3");
        assert_eq!(key(KeyCode::ShiftLeft), "Left Shift");
        assert_eq!(key(KeyCode::Numpad7), "Numpad 7");
        assert_eq!(key(KeyCode::F5), "F5");
        assert_eq!(
            InputButton::Mouse(MouseButton::Left).label(PadStyle::Xbox),
            "Left click"
        );
        assert_eq!(
            InputButton::Wheel(WheelDirection::Down).label(PadStyle::Xbox),
            "Wheel down"
        );
    }

    #[test]
    fn buttons_are_saved_by_name() {
        for (text, button) in [
            ("KeyW", InputButton::Key(KeyCode::KeyW)),
            ("Digit1", InputButton::Key(KeyCode::Digit1)),
            ("MouseLeft", InputButton::Mouse(MouseButton::Left)),
            ("WheelDown", InputButton::Wheel(WheelDirection::Down)),
            (
                "Unidentified(Xkb(123))",
                InputButton::Key(KeyCode::Unidentified(NativeKeyCode::Xkb(123))),
            ),
        ] {
            assert_eq!(ron::to_string(&button).unwrap(), text);
            assert_eq!(ron::from_str::<InputButton>(text).unwrap(), button);
        }
        assert!(ron::from_str::<InputButton>("KeyÉ").is_err());
        assert!(ron::from_str::<InputButton>("MouseElbow").is_err());
    }

    #[test]
    fn unnamed_buttons_cannot_be_bound() {
        assert!(!InputButton::Mouse(MouseButton::Other(9)).is_bindable());
        assert!(InputButton::Mouse(MouseButton::Back).is_bindable());
        assert!(InputButton::Key(KeyCode::KeyA).is_bindable());
    }

    #[test]
    fn trackpads_scroll_by_whole_notches() {
        let mut notches = WheelNotches::default();
        let mut total = 0;
        for _ in 0..10 {
            notches.add(0.25);
            total += notches.this_frame;
        }
        assert_eq!(total, 2);
        // The half notch left doesn't delay going back.
        notches.add(-1.0);
        assert_eq!(notches.this_frame, -1);
        assert_eq!(notches.presses(WheelDirection::Down), 1);
        assert_eq!(notches.presses(WheelDirection::Up), 0);
        notches.add(0.0);
        assert_eq!(notches.this_frame, 0);
    }

    #[test]
    fn keys_mouse_buttons_and_notches_are_gathered() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<AccumulatedMouseScroll>();
        plugin(&mut app);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyE);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.world_mut()
            .resource_mut::<AccumulatedMouseScroll>()
            .delta = Vec2::Y * 2.0;
        app.update();

        let key = InputButton::Key(KeyCode::KeyE);
        let click = InputButton::Mouse(MouseButton::Left);
        let wheel = InputButton::Wheel(WheelDirection::Up);
        let buttons = app.world().resource::<ButtonInput<InputButton>>();
        let notches = app.world().resource::<WheelNotches>();
        assert!(buttons.just_pressed(key) && buttons.pressed(key));
        assert!(buttons.just_pressed(click) && buttons.pressed(click));
        assert!(buttons.just_pressed(wheel) && !buttons.pressed(wheel));
        assert_eq!(presses(wheel, buttons, notches), 2);
        assert_eq!(presses(key, buttons, notches), 1);

        // The next frame, buttons are still held but not pressed anew.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear();
        let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        mouse.clear();
        mouse.release(MouseButton::Left);
        app.world_mut()
            .resource_mut::<AccumulatedMouseScroll>()
            .delta = Vec2::ZERO;
        app.update();
        let buttons = app.world().resource::<ButtonInput<InputButton>>();
        assert!(buttons.pressed(key) && !buttons.just_pressed(key));
        assert!(!buttons.pressed(click));
        assert!(!buttons.just_pressed(wheel));
    }
}
