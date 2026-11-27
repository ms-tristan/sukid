//! Telling pads apart, and what is printed on their buttons.

use bevy::prelude::*;

/// What is printed on the buttons. Buttons are told apart by where they are:
/// [`GamepadButton::South`] is the bottom one, whatever its name.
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

pub(super) fn style_of(gamepad: &Gamepad, name: Option<&Name>) -> PadStyle {
    PadStyle::of(gamepad.vendor_id(), name.map_or("", Name::as_str))
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
