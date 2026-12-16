//! A train standing on the map's rails: where a map puts one, for players to walk in and around.

use bevy::math::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::city::builder::CityBuilder;

/// The most cars a train placed by a map has: as many as the players' trains coupled together.
pub const MAX_PARKED_CARS: u8 = 4;

/// A train standing on the rails, its middle on the track nearest `at` (on the ground plane,
/// `height` meters up: the track's own level, whatever the relief), facing along the track (see
/// [`crate::train::rail`]). It stands where it says in the world, as a tunnel module does: one
/// placed far from any rail stands nowhere.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParkedTrain {
    pub at: Vec2,
    #[serde(default)]
    pub height: f32,
    /// How many cars it has, from 1 to [`MAX_PARKED_CARS`].
    #[serde(default = "one")]
    pub cars: u8,
}

fn one() -> u8 {
    1
}

impl ParkedTrain {
    /// Where it is asked to stand, in the world.
    pub fn point(&self) -> Vec3 {
        Vec3::new(self.at.x, self.height, self.at.y)
    }

    pub(super) fn build(&self, b: &mut CityBuilder) {
        b.train(self.point(), self.cars.clamp(1, MAX_PARKED_CARS));
    }
}
