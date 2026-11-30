//! The drop tower, on the west of the square: where falls and falling props are tried out.
//!
//! - A stone staircase climbs 12 m to a platform: jumping off a step hurts more the higher it is
//!   (a red step marks every 3 m), and the platform is too high to survive a fall from.
//! - A ledge, 3.6 m up, holds a heavy crate over its edge: drag it down onto yourself, or push the
//!   props of the platform onto someone standing on the dark stone below.

use bevy::prelude::*;

use serde::{Deserialize, Serialize};

use super::Build;
use crate::city::Paint;
use crate::city::builder::{CityBuilder, Group};

/// Each step rises this much, in meters: players walk up as high as
/// [`STEP_UP`](crate::arena), no jump needed.
const RISE: f32 = 0.24;
/// The depth of a step, in meters: more than a player's radius, or the next step would stop it.
const TREAD: f32 = 0.5;
const STEPS: usize = 51;
const WIDTH: f32 = 3.0;
/// Where the first step starts, on the ground, and the direction the staircase climbs (-Z).
const FOOT: Vec2 = Vec2::new(-53.5, -4.0);
/// A red step every this many meters of height.
const MARK_EVERY: f32 = 3.0;
const PLATFORM: Vec2 = Vec2::new(4.0, 4.0);
const LEDGE_SIZE: Vec3 = Vec3::new(3.0, 3.6, 3.0);
const PAD: f32 = 2.0;

/// The middle of the top of the platform.
pub const DROP_TOWER_TOP: Vec3 = Vec3::new(
    FOOT.x,
    RISE * STEPS as f32,
    FOOT.y - TREAD * STEPS as f32 - PLATFORM.y / 2.0,
);
/// The middle of the top of the ledge.
pub const DROP_LEDGE_TOP: Vec3 = Vec3::new(-47.5, LEDGE_SIZE.y, -18.5);

/// The tower to fall from: a long staircase to a platform, and a low ledge. It is laid out for
/// the town square; `at` is the foot of its staircase, and moving it moves it all.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DropTower {
    #[serde(default = "foot")]
    pub at: Vec2,
    /// How high above the ground it floats, in meters.
    #[serde(default)]
    pub height: f32,
}

fn foot() -> Vec2 {
    FOOT
}

impl Default for DropTower {
    /// Where the town square has it.
    fn default() -> Self {
        Self {
            at: FOOT,
            height: 0.0,
        }
    }
}

impl DropTower {
    /// The ground it covers around `at`: from the corner to the corner, as it is laid out.
    pub const EXTENT: (Vec2, Vec2) = (
        Vec2::new(-WIDTH / 2.0, DROP_TOWER_TOP.z - FOOT.y - PLATFORM.y / 2.0),
        Vec2::new(DROP_LEDGE_TOP.x - FOOT.x + LEDGE_SIZE.x / 2.0 + PAD, 0.0),
    );
}

impl Build for DropTower {
    fn build(&self, b: &mut CityBuilder) {
        b.shift(self.at - FOOT);
        let g = Group::WORLD;
        let mut mark = MARK_EVERY;
        for step in 0..STEPS {
            let top = RISE * (step + 1) as f32;
            let z = FOOT.y - TREAD * (step as f32 + 0.5);
            let paint = if top >= mark {
                mark += MARK_EVERY;
                Paint::Tile
            } else {
                Paint::Stone
            };
            // Solid down to the ground: nobody walks under the staircase.
            let center = Vec3::new(FOOT.x, top / 2.0, z);
            let size = Vec3::new(WIDTH, top, TREAD);
            b.block(g, paint, center, size);
            b.solid_block(g, center, size);
        }
        let top = DROP_TOWER_TOP;
        let platform = Vec3::new(PLATFORM.x, top.y, PLATFORM.y);
        b.block(g, Paint::DarkStone, top.with_y(top.y / 2.0), platform);
        b.solid_block(g, top.with_y(top.y / 2.0), platform);

        let ledge = DROP_LEDGE_TOP;
        b.block(g, Paint::DarkStone, ledge.with_y(ledge.y / 2.0), LEDGE_SIZE);
        b.solid_block(g, ledge.with_y(ledge.y / 2.0), LEDGE_SIZE);

        // The corners of the platform and of the ledge.
        for (middle, half) in [
            (top, PLATFORM / 2.0 - Vec2::splat(0.15)),
            (
                ledge,
                Vec2::new(LEDGE_SIZE.x, LEDGE_SIZE.z) / 2.0 - Vec2::splat(0.15),
            ),
        ] {
            for corner in [
                Vec2::ONE,
                Vec2::NEG_ONE,
                Vec2::X - Vec2::Y,
                Vec2::Y - Vec2::X,
            ] {
                let at = middle + Vec3::new(corner.x * half.x, 0.0, corner.y * half.y);
                b.perch(g, at);
            }
        }

        // Where to stand to be hit: below the east edges of the platform and of the ledge.
        for edge in [
            top.with_x(top.x + PLATFORM.x / 2.0),
            ledge.with_x(ledge.x + LEDGE_SIZE.x / 2.0),
        ] {
            let pad = Vec3::new(edge.x + PAD / 2.0, 0.16, edge.z);
            let shape = crate::city::Shape::Cuboid(Vec3::new(PAD, 0.02, PAD));
            b.flat_shape(
                g,
                Paint::GroundInlay,
                shape,
                Transform::from_translation(pad),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::town_square;
    use crate::life::{LETHAL_FALL_SPEED, SAFE_FALL_SPEED};
    use crate::player::{GRAVITY, PlayerState, WALK_SPEED, step};
    use crate::protocol::{PlayerInput, Position};

    #[test]
    fn the_platform_is_deadly_and_the_first_mark_is_safe() {
        let speed = |height: f32| (2.0 * GRAVITY * height).sqrt();
        // With a margin: a fall is simulated tick by tick, and lands a little slower.
        assert!(speed(DROP_TOWER_TOP.y - 0.15) > LETHAL_FALL_SPEED + 1.0);
        assert!(speed(MARK_EVERY) < SAFE_FALL_SPEED);
    }

    #[test]
    fn players_walk_up_the_staircase() {
        let mut state = PlayerState {
            position: Position(Vec3::new(FOOT.x, 0.15, FOOT.y + 1.0)),
            ..default()
        };
        // From the foot of the staircase to the middle of the platform, without jumping.
        let walk = PlayerInput::from_direction(Vec2::NEG_Y);
        let distance = state.position.z - DROP_TOWER_TOP.z;
        for _ in 0..(distance / WALK_SPEED * 64.0) as usize {
            state = step(walk, state, town_square(), core::iter::empty(), 1.0 / 64.0);
        }
        assert!(
            (state.position.y - DROP_TOWER_TOP.y).abs() < 1e-3,
            "{state:?}"
        );
    }

    #[test]
    fn the_ledge_and_the_platform_are_ground() {
        assert_eq!(
            town_square().ground(DROP_LEDGE_TOP + Vec3::Y),
            DROP_LEDGE_TOP.y
        );
        assert_eq!(
            town_square().ground(DROP_TOWER_TOP + Vec3::Y),
            DROP_TOWER_TOP.y
        );
        // And the pads below are free.
        let pad = DROP_LEDGE_TOP.with_x(DROP_LEDGE_TOP.x + LEDGE_SIZE.x / 2.0 + 1.0);
        let feet = pad.with_y(0.15);
        assert_eq!(town_square().clamp(feet), feet);
    }
}
