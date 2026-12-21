//! Spray paint: a can ([`ItemKind::Spray`](crate::items::ItemKind::Spray)) holds one colour, and
//! each use, until it's empty ([`CAN`]), leaves a [`Splat`] on what it reaches, within [`REACH`].
//!
//! The server decides where (see its `paint.rs`) and keeps every splat as an entity of its own,
//! [`Splat::on`] what it is painted on: a train's car, a prop, a player, a creature, or the
//! [`Canvas`] for the rest of the world. Its place is in the frame of what it's on, so that it
//! goes where that goes, and it goes away with it. Clients paint it onto the surfaces they draw
//! there, which the server doesn't know: it says where the spray went, and which way. A splat is sent once, when it's made, and a
//! newcomer gets all of them: that's why they aren't a list in one component, which would be sent
//! again whole at each new one. A player sprayed in the face is told ([`PaintedEyes`]): its client
//! sees the paint on its screen for a while.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

/// How far a can sprays, from the eyes, in meters.
pub const REACH: f32 = 2.5;
/// How wide a splat is, in meters.
pub const SPLAT_SIZE: f32 = 0.45;
/// How many splats a can holds: a minute of spraying.
pub const CAN: u16 = 1000;

/// The colour of a can, and of its splats.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Reflect)]
pub enum Paint {
    #[default]
    Red,
    Yellow,
    Green,
    Blue,
    White,
    Black,
}

impl Paint {
    pub const ALL: [Self; 6] = [
        Self::Red,
        Self::Yellow,
        Self::Green,
        Self::Blue,
        Self::White,
        Self::Black,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Red => "Red spray",
            Self::Yellow => "Yellow spray",
            Self::Green => "Green spray",
            Self::Blue => "Blue spray",
            Self::White => "White spray",
            Self::Black => "Black spray",
        }
    }
}

/// A splat of paint on `on`, where a spray along `direction` (a unit vector) met it at `at`, both
/// in the frame of `on`: a car's ([`CarPlace`](crate::train::CarPlace)), a prop's (its position
/// and orientation), a body's (its feet and heading), the world's for the [`Canvas`].
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Reflect)]
#[relationship(relationship_target = Splats)]
pub struct Splat {
    #[relationship]
    #[entities]
    pub on: Entity,
    pub at: Vec3,
    pub direction: Vec3,
    pub paint: Paint,
}

/// The splats on an entity, oldest first. They go away with it.
#[derive(Component, Debug, Default)]
#[relationship_target(relationship = Splat, linked_spawn)]
pub struct Splats(Vec<Entity>);

/// What the splats on nothing that moves are on: the world's frame.
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub struct Canvas;

/// The player it's sent to was sprayed in the eyes with `paint`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaintedEyes {
    pub paint: Paint,
}
