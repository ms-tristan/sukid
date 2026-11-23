//! The play area: a flat, square floor at `y = 0`, centered on the origin.

use crate::player;
use bevy::math::Vec3;

/// Half the side length of the arena, in meters.
pub const HALF_EXTENT: f32 = 25.0;

/// Keeps a player inside the arena: between its walls, and on or above its floor.
pub fn clamp(position: Vec3) -> Vec3 {
    let limit = HALF_EXTENT - player::RADIUS;
    Vec3::new(
        position.x.clamp(-limit, limit),
        position.y.max(0.0),
        position.z.clamp(-limit, limit),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn players_stay_between_the_walls_and_above_the_floor() {
        let limit = HALF_EXTENT - player::RADIUS;
        assert_eq!(
            clamp(Vec3::new(100.0, -1.0, -100.0)),
            Vec3::new(limit, 0.0, -limit)
        );
        assert_eq!(clamp(Vec3::new(1.0, 2.0, 3.0)), Vec3::new(1.0, 2.0, 3.0));
    }
}
