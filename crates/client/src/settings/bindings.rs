//! Which keys trigger which action.
//!
//! Bindings use physical key codes (where the key is on the keyboard, not what it types), so the
//! defaults keep the same layout on every keyboard: WASD is ZQSD on an AZERTY keyboard.

use bevy::platform::collections::HashSet;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Something the player can do with a key.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Action {
    MoveForward,
    MoveBackward,
    MoveLeft,
    MoveRight,
    Run,
    Jump,
    Crouch,
}

impl Action {
    /// Every action, in the order the settings menu lists them.
    pub const ALL: [Self; 7] = [
        Self::MoveForward,
        Self::MoveBackward,
        Self::MoveLeft,
        Self::MoveRight,
        Self::Run,
        Self::Jump,
        Self::Crouch,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::MoveForward => "Move forward",
            Self::MoveBackward => "Move backward",
            Self::MoveLeft => "Move left",
            Self::MoveRight => "Move right",
            Self::Run => "Run",
            Self::Jump => "Jump",
            Self::Crouch => "Crouch",
        }
    }

    fn default_binding(self) -> Binding {
        let (primary, secondary) = match self {
            Self::MoveForward => (KeyCode::KeyW, Some(KeyCode::ArrowUp)),
            Self::MoveBackward => (KeyCode::KeyS, Some(KeyCode::ArrowDown)),
            Self::MoveLeft => (KeyCode::KeyA, Some(KeyCode::ArrowLeft)),
            Self::MoveRight => (KeyCode::KeyD, Some(KeyCode::ArrowRight)),
            Self::Run => (KeyCode::ShiftLeft, None),
            Self::Jump => (KeyCode::Space, None),
            Self::Crouch => (KeyCode::ControlLeft, Some(KeyCode::KeyC)),
        };
        Binding {
            primary: Some(primary),
            secondary,
        }
    }
}

/// One of the two keys an action can be bound to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Slot {
    Primary,
    Secondary,
}

impl Slot {
    pub const ALL: [Self; 2] = [Self::Primary, Self::Secondary];
}

/// The keys bound to an action: either triggers it.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub(crate) struct Binding {
    pub primary: Option<KeyCode>,
    pub secondary: Option<KeyCode>,
}

impl Binding {
    pub fn get(&self, slot: Slot) -> Option<KeyCode> {
        match slot {
            Slot::Primary => self.primary,
            Slot::Secondary => self.secondary,
        }
    }

    fn get_mut(&mut self, slot: Slot) -> &mut Option<KeyCode> {
        match slot {
            Slot::Primary => &mut self.primary,
            Slot::Secondary => &mut self.secondary,
        }
    }

    fn keys(&self) -> impl Iterator<Item = KeyCode> {
        [self.primary, self.secondary].into_iter().flatten()
    }
}

/// Keys that can't be bound: Escape opens and closes the menus, and cancels rebinding.
pub(crate) const RESERVED_KEYS: [KeyCode; 1] = [KeyCode::Escape];

/// The binding of every action. A key triggers at most one action.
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

    pub fn pressed(&self, action: Action, keys: &ButtonInput<KeyCode>) -> bool {
        keys.any_pressed(self.get(action).keys())
    }

    pub fn just_pressed(&self, action: Action, keys: &ButtonInput<KeyCode>) -> bool {
        keys.any_just_pressed(self.get(action).keys())
    }

    /// Binds `key` to a slot of `action` (`None` clears the slot). The key is unbound from any
    /// other action first, so that a key never triggers two actions. Reserved keys are ignored.
    pub fn bind(&mut self, action: Action, slot: Slot, key: Option<KeyCode>) {
        if key.is_some_and(|key| RESERVED_KEYS.contains(&key)) {
            return;
        }
        if let Some(key) = key {
            for binding in self.0.values_mut() {
                for slot in Slot::ALL {
                    if binding.get(slot) == Some(key) {
                        *binding.get_mut(slot) = None;
                    }
                }
            }
        }
        let mut binding = self.get(action);
        *binding.get_mut(slot) = key;
        self.0.insert(action, binding);
    }

    /// Lists every action, drops reserved keys and keys bound twice, as a hand-edited file may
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
            let mut binding = self.get(action);
            for slot in Slot::ALL {
                let key = binding.get_mut(slot);
                if key.is_some_and(|key| RESERVED_KEYS.contains(&key) || !used.insert(key)) {
                    *key = None;
                }
            }
            sanitized.insert(action, binding);
        }
        Self(sanitized)
    }
}

