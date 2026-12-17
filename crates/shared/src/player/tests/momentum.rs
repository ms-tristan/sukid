//! What a player carries on with off a train: kept in the air, worn down on the ground, lost
//! against what it runs into, which is what it struck.

use super::*;
use crate::life::{LETHAL_SMASH_SPEED, smash_damage};
use crate::protocol::Momentum;
use crate::train::motion::FULL_SPEED;

fn carrying(position: Vec3, velocity: Vec2) -> PlayerState {
    PlayerState {
        position: Position(position),
        momentum: Momentum {
            velocity,
            struck: 0.0,
        },
        ..default()
    }
}

#[test]
fn off_a_train_at_full_speed_a_player_slides_a_few_meters_and_stops() {
    let slid = run(
        PlayerInput::default(),
        carrying(START, Vec2::X * FULL_SPEED),
        128,
    );
    let distance = slid.position.distance(START);
    let expected = FULL_SPEED * FULL_SPEED / (2.0 * GRIP);
    assert!((distance - expected).abs() < 0.2, "{distance}");
    assert_eq!(slid.momentum, Momentum::default());
    // Its own steps add to it.
    let walked = run(
        PlayerInput::new(Vec2::Y, Actions::NONE),
        carrying(START, Vec2::X * FULL_SPEED),
        32,
    );
    assert!(walked.position.z > START.z + 2.0, "{walked:?}");
}

#[test]
fn in_the_air_nothing_wears_it_down() {
    let high = carrying(START + Vec3::Y * 20.0, Vec2::X * 5.0);
    let falling = run(PlayerInput::default(), high, 16);
    assert!(!falling.is_grounded());
    assert_eq!(falling.momentum.velocity, Vec2::X * 5.0);
    assert!((falling.position.x - START.x - 5.0 * 16.0 * DT).abs() < 1e-3);
}

#[test]
fn a_wall_stops_what_goes_into_it_at_once_and_that_hurts() {
    let wall = [TestCrate::new(0.9, 0.0)];
    let mut state = carrying(START, Vec2::new(FULL_SPEED, 3.0));
    let mut struck = Vec::new();
    for _ in 0..32 {
        state = run_among(&wall, PlayerInput::default(), state, 1);
        struck.push(state.momentum.struck);
    }
    // All of it into the crate, at once; along its face, it goes on.
    let hits: Vec<_> = struck.iter().filter(|&&s| s > 0.0).collect();
    assert_eq!(hits.len(), 1, "{struck:?}");
    assert!(*hits[0] > LETHAL_SMASH_SPEED, "{struck:?}");
    assert_eq!(state.momentum.velocity.x, 0.0);
    assert!(state.position.z > START.z + 0.2, "{state:?}");
    // Head on at full speed, it kills; at a hand's pace, it doesn't hurt.
    assert!(smash_damage(*hits[0]) >= MAX_HEALTH);
    assert_eq!(smash_damage(1.5), 0.0);
}
