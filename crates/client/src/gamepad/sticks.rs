//! The two sticks, with the player's dead zone. Bevy has already filtered each axis by its own
//! small default (see `GamepadSettings`): this one is round, and the one the settings change.

use bevy::prelude::*;

/// How far a stick is tilted (a length of at most 1), ignoring the dead zone around its center:
/// below that tilt, it isn't touched.
pub(super) fn tilt(raw: Vec2, dead_zone: f32) -> Vec2 {
    let length = raw.length();
    if length <= dead_zone {
        return Vec2::ZERO;
    }
    raw / length * ((length - dead_zone) / (1.0 - dead_zone)).min(1.0)
}

/// The tilt of a stick on whichever gamepad pushes it the furthest.
pub(crate) fn stick<'a>(
    gamepads: impl IntoIterator<Item = &'a Gamepad>,
    read: fn(&Gamepad) -> Vec2,
    dead_zone: f32,
) -> Vec2 {
    gamepads
        .into_iter()
        .map(|gamepad| tilt(read(gamepad), dead_zone))
        .max_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sticks_have_a_dead_zone_and_reach_full_tilt() {
        assert_eq!(tilt(Vec2::splat(0.1), 0.2), Vec2::ZERO);
        assert!(tilt(Vec2::X * 0.21, 0.2).x < 0.02);
        assert_eq!(tilt(Vec2::X, 0.2), Vec2::X);
        // Square gates report more than 1 in diagonals.
        assert!((tilt(Vec2::ONE, 0.2).length() - 1.0).abs() < 1e-6);
        // A drifting stick is silenced by a wider dead zone, which still reaches full tilt.
        assert_eq!(tilt(Vec2::X * 0.3, 0.35), Vec2::ZERO);
        assert_eq!(tilt(Vec2::X, 0.35), Vec2::X);
    }
}
