//! The light and the air of the city, one table of values per climate of the map (see
//! [`Climate`]): read by the materials (sun, ambient, lamps, fog), the sky and the screen's colour
//! filter, so the whole look is tuned in one place.

use bevy::prelude::*;
use sukid_shared::city::LampKind;
use sukid_shared::map::{Climate, Map};

pub(crate) struct Atmosphere {
    /// The sky's gradient, from the top down to the horizon.
    pub sky_zenith: Color,
    pub sky_middle: Color,
    pub sky_horizon: Color,
    /// How thick the clouds are, from 0 (none) to 1, and their color.
    pub clouds: f32,
    pub cloud_color: Color,
    /// The haze. Its color matches the bottom of the sky, so the distance melts into it.
    pub fog: Color,
    /// Where the haze starts and where it's thickest, in meters from the camera.
    pub fog_start: f32,
    pub fog_end: f32,
    /// How opaque the haze gets: below 1, the far silhouettes still show through.
    pub fog_max: f32,
    /// Towards the sun, or the moon (not normalized).
    pub sun_direction: Vec3,
    /// What a surface facing the sun receives, added to the ambient light.
    pub sun: LinearRgba,
    /// Whether the sun shows in the sky, as a corona.
    pub sun_corona: bool,
    /// What every surface receives.
    pub ambient: LinearRgba,
    /// The screen's colour filter: the frame plus itself tinted by this color, `alpha` times. It's
    /// what gives the PS2-era picture its washed-out glow.
    pub colour_filter: LinearRgba,
    /// Whether snow falls.
    pub snow: bool,
}

impl Atmosphere {
    pub fn sun_direction(&self) -> Vec3 {
        self.sun_direction.normalize()
    }

    /// The atmosphere of a climate.
    pub fn of(climate: Climate) -> &'static Self {
        match climate {
            Climate::Afternoon => &ATMOSPHERE,
            Climate::WinterNight => &WINTER_NIGHT,
        }
    }

    /// The atmosphere of the map, or the afternoon's without one.
    pub fn of_map(map: Option<&Map>) -> &'static Self {
        Self::of(map.map_or(Climate::default(), |map| map.climate))
    }
}

/// What a surface right under a lamp of this kind receives: the same in every climate.
pub(crate) fn lamp_color(kind: LampKind) -> LinearRgba {
    match kind {
        LampKind::Lantern => LinearRgba::rgb(1.1, 0.62, 0.26),
        LampKind::Sodium => LinearRgba::rgb(1.35, 0.66, 0.2),
        LampKind::Bulb => LinearRgba::rgb(1.15, 0.84, 0.5),
        LampKind::Tube => LinearRgba::rgb(0.78, 0.96, 0.98),
        LampKind::Flame => LinearRgba::rgb(1.45, 0.55, 0.14),
    }
}

/// A hazy late afternoon in a southern town: the town square's.
pub(crate) const ATMOSPHERE: Atmosphere = Atmosphere {
    sky_zenith: Color::srgb(0.24, 0.34, 0.56),
    sky_middle: Color::srgb(0.58, 0.58, 0.64),
    sky_horizon: Color::srgb(0.90, 0.69, 0.51),
    clouds: 0.85,
    cloud_color: Color::srgb(1.0, 0.92, 0.84),
    fog: Color::srgb(0.84, 0.66, 0.52),
    fog_start: 35.0,
    fog_end: 420.0,
    fog_max: 0.9,
    // Low in the west: one facade out of two in the light.
    sun_direction: Vec3::new(-1.0, 0.42, 0.3),
    sun: LinearRgba::rgb(0.95, 0.72, 0.48),
    sun_corona: true,
    ambient: LinearRgba::rgb(0.34, 0.33, 0.40),
    colour_filter: LinearRgba::new(1.0, 0.78, 0.58, 0.22),
    snow: false,
};

/// A winter night in the taiga: low snow clouds lit orange from below by the sodium lamps, blue
/// moonlight through them, snow falling into a haze that swallows the distance.
pub(crate) const WINTER_NIGHT: Atmosphere = Atmosphere {
    sky_zenith: Color::srgb(0.03, 0.035, 0.07),
    sky_middle: Color::srgb(0.09, 0.09, 0.14),
    sky_horizon: Color::srgb(0.25, 0.23, 0.27),
    clouds: 0.55,
    cloud_color: Color::srgb(0.32, 0.24, 0.22),
    // A slight fog: snow in the air, lit by the town's lamps from below. It fades the far
    // buildings into the horizon instead of into the dark.
    fog: Color::srgb(0.25, 0.24, 0.3),
    fog_start: 8.0,
    fog_end: 150.0,
    fog_max: 0.9,
    // A moon high in the south-east, behind the clouds.
    sun_direction: Vec3::new(0.45, 0.8, 0.5),
    sun: LinearRgba::rgb(0.14, 0.17, 0.27),
    sun_corona: false,
    ambient: LinearRgba::rgb(0.16, 0.18, 0.28),
    colour_filter: LinearRgba::new(0.74, 0.82, 1.0, 0.24),
    snow: true,
};
