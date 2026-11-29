//! Jumps and falls: how high and how long, the forgiving timings around the ground (see
//! [`jump`]), and control in the air.

use super::*;
use crate::jump;

/// Jumps from the avenue, holding the button for `held` ticks. Returns the highest the feet
/// went, and how many ticks the jump lasted.
fn jump_for(held: usize) -> (f32, usize, PlayerState) {
    let jump = PlayerInput::new(Vec2::ZERO, Actions::JUMP);
    let mut state = tick(jump, on_avenue());
    assert!(!state.is_grounded());
    let mut apex = 0.0_f32;
    let mut ticks = 1;
    while !state.is_grounded() {
        let input = if ticks < held {
            jump
        } else {
            PlayerInput::default()
        };
        state = tick(input, state);
        apex = apex.max(state.position.y);
        ticks += 1;
        assert!(ticks < 200, "never landed");
    }
    (apex, ticks, state)
}

#[test]
fn jumps_rise_and_land() {
    // Held all the way up.
    let (apex, ticks, state) = jump_for((JUMP_SPEED / GRAVITY / DT) as usize + 1);
    let expected_apex = JUMP_SPEED * JUMP_SPEED / (2.0 * GRAVITY);
    assert!((apex - expected_apex).abs() < 0.1, "apex {apex}");
    let expected_ticks = 2.0 * JUMP_SPEED / GRAVITY / DT;
    assert!(
        (ticks as f32 - expected_ticks).abs() <= 2.0,
        "{ticks} ticks"
    );
    assert_eq!(state.vertical_velocity.0, 0.0);
    assert_eq!(state.position.y, 0.0);
}

#[test]
fn a_tap_hops_and_holding_longer_jumps_higher() {
    let full = (JUMP_SPEED / GRAVITY / DT) as usize + 1;
    let apexes: Vec<f32> = [1, 6, 12, full].map(|held| jump_for(held).0).into();
    assert!(apexes.is_sorted(), "{apexes:?}");
    // A tap rises about a quarter as high as a full jump.
    let (tap, full) = (apexes[0], apexes[3]);
    assert!(tap < 0.35 * full && tap > 0.15 * full, "{tap} / {full}");
}

#[test]
fn players_can_still_jump_just_after_walking_off_an_edge() {
    let crates = [TestCrate::new(0.0, 0.0)];
    let walk = PlayerInput::from_direction(Vec2::X);
    let jump = PlayerInput::new(Vec2::X, Actions::JUMP);
    let on_top = PlayerState {
        position: Position(START + Vec3::Y),
        ..default()
    };
    let mut state = run_among(&crates, walk, on_top, 1);
    while state.is_grounded() {
        state = run_among(&crates, walk, state, 1);
        assert!(state.position.x < START.x + 2.0, "never left the crate");
    }
    // Falling, a moment later: the jump still goes.
    let falling = run_among(&crates, walk, state, usize::from(jump::COYOTE_TICKS) - 2);
    assert!(falling.vertical_velocity.0 < 0.0);
    let jumped = run_among(&crates, jump, falling, 1);
    assert!(jumped.vertical_velocity.0 > 0.0, "{jumped:?}");
    // Pressing again in the air doesn't jump twice.
    let released = run_among(&crates, walk, jumped, 1);
    let again = run_among(&crates, jump, released, 1);
    assert!(again.vertical_velocity.0 < released.vertical_velocity.0);
    // Too late.
    let late = run_among(&crates, walk, state, usize::from(jump::COYOTE_TICKS) + 1);
    assert!(late.position.y > 0.5, "{late:?}");
    let fell = run_among(&crates, jump, late, 1);
    assert!(fell.vertical_velocity.0 < 0.0, "{fell:?}");
}

/// Jumps high, then waits until the feet are below `height`, falling.
fn falling_to(height: f32) -> PlayerState {
    let jump = PlayerInput::new(Vec2::ZERO, Actions::JUMP);
    let mut state = run(jump, on_avenue(), 30);
    while state.position.y > height || state.vertical_velocity.0 > 0.0 {
        state = tick(PlayerInput::default(), state);
    }
    state
}

#[test]
fn a_press_just_before_landing_jumps_on_landing() {
    let jump = PlayerInput::new(Vec2::ZERO, Actions::JUMP);
    // A tap a few ticks before landing: the player hops as soon as it lands.
    let tapped = tick(jump, falling_to(0.3));
    let mut state = tapped;
    let mut hopped = false;
    for _ in 0..20 {
        state = tick(PlayerInput::default(), state);
        hopped |= state.vertical_velocity.0 > 0.0;
    }
    assert!(hopped, "{state:?}");
    // A tap long before landing is forgotten.
    let mut state = tick(jump, falling_to(1.2));
    for _ in 0..40 {
        state = tick(PlayerInput::default(), state);
        assert!(state.vertical_velocity.0 <= 0.0, "{state:?}");
    }
    assert!(state.is_grounded());
}

#[test]
fn players_cannot_jump_in_the_air() {
    let jump = PlayerInput::new(Vec2::ZERO, Actions::JUMP);
    let mut state = tick(jump, on_avenue());
    // Holding jump in the air doesn't push the player up again: it only slows down.
    for _ in 0..10 {
        let next = tick(jump, state);
        assert!(next.vertical_velocity.0 < state.vertical_velocity.0);
        state = next;
    }
}

#[test]
fn holding_jump_jumps_again_on_landing() {
    let jump = PlayerInput::new(Vec2::ZERO, Actions::JUMP);
    let mut state = tick(jump, on_avenue());
    let mut landings = 0;
    for _ in 0..200 {
        let next = tick(jump, state);
        if next.vertical_velocity.0 > state.vertical_velocity.0 {
            landings += 1;
        }
        state = next;
    }
    assert!(landings >= 3, "{landings} jumps");
}

#[test]
fn players_move_horizontally_in_the_air() {
    let input = PlayerInput::new(Vec2::X, Actions::JUMP);
    let state = run(input, on_avenue(), 10);
    assert!(!state.is_grounded());
    assert!((state.position.x - START.x - 10.0 * WALK_SPEED * DT).abs() < 1e-4);
}

#[test]
fn players_spawned_in_the_air_fall() {
    let start = PlayerState {
        position: Position(START + Vec3::Y * 5.0),
        ..default()
    };
    let state = run(PlayerInput::default(), start, 128);
    assert_eq!(state.position.y, 0.0);
    assert!(state.is_grounded());
}
