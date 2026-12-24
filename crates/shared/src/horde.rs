//! The horde that finds a train which stays: what its players are told of it. The server alone knows
//! when it comes; players hear it in the tunnels and see the lamps falter, nothing counts it down.
//! The lamps go out at once, too, when the power is cut (see [`Horde::dark`]).

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

/// How near the horde is, on one entity.
#[derive(
    Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect,
)]
pub struct Horde {
    /// How stirred it is, from 0 (the train just came) to [`Horde::MAX_DREAD`].
    pub dread: u8,
    /// A wave comes in a moment.
    pub coming: bool,
    /// The power is cut: no lamp shines, for a while.
    pub dark: bool,
}

impl Horde {
    pub const MAX_DREAD: u8 = 20;
}
