//! The power being cut: every lamp of the city goes out at once, for a while (the trains have their own). The
//! server alone knows when.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

/// Whether the power is cut, on one entity.
#[derive(
    Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect,
)]
pub struct Blackout(pub bool);
