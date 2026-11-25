//! Player rules, shared by the server (authoritative simulation) and the clients (prediction).
//!
//! Prediction only works if the client computes exactly what the server computes from the same
//! inputs, so this module must stay deterministic: fixed timestep, no randomness, no local state.

use crate::arena;
use crate::protocol::{Actions, Heading, PlayerInput, Position, Stance, VerticalVelocity};
use bevy::prelude::*;
use lightyear::prelude::input::native::ActionState;

/// Ground speed of a walking player, in meters per second.
pub const WALK_SPEED: f32 = 6.0;
/// Ground speed of a running player, in meters per second.
pub const RUN_SPEED: f32 = 10.0;
/// Ground speed of a crouching player, in meters per second.
pub const CROUCH_SPEED: f32 = 3.0;
/// Vertical speed at the start of a jump, in meters per second.
pub const JUMP_SPEED: f32 = 8.0;
/// Downward acceleration, in meters per second squared. With [`JUMP_SPEED`], a jump rises about
/// 1.3 m and lasts about 0.67 s: snappier than real gravity, as usual in games.
pub const GRAVITY: f32 = 24.0;
/// How fast a player turns to face its movement direction, in radians per second.
pub const TURN_SPEED: f32 = 12.0;
/// Radius of a player's body, in meters.
pub const RADIUS: f32 = 0.4;
/// Height of a standing player's body, in meters.
pub const HEIGHT: f32 = 1.8;
/// Height of a crouching player's body, in meters.
pub const CROUCH_HEIGHT: f32 = 1.1;
/// Health points a player spawns with and can never exceed.
pub const MAX_HEALTH: f32 = 100.0;

/// The system set moving players, to order gameplay systems relative to it.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlayerMovementSystems;

/// Moves players according to their inputs, every fixed tick.
pub struct PlayerMovementPlugin;

impl Plugin for PlayerMovementPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(FixedUpdate, move_players.in_set(PlayerMovementSystems));
    }
}

/// The simulated state of a player: every component [`step`] reads and writes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerState {
    pub position: Position,
    pub heading: Heading,
    pub vertical_velocity: VerticalVelocity,
    pub stance: Stance,
}

impl PlayerState {
    /// Whether the player stands on the floor or on top of an obstacle (the arena keeps it from
    /// going lower).
    pub fn is_grounded(&self) -> bool {
        self.position.y <= arena::ground(self.position.0)
    }
}

/// Moves every entity that has an input.
///
/// On the server, that is every player. On a client, it is only its own predicted player, which
/// is also re-simulated here when Lightyear replays ticks during a rollback.
fn move_players(
    time: Res<Time<Fixed>>,
    mut players: Query<(
        &ActionState<PlayerInput>,
        &mut Position,
        &mut Heading,
        &mut VerticalVelocity,
        &mut Stance,
    )>,
) {
    for (input, mut position, mut heading, mut vertical_velocity, mut stance) in &mut players {
        let state = PlayerState {
            position: *position,
            heading: *heading,
            vertical_velocity: *vertical_velocity,
            stance: *stance,
        };
        let next = step(input.0, state, time.delta_secs());
        // Only write actual changes: unchanged components are not re-sent over the network.
        position.set_if_neq(next.position);
        heading.set_if_neq(next.heading);
        vertical_velocity.set_if_neq(next.vertical_velocity);
        stance.set_if_neq(next.stance);
    }
}

/// Advances a player by `dt` seconds.
///
/// - Crouching lasts while the button is held. It slows the player down, and wins over running.
/// - A jump can only start from the floor. Holding the button jumps again on landing.
/// - Players keep control of their horizontal movement in the air.
pub fn step(input: PlayerInput, state: PlayerState, dt: f32) -> PlayerState {
    let actions = input.actions();
    let stance = if actions.contains(Actions::CROUCH) {
        Stance::Crouching
    } else {
        Stance::Standing
    };
    let speed = match stance {
        Stance::Crouching => CROUCH_SPEED,
        Stance::Standing if actions.contains(Actions::RUN) => RUN_SPEED,
        Stance::Standing => WALK_SPEED,
    };

    let jumping = state.is_grounded() && actions.contains(Actions::JUMP);
    let initial_vertical_velocity = if jumping {
        JUMP_SPEED
    } else {
        state.vertical_velocity.0
    };
    // Semi-implicit Euler: update the velocity, then move with the new one.
    let vertical_velocity = initial_vertical_velocity - GRAVITY * dt;
    let direction = input.direction();
    let horizontal = direction * speed * dt;
    let displacement = Vec3::new(horizontal.x, vertical_velocity * dt, horizontal.y);
    let position = Position(arena::clamp(state.position.0 + displacement));

    let heading = if direction == Vec2::ZERO {
        state.heading
    } else {
        state
            .heading
            .rotated_towards(Heading::facing(direction), TURN_SPEED * dt)
    };
    let mut next = PlayerState {
        position,
        heading,
        vertical_velocity: VerticalVelocity(vertical_velocity),
        stance,
    };
    // The floor stops the fall.
    if next.is_grounded() {
        next.vertical_velocity = VerticalVelocity(0.0);
    }
    next
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::TICK_DURATION;

    const DT: f32 = 1.0 / 64.0;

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
            state = step(input, state, DT);
        }
        state
    }

    /// Ground distance covered in one tick.
    fn ground_speed(actions: Actions) -> f32 {
        let input = PlayerInput::new(Vec2::X, actions);
        let next = step(input, on_avenue(), DT);
        next.position.distance(START) / DT
    }

    #[test]
    fn idle_players_do_not_move() {
        let state = PlayerState {
            position: Position(START + Vec3::new(1.0, 0.0, 2.0)),
            heading: Heading::new(0.5),
            ..default()
        };
        assert_eq!(step(PlayerInput::default(), state, DT), state);
    }

    #[test]
    fn players_move_at_most_at_walk_speed() {
        assert_eq!(TICK_DURATION.as_secs_f32(), DT);
        let input = PlayerInput::from_direction(Vec2::new(1.0, 1.0));
        let next = step(input, on_avenue(), DT);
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
        let crouched = step(
            PlayerInput::new(Vec2::ZERO, Actions::CROUCH),
            on_avenue(),
            DT,
        );
        assert_eq!(crouched.stance, Stance::Crouching);
        let released = step(PlayerInput::default(), crouched, DT);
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
    fn jumps_rise_and_land() {
        let jump = PlayerInput::new(Vec2::ZERO, Actions::JUMP);
        let mut state = step(jump, on_avenue(), DT);
        assert!(!state.is_grounded());
        let mut apex = 0.0_f32;
        let mut ticks = 1;
        while !state.is_grounded() {
            state = step(PlayerInput::default(), state, DT);
            apex = apex.max(state.position.y);
            ticks += 1;
            assert!(ticks < 200, "never landed");
        }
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
    fn players_cannot_jump_in_the_air() {
        let jump = PlayerInput::new(Vec2::ZERO, Actions::JUMP);
        let mut state = step(jump, on_avenue(), DT);
        // Holding jump in the air doesn't push the player up again: it only slows down.
        for _ in 0..10 {
            let next = step(jump, state, DT);
            assert!(next.vertical_velocity.0 < state.vertical_velocity.0);
            state = next;
        }
    }

    #[test]
    fn holding_jump_jumps_again_on_landing() {
        let jump = PlayerInput::new(Vec2::ZERO, Actions::JUMP);
        let mut state = step(jump, on_avenue(), DT);
        let mut landings = 0;
        for _ in 0..200 {
            let next = step(jump, state, DT);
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
}
