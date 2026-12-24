//! Which buttons trigger which action: keys, mouse buttons or the mouse wheel.
//!
//! Key bindings use physical key codes (where the key is on the keyboard, not what it types), so the
//! defaults keep the same layout on every keyboard: WASD is ZQSD on an AZERTY keyboard.

use super::buttons::{self, InputButton, WheelDirection, WheelNotches};
use crate::gamepad::PadStyle;
use bevy::platform::collections::HashSet;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use sukid_shared::inventory::{HotbarSlot, SLOT_COUNT};

/// Something the player can do with a button.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Action {
    MoveForward,
    MoveBackward,
    MoveLeft,
    MoveRight,
    Run,
    Jump,
    Crouch,
    /// Use the held item, or drag props with empty hands.
    Use,
    PickUp,
    Throw,
    /// Reload the gun in hand.
    Reload,
    /// Strike with what is in hand, or bare hands.
    Strike,
    /// Zoom in and turn slower, while held.
    Aim,
    SelectSlot1,
    SelectSlot2,
    SelectSlot3,
    SelectSlot4,
    SelectSlot5,
    NextSlot,
    PreviousSlot,
    /// Gamepad only: held, the right stick picks a slot on a wheel; tapped, it's the previous one.
    ItemWheel,
    /// Open the chat line.
    Chat,
    /// Open the list of emotes.
    Emotes,
    /// Show the list of players, while held.
    PlayerList,
    /// Talk to those around, while held.
    PushToTalk,
}

impl Action {
    /// Every action, in the order the settings menu lists them.
    pub const ALL: [Self; 25] = [
        Self::MoveForward,
        Self::MoveBackward,
        Self::MoveLeft,
        Self::MoveRight,
        Self::Run,
        Self::Jump,
        Self::Crouch,
        Self::Use,
        Self::PickUp,
        Self::Throw,
        Self::Reload,
        Self::Strike,
        Self::Aim,
        Self::SelectSlot1,
        Self::SelectSlot2,
        Self::SelectSlot3,
        Self::SelectSlot4,
        Self::SelectSlot5,
        Self::NextSlot,
        Self::PreviousSlot,
        Self::ItemWheel,
        Self::Chat,
        Self::Emotes,
        Self::PlayerList,
        Self::PushToTalk,
    ];

    const SELECT_SLOT: [Self; SLOT_COUNT] = [
        Self::SelectSlot1,
        Self::SelectSlot2,
        Self::SelectSlot3,
        Self::SelectSlot4,
        Self::SelectSlot5,
    ];

