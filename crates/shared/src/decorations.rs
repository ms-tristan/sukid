//! What players decorate their trains with: things for comfort or for a laugh, dragged into a car
//! as any prop and left there, where everyone sees them. They give nothing in missions: a veteran's
//! train has more style, not a stronger crew.
//!
//! Adding one is adding a [`DecorationKind`] and its definition here, and its model on the client.

use crate::props::{PropDefinition, PropShape};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
pub enum DecorationKind {
    Armchair,
    StandingLamp,
    PottedPlant,
    TeddyBear,
    /// A garden gnome, a long way from any garden.
    Gnome,
    /// A soldier's field radio: found, it is calling (see [`Calling`]).
    Radio,
    /// The map of the metro's lines, pinned on a stand: the tunnels as they are, what blocks them, and
    /// where it stands itself, which its clients draw from the game's map.
    LineMap,
}

/// A radio still calling, in Morse, over and over, where whoever left it put it down: heard from
/// afar, by the dead as well. Moved, it falls silent.
#[derive(
    Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect,
)]
pub struct Calling;

impl DecorationKind {
    pub const ALL: [Self; 7] = [
        Self::Armchair,
        Self::StandingLamp,
        Self::PottedPlant,
        Self::TeddyBear,
        Self::Gnome,
        Self::Radio,
        Self::LineMap,
    ];

    /// Each one goes through a car's doorway, however it turns.
    pub const fn definition(self) -> PropDefinition {
        match self {
            // Heavy enough to sit in: players walk around it, not through it.
            Self::Armchair => PropDefinition {
                label: "Armchair",
                shape: PropShape::Cuboid {
                    size: Vec3::new(0.8, 0.9, 0.8),
                },
                mass: 35.0,
                friction: 0.5,
                restitution: 0.0,
            },
            Self::StandingLamp => PropDefinition {
                label: "Standing lamp",
                shape: PropShape::Cylinder {
                    radius: 0.22,
                    height: 1.6,
                },
                mass: 6.0,
                friction: 0.6,
                restitution: 0.1,
            },
            Self::PottedPlant => PropDefinition {
                label: "Potted plant",
                shape: PropShape::Cylinder {
                    radius: 0.25,
                    height: 0.9,
                },
                mass: 12.0,
                friction: 0.6,
                restitution: 0.05,
            },
            Self::TeddyBear => PropDefinition {
                label: "Teddy bear",
                shape: PropShape::Cuboid {
                    size: Vec3::new(0.35, 0.45, 0.3),
                },
                mass: 1.0,
                friction: 0.8,
                restitution: 0.2,
            },
            // Square-built: a small cylinder would roll about for ever once knocked over.
            Self::Gnome => PropDefinition {
                label: "Garden gnome",
                shape: PropShape::Cuboid {
                    size: Vec3::new(0.26, 0.45, 0.26),
                },
                mass: 4.0,
                friction: 0.6,
                restitution: 0.1,
            },
            Self::Radio => PropDefinition {
                label: "Field radio",
                shape: PropShape::Cuboid {
                    size: Vec3::new(0.45, 0.35, 0.25),
                },
                mass: 8.0,
                friction: 0.7,
                restitution: 0.05,
            },
            // Its feet are wide enough for it to stand in a train that brakes.
            Self::LineMap => PropDefinition {
                label: "Line map",
                shape: PropShape::Cuboid {
                    size: Vec3::new(1.1, 1.35, 0.5),
                },
                mass: 10.0,
                friction: 0.8,
                restitution: 0.0,
            },
        }
    }
}
