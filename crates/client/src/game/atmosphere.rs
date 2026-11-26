//! The light and the air of the city: a hazy late afternoon. One table of values, read by the
//! materials (sun, ambient, lamps, fog), the sky and the screen's colour filter, so the whole
//! look is tuned in one place.

use bevy::prelude::*;

pub(crate) struct Atmosphere {
    /// The sky's gradient, from the top down to the horizon.
    pub sky_zenith: Color,
    pub sky_middle: Color,
    pub sky_horizon: Color,
    /// The haze. Its color matches the bottom of the sky, so the distance melts into it.
    pub fog: Color,
    /// Where the haze starts and where it's thickest, in meters from the camera.
    pub fog_start: f32,
    pub fog_end: f32,
    /// How opaque the haze gets: below 1, the far silhouettes still show through.
    pub fog_max: f32,
    /// Towards the sun (not normalized).
    pub sun_direction: Vec3,
    /// What a surface facing the sun receives, added to the ambient light.
    pub sun: LinearRgba,
    /// What every surface receives.
    pub ambient: LinearRgba,
    /// What a surface right under a lamp receives.
    pub lamp: LinearRgba,
    /// The screen's colour filter: the frame plus itself tinted by this color, `alpha` times. It's
    /// what gives the PS2-era picture its warm, washed-out glow.
    pub colour_filter: LinearRgba,
}

impl Atmosphere {
    pub fn sun_direction(&self) -> Vec3 {
        self.sun_direction.normalize()
    }
}

pub(crate) const ATMOSPHERE: Atmosphere = Atmosphere {
    sky_zenith: Color::srgb(0.24, 0.34, 0.56),
    sky_middle: Color::srgb(0.58, 0.58, 0.64),
    sky_horizon: Color::srgb(0.90, 0.69, 0.51),
    fog: Color::srgb(0.84, 0.66, 0.52),
    fog_start: 35.0,
    fog_end: 420.0,
    fog_max: 0.9,
    // Low in the west: one facade out of two in the light.
    sun_direction: Vec3::new(-1.0, 0.42, 0.3),
    sun: LinearRgba::rgb(0.95, 0.72, 0.48),
    ambient: LinearRgba::rgb(0.34, 0.33, 0.40),
    lamp: LinearRgba::rgb(1.1, 0.62, 0.26),
    colour_filter: LinearRgba::new(1.0, 0.78, 0.58, 0.22),
};