/// A short, readable name for a key, as printed on a US keyboard.
pub(crate) fn key_name(key: KeyCode) -> String {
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
    fn defaults_bind_every_action_to_distinct_keys() {
        let bindings = KeyBindings::default();
        let mut keys: Vec<_> = Action::ALL
            .into_iter()
            .flat_map(|action| {
                let binding = bindings.get(action);
                [binding.primary, binding.secondary]
            })
            .flatten()
            .collect();
        let count = keys.len();
        keys.sort_by_key(|key| format!("{key:?}"));
        keys.dedup();
        assert_eq!(keys.len(), count);
        assert_eq!(bindings.clone().sanitized(), bindings);
    }

    #[test]
    fn binding_a_key_unbinds_it_elsewhere() {
        let mut bindings = KeyBindings::default();
        bindings.bind(Action::Jump, Slot::Secondary, Some(KeyCode::KeyW));
        assert_eq!(bindings.get(Action::Jump).secondary, Some(KeyCode::KeyW));
        assert_eq!(bindings.get(Action::MoveForward).primary, None);
        assert_eq!(
            bindings.get(Action::MoveForward).secondary,
            Some(KeyCode::ArrowUp)
        );
    }

    #[test]
    fn reserved_keys_cannot_be_bound() {
        let mut bindings = KeyBindings::default();
        bindings.bind(Action::Jump, Slot::Primary, Some(KeyCode::Escape));
        assert_eq!(bindings.get(Action::Jump).primary, Some(KeyCode::Space));
        bindings.bind(Action::Jump, Slot::Primary, None);
        assert_eq!(bindings.get(Action::Jump).primary, None);
    }

    #[test]
    fn sanitizing_drops_duplicates_and_keeps_explicit_bindings() {
        let mut map = BTreeMap::new();
        // Takes Crouch's default secondary key, and Escape is reserved.
        let jump = Binding {
            primary: Some(KeyCode::KeyC),
            secondary: Some(KeyCode::Escape),
        };
        map.insert(Action::Jump, jump);
        map.insert(Action::Run, jump);
        let bindings = KeyBindings(map).sanitized();
        // Bound twice in the file: the action listed first in the menu keeps the key.
        assert_eq!(bindings.get(Action::Run).primary, Some(KeyCode::KeyC));
        assert_eq!(bindings.get(Action::Run).secondary, None);
        assert_eq!(bindings.get(Action::Jump), Binding::default());
        // Crouch wasn't in the file: it gets its defaults, except the key Jump took.
        assert_eq!(
            bindings.get(Action::Crouch).primary,
            Some(KeyCode::ControlLeft)
        );
        assert_eq!(bindings.get(Action::Crouch).secondary, None);
        assert_eq!(
            bindings.get(Action::MoveForward).primary,
            Some(KeyCode::KeyW)
        );
    }

    #[test]
    fn keys_have_readable_names() {
        assert_eq!(key_name(KeyCode::KeyW), "W");
        assert_eq!(key_name(KeyCode::Digit3), "3");
        assert_eq!(key_name(KeyCode::ShiftLeft), "Left Shift");
        assert_eq!(key_name(KeyCode::Numpad7), "Numpad 7");
        assert_eq!(key_name(KeyCode::F5), "F5");
    }
}
