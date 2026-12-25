//! Vibrations of the gamepad: getting hurt, dying, firing a gun and blasts nearby. They're felt only
//! while the gamepad is what the player is using, as strongly as the settings say.

use crate::gamepad::ActiveGamepad;
use crate::settings::Settings;
use bevy::input::gamepad::{GamepadRumbleIntensity, GamepadRumbleRequest};
use bevy::prelude::*;
use core::time::Duration;

pub(super) fn plugin(app: &mut App) {
    app.add_observer(rumble);
}

/// Something the local player should feel.
#[derive(Event, Clone, Copy, Debug)]
pub(super) enum Rumble {
    /// A wound, from 0 (a scratch) to 1 (as bad as they're felt).
    Wound(f32),
    Death,
    Shot,
    /// A blow of the player landing.
    Blow,
    /// A blast nearby, from 0 (far) to 1 (right there).
    Blast(f32),
}

impl Rumble {
    /// How long it lasts, and how hard each motor turns: the strong one thuds, the weak one
    /// buzzes. `setting` goes from 0 (off) to 1; there's nothing to feel at 0.
    fn motors(self, setting: f32) -> Option<(Duration, GamepadRumbleIntensity)> {
        let (millis, strong, weak) = match self {
            Self::Wound(wound) => {
                let wound = wound.clamp(0.0, 1.0);
                (180, 0.3 + 0.5 * wound, 0.2 + 0.4 * wound)
            }
            Self::Death => (600, 1.0, 0.8),
            Self::Shot => (70, 0.0, 0.4),
            Self::Blow => (90, 0.45, 0.3),
            Self::Blast(closeness) => {
                let closeness = closeness.clamp(0.0, 1.0);
                (350, closeness, 0.3 + 0.5 * closeness)
            }
        };
        (setting > 0.0).then(|| {
            let intensity = GamepadRumbleIntensity {
                strong_motor: strong * setting,
                weak_motor: weak * setting,
            };
            (Duration::from_millis(millis), intensity)
        })
    }
}

fn rumble(
    felt: On<Rumble>,
    settings: Res<Settings>,
    device: Res<ActiveGamepad>,
    gamepads: Query<Entity, With<Gamepad>>,
    mut requests: MessageWriter<GamepadRumbleRequest>,
) {
    let Some((duration, intensity)) = felt.event().motors(settings.gameplay.vibration) else {
        return;
    };
    if device.0.is_none() {
        return;
    }
    for gamepad in &gamepads {
        // Rumbles add up: death replaces the wound that caused it.
        if matches!(felt.event(), Rumble::Death) {
            requests.write(GamepadRumbleRequest::Stop { gamepad });
        }
        requests.write(GamepadRumbleRequest::Add {
            duration,
            intensity,
            gamepad,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rumbles_follow_the_setting_and_how_bad_it_is() {
        for felt in [
            Rumble::Wound(0.5),
            Rumble::Death,
            Rumble::Shot,
            Rumble::Blow,
            Rumble::Blast(0.4),
        ] {
            assert!(felt.motors(0.0).is_none(), "{felt:?}");
        }
        let strong = |felt: Rumble, setting| felt.motors(setting).unwrap().1.strong_motor;
        assert!(strong(Rumble::Wound(1.0), 1.0) > strong(Rumble::Wound(0.25), 1.0));
        assert!(strong(Rumble::Death, 1.0) > strong(Rumble::Wound(1.0), 1.0));
        assert_eq!(strong(Rumble::Death, 0.5), 0.5);
        // A shot only buzzes.
        assert_eq!(strong(Rumble::Shot, 1.0), 0.0);
    }
}
