//! What props do when a player uses them, with the press that picks up what can be. The server does it
//! (its `uses.rs`), and clients show what can be used and how: both ask [`PropKind::usage`].
//!
//! Giving a prop a use is adding it there. A new kind of use is a [`Usage`], what the server does for
//! it, and the words of the client's prompt.

use crate::decorations::DecorationKind;
use crate::props::PropKind;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Usage {
    /// An engine's lever, a notch towards the end of it aimed at, once it is on a car's mount (see
    /// [`crate::train::Lever`]).
    Lever,
    /// A horn, set on a car: a press sounds it, where the car has no button for that.
    Sound,
    /// A charger, which a battery is taken out of (see [`crate::battery::Charger`]).
    TakeOut,
    /// A switch, which turns it off, then on again (see [`SwitchedOff`]).
    Switch,
    /// A store's main breaker, thrown once and for all (see [`crate::hall`]).
    Throw,
    /// A government telephone, which the merchant answers (see [`crate::train::stall`]).
    Call,
    /// A kit, put on for good by who has none of its sort (see [`crate::upgrades`]).
    PutOn,
}

/// On a prop its switch turned off: one without it is on, as every new one. On a train's car too, whose
/// lamps are out, once its batteries are flat (see [`crate::battery`]).
#[derive(
    Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect,
)]
pub struct SwitchedOff;

impl PropKind {
    /// What using it does, if it can be.
    pub const fn usage(self) -> Option<Usage> {
        match self {
            Self::Engine => Some(Usage::Lever),
            Self::Horn => Some(Usage::Sound),
            Self::Charger => Some(Usage::TakeOut),
            Self::Decoration(DecorationKind::StandingLamp) => Some(Usage::Switch),
            Self::Telephone => Some(Usage::Call),
            Self::Breaker => Some(Usage::Throw),
            Self::Upgrade(_) => Some(Usage::PutOn),
            _ => None,
        }
    }
}
