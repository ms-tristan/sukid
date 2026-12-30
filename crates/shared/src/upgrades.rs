//! What a robot is improved with, for good: kits the merchant sells (see [`crate::train::stall`]), which whoever
//! has none of that sort puts on itself.
//!
//! They stay with their player whatever it dies of, and go with the journey: a game over starts everybody bare. What
//! each does is the server's (its `combat.rs`, `grabs.rs`, `trains/battery.rs` and `npcs`), and everybody sees who
//! wears what.

use crate::player::STRENGTH;
use crate::props::{PropDefinition, PropShape};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
pub enum Upgrade {
    /// Soles of felt and rubber.
    QuietFeet,
    /// Rams along the forearms.
    StrongArms,
    /// A second pack on the back.
    BigBattery,
    /// Plates over the chest and the shoulders.
    Armour,
}

impl Upgrade {
    pub const ALL: [Self; 4] = [
        Self::QuietFeet,
        Self::StrongArms,
        Self::BigBattery,
        Self::Armour,
    ];

    /// What it does, for a prompt.
    pub const fn effect(self) -> &'static str {
        match self {
            Self::QuietFeet => "Running is heard half as far",
            Self::StrongArms => "Heavy things are dragged faster",
            Self::BigBattery => "A third more battery",
            Self::Armour => "A quarter less damage",
        }
    }

    pub const fn definition(self) -> PropDefinition {
        let (label, size, mass) = match self {
            Self::QuietFeet => ("Quiet feet", Vec3::new(0.27, 0.27, 0.11), 3.0),
            Self::StrongArms => ("Strong arms", Vec3::new(0.25, 0.18, 0.24), 8.0),
            Self::BigBattery => ("Bigger battery", Vec3::new(0.3, 0.21, 0.12), 9.0),
            Self::Armour => ("Armour", Vec3::new(0.48, 0.27, 0.3), 12.0),
        };
        PropDefinition {
            label,
            shape: PropShape::Cuboid { size },
            mass,
            friction: 0.7,
            restitution: 0.05,
        }
    }
}

/// What a player wears of them.
#[derive(
    Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect,
)]
#[serde(default)]
pub struct Upgrades {
    pub quiet_feet: bool,
    pub strong_arms: bool,
    pub big_battery: bool,
    pub armour: bool,
}

impl Upgrades {
    pub const fn has(self, upgrade: Upgrade) -> bool {
        match upgrade {
            Upgrade::QuietFeet => self.quiet_feet,
            Upgrade::StrongArms => self.strong_arms,
            Upgrade::BigBattery => self.big_battery,
            Upgrade::Armour => self.armour,
        }
    }

    pub const fn add(&mut self, upgrade: Upgrade) {
        *match upgrade {
            Upgrade::QuietFeet => &mut self.quiet_feet,
            Upgrade::StrongArms => &mut self.strong_arms,
            Upgrade::BigBattery => &mut self.big_battery,
            Upgrade::Armour => &mut self.armour,
        } = true;
    }

    /// How hard it pulls, in newtons.
    pub const fn strength(self) -> f32 {
        if self.strong_arms {
            1.5 * STRENGTH
        } else {
            STRENGTH
        }
    }

    /// How many times what others have its battery holds.
    pub const fn capacity(self) -> f32 {
        if self.big_battery { 4.0 / 3.0 } else { 1.0 }
    }

    /// The share of what hurts it that its armour stops.
    pub const fn armour(self) -> f32 {
        if self.armour { 0.25 } else { 0.0 }
    }
}
