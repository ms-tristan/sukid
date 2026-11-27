//! Playing with a gamepad: its sticks, the names of its buttons, and the menus. Which button does
//! what is in the bindings, with the keys.
//!
//! The menus already work with the keyboard alone: rather than teaching every widget about
//! gamepads, the pad types the keys they listen to.

use crate::game::GameState;
use crate::settings::Settings;
use crate::settings_menu::BindingCapture;
use bevy::input::ButtonState;
use bevy::input::InputSystems;
use bevy::input::gamepad::gamepad_event_processing_system;
use bevy::input::keyboard::{Key, KeyboardInput, keyboard_input_system};
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::input_focus::{InputFocus, InputFocusVisible};
use bevy::prelude::*;
use bevy::text::EditableText;
use bevy::window::PrimaryWindow;

/// What is printed on the buttons. Buttons are told apart by where they are: [`GamepadButton::South`]
/// is the bottom one, whatever its name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PadStyle {
    /// Also those that couldn't be told apart: most pads for computers copy it.
    #[default]
    Xbox,
    PlayStation,
    Nintendo,
}

/// The USB vendor ids of the console makers.
const MICROSOFT: u16 = 0x045e;
const SONY: u16 = 0x054c;
const NINTENDO: u16 = 0x057e;

/// Words in the names of pads made by others for a console.
const PLAYSTATION_NAMES: [&str; 6] = ["playstation", "dualsense", "dualshock", "ps3", "ps4", "ps5"];
const NINTENDO_NAMES: [&str; 4] = ["nintendo", "switch", "joy-con", "gamecube"];

impl PadStyle {
    /// Who made the pad says it best. Pads in an emulation mode report who they emulate.
    fn of(vendor: Option<u16>, name: &str) -> Self {
        match vendor {
            Some(MICROSOFT) => return Self::Xbox,
            Some(SONY) => return Self::PlayStation,
            Some(NINTENDO) => return Self::Nintendo,
            _ => {}
        }
        let name = name.to_ascii_lowercase();
        let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
        if has(&PLAYSTATION_NAMES) {
            Self::PlayStation
        } else if has(&NINTENDO_NAMES) {
            Self::Nintendo
        } else {
            Self::Xbox
        }
    }

    /// The button validating in the menus: the bottom one, except on Nintendo's pads, where
    /// it's the right one (their A).
    pub fn confirm(self) -> GamepadButton {
        match self {
            Self::Nintendo => GamepadButton::East,
            Self::Xbox | Self::PlayStation => GamepadButton::South,
        }
    }

    /// The button going back in the menus.
    pub fn back(self) -> GamepadButton {
        match self {
            Self::Nintendo => GamepadButton::South,
            Self::Xbox | Self::PlayStation => GamepadButton::East,
        }
    }

    /// The name of a button. Those printed as a symbol are that symbol, drawn by
    /// [`crate::ui::GlyphText`].
    pub fn name(self, button: GamepadButton) -> String {
        use GamepadButton as Pad;
        let pick = |xbox, playstation, nintendo| match self {
            Self::Xbox => xbox,
            Self::PlayStation => playstation,
            Self::Nintendo => nintendo,
        };
        match button {
            Pad::South => pick("A", "✕", "B"),
            Pad::East => pick("B", "○", "A"),
            Pad::West => pick("X", "□", "Y"),
            Pad::North => pick("Y", "△", "X"),
            Pad::LeftTrigger => pick("LB", "L1", "L"),
            Pad::RightTrigger => pick("RB", "R1", "R"),
            Pad::LeftTrigger2 => pick("LT", "L2", "ZL"),
            Pad::RightTrigger2 => pick("RT", "R2", "ZR"),
            Pad::LeftThumb => pick("LS", "L3", "LS"),
            Pad::RightThumb => pick("RS", "R3", "RS"),
            Pad::Select => pick("⧉", "▭", "⊖"),
            Pad::Start => pick("☰", "☰", "⊕"),
            Pad::DPadUp => "✚ up",
            Pad::DPadDown => "✚ down",
            Pad::DPadLeft => "✚ left",
            Pad::DPadRight => "✚ right",
            other => return format!("Pad {other:?}"),
        }
        .to_owned()
    }
}

fn style_of(gamepad: &Gamepad, name: Option<&Name>) -> PadStyle {
    PadStyle::of(gamepad.vendor_id(), name.map_or("", Name::as_str))
}

/// How the interface shows moving through a menu: with the D-pad or the left stick.
pub(crate) const MOVE_SYMBOLS: &str = "✚ / ◉";

