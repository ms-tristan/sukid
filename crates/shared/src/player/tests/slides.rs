//! Slides: from a run or down a steep ramp, until friction, a jump, a wall or letting crouch go
//! ends them.

use super::*;
use crate::aim::Aim;
use crate::city;

/// Runs `input` until the player stops sliding, at most `max_ticks`. Returns the state then.
fn slide_out(input: PlayerInput, mut state: PlayerState, max_ticks: usize) -> PlayerState {
    for _ in 0..max_ticks {
        if state.stance != Stance::Sliding {
            return state;
        }
        state = tick(input, state);
    }
    panic!("still sliding after {max_ticks} ticks: {state:?}");
}

/// Along the avenue, which is long: a slide across it would end in a house.
const NORTH: Vec2 = Vec2::NEG_Y;

#[test]
fn running_players_who_crouch_slide_on() {
    let running = run(PlayerInput::new(NORTH, Actions::RUN), on_avenue(), 32);
    // With a gamepad, crouching ends the run at once: the slide goes on with the speed.
    let crouch = PlayerInput::new(NORTH, Actions::CROUCH);
    let sliding = tick(crouch, running);
    assert_eq!(sliding.stance, Stance::Sliding);
    assert!(sliding.horizontal_velocity.length() > RUN_SPEED);
    let stopped = slide_out(crouch, sliding, 64 * 3);
    // Further than crouching for as long, slowing down all the way.
    let distance = running.position.z - stopped.position.z;
    assert!(distance > 7.0, "slid {distance} m");
    assert_eq!(stopped.stance, Stance::Crouching);
    assert!(stopped.is_grounded());
    // Crouching on: no second slide.
    assert_eq!(tick(crouch, stopped).stance, Stance::Crouching);
    // Letting the button go ends the slide at once: the player runs on.
    let run_on = PlayerInput::new(NORTH, Actions::RUN);
    let released = tick(run_on, run(crouch, sliding, 8));
    assert_eq!(released.stance, Stance::Standing);
    assert!((released.horizontal_velocity.length() - RUN_SPEED).abs() < 1e-3);
}

#[test]
fn walking_or_standing_players_who_crouch_only_crouch() {
    let crouch = PlayerInput::new(NORTH, Actions::CROUCH);
    let walking = run(PlayerInput::from_direction(NORTH), on_avenue(), 32);
    assert_eq!(tick(crouch, walking).stance, Stance::Crouching);
    assert_eq!(tick(crouch, on_avenue()).stance, Stance::Crouching);
}

#[test]
fn jumping_ends_a_slide_and_walls_stop_it() {
    let running = run(PlayerInput::new(NORTH, Actions::RUN), on_avenue(), 32);
    let sliding = tick(PlayerInput::new(NORTH, Actions::CROUCH), running);
    let jumped = tick(PlayerInput::new(NORTH, Actions::JUMP), sliding);
    assert!(!jumped.is_grounded());
    assert_eq!(jumped.stance, Stance::Standing);

    // A crate a meter in front of the slide.
    let ahead = START.z - running.position.z + 1.0 + RADIUS + 0.5;
    let crates = [TestCrate::new(0.0, -ahead)];
    let crouch = PlayerInput::new(NORTH, Actions::CROUCH);
    let stopped = run_among(&crates, crouch, sliding, 32);
    assert_eq!(stopped.stance, Stance::Crouching);
    let face = crates[0].position.z + 0.5;
    assert!(stopped.position.z > face + RADIUS - 0.02, "{stopped:?}");
}

#[test]
fn sliding_players_face_the_slide_unless_they_aim_behind_it() {
    let running = run(PlayerInput::new(NORTH, Actions::RUN), on_avenue(), 64);
    let facing = |state: PlayerState| state.heading.to_quat() * Vec3::NEG_Z;
    let slide = |aim: Vec3| {
        let input = PlayerInput::new(NORTH, Actions::CROUCH | Actions::AIM)
            .with_aim(Aim::from_direction(aim));
        run(input, running, 8)
    };
    // Aiming to the side: the arm aims, the body slides on, feet first.
    let sideways = slide(Vec3::new(1.0, 0.0, -0.2));
    assert_eq!(sideways.stance, Stance::Sliding);
    assert!(
        facing(sideways).distance(Vec3::NEG_Z) < 0.02,
        "{sideways:?}"
    );
    // Aiming back: the body turns round.
    let back = slide(Vec3::new(0.2, 0.0, 1.0));
    assert!(facing(back).z > 0.9, "{back:?}");
}

#[test]
fn sliding_players_are_lowest() {
    assert!(body_height(Stance::Sliding) < body_height(Stance::Crouching));
    assert!(body_height(Stance::Sliding) > 2.0 * RADIUS);
}

#[test]
fn crouching_slides_down_the_steep_ramp_but_not_the_gentle_one() {
    let crouch = PlayerInput::new(Vec2::ZERO, Actions::CROUCH);
    let (foot, top) = city::steep_ramp();
    let start = on_ramp(top - Vec3::X * 0.5);
    let sliding = run(crouch, start, 16);
    assert_eq!(sliding.stance, Stance::Sliding);
    assert!(sliding.position.x < start.position.x - 0.1, "{sliding:?}");
    // Down to the bottom, faster and faster, and on over the floor.
    let stopped = slide_out(crouch, sliding, 64 * 10);
    assert!(stopped.position.x < foot.x - 1.0, "{stopped:?}");

    let (_, top) = city::gentle_ramp();
    let start = on_ramp(top - Vec3::X * 0.5);
    assert_eq!(tick(crouch, start).stance, Stance::Crouching);
}