    /// The action selecting a slot of the hotbar.
    pub fn select_slot(slot: HotbarSlot) -> Self {
        Self::SELECT_SLOT[slot.index()]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::MoveForward => "Move forward",
            Self::MoveBackward => "Move backward",
            Self::MoveLeft => "Move left",
            Self::MoveRight => "Move right",
            Self::Run => "Run",
            Self::Jump => "Jump",
            Self::Crouch => "Crouch",
            Self::Use => "Use item / drag props",
            Self::PickUp => "Pick up item",
            Self::Throw => "Throw item",
            Self::Reload => "Reload",
            Self::Strike => "Strike",
            Self::Aim => "Aim",
            Self::SelectSlot1 => "Select slot 1",
            Self::SelectSlot2 => "Select slot 2",
            Self::SelectSlot3 => "Select slot 3",
            Self::SelectSlot4 => "Select slot 4",
            Self::SelectSlot5 => "Select slot 5",
            Self::NextSlot => "Next slot",
            Self::PreviousSlot => "Previous slot",
            Self::ItemWheel => "Item wheel / previous",
            Self::Chat => "Chat",
            Self::Emotes => "Emotes",
            Self::PlayerList => "Players",
            Self::PushToTalk => "Push to talk",
        }
    }

    fn default_binding(self) -> Binding {
        use InputButton::{Key, Mouse, Wheel};
        let (primary, secondary) = match self {
            Self::MoveForward => (Key(KeyCode::KeyW), Some(Key(KeyCode::ArrowUp))),
            Self::MoveBackward => (Key(KeyCode::KeyS), Some(Key(KeyCode::ArrowDown))),
            Self::MoveLeft => (Key(KeyCode::KeyA), Some(Key(KeyCode::ArrowLeft))),
            Self::MoveRight => (Key(KeyCode::KeyD), Some(Key(KeyCode::ArrowRight))),
            Self::Run => (Key(KeyCode::ShiftLeft), None),
            Self::Jump => (Key(KeyCode::Space), None),
            Self::Crouch => (Key(KeyCode::ControlLeft), Some(Key(KeyCode::KeyC))),
            Self::Use => (Mouse(MouseButton::Left), None),
            Self::PickUp => (Key(KeyCode::KeyE), None),
            Self::Throw => (Key(KeyCode::KeyZ), None),
            Self::Reload => (Key(KeyCode::KeyR), None),
            Self::Strike => (Key(KeyCode::KeyF), None),
            Self::Aim => (Mouse(MouseButton::Right), None),
            Self::SelectSlot1 => (Key(KeyCode::Digit1), None),
            Self::SelectSlot2 => (Key(KeyCode::Digit2), None),
            Self::SelectSlot3 => (Key(KeyCode::Digit3), None),
            Self::SelectSlot4 => (Key(KeyCode::Digit4), None),
            Self::SelectSlot5 => (Key(KeyCode::Digit5), None),
            Self::NextSlot => (Wheel(WheelDirection::Down), None),
            Self::PreviousSlot => (Wheel(WheelDirection::Up), None),
            // The keyboard picks slots with their numbers.
            Self::ItemWheel => return self.with_default_pad(None, None),
            Self::Chat => (Key(KeyCode::KeyT), None),
            Self::Emotes => (Key(KeyCode::KeyG), None),
            Self::PlayerList => (Key(KeyCode::Tab), None),
            Self::PushToTalk => (Key(KeyCode::KeyV), None),
        };
        self.with_default_pad(Some(primary), secondary)
    }

    fn with_default_pad(
        self,
        primary: Option<InputButton>,
        secondary: Option<InputButton>,
    ) -> Binding {
        Binding {
            primary,
            secondary,
            gamepad: self.default_pad().map_or(PadSlot::Unbound, PadSlot::Button),
        }
    }

    /// The gamepad button of the default layout: the one of most third-person and shooting games
    /// (jump on the bottom button, crouch on the right one, run by clicking the left stick).
    /// Movement is on that stick, and chatting needs a keyboard anyway.
    fn default_pad(self) -> Option<GamepadButton> {
        use GamepadButton as Pad;
        Some(match self {
            Self::Jump => Pad::South,
            Self::Crouch => Pad::East,
            Self::PickUp => Pad::West,
            Self::Throw => Pad::North,
            Self::Run => Pad::LeftThumb,
            Self::PushToTalk => Pad::RightThumb,
            Self::Aim => Pad::LeftTrigger2,
            Self::Use => Pad::RightTrigger2,
            Self::ItemWheel => Pad::LeftTrigger,
            Self::NextSlot => Pad::RightTrigger,
            Self::Emotes => Pad::DPadRight,
            Self::Reload => Pad::DPadLeft,
            Self::Strike => Pad::DPadUp,
            Self::MoveForward
            | Self::MoveBackward
            | Self::MoveLeft
            | Self::MoveRight
            | Self::SelectSlot1
            | Self::SelectSlot2
            | Self::SelectSlot3
            | Self::SelectSlot4
            | Self::SelectSlot5
            | Self::PreviousSlot
            | Self::Chat
            // Select shows the players, whatever the bindings (see `game::player_list`).
            | Self::PlayerList => return None,
        })
    }

    /// Whether only a gamepad can do it: no key can be bound to it.
    pub fn is_gamepad_only(self) -> bool {
        self == Self::ItemWheel
    }
}

/// One of the buttons an action can be bound to: two for the keyboard and mouse, one for the
/// gamepad.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Slot {
    Primary,
    Secondary,
    Gamepad,
}

impl Slot {
    pub const ALL: [Self; 3] = [Self::Primary, Self::Secondary, Self::Gamepad];

