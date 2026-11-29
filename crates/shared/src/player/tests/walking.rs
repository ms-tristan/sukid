//! Moving on the ground: speeds, crouching, turning, the city's ground and walls, and the body.

use super::*;
use crate::aim::Aim;
use crate::city;
use crate::config::TICK_DURATION;

/// Ground distance covered in one tick.
fn ground_speed(actions: Actions) -> f32 {
    let input = PlayerInput::new(Vec2::X, actions);
    let next = tick(input, on_avenue());
    next.position.distance(START) / DT
}

#[test]
fn idle_players_do_not_move() {
    let state = PlayerState {
        position: Position(START + Vec3::new(1.0, 0.0, 2.0)),
        heading: Heading::new(0.5),
        ..default()
    };
    // Once on the ground for a tick (it may jump a moment after leaving it), nothing changes.
    let settled = tick(PlayerInput::default(), state);
    assert_eq!(settled.position, state.position);
    assert_eq!(tick(PlayerInput::default(), settled), settled);
}

#[test]
fn players_move_at_most_at_walk_speed() {
    assert_eq!(TICK_DURATION.as_secs_f32(), DT);
    let input = PlayerInput::from_direction(Vec2::new(1.0, 1.0));
    let next = tick(input, on_avenue());
    assert!(next.position.distance(START) <= WALK_SPEED * DT + 1e-6);
    assert!(next.position.distance(START) > 0.99 * WALK_SPEED * DT);
}

#[test]
fn running_is_faster_and_crouching_slower() {
    assert!((ground_speed(Actions::NONE) - WALK_SPEED).abs() < 0.1);
    assert!((ground_speed(Actions::RUN) - RUN_SPEED).abs() < 0.1);
    assert!((ground_speed(Actions::CROUCH) - CROUCH_SPEED).abs() < 0.1);
    // Crouching wins over running.
    assert!((ground_speed(Actions::RUN | Actions::CROUCH) - CROUCH_SPEED).abs() < 0.1);
}

#[test]
fn crouching_lasts_while_held() {
    let crouched = tick(PlayerInput::new(Vec2::ZERO, Actions::CROUCH), on_avenue());
    assert_eq!(crouched.stance, Stance::Crouching);
    let released = tick(PlayerInput::default(), crouched);
    assert_eq!(released.stance, Stance::Standing);
}

#[test]
fn players_turn_towards_their_movement() {
    let state = run(PlayerInput::from_direction(Vec2::X), on_avenue(), 64);
    let forward = state.heading.to_quat() * Vec3::NEG_Z;
    assert!(forward.distance(Vec3::X) < 0.02, "{forward}");
}

#[test]
fn players_stay_inside_the_arena() {
    // North across the square, through the passage under the town hall, to the end of the north avenue.
    let state = run(
        PlayerInput::from_direction(Vec2::NEG_Y),
        on_avenue(),
        10_000,
    );
    assert!(state.position.z < -200.0, "{:?}", state.position);
    assert_eq!(state.position.x, START.x);
    assert_eq!(state.position.y, 0.0);
}

#[test]
fn players_walk_up_onto_the_square() {
    // From the south avenue to the raised square (15 cm up), which starts 43 m south of the center.
    let state = run(
        PlayerInput::from_direction(Vec2::NEG_Y),
        on_avenue(),
        64 * 12,
    );
    assert!(state.position.z < 40.0, "{:?}", state.position);
    assert_eq!(state.position.y, 0.15);
    assert!(state.is_grounded());
}

#[test]
fn players_face_their_aim_while_using_something() {
    let aim = Aim::from_direction(Vec3::new(1.0, -0.5, 0.0));
    let walking = PlayerInput::from_direction(Vec2::NEG_X).with_aim(aim);
    let forward = run(walking, on_avenue(), 64).heading.to_quat() * Vec3::NEG_Z;
    assert!(forward.distance(Vec3::NEG_X) < 0.02, "{forward}");
    // At once, whichever way it walks: nobody shoots behind its back.
    for actions in [Actions::USE, Actions::AIM] {
        let using = PlayerInput::new(Vec2::NEG_X, actions).with_aim(aim);
        let forward = tick(using, on_avenue()).heading.to_quat() * Vec3::NEG_Z;
        assert!(forward.distance(Vec3::X) < 1e-3, "{forward}");
    }
}

#[test]
fn players_walk_down_ramps_and_steps_without_falling() {
    let (foot, top) = city::steep_ramp();
    let mut state = on_ramp(top - Vec3::X * 0.5);
    let walk = PlayerInput::from_direction(Vec2::NEG_X);
    while state.position.x > foot.x {
        state = tick(walk, state);
        assert!(state.is_grounded(), "{state:?}");
        assert_eq!(state.position.y, town_square().ground(state.position.0));
    }
}

#[test]
fn eyes_are_inside_the_body() {
    for stance in [Stance::Standing, Stance::Crouching, Stance::Sliding] {
        let eye = eye_position(Vec3::ZERO, stance);
        assert!(eye.y > 0.0 && eye.y < body_height(stance));
    }
}
