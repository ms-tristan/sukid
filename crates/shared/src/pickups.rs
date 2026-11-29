//! Supplies lying in the world: boxes of rounds and first-aid kits. Picked up like items, they
//! don't go in the inventory: they restock the player at once, if it needs them.
//!
//! The server decides who gets what (see the server's `items.rs`): clients only see the props go,
//! and their own rounds and health come back.

use crate::items::AmmoKind;
use crate::props::{PropDefinition, PropShape};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
pub enum PickupKind {
    /// Rounds for every gun.
    Ammo,
    /// Health.
    FirstAid,
}

/// What a supply gives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Supply {
    /// These rounds, of each kind.
    Rounds(&'static [(AmmoKind, u16)]),
    /// This much health, in health points.
    Health(f32),
}

impl PickupKind {
    pub const ALL: [Self; 2] = [Self::Ammo, Self::FirstAid];

    pub const fn definition(self) -> PropDefinition {
        match self {
            Self::Ammo => PropDefinition {
                label: "Ammunition",
                shape: PropShape::Cuboid {
                    size: Vec3::new(0.42, 0.22, 0.28),
                },
                mass: 6.0,
                friction: 0.7,
                restitution: 0.1,
            },
            Self::FirstAid => PropDefinition {
                label: "First aid kit",
                shape: PropShape::Cuboid {
                    size: Vec3::new(0.4, 0.14, 0.3),
                },
                mass: 1.5,
                friction: 0.7,
                restitution: 0.15,
            },
        }
    }

    pub const fn supply(self) -> Supply {
        match self {
            // Two magazines of each gun.
            Self::Ammo => Supply::Rounds(&[(AmmoKind::Pistol, 24), (AmmoKind::Rifle, 60)]),
            Self::FirstAid => Supply::Health(50.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::ItemKind;

    #[test]
    fn ammunition_feeds_every_gun() {
        let Supply::Rounds(rounds) = PickupKind::Ammo.supply() else {
            panic!("no rounds in the ammunition");
        };
        for item in ItemKind::ALL {
            if let Some(magazine) = item.magazine() {
                assert!(
                    rounds.iter().any(|(kind, count)| *kind == magazine.ammo
                        && *count >= u16::from(magazine.capacity)),
                    "{item:?}"
                );
            }
        }
    }
}
