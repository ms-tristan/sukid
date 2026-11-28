//! The training yard, on the east of the square: where slides and climbs are tried out.
//!
//! - A row of walls of growing heights: the lowest are climbed from the ground, the 3 m one only
//!   by catching its ledge during a jump, and the 4 m one is out of reach.
//! - A steep ramp up to a platform: crouching on it slides down, even from standing still.
//! - A gentle ramp: sliding down it needs a run first, and it carries the slide further.

use bevy::prelude::*;

use super::Element;
use crate::city::Paint;
use crate::city::builder::{CityBuilder, Group, RampSize};

/// The height of the square's floor, which the yard stands on.
const FLOOR: f32 = 0.15;
/// The heights of the walls above the floor, in meters, from north to south.
pub const TRAINING_WALL_HEIGHTS: [f32; 5] = [1.0, 1.6, 2.2, 3.0, 4.0];
/// Where the walls' west faces are, which players climb, and how deep and wide each one is.
const WALL_FACE_X: f32 = 50.0;
const WALL_DEPTH: f32 = 2.0;
const WALL_WIDTH: f32 = 3.0;
/// The middle of the northernmost wall, and the distance between the middles of two walls.
const FIRST_WALL_Z: f32 = -28.0;
const WALL_SPACING: f32 = 4.0;
/// Where the ramps start, on the west, rising towards the east.
const RAMPS_X: f32 = 42.0;
const RAMP_WIDTH: f32 = 4.0;
/// The steep ramp: its slope, the height it climbs, and the platform at its top.
pub const STEEP_RAMP_DEGREES: f32 = 35.0;
const STEEP_RAMP_RISE: f32 = 4.0;
const STEEP_RAMP_Z: f32 = 4.0;
const PLATFORM_DEPTH: f32 = 3.0;
/// The gentle ramp, and the landing at its top.
pub const GENTLE_RAMP_DEGREES: f32 = 12.0;
const GENTLE_RAMP_RISE: f32 = 1.2;
const GENTLE_RAMP_Z: f32 = 14.0;
const LANDING_DEPTH: f32 = 2.0;

/// The middle of the west face of a training wall, at the foot of it.
pub fn training_wall_foot(index: usize) -> Vec3 {
    Vec3::new(
        WALL_FACE_X,
        FLOOR,
        FIRST_WALL_Z + WALL_SPACING * index as f32,
    )
}

/// Where the steep ramp starts, on the floor, and where it ends, at the edge of its platform.
pub fn steep_ramp() -> (Vec3, Vec3) {
    ramp_ends(STEEP_RAMP_DEGREES, STEEP_RAMP_RISE, STEEP_RAMP_Z)
}

/// Where the gentle ramp starts, on the floor, and where it ends, at the edge of its landing.
pub fn gentle_ramp() -> (Vec3, Vec3) {
    ramp_ends(GENTLE_RAMP_DEGREES, GENTLE_RAMP_RISE, GENTLE_RAMP_Z)
}

fn ramp_ends(degrees: f32, rise: f32, z: f32) -> (Vec3, Vec3) {
    let length = rise / degrees.to_radians().tan();
    (
        Vec3::new(RAMPS_X, FLOOR, z),
        Vec3::new(RAMPS_X + length, FLOOR + rise, z),
    )
}

pub struct TrainingYard;

impl Element for TrainingYard {
    fn build(&self, b: &mut CityBuilder) {
        let g = Group::WORLD;
        for (index, height) in TRAINING_WALL_HEIGHTS.into_iter().enumerate() {
            let foot = training_wall_foot(index);
            // Down to the ground under the square, like the drop tower.
            let top = FLOOR + height;
            let center = Vec3::new(foot.x + WALL_DEPTH / 2.0, top / 2.0, foot.z);
            let size = Vec3::new(WALL_DEPTH, top, WALL_WIDTH);
            b.block(g, Paint::Stone, center, size);
            b.solid_block(g, center, size);
            // A red cap on the walls within reach from the ground.
            let capped = height <= crate::climb::REACH;
            if capped {
                let cap = Vec3::new(WALL_DEPTH, 0.04, WALL_WIDTH);
                b.block(g, Paint::Tile, center.with_y(top + 0.02), cap);
            }
            // Along the front edge of the top.
            let surface = if capped { top + 0.04 } else { top };
            for side in [-1.0, 1.0] {
                let at = Vec3::new(foot.x + 0.15, surface, foot.z + side * WALL_WIDTH / 3.0);
                b.perch(g, at);
            }
        }
        for ((start, end), z, depth) in [
            (steep_ramp(), STEEP_RAMP_Z, PLATFORM_DEPTH),
            (gentle_ramp(), GENTLE_RAMP_Z, LANDING_DEPTH),
        ] {
            let length = end.x - start.x;
            b.ramp(
                Paint::DarkStone,
                Vec2::new(start.x + length / 2.0, z),
                Vec2::X,
                RampSize {
                    length,
                    width: RAMP_WIDTH,
                    low: start.y,
                    high: end.y,
                },
            );
            let center = Vec3::new(end.x + depth / 2.0, end.y / 2.0, z);
            let size = Vec3::new(depth, end.y, RAMP_WIDTH);
            b.block(g, Paint::DarkStone, center, size);
            b.solid_block(g, center, size);
        }
    }
}