    /// Whether a button can be bound to this slot. Reserved ones never can: Escape and Start open
    /// and close the menus, and cancel rebinding; Delete, Backspace and Select unbind.
    pub fn accepts(self, button: InputButton) -> bool {
        match (self, button) {
            (Self::Gamepad, InputButton::Pad(pad)) => !matches!(
                pad,
                GamepadButton::Start
                    | GamepadButton::Select
                    | GamepadButton::Mode
                    | GamepadButton::Other(_)
            ),
            (Self::Gamepad, _) | (_, InputButton::Pad(_)) => false,
            (_, InputButton::Key(KeyCode::Escape | KeyCode::Delete | KeyCode::Backspace)) => false,
            (_, button) => button.is_bindable(),
        }
    }
}

/// The gamepad button of an action.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PadSlot {
    /// Not said by the settings file (written before gamepads, for instance): the default one,
    /// unless it's bound to something else. [`KeyBindings::sanitized`] settles it.
    #[default]
    Default,
    Unbound,
    Button(GamepadButton),
}

/// The buttons bound to an action: any triggers it.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub(crate) struct Binding {
    pub primary: Option<InputButton>,
    pub secondary: Option<InputButton>,
    pub gamepad: PadSlot,
}

impl Binding {
    pub fn get(&self, slot: Slot) -> Option<InputButton> {
        match slot {
            Slot::Primary => self.primary,
            Slot::Secondary => self.secondary,
            Slot::Gamepad => match self.gamepad {
                PadSlot::Button(button) => Some(InputButton::Pad(button)),
                PadSlot::Default | PadSlot::Unbound => None,
            },
        }
    }

    fn set(&mut self, slot: Slot, button: Option<InputButton>) {
        match slot {
            Slot::Primary => self.primary = button,
            Slot::Secondary => self.secondary = button,
            Slot::Gamepad => {
                self.gamepad = match button {
                    Some(InputButton::Pad(button)) => PadSlot::Button(button),
                    _ => PadSlot::Unbound,
                };
            }
        }
    }

    fn buttons(&self) -> impl Iterator<Item = InputButton> + use<> {
        let binding = *self;
        Slot::ALL
            .into_iter()
            .filter_map(move |slot| binding.get(slot))
    }
}

/// The binding of every action. A button triggers at most one action.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct KeyBindings(BTreeMap<Action, Binding>);

impl Default for KeyBindings {
    fn default() -> Self {
        Self(
            Action::ALL
                .into_iter()
                .map(|action| (action, action.default_binding()))
                .collect(),
        )
    }
}

impl KeyBindings {
    pub fn get(&self, action: Action) -> Binding {
        self.0
            .get(&action)
            .copied()
            .unwrap_or_else(|| action.default_binding())
    }

    pub fn pressed(&self, action: Action, buttons: &ButtonInput<InputButton>) -> bool {
        buttons.any_pressed(self.get(action).buttons())
    }

    pub fn just_pressed(&self, action: Action, buttons: &ButtonInput<InputButton>) -> bool {
        buttons.any_just_pressed(self.get(action).buttons())
    }

    /// Whether a key or a mouse button bound to the action is held, whatever the gamepad does.
    pub fn keys_pressed(&self, action: Action, buttons: &ButtonInput<InputButton>) -> bool {
        let binding = self.get(action);
        buttons.any_pressed(binding.primary.into_iter().chain(binding.secondary))
    }

    pub fn keys_just_pressed(&self, action: Action, buttons: &ButtonInput<InputButton>) -> bool {
        let binding = self.get(action);
        buttons.any_just_pressed(binding.primary.into_iter().chain(binding.secondary))
    }

    pub fn pad_just_pressed(&self, action: Action, buttons: &ButtonInput<InputButton>) -> bool {
        buttons.any_just_pressed(self.get(action).get(Slot::Gamepad))
    }

    /// How many times an action was triggered on this frame: the mouse wheel can turn several
    /// notches at once.
    pub fn presses(
        &self,
        action: Action,
        buttons: &ButtonInput<InputButton>,
        notches: &WheelNotches,
    ) -> u32 {
        self.get(action)
            .buttons()
            .map(|button| buttons::presses(button, buttons, notches))
            .sum()
    }

    /// The name of the button to press for an action, on the device the player is using.
    pub fn label(&self, action: Action, device: Option<PadStyle>) -> String {
        let binding = self.get(action);
        let button = match device {
            Some(_) => binding.get(Slot::Gamepad),
            None => binding.primary.or(binding.secondary),
        };
        button.map_or_else(
            || "Unbound".to_owned(),
            |button| button.label(device.unwrap_or_default()),
        )
    }

