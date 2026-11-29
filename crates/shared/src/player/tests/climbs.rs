//! Climbs: jumping towards a wall within reach climbs onto it, from the ground or during a jump.

use super::*;
use crate::city::{self, TRAINING_WALL_HEIGHTS};

#[test]
fn players_climb_onto_what_they_jump_towards() {
    let crates = [TestCrate::new(1.4, 0.0)];
    let climb = PlayerInput::new(Vec2::X, Actions::JUMP);
    let first = run_among(&crates, climb, on_avenue(), 1);
    assert!(matches!(first.traversal, Traversal::Climb(_)), "{first:?}");
    // The climb goes on whatever the input, then the player stands on the crate.
    let mut state = first;
    for _ in 0..64 {
        state = run_among(&crates, PlayerInput::default(), state, 1);
        assert!(state.position.y <= 1.0 + 1e-6, "{state:?}");
    }
    assert_eq!(state.traversal, Traversal::Free);
    assert!((state.position.y - 1.0).abs() < 1e-3, "{state:?}");
    assert!(state.is_grounded());
    assert!(state.position.x > START.x + 1.0);
}

#[test]
fn jumping_in_place_or_away_from_a_wall_only_jumps() {
    let crates = [TestCrate::new(1.4, 0.0)];
    for direction in [Vec2::ZERO, Vec2::NEG_X] {
        let jump = PlayerInput::new(direction, Actions::JUMP);
        let state = run_among(&crates, jump, on_avenue(), 1);
        assert_eq!(state.traversal, Traversal::Free);
        assert!(!state.is_grounded());
    }
}

#[test]
fn players_catch_high_ledges_during_a_jump() {
    let walls = TRAINING_WALL_HEIGHTS;
    let index = walls.iter().position(|&h| h > climb::REACH).unwrap();
    let foot = city::training_wall_foot(index);
    let start = on_ramp(foot - Vec3::X * (RADIUS + 0.05));
    let towards = PlayerInput::new(Vec2::X, Actions::JUMP);
    let mut state = start;
    let mut ticks = 0;
    while !matches!(state.traversal, Traversal::Climb(_)) {
        state = tick(towards, state);
        ticks += 1;
        assert!(ticks < 64, "never caught the ledge: {state:?}");
    }
    state = run(PlayerInput::default(), state, 64);
    assert!(
        (state.position.y - foot.y - walls[index]).abs() < 1e-3,
        "{state:?}"
    );
    // The highest wall stays out of reach.
    let foot = city::training_wall_foot(walls.len() - 1);
    let mut state = on_ramp(foot - Vec3::X * (RADIUS + 0.05));
    for _ in 0..128 {
        state = tick(towards, state);
        assert_eq!(state.traversal, Traversal::Free);
    }
}
