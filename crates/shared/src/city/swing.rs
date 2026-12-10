//! A swing: a seat hanging on two chains from a bar, which bodies walking into it push. It is the
//! clients' to move (nothing of the rules depends on it): each one swings it the same way from
//! the bodies it sees.

use bevy::math::Vec3;

/// The longest chain a swing hangs on, in meters.
pub const MAX_CHAIN: f32 = 10.0;

/// A swing, in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swing {
    /// Where its chains hang from: the middle of the bar, above the seat.
    pub pivot: Vec3,
    /// Which way its bar runs: along its local `x`, turned by `yaw`; it swings along local `z`.
    pub yaw: f32,
    /// How far below the bar the seat hangs, in meters.
    pub length: f32,
    /// The seat's size: across, thick and deep.
    pub seat: Vec3,
}
