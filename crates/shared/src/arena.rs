//! The play area: a flat, square floor centered on the origin.

use crate::player;
use bevy::math::Vec3;

/// Half the side length of the arena, in meters.
pub const HALF_EXTENT: f32 = 25.0;

/// Keeps a player standing on the arena floor.
pub fn clamp(position: Vec3) -> Vec3 {
    let limit = HALF_EXTENT - player::RADIUS;
    Vec3::new(
        position.x.clamp(-limit, limit),
        0.0,
        position.z.clamp(-limit, limit),
    )
}
