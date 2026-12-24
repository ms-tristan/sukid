//! Emotes: short gestures players make to each other.
//!
//! A client asks for one ([`PlayEmote`]); the server starts it if the player is alive and not
//! busy, and replicates it ([`Emote`]) for everyone to see. It ends after its duration, or as soon
//! as the player moves, jumps, aims or uses something. Clients pose the character's arms for it.

use crate::config::TICK_RATE_HZ;
use crate::protocol::{Actions, PlayerInput};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

/// The gestures a player can make.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
pub enum EmoteKind {
    Wave,
    Cheer,
    Point,
    Shrug,
    Dance,
}

impl EmoteKind {
    pub const ALL: [Self; 5] = [
        Self::Wave,
        Self::Cheer,
        Self::Point,
        Self::Shrug,
        Self::Dance,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Wave => "Wave",
            Self::Cheer => "Cheer",
            Self::Point => "Point",
            Self::Shrug => "Shrug",
            Self::Dance => "Dance",
        }
    }

    /// What to type in the chat, after a slash, to play it.
    pub fn command(self) -> &'static str {
        match self {
            Self::Wave => "wave",
            Self::Cheer => "cheer",
            Self::Point => "point",
            Self::Shrug => "shrug",
            Self::Dance => "dance",
        }
    }

    pub fn from_command(command: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.command().eq_ignore_ascii_case(command))
    }

    /// How long it lasts, in seconds.
    pub fn duration(self) -> f32 {
        match self {
            Self::Wave => 2.0,
            Self::Cheer => 2.4,
            Self::Point => 2.5,
            Self::Shrug => 1.6,
            Self::Dance => 6.0,
        }
    }

    /// How long it lasts, in ticks.
    pub fn duration_ticks(self) -> u16 {
        (self.duration() * TICK_RATE_HZ as f32).round() as u16
    }
}

/// Client → server: the player wants to make a gesture.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayEmote(pub EmoteKind);

/// The gesture a player is making, if any. Decided by the server, replicated to everyone.
#[derive(
    Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect,
)]
pub struct Emote(pub Option<EmoteKind>);

/// What stops a gesture: moving, or any action but crouching and running.
pub fn interrupts(input: PlayerInput) -> bool {
    let busy = Actions::JUMP
        | Actions::USE
        | Actions::STRIKE
        | Actions::PICK_UP
        | Actions::THROW
        | Actions::AIM;
    input.direction() != Vec2::ZERO || input.actions().intersects(busy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_name_every_emote() {
        for kind in EmoteKind::ALL {
            assert_eq!(EmoteKind::from_command(kind.command()), Some(kind));
            assert!(kind.duration_ticks() > 0);
        }
        assert_eq!(EmoteKind::from_command("WAVE"), Some(EmoteKind::Wave));
        assert_eq!(EmoteKind::from_command("fly"), None);
    }

    #[test]
    fn moving_and_acting_interrupt_gestures() {
        assert!(!interrupts(PlayerInput::default()));
        assert!(!interrupts(PlayerInput::new(Vec2::ZERO, Actions::CROUCH)));
        assert!(interrupts(PlayerInput::from_direction(Vec2::X)));
        assert!(interrupts(PlayerInput::new(Vec2::ZERO, Actions::USE)));
        assert!(interrupts(PlayerInput::new(
            Vec2::ZERO,
            Actions::RUN | Actions::JUMP
        )));
    }
}
