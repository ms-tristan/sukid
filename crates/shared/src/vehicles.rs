//! Vehicles: cars and lorries left in the settlement, props of their own (see
//! [`crate::props::PropKind::Vehicle`]). They're heavy bodies of the physics: a blast moves them a
//! little, bodies stand on them and can't walk through them, nobody picks them up.
//!
//! Shots and blasts wear them down (the server keeps how much); past what a vehicle takes it goes
//! off like a barrel, once, and stays a wreck ([`Wrecked`]): burnt, its glass gone, burning a
//! while.

use bevy::math::Vec3;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::city::FIXTURE_SCALE;
use crate::props::{PropDefinition, PropShape};

/// What a vehicle is.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
pub enum VehicleKind {
    /// A VAZ-2101 saloon.
    Zhiguli,
    /// A GAZ-53 lorry.
    Lorry,
}

impl VehicleKind {
    pub const ALL: [Self; 2] = [Self::Zhiguli, Self::Lorry];

    /// The box the physics knows it by, in meters: as wide, high and long as its model, which
    /// is built as big as the fixtures (the kit's `vehicles.py` says the same).
    pub const fn size(self) -> Vec3 {
        let [x, y, z] = match self {
            Self::Zhiguli => [1.62, 1.44, 4.07],
            Self::Lorry => [2.38, 2.36, 6.4],
        };
        const S: f32 = FIXTURE_SCALE;
        Vec3::new(x * S, y * S, z * S)
    }

    /// The name of its model (`models/fixtures/vehicle_<name>.glb`).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Zhiguli => "zhiguli",
            Self::Lorry => "lorry",
        }
    }

    /// How much shots and blasts it takes before it goes off (in the damage they do to players).
    pub const fn toughness(self) -> f32 {
        match self {
            Self::Zhiguli => 260.0,
            Self::Lorry => 420.0,
        }
    }

    pub const fn definition(self) -> PropDefinition {
        match self {
            Self::Zhiguli => PropDefinition {
                label: "Zhiguli",
                shape: PropShape::Cuboid { size: self.size() },
                mass: 955.0,
                friction: 0.8,
                restitution: 0.05,
            },
            Self::Lorry => PropDefinition {
                label: "Lorry",
                shape: PropShape::Cuboid { size: self.size() },
                mass: 3_250.0,
                friction: 0.8,
                restitution: 0.02,
            },
        }
    }
}

/// How many times a blast wears a vehicle more than it hurts a player: its tank and its glass.
pub const BLAST_WEAR: f32 = 3.5;

/// A vehicle that went off: a wreck, for good.
#[derive(
    Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect,
)]
pub struct Wrecked;

/// A vehicle whose alarm sounds: its horn and its lamps, for all to hear.
#[derive(
    Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect,
)]
pub struct Alarm;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_barrel_going_off_beside_a_car_wrecks_it() {
        // Beside it: the barrel's middle 1.3 m from the car's.
        let wear = crate::explosions::blast_damage(1.3) * BLAST_WEAR;
        assert!(wear >= VehicleKind::Zhiguli.toughness(), "{wear}");
        // Three meters away, it takes a few.
        let far = crate::explosions::blast_damage(3.0) * BLAST_WEAR;
        assert!(far < VehicleKind::Zhiguli.toughness(), "{far}");
    }
}