    /// The binding a button triggers, if any.
    pub fn holder(&self, button: InputButton) -> Option<(Action, Slot)> {
        Action::ALL.into_iter().find_map(|action| {
            let binding = self.get(action);
            Slot::ALL
                .into_iter()
                .find(|slot| binding.get(*slot) == Some(button))
                .map(|slot| (action, slot))
        })
    }

    /// Binds `button` to a slot of `action` (`None` clears the slot). A button never triggers two:
    /// if another slot had it, the two swap, that one taking what this one had (nothing if it was
    /// unbound). Buttons the slot doesn't accept are ignored.
    pub fn bind(&mut self, action: Action, slot: Slot, button: Option<InputButton>) {
        if button.is_some_and(|button| !slot.accepts(button)) {
            return;
        }
        if let Some(button) = button {
            // Slots that can share a button accept the same ones: the swap always fits.
            let previous = self.get(action).get(slot);
            for binding in self.0.values_mut() {
                for other in Slot::ALL {
                    if binding.get(other) == Some(button) {
                        binding.set(other, previous);
                    }
                }
            }
        }
        let mut binding = self.get(action);
        binding.set(slot, button);
        self.0.insert(action, binding);
    }

    /// Back to the default buttons of the gamepad, or of the keyboard and mouse: the other keeps
    /// the player's choices.
    pub fn reset(&mut self, gamepad: bool) {
        for action in Action::ALL {
            let default = action.default_binding();
            let mut binding = self.get(action);
            if gamepad {
                binding.gamepad = default.gamepad;
            } else {
                (binding.primary, binding.secondary) = (default.primary, default.secondary);
            }
            self.0.insert(action, binding);
        }
    }

    /// Lists every action, drops reserved buttons and those bound twice, as a hand-edited file may
    /// have them. Bindings from the file win over the defaults of actions it doesn't mention
    /// (added in a later version, for instance).
    pub(super) fn sanitized(self) -> Self {
        let mut used = HashSet::new();
        let mut sanitized = BTreeMap::new();
        let explicit = Action::ALL
            .into_iter()
            .filter(|action| self.0.contains_key(action));
        let defaulted = Action::ALL
            .into_iter()
            .filter(|action| !self.0.contains_key(action));
        for action in explicit.chain(defaulted) {
            let mut binding = self.0.get(&action).copied().unwrap_or_else(|| Binding {
                gamepad: PadSlot::Default,
                ..action.default_binding()
            });
            for slot in Slot::ALL {
                if let Some(button) = binding.get(slot)
                    && (!slot.accepts(button) || !used.insert(button))
                {
                    binding.set(slot, None);
                }
            }
            sanitized.insert(action, binding);
        }
        // Once the file's gamepad buttons are taken, the others get what is left of the defaults.
        for (action, binding) in &mut sanitized {
            if binding.gamepad == PadSlot::Default {
                let free = action
                    .default_pad()
                    .map(InputButton::Pad)
                    .filter(|button| used.insert(*button));
                binding.set(Slot::Gamepad, free);
            }
        }
        Self(sanitized)
    }
}

#[cfg(test)]
mod tests {
    use super::InputButton::{Key, Mouse, Wheel};
    use super::*;

    #[test]
    fn defaults_bind_every_action_to_distinct_keys() {
        let bindings = KeyBindings::default();
        let mut keys: Vec<_> = Action::ALL
            .into_iter()
            .flat_map(|action| bindings.get(action).buttons())
            .collect();
        let count = keys.len();
        keys.sort_by_key(|key| format!("{key:?}"));
        keys.dedup();
        assert_eq!(keys.len(), count);
        assert_eq!(bindings.clone().sanitized(), bindings);
    }

    #[test]
    fn a_key_taken_by_an_empty_slot_leaves_the_other_one_empty() {
        let mut bindings = KeyBindings::default();
        bindings.bind(Action::Jump, Slot::Secondary, Some(Key(KeyCode::KeyW)));
        assert_eq!(
            bindings.get(Action::Jump).secondary,
            Some(Key(KeyCode::KeyW))
        );
        assert_eq!(bindings.get(Action::MoveForward).primary, None);
        assert_eq!(
            bindings.get(Action::MoveForward).secondary,
            Some(Key(KeyCode::ArrowUp))
        );
    }

