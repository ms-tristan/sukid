//! The samovar: a station's, of brass, as heavy as a player can drag. While it stands upright it
//! simmers, and whoever stays by it gets its health back, slowly: a train with one is a home. It
//! is a prop like another ([`crate::props::PropKind::Samovar`]), saved with the car it is in.

use bevy::math::{Quat, Vec3};

/// How near it warms, in meters.
pub const WARMTH: f32 = 3.0;
/// How much health it gives back a second.
pub const COMFORT: f32 = 2.0;

/// Whether a samovar turned by `orientation` still stands: spilt, it does nothing.
pub fn is_upright(orientation: Quat) -> bool {
    (orientation * Vec3::Y).y > 0.9
}
