//! Tests of [`step`](super::step), by topic, and the helpers they share: a player on open
//! ground of the town square, ticked alone or among crates.

use super::*;
use crate::arena::town_square;

mod ceilings;
mod climbs;
mod jumps;
mod momentum;
mod obstacles;
mod slides;
mod waking;
mod walking;

const DT: f32 = 1.0 / 64.0;

/// Advances a player by a tick, without any prop around.
fn tick(input: PlayerInput, state: PlayerState) -> PlayerState {
    step(input, state, town_square(), core::iter::empty(), DT)
}

/// Open, flat ground: the south avenue, beside the tree at the edge of the square.
const START: Vec3 = Vec3::new(2.0, 0.0, 110.0);

fn on_avenue() -> PlayerState {
    PlayerState {
        position: Position(START),
        ..default()
    }
}

fn run(input: PlayerInput, mut state: PlayerState, ticks: usize) -> PlayerState {
    for _ in 0..ticks {
        state = tick(input, state);
    }
    state
}

/// A cubic obstacle, 1 m wide, standing on the avenue.
struct TestCrate {
    collider: Collider,
    position: Vec3,
}

impl TestCrate {
    /// Where it stands is relative to [`START`].
    fn new(x: f32, z: f32) -> Self {
        Self {
            collider: Collider::cuboid(1.0, 1.0, 1.0),
            position: START + Vec3::new(x, 0.5, z),
        }
    }

    fn obstacle(&self) -> Obstacle<'_> {
        Obstacle {
            collider: &self.collider,
            position: self.position,
            orientation: Quat::IDENTITY,
        }
    }
}

fn run_among(
    crates: &[TestCrate],
    input: PlayerInput,
    mut state: PlayerState,
    ticks: usize,
) -> PlayerState {
    for _ in 0..ticks {
        state = step(
            input,
            state,
            town_square(),
            crates.iter().map(TestCrate::obstacle),
            DT,
        );
    }
    state
}

/// Ticks along a ramp from `start` (on it, or at its top), towards `direction`.
fn on_ramp(at: Vec3) -> PlayerState {
    PlayerState {
        position: Position(at.with_y(town_square().ground(at))),
        ..default()
    }
}