    #[test]
    fn taking_a_button_in_use_swaps_the_two() {
        let mut bindings = KeyBindings::default();
        bindings.bind(Action::Jump, Slot::Primary, Some(Key(KeyCode::KeyE)));
        assert_eq!(bindings.label(Action::Jump, None), "E");
        assert_eq!(bindings.label(Action::PickUp, None), "Space");
        // Between the two keys of an action too.
        let up = Some(Key(KeyCode::ArrowUp));
        bindings.bind(Action::MoveForward, Slot::Primary, up);
        let forward = bindings.get(Action::MoveForward);
        assert_eq!(forward.primary, up);
        assert_eq!(forward.secondary, Some(Key(KeyCode::KeyW)));
        // Binding what is already there changes nothing.
        let before = bindings.clone();
        bindings.bind(Action::MoveForward, Slot::Primary, up);
        assert_eq!(bindings, before);
        assert_eq!(bindings.clone().sanitized(), bindings);
    }

    #[test]
    fn reserved_keys_cannot_be_bound() {
        let mut bindings = KeyBindings::default();
        bindings.bind(Action::Jump, Slot::Primary, Some(Key(KeyCode::Escape)));
        assert_eq!(
            bindings.get(Action::Jump).primary,
            Some(Key(KeyCode::Space))
        );
        bindings.bind(Action::Jump, Slot::Primary, None);
        assert_eq!(bindings.get(Action::Jump).primary, None);
    }

    #[test]
    fn sanitizing_drops_duplicates_and_keeps_explicit_bindings() {
        let mut map = BTreeMap::new();
        // Takes Crouch's default secondary key, and Escape is reserved.
        let jump = Binding {
            primary: Some(Key(KeyCode::KeyC)),
            secondary: Some(Key(KeyCode::Escape)),
            gamepad: PadSlot::Unbound,
        };
        map.insert(Action::Jump, jump);
        map.insert(Action::Run, jump);
        let bindings = KeyBindings(map).sanitized();
        // Bound twice in the file: the action listed first in the menu keeps the key.
        assert_eq!(bindings.get(Action::Run).primary, Some(Key(KeyCode::KeyC)));
        assert_eq!(bindings.get(Action::Run).secondary, None);
        let nothing = Binding {
            gamepad: PadSlot::Unbound,
            ..default()
        };
        assert_eq!(bindings.get(Action::Jump), nothing);
        // Crouch wasn't in the file: it gets its defaults, except the key Jump took.
        assert_eq!(
            bindings.get(Action::Crouch).primary,
            Some(Key(KeyCode::ControlLeft))
        );
        assert_eq!(bindings.get(Action::Crouch).secondary, None);
        assert_eq!(
            bindings.get(Action::MoveForward).primary,
            Some(Key(KeyCode::KeyW))
        );
    }

    #[test]
    fn slots_are_selected_with_their_own_action() {
        let mut actions: Vec<_> = HotbarSlot::all().map(Action::select_slot).collect();
        assert_eq!(actions.len(), SLOT_COUNT);
        actions.dedup();
        assert_eq!(actions.len(), SLOT_COUNT);
        assert!(actions.iter().all(|action| Action::ALL.contains(action)));
    }

    #[test]
    fn mouse_buttons_and_wheel_can_be_bound() {
        let mut bindings = KeyBindings::default();
        bindings.bind(
            Action::Jump,
            Slot::Secondary,
            Some(Mouse(MouseButton::Right)),
        );
        bindings.bind(
            Action::Throw,
            Slot::Primary,
            Some(Wheel(WheelDirection::Up)),
        );
        assert_eq!(bindings.label(Action::Throw, None), "Wheel up");
        assert_eq!(bindings.label(Action::PreviousSlot, None), "Z");
        let mut buttons = ButtonInput::default();
        buttons.press(Mouse(MouseButton::Right));
        assert!(bindings.pressed(Action::Jump, &buttons));
        assert!(!bindings.pressed(Action::Use, &buttons));
        // It has no name to be saved with.
        bindings.bind(
            Action::Run,
            Slot::Primary,
            Some(Mouse(MouseButton::Other(12))),
        );
        assert_eq!(
            bindings.get(Action::Run).primary,
            Some(Key(KeyCode::ShiftLeft))
        );
    }