/// The gamepad the player is using, if the last thing they touched is one: the interface then
/// names its buttons rather than keys.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ActiveGamepad(pub Option<PadStyle>);

fn follow_device(
    gamepads: Query<(&Gamepad, Option<&Name>)>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    settings: Res<Settings>,
    mut active: ResMut<ActiveGamepad>,
) {
    let dead_zone = settings.gameplay.stick_dead_zone;
    let used = gamepads.iter().find(|(pad, _)| {
        pad.get_just_pressed().next().is_some()
            // Held too: a direction held in the menus types its keys again and again.
            || pad.digital().get_pressed().next().is_some()
            || tilt(pad.left_stick(), dead_zone) != Vec2::ZERO
            || tilt(pad.right_stick(), dead_zone) != Vec2::ZERO
    });
    // The gamepad first: in menus, it types keys on the same frame (see `type_keys`).
    if let Some((pad, name)) = used {
        active.set_if_neq(ActiveGamepad(Some(style_of(pad, name))));
    } else if keys.get_just_pressed().next().is_some()
        || mouse.get_just_pressed().next().is_some()
        || motion.delta != Vec2::ZERO
        || scroll.delta != Vec2::ZERO
        || gamepads.is_empty()
    {
        active.set_if_neq(ActiveGamepad(None));
    }
}

/// How far a stick is tilted (a length of at most 1), ignoring the dead zone around its center:
/// below that tilt, it isn't touched.
fn tilt(raw: Vec2, dead_zone: f32) -> Vec2 {
    let length = raw.length();
    if length <= dead_zone {
        return Vec2::ZERO;
    }
    raw / length * ((length - dead_zone) / (1.0 - dead_zone)).min(1.0)
}

/// The tilt of a stick on whichever gamepad pushes it the furthest.
pub(crate) fn stick<'a>(
    gamepads: impl IntoIterator<Item = &'a Gamepad>,
    read: fn(&Gamepad) -> Vec2,
    dead_zone: f32,
) -> Vec2 {
    gamepads
        .into_iter()
        .map(|gamepad| tilt(read(gamepad), dead_zone))
        .max_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
        .unwrap_or_default()
}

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
struct MenuButton {
    was_down: bool,
    /// The keys it holds down.
    typed: Option<Keys>,
    /// For how long, in seconds, before the next repeat.
    repeat_in: f32,
}

/// Pauses and resumes, like Escape, in game as in the menus.
const PAUSE_KEY: (GamepadButton, Keys) = (GamepadButton::Start, &[(KeyCode::Escape, Key::Escape)]);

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

/// The button of a pad doing what `button` of an Xbox pad does in the menus.
fn in_menus(button: GamepadButton, style: PadStyle) -> GamepadButton {
    match button {
        GamepadButton::South => style.confirm(),
        GamepadButton::East => style.back(),
        other => other,
    }
}

fn type_keys(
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

    #[test]
    fn sticks_have_a_dead_zone_and_reach_full_tilt() {
        assert_eq!(tilt(Vec2::splat(0.1), 0.2), Vec2::ZERO);
        assert!(tilt(Vec2::X * 0.21, 0.2).x < 0.02);
        assert_eq!(tilt(Vec2::X, 0.2), Vec2::X);
        // Square gates report more than 1 in diagonals.
        assert!((tilt(Vec2::ONE, 0.2).length() - 1.0).abs() < 1e-6);
        // A drifting stick is silenced by a wider dead zone, which still reaches full tilt.
        assert_eq!(tilt(Vec2::X * 0.3, 0.35), Vec2::ZERO);
        assert_eq!(tilt(Vec2::X, 0.35), Vec2::X);
    }

    #[test]
    fn pads_are_recognised_by_their_maker_or_their_name() {
        use PadStyle::{Nintendo, PlayStation, Xbox};
        assert_eq!(PadStyle::of(Some(SONY), "Wireless Controller"), PlayStation);
        assert_eq!(PadStyle::of(Some(NINTENDO), "Pro Controller"), Nintendo);
        assert_eq!(PadStyle::of(Some(MICROSOFT), "X-Box 360 pad"), Xbox);
        // Made by others.
        assert_eq!(
            PadStyle::of(Some(0x0f0d), "HORI Fighting Stick PS4"),
            PlayStation
        );
        assert_eq!(
            PadStyle::of(Some(0x20d6), "PowerA Nintendo Switch Controller"),
            Nintendo
        );
        // Unknown: Xbox.
        assert_eq!(PadStyle::of(Some(0x2dc8), "8BitDo Pro 2"), Xbox);
        assert_eq!(PadStyle::of(None, ""), Xbox);
    }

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
