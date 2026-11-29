//! Heavy props in the way: they stop players, who slide along them, stand on them and bump into
//! them overhead, whatever their order.

use super::*;

#[test]
fn obstacles_stop_players() {
    let crates = [TestCrate::new(3.0, 0.0)];
    let input = PlayerInput::new(Vec2::X, Actions::RUN);
    let state = run_among(&crates, input, on_avenue(), 128);
    // The crate's side is 2.5 m away.
    assert!(
        (state.position.x - START.x - (2.5 - RADIUS)).abs() < 0.02,
        "{state:?}"
    );
    assert_eq!(state.position.y, 0.0);
    assert!(state.is_grounded());
}

#[test]
fn players_slide_along_obstacles() {
    let crates = [TestCrate::new(3.0, 0.0)];
    let input = PlayerInput::from_direction(Vec2::new(1.0, 1.0));
    let state = run_among(&crates, input, on_avenue(), 96);
    assert!(state.position.x > START.x + 4.0, "{state:?}");
}

#[test]
fn players_jump_on_obstacles_and_stay_there() {
    let crates = [TestCrate::new(1.5, 0.0)];
    // Jump towards the crate, then stop above it.
    let jump = PlayerInput::new(Vec2::X, Actions::JUMP);
    let state = run_among(&crates, jump, on_avenue(), 18);
    let landed = run_among(&crates, PlayerInput::default(), state, 64);
    assert!((landed.position.y - 1.0).abs() < 0.02, "{landed:?}");
    assert!(landed.is_grounded());
    // Standing still doesn't drift, and nothing is re-sent over the network.
    let later = run_among(&crates, PlayerInput::default(), landed, 256);
    assert_eq!(later, landed);
    // Obstacles are as good as the floor to jump from.
    let jump = PlayerInput::new(Vec2::ZERO, Actions::JUMP);
    let jumped = run_among(&crates, jump, landed, 10);
    assert!(jumped.position.y > 1.8, "{jumped:?}");
    // Walking off the edge falls back to the floor.
    let walk = PlayerInput::from_direction(Vec2::X);
    let fallen = run_among(&crates, walk, landed, 64);
    assert_eq!(fallen.position.y, 0.0);
    assert!(fallen.is_grounded());
}

#[test]
fn obstacles_do_not_depend_on_their_order() {
    let mut crates = [
        TestCrate::new(2.0, 0.6),
        TestCrate::new(2.0, -0.6),
        TestCrate::new(2.9, 0.0),
    ];
    let input = PlayerInput::new(Vec2::new(1.0, 0.2), Actions::RUN);
    let state = run_among(&crates, input, on_avenue(), 100);
    crates.reverse();
    assert_eq!(run_among(&crates, input, on_avenue(), 100), state);
}

#[test]
fn obstacles_landing_on_players_push_them_out_smoothly() {
    let crates = [TestCrate::new(0.2, 0.0)];
    let mut state = on_avenue();
    for _ in 0..64 {
        let next = run_among(&crates, PlayerInput::default(), state, 1);
        assert!(next.position.distance(state.position.0) < 0.5, "{next:?}");
        state = next;
    }
    assert!(
        !crates[0]
            .obstacle()
            .contact(state.position.0, state.stance, 0.0)
            .is_some_and(|contact| contact.penetration > CONTACT_MARGIN)
    );
}

#[test]
fn bumping_overhead_ends_the_jump() {
    let mut above = TestCrate::new(0.0, 0.0);
    above.position.y = HEIGHT + 0.5 + 0.3;
    let jump = PlayerInput::new(Vec2::ZERO, Actions::JUMP);
    let crates = [above];
    let mut state = run_among(&crates, jump, on_avenue(), 1);
    let mut apex = 0.0_f32;
    while !state.is_grounded() {
        state = run_among(&crates, PlayerInput::default(), state, 1);
        apex = apex.max(state.position.y);
    }
    assert!(apex < 0.35, "apex {apex}");
    assert_eq!(state.position.y, 0.0);
}
