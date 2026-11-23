//! Player rules, shared by the server (authoritative simulation) and the clients (prediction).
//!
//! Prediction only works if the client computes exactly what the server computes from the same
//! inputs, so this module must stay deterministic: fixed timestep, no randomness, no local state.

use crate::arena;
use crate::protocol::{Heading, PlayerInput, Position};
use bevy::prelude::*;
use lightyear::prelude::input::native::ActionState;

/// Ground speed of a player, in meters per second.
pub const MOVE_SPEED: f32 = 6.0;
/// How fast a player turns to face its movement direction, in radians per second.
pub const TURN_SPEED: f32 = 12.0;
/// Radius of a player's body, in meters.
pub const RADIUS: f32 = 0.4;
/// Height of a player's body, in meters.
pub const HEIGHT: f32 = 1.8;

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

/// Moves every entity that has an input.
///
/// On the server, that is every player. On a client, it is only its own predicted player, which
/// is also re-simulated here when Lightyear replays ticks during a rollback.
fn move_players(
    time: Res<Time<Fixed>>,
    mut players: Query<(&ActionState<PlayerInput>, &mut Position, &mut Heading)>,
) {
    for (input, mut position, mut heading) in &mut players {
        let (new_position, new_heading) = step(input.0, *position, *heading, time.delta_secs());
        // Only write actual changes: unchanged components are not re-sent over the network.
        position.set_if_neq(new_position);
        heading.set_if_neq(new_heading);
    }
}

/// Advances a player by `dt` seconds.
pub fn step(input: PlayerInput, position: Position, heading: Heading, dt: f32) -> (Position, Heading) {
    let direction = input.direction();
    if direction == Vec2::ZERO {
        return (position, heading);
    }
    let displacement = direction * MOVE_SPEED * dt;
    let position = Position(arena::clamp(position.0 + Vec3::new(displacement.x, 0.0, displacement.y)));
    let heading = heading.rotated_towards(Heading::facing(direction), TURN_SPEED * dt);
    (position, heading)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::TICK_DURATION;

    const DT: f32 = 1.0 / 64.0;

    #[test]
    fn idle_players_do_not_move() {
        let position = Position(Vec3::new(1.0, 0.0, 2.0));
        let heading = Heading::new(0.5);
        assert_eq!(step(PlayerInput::default(), position, heading, DT), (position, heading));
    }

    #[test]
    fn players_move_at_most_at_move_speed() {
        assert_eq!(TICK_DURATION.as_secs_f32(), DT);
        let input = PlayerInput::from_direction(Vec2::new(1.0, 1.0));
        let (position, _) = step(input, Position::default(), Heading::default(), DT);
        assert!(position.length() <= MOVE_SPEED * DT + 1e-6);
        assert!(position.length() > 0.99 * MOVE_SPEED * DT);
    }

    #[test]
    fn players_turn_towards_their_movement() {
        let input = PlayerInput::from_direction(Vec2::X);
        let mut state = (Position::default(), Heading::default());
        for _ in 0..64 {
            state = step(input, state.0, state.1, DT);
        }
        let forward = state.1.to_quat() * Vec3::NEG_Z;
        assert!(forward.distance(Vec3::X) < 0.02, "{forward}");
    }

    #[test]
    fn players_stay_inside_the_arena() {
        let input = PlayerInput::from_direction(Vec2::NEG_Y);
        let mut state = (Position::default(), Heading::default());
        for _ in 0..10_000 {
            state = step(input, state.0, state.1, DT);
        }
        assert_eq!(state.0.z, -(arena::HALF_EXTENT - RADIUS));
    }
}
