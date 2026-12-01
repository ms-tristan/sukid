//! Hit confirmations: the server tells a shooter that a shot of theirs hurt someone.
//!
//! The server alone decides what a shot hits (see its `combat.rs`), and the shooter's client can't
//! tell: the target's health only shows up in the replicated state a moment later, and says
//! nothing of who caused it. So the server sends the shooter, and nobody else, one
//! [`HitConfirmed`] for each shot that hurts a player or a creature, for the client to show a
//! hitmarker.

use serde::{Deserialize, Serialize};

/// What a shot did to who it hit.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// It hurt them, and they are still standing.
    Hurt,
    /// It was the shot that killed them.
    Killed,
}

/// A shot of the player it is sent to hurt someone.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HitConfirmed {
    pub outcome: Outcome,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_confirmation_survives_the_wire() {
        for outcome in [Outcome::Hurt, Outcome::Killed] {
            let sent = HitConfirmed { outcome };
            let wire = postcard::to_allocvec(&sent).unwrap();
            assert_eq!(wire.len(), 1, "a byte is enough for it");
            assert_eq!(postcard::from_bytes::<HitConfirmed>(&wire).unwrap(), sent);
        }
    }
}