    #[test]
    fn settings_from_before_mouse_bindings_still_load() {
        let text = "({
            MoveForward: (primary: Some(KeyW), secondary: Some(ArrowUp)),
            Jump: (primary: Some(KeyE), secondary: None),
        })";
        let bindings: KeyBindings = ron::from_str(text).unwrap();
        let bindings = bindings.sanitized();
        assert_eq!(bindings.label(Action::MoveForward, None), "W");
        assert_eq!(bindings.label(Action::Jump, None), "E");
        // New actions get their defaults, unless the player already uses them for something else.
        assert_eq!(bindings.label(Action::Use, None), "Left click");
        assert_eq!(bindings.label(Action::PickUp, None), "Unbound");
        let saved = ron::to_string(&bindings).unwrap();
        assert_eq!(ron::from_str::<KeyBindings>(&saved).unwrap(), bindings);
    }

    #[test]
    fn each_device_is_reset_on_its_own() {
        let mut changed = KeyBindings::default();
        changed.bind(Action::Jump, Slot::Primary, Some(Key(KeyCode::KeyJ)));
        // Taken from Crouch.
        let south = Some(InputButton::Pad(GamepadButton::East));
        changed.bind(Action::Jump, Slot::Gamepad, south);

        let mut bindings = changed.clone();
        bindings.reset(true);
        assert_eq!(bindings.label(Action::Jump, None), "J");
        for action in Action::ALL {
            let defaults = KeyBindings::default().get(action);
            assert_eq!(bindings.get(action).gamepad, defaults.gamepad);
        }

        let mut bindings = changed.clone();
        bindings.reset(false);
        assert_eq!(bindings.label(Action::Jump, None), "Space");
        assert_eq!(bindings.get(Action::Jump).get(Slot::Gamepad), south);
        // Crouch got Jump's button in exchange, and keeps it.
        let swapped = PadSlot::Button(GamepadButton::South);
        assert_eq!(bindings.get(Action::Crouch).gamepad, swapped);
        assert_eq!(bindings.clone().sanitized(), bindings);
    }

    #[test]
    fn the_gamepad_has_its_own_slot() {
        use InputButton::Pad;
        let mut bindings = KeyBindings::default();
        bindings.bind(Action::Run, Slot::Gamepad, Some(Pad(GamepadButton::South)));
        // They swap: Jump takes the button Run had.
        assert_eq!(bindings.label(Action::Jump, Some(PadStyle::Xbox)), "LS");
        bindings.bind(Action::Jump, Slot::Gamepad, Some(Pad(GamepadButton::South)));
        let ps = Some(PadStyle::PlayStation);
        assert_eq!(bindings.label(Action::Jump, ps), "✕");
        // The keys are left alone, and slots don't take each other's buttons.
        assert_eq!(bindings.label(Action::Jump, None), "Space");
        bindings.bind(Action::Jump, Slot::Primary, Some(Pad(GamepadButton::West)));
        bindings.bind(Action::Jump, Slot::Gamepad, Some(Key(KeyCode::KeyJ)));
        bindings.bind(Action::Jump, Slot::Gamepad, Some(Pad(GamepadButton::Start)));
        assert_eq!(bindings.label(Action::Jump, ps), "✕");
        let saved = ron::to_string(&bindings).unwrap();
        let loaded: KeyBindings = ron::from_str(&saved).unwrap();
        assert_eq!(loaded.sanitized(), bindings);
    }

    #[test]
    fn files_from_before_gamepads_get_the_default_layout() {
        let text = "({
            Run: (primary: Some(ShiftLeft), secondary: None),
            Jump: (primary: Some(Space), secondary: None, gamepad: Button(West)),
        })";
        let bindings = ron::from_str::<KeyBindings>(text).unwrap().sanitized();
        let pad = |action| bindings.get(action).gamepad;
        assert_eq!(pad(Action::Throw), PadSlot::Button(GamepadButton::North));
        // The file's choice wins over the default of PickUp.
        assert_eq!(pad(Action::Jump), PadSlot::Button(GamepadButton::West));
        assert_eq!(pad(Action::PickUp), PadSlot::Unbound);
        assert_eq!(pad(Action::Run), PadSlot::Button(GamepadButton::LeftThumb));
    }
}
