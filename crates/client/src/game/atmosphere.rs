//! The light and the air of the city, through the day. One table of values per moment of the day
//! ([`KEYS`]), mixed with the weather, read by the materials (sun, ambient, lamps, fog) and the
//! sky, so the light in the open is tuned in one place. What each zone makes of it, and the light
//! and the air underground, are its mood's (see `print`).
//!
//! The city was tuned for a hazy late afternoon: [`ATMOSPHERE`] is that moment.

use crate::AppState;
use bevy::color::Mix;
use bevy::prelude::*;
use core::f32::consts::PI;
use lightyear::prelude::MessageReceiver;
use lightyear::prelude::client::Client;
use sukid_shared::arena::Arena;
use sukid_shared::city::LampKind;
use sukid_shared::map::Map;
use sukid_shared::sky::{MapSky, Sky, Weather};

/// How often the atmosphere is recomputed, in seconds: the day is slow enough for it not to show,
/// and everything that reads the atmosphere is sent to the GPU again each time.
const REFRESH_SECONDS: f32 = 0.1;
/// How far one sees where the fog round a town is thickest, in meters.
const FOG_SIGHT: f32 = 6.0;
/// The darkest that fog gets: at night, the snow under it lights it, or it would only be the dark.
const FOG_PALE: LinearRgba = LinearRgba::rgb(0.075, 0.09, 0.145);
/// How long the weather takes to change, in seconds.
const WEATHER_BLEND_SECONDS: f32 = 10.0;

#[derive(Resource, Clone, Copy, Debug, PartialEq)]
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
    /// Towards the light of the sky: the sun, and the moon at night (not normalized).
    pub sun_direction: Vec3,
    /// What a surface facing the sun receives, added to the ambient light.
    pub sun: LinearRgba,
    /// What every surface receives.
    pub ambient: LinearRgba,
    /// What a surface right under a lamp receives.
    pub lamp: LinearRgba,
    /// The color of the clouds.
    pub cloud_tint: Color,
    /// How much of the sky the clouds cover, from patches (0) to a solid ceiling (1).
    pub cloud_cover: f32,
    /// How much of the ground facing up the snow covers, from bare (0) to white (1).
    pub snow_cover: f32,
    /// How hard it rains, from dry (0) to a downpour (1), which wets the ground.
    pub rain: f32,
}

impl Atmosphere {
    pub fn sun_direction(&self) -> Vec3 {
        self.sun_direction.normalize()
    }

    /// How lit the lamps are, compared to the hazy afternoon: nearly nothing at noon.
    pub fn lamp_gain(&self) -> f32 {
        self.lamp.red / ATMOSPHERE.lamp.red
    }

    fn mix(&self, other: &Self, t: f32) -> Self {
        let lerp = |a: f32, b: f32| a + (b - a) * t;
        Self {
            sky_zenith: self.sky_zenith.mix(&other.sky_zenith, t),
            sky_middle: self.sky_middle.mix(&other.sky_middle, t),
            sky_horizon: self.sky_horizon.mix(&other.sky_horizon, t),
            fog: self.fog.mix(&other.fog, t),
            fog_start: lerp(self.fog_start, other.fog_start),
            fog_end: lerp(self.fog_end, other.fog_end),
            fog_max: lerp(self.fog_max, other.fog_max),
            sun_direction: self.sun_direction.lerp(other.sun_direction, t),
            sun: self.sun.mix(&other.sun, t),
            ambient: self.ambient.mix(&other.ambient, t),
            lamp: self.lamp.mix(&other.lamp, t),
            cloud_tint: self.cloud_tint.mix(&other.cloud_tint, t),
            cloud_cover: lerp(self.cloud_cover, other.cloud_cover),
            snow_cover: lerp(self.snow_cover, other.snow_cover),
            rain: lerp(self.rain, other.rain),
        }
    }

    /// The atmosphere at `time` of the day (see [`Sky::time`]), under clear skies.
    pub fn at(time: f32) -> Self {
        let time = time.rem_euclid(1.0);
        let after = KEYS
            .iter()
            .position(|(at, _)| *at > time)
            .unwrap_or(KEYS.len() - 1);
        let ((from, a), (to, b)) = (KEYS[after.max(1) - 1], KEYS[after]);
        let mut atmosphere = a.mix(&b, ((time - from) / (to - from)).clamp(0.0, 1.0));
        atmosphere.sun_direction = sky_light_direction(time);
        atmosphere
    }

    /// The same, with the weather (see [`Levels`]) on top: less sun, greyer colors, and the distance
    /// gone sooner. `cover` is how white the snow has made the ground, from 0 to 1.
    pub fn weathered(&self, levels: Levels, cover: f32) -> Self {
        let Levels {
            overcast,
            rain,
            fog,
            snow,
        } = levels;
        let grey = |color: Color, grey: f32, dark: f32| -> Color {
            let color = LinearRgba::from(color);
            let luma = color.luminance();
            LinearRgba::rgb(luma, luma, luma)
                .mix(&color, 1.0 - grey)
                .with_luminance(color.luminance() * dark)
                .into()
        };
        // Snow lights the grey sky up from below: a snowy day is bright.
        let dark = (1.0 - 0.25 * overcast) * (1.0 - 0.25 * rain) * (1.0 + 0.3 * snow);
        let sky = |color: Color| {
            grey(
                color,
                (0.7 * overcast + 0.2 * rain + 0.3 * fog + 0.1 * snow).min(1.0),
                dark,
            )
        };
        let sun = (1.0 - 0.75 * overcast - 0.2 * rain) * (1.0 - 0.5 * fog) * (1.0 - 0.2 * snow);
        Self {
            sky_zenith: sky(self.sky_zenith),
            sky_middle: sky(self.sky_middle),
            sky_horizon: sky(self.sky_horizon),
            fog: sky(self.fog),
            fog_start: self.fog_start * (1.0 - 0.8 * fog) * (1.0 - 0.5 * snow),
            fog_end: self.fog_end
                * (1.0 - 0.35 * overcast)
                * (1.0 - 0.4 * rain)
                * (1.0 - 0.88 * fog)
                * (1.0 - 0.75 * snow),
            fog_max: self.fog_max + (0.97 - self.fog_max).max(0.0) * rain.max(fog).max(snow),
            sun: self.sun * sun,
            // The sky's light stays, only a little less than the sun's.
            // The snow on the ground throws light back up.
            ambient: self.ambient * (1.0 - 0.1 * rain) * (1.0 + 0.25 * cover),
            cloud_tint: grey(
                self.cloud_tint,
                0.8 * overcast,
                1.0 - 0.35 * overcast - 0.15 * rain,
            ),
            cloud_cover: self.cloud_cover.max(overcast),
            snow_cover: cover,
            rain,
            ..*self
        }
    }
}

impl Atmosphere {
    /// The same, `thick` (from 0 to 1) in the fog round a town: it closes the view, the sky's too,
    /// well before the end of the town's ground.
    fn in_fog(&self, thick: f32) -> Self {
        let lerp = |a: f32, b: f32| a + (b - a) * thick;
        let fog = LinearRgba::from(self.fog);
        let pale = Color::linear_rgb(
            fog.red.max(FOG_PALE.red),
            fog.green.max(FOG_PALE.green),
            fog.blue.max(FOG_PALE.blue),
        );
        let into_fog = |color: Color| color.mix(&pale, thick);
        Self {
            fog: into_fog(self.fog),
            sky_zenith: into_fog(self.sky_zenith),
            sky_middle: into_fog(self.sky_middle),
            sky_horizon: into_fog(self.sky_horizon),
            cloud_tint: into_fog(self.cloud_tint),
            fog_start: lerp(self.fog_start, 0.0),
            // As much closer with each step, however far one sees from.
            fog_end: self.fog_end * (FOG_SIGHT / self.fog_end).powf(thick),
            fog_max: lerp(self.fog_max, 1.0),
            ..*self
        }
    }
}

/// How far down the camera is, from 0 out in the open to 1 in a tunnel module: the air
/// (see `render`) and the sound (`audio`) follow it, easing through a portal.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct Depth(pub f32);

/// How long [`Depth`] takes to get most of the way to a new value, in seconds.
const DEPTH_EASING: f32 = 0.6;

impl Depth {
    /// How far down `at` is in `arena`, without easing: all the way underground.
    pub fn at(arena: &Arena, at: Vec3) -> Self {
        Self(f32::from(u8::from(arena.is_underground(at))))
    }

    /// `self` after `seconds` easing towards `target`, snapping to it once close.
    fn toward(self, target: f32, seconds: f32) -> Self {
        let next = self.0 + (target - self.0) * (1.0 - (-seconds / DEPTH_EASING).exp());
        Self(if (target - next).abs() < 0.01 {
            target
        } else {
            next
        })
    }
}

/// Whether the camera is down in one of the map's tunnel modules, and the depth easing there.
fn measure_depth(
    time: Res<Time>,
    arena: Option<Res<Arena>>,
    camera: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut depth: ResMut<Depth>,
) {
    let (Some(arena), Some(camera)) = (arena, camera) else {
        return;
    };
    let target = Depth::at(&arena, camera.translation());
    depth.set_if_neq(depth.toward(target.0, time.delta_secs()));
}

/// The color of a lamp of this kind, at the reference moment: what a surface right under it
/// receives. Scaled by [`Atmosphere::lamp_gain`] at other times.
pub(crate) fn lamp_color(kind: LampKind) -> LinearRgba {
    match kind {
        LampKind::Lantern => ATMOSPHERE.lamp,
        LampKind::Sodium => LinearRgba::rgb(0.8, 0.36, 0.1),
        LampKind::Bulb => LinearRgba::rgb(1.15, 0.84, 0.5),
        LampKind::Tube => LinearRgba::rgb(0.78, 0.96, 0.98),
        LampKind::Flame => LinearRgba::rgb(1.45, 0.55, 0.14),
        LampKind::Signal => LinearRgba::rgb(1.7, 0.1, 0.06),
    }
}

/// The reference moment: the hazy late afternoon the lamps' colours were chosen for.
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
    cloud_tint: Color::srgb(1.0, 0.92, 0.84),
    cloud_cover: 0.0,
    snow_cover: 0.0,
    rain: 0.0,
};

impl Default for Atmosphere {
    fn default() -> Self {
        ATMOSPHERE
    }
}

const fn srgb(c: [f32; 3]) -> Color {
    Color::srgb(c[0], c[1], c[2])
}

const fn linear(c: [f32; 3]) -> LinearRgba {
    LinearRgba::rgb(c[0], c[1], c[2])
}

/// A moment of the day: sky (zenith, middle, horizon), haze, sun (or moon), ambient light, lamps,
/// clouds, and how far one sees. The direction of the sun is computed.
const fn key(
    sky: [[f32; 3]; 3],
    fog: [f32; 3],
    fog_end: f32,
    sun: [f32; 3],
    ambient: [f32; 3],
    lamp: [f32; 3],
    clouds: [f32; 3],
) -> Atmosphere {
    Atmosphere {
        sky_zenith: srgb(sky[0]),
        sky_middle: srgb(sky[1]),
        sky_horizon: srgb(sky[2]),
        fog: srgb(fog),
        fog_end,
        sun: linear(sun),
        ambient: linear(ambient),
        lamp: linear(lamp),
        cloud_tint: srgb(clouds),
        ..ATMOSPHERE
    }
}

/// The day, from midnight to midnight. The light of the sky is the moon's from dusk to dawn, so
/// the sun's color is close to it at both ends of the day, where the light changes sides.
const KEYS: [(f32, Atmosphere); 11] = [
    // Midnight.
    (
        0.0,
        key(
            [[0.02, 0.03, 0.09], [0.05, 0.06, 0.14], [0.09, 0.10, 0.20]],
            [0.06, 0.07, 0.15],
            300.0,
            [0.10, 0.14, 0.26],
            [0.10, 0.11, 0.20],
            [1.38, 0.78, 0.33],
            [0.20, 0.24, 0.40],
        ),
    ),
    // Before dawn.
    (
        0.20,
        key(
            [[0.05, 0.06, 0.16], [0.14, 0.13, 0.26], [0.30, 0.22, 0.36]],
            [0.22, 0.17, 0.30],
            330.0,
            [0.10, 0.14, 0.26],
            [0.12, 0.12, 0.22],
            [1.38, 0.78, 0.33],
            [0.35, 0.30, 0.45],
        ),
    ),
    // Dawn.
    (
        0.25,
        key(
            [[0.12, 0.16, 0.36], [0.45, 0.36, 0.48], [0.95, 0.55, 0.34]],
            [0.80, 0.50, 0.38],
            380.0,
            [0.14, 0.13, 0.24],
            [0.20, 0.19, 0.30],
            [1.2, 0.68, 0.28],
            [0.95, 0.65, 0.55],
        ),
    ),
    // Sunrise.
    (
        0.29,
        key(
            [[0.20, 0.28, 0.50], [0.62, 0.50, 0.55], [0.98, 0.60, 0.36]],
            [0.90, 0.58, 0.42],
            420.0,
            [0.90, 0.50, 0.28],
            [0.30, 0.28, 0.36],
            [0.9, 0.5, 0.2],
            [1.0, 0.78, 0.65],
        ),
    ),
    // Morning.
    (
        0.38,
        key(
            [[0.20, 0.38, 0.70], [0.55, 0.68, 0.85], [0.85, 0.82, 0.78]],
            [0.78, 0.78, 0.78],
            480.0,
            [1.0, 0.88, 0.70],
            [0.38, 0.40, 0.50],
            [0.25, 0.14, 0.06],
            [1.0, 0.97, 0.92],
        ),
    ),
    // Noon.
    (
        0.50,
        key(
            [[0.16, 0.36, 0.78], [0.50, 0.70, 0.92], [0.80, 0.88, 0.95]],
            [0.76, 0.84, 0.90],
            520.0,
            [1.15, 1.05, 0.90],
            [0.42, 0.44, 0.54],
            [0.12, 0.07, 0.03],
            [1.0, 1.0, 1.0],
        ),
    ),
    // The reference afternoon.
    (0.70, ATMOSPHERE),
    // The sun going down.
    (
        0.72,
        key(
            [[0.20, 0.26, 0.48], [0.60, 0.45, 0.52], [1.0, 0.52, 0.26]],
            [0.88, 0.50, 0.34],
            400.0,
            [0.75, 0.36, 0.20],
            [0.30, 0.28, 0.36],
            [1.2, 0.68, 0.28],
            [1.0, 0.75, 0.62],
        ),
    ),
    // Sunset.
    (
        0.75,
        key(
            [[0.12, 0.16, 0.38], [0.45, 0.32, 0.46], [0.90, 0.40, 0.24]],
            [0.70, 0.38, 0.30],
            360.0,
            [0.14, 0.13, 0.24],
            [0.20, 0.19, 0.30],
            [1.3, 0.74, 0.31],
            [0.80, 0.50, 0.50],
        ),
    ),
    // Dusk.
    (
        0.82,
        key(
            [[0.04, 0.06, 0.18], [0.12, 0.12, 0.26], [0.28, 0.20, 0.36]],
            [0.18, 0.14, 0.28],
            320.0,
            [0.10, 0.14, 0.26],
            [0.12, 0.12, 0.22],
            [1.38, 0.78, 0.33],
            [0.32, 0.28, 0.45],
        ),
    ),
    // Midnight again.
    (
        1.0,
        key(
            [[0.02, 0.03, 0.09], [0.05, 0.06, 0.14], [0.09, 0.10, 0.20]],
            [0.06, 0.07, 0.15],
            300.0,
            [0.10, 0.14, 0.26],
            [0.10, 0.11, 0.20],
            [1.38, 0.78, 0.33],
            [0.20, 0.24, 0.40],
        ),
    ),
];

/// Towards the sun by day and towards the moon by night, across the sky from east to west, a little
/// to the south. At the reference time it's [`ATMOSPHERE`]'s.
fn sky_light_direction(time: f32) -> Vec3 {
    // Rises at 0.25 and sets at 0.75; the moon does the same, half a day later.
    let angle = ((time - 0.25).rem_euclid(0.5) / 0.5) * PI;
    Vec3::new(angle.cos() * 1.05, angle.sin() * 1.35, 0.3)
}

/// What the weather does to the sky, each from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Levels {
    pub overcast: f32,
    pub rain: f32,
    pub fog: f32,
    pub snow: f32,
}

/// What a weather does to the sky once it has settled.
pub(crate) fn levels(weather: Weather) -> Levels {
    let none = Levels::default();
    match weather {
        Weather::Clear => none,
        Weather::Overcast => Levels {
            overcast: 1.0,
            ..none
        },
        Weather::Rain => Levels {
            overcast: 1.0,
            rain: 1.0,
            ..none
        },
        Weather::Fog => Levels {
            overcast: 0.8,
            fog: 1.0,
            ..none
        },
        Weather::Snow => Levels {
            overcast: 1.0,
            snow: 1.0,
            ..none
        },
    }
}

/// Where the snow on the ground is headed: white under a snowfall, and for good on a map that says
/// so; bare otherwise, once it has melted.
pub(crate) fn snow_cover(weather: Weather, permanent: bool) -> f32 {
    f32::from(permanent || weather == Weather::Snow)
}

/// How long the snow takes to cover the ground, and to melt away, in seconds.
const SETTLE_SECONDS: f32 = 45.0;
const MELT_SECONDS: f32 = 120.0;
/// How long a town's sky takes to replace the map's, or to give way to it, in seconds.
const TOWN_BLEND_SECONDS: f32 = 4.0;

/// The sky as this client sees it: the server's, running on its own between two messages, and the
/// weather easing in and out.
#[derive(Resource, Debug, Default, Clone, Copy)]
pub(crate) struct SkyClock {
    pub sky: Sky,
    /// How clouded the sky is, from 0 to 1, moving towards where the weather wants it.
    pub overcast: f32,
    /// How hard it rains, from 0 to 1.
    pub rain: f32,
    /// How thick the fog is, from 0 to 1.
    pub fog: f32,
    /// How hard it snows, from 0 to 1.
    pub snow: f32,
    /// How white the snow has made the ground, from 0 to 1: slow to settle, slower to melt.
    pub cover: f32,
    /// The sky of the town the camera is in, or was last in (see
    /// [`sukid_shared::relief::Patch::sky`]): its hour and weather instead of the server's there.
    town: Option<MapSky>,
    /// How far that town is turned: its sun and its moon are too, for its light to fall where it was made to.
    turned: f32,
    /// Whether the camera is in that town.
    in_town: bool,
    /// How much of the town's sky is seen, from 0 to 1, easing in and out.
    inside: f32,
    /// How thick the fog round the towns is where the camera is, from 0 to 1.
    thick: f32,
    /// Whether the server has spoken: the first word settles the weather at once, instead of
    /// easing in from clear skies.
    known: bool,
}

impl SkyClock {
    /// Where the weather is headed, and how white the ground is going to be.
    fn target(&self) -> (Levels, f32) {
        let (weather, permanent) = match self.town.filter(|_| self.in_town) {
            Some(town) => (town.weather, town.permanent_snow),
            None => (self.sky.weather, self.sky.permanent_snow),
        };
        (levels(weather), snow_cover(weather, permanent))
    }

    /// How much of the background is a snowy map's (see `audio`): the server's sky's, or the
    /// town's as much as it is seen.
    pub fn winter(&self) -> f32 {
        let winter = |sky_permanent: bool| f32::from(u8::from(sky_permanent));
        let map = winter(self.sky.permanent_snow);
        self.town.map_or(map, |town| {
            map + (winter(town.permanent_snow) - map) * self.inside
        })
    }

    fn levels(&self) -> Levels {
        Levels {
            overcast: self.overcast,
            rain: self.rain,
            fog: self.fog,
            snow: self.snow,
        }
    }

    /// Puts the weather where it is headed, with no easing.
    fn settle(&mut self) {
        let (levels, cover) = self.target();
        (self.overcast, self.rain, self.fog, self.snow) =
            (levels.overcast, levels.rain, levels.fog, levels.snow);
        self.cover = cover;
        self.inside = f32::from(u8::from(self.in_town));
    }

    fn advance(&mut self, seconds: f32) {
        self.sky.advance(seconds);
        let (levels, cover) = self.target();
        let toward = |value: &mut f32, target: f32, step: f32| {
            *value += (target - *value).clamp(-step, step);
        };
        let step = seconds / WEATHER_BLEND_SECONDS;
        toward(&mut self.overcast, levels.overcast, step);
        toward(&mut self.rain, levels.rain, step);
        toward(&mut self.fog, levels.fog, step);
        toward(&mut self.snow, levels.snow, step);
        let slow = if cover > self.cover {
            SETTLE_SECONDS
        } else {
            MELT_SECONDS
        };
        toward(&mut self.cover, cover, seconds / slow);
        let inside = f32::from(u8::from(self.in_town));
        toward(&mut self.inside, inside, seconds / TOWN_BLEND_SECONDS);
    }

    fn atmosphere(&self) -> Atmosphere {
        let map = Atmosphere::at(self.sky.time);
        // shortcut: a town's hour stands still, as Kedrovy's does; run it if one's ever shouldn't.
        let hour = self.town.map_or(map, |town| {
            let mut there = Atmosphere::at(town.time);
            there.sun_direction = Quat::from_rotation_y(self.turned) * there.sun_direction;
            map.mix(&there, self.inside)
        });
        hour.weathered(self.levels(), self.cover).in_fog(self.thick)
    }
}

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<SkyClock>();
    // Each game starts from the server's word, and the menus are in the afternoon, not where the
    // last game left the day.
    app.add_systems(
        OnExit(AppState::InGame),
        |mut clock: ResMut<SkyClock>,
         mut atmosphere: ResMut<Atmosphere>,
         mut depth: ResMut<Depth>| {
            *clock = SkyClock::default();
            *atmosphere = Atmosphere::default();
            *depth = Depth::default();
        },
    );
    app.add_systems(
        Update,
        (receive_sky, enter_towns, run_sky_clock, measure_depth)
            .chain()
            .run_if(in_state(AppState::InGame)),
    );
}

/// Takes the server's word for the time and the weather.
fn receive_sky(
    mut receivers: Query<&mut MessageReceiver<Sky>, With<Client>>,
    mut clock: ResMut<SkyClock>,
) {
    for mut receiver in &mut receivers {
        for sky in receiver.receive() {
            clock.sky = sky;
            if !clock.known {
                clock.known = true;
                clock.settle();
            }
        }
    }
}

/// Whether the camera is in a town with its own sky, and which, and how far in the fog round it.
fn enter_towns(
    map: Option<Res<Map>>,
    arena: Option<Res<Arena>>,
    camera: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut clock: ResMut<SkyClock>,
) {
    let (Some(map), Some(arena), Some(camera)) = (map, arena, camera) else {
        return;
    };
    clock.thick = arena.fog(camera.translation());
    let at = camera.translation().xz();
    let town = map
        .patches
        .iter()
        .find(|patch| patch.covers(at))
        .and_then(|patch| Some((patch.sky?, patch.yaw)));
    clock.in_town = town.is_some();
    // shortcut: entering a town while the last one's sky still fades out swaps it at once; fade
    // from one to the other if two towns ever lie that close.
    if let Some((sky, yaw)) = town {
        clock.town = Some(sky);
        clock.turned = yaw;
    }
}

/// Runs the clock, and updates the atmosphere every [`REFRESH_SECONDS`].
fn run_sky_clock(
    time: Res<Time>,
    mut clock: ResMut<SkyClock>,
    mut atmosphere: ResMut<Atmosphere>,
    mut since: Local<f32>,
) {
    clock.advance(time.delta_secs());
    *since += time.delta_secs();
    if *since >= REFRESH_SECONDS {
        *since = 0.0;
        atmosphere.set_if_neq(clock.atmosphere());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depth_eases_then_settles() {
        let mut depth = Depth(0.0);
        depth = depth.toward(1.0, 1.0 / 60.0);
        assert!(depth.0 > 0.0 && depth.0 < 0.1);
        for _ in 0..600 {
            depth = depth.toward(1.0, 1.0 / 60.0);
        }
        assert_eq!(depth, Depth(1.0));
    }

    #[test]
    fn the_afternoon_is_the_reference() {
        let reference = Atmosphere::at(0.70);
        assert_eq!(reference.sky_horizon, ATMOSPHERE.sky_horizon);
        let dir = reference.sun_direction().dot(ATMOSPHERE.sun_direction());
        assert!(dir > 0.99, "{dir}");
    }

    #[test]
    fn the_light_comes_from_the_moon_at_night() {
        assert!(Atmosphere::at(0.5).sun_direction().y > 0.9);
        assert!(Atmosphere::at(0.0).sun_direction().y > 0.9);
        assert!(Atmosphere::at(0.0).sun.red < 0.2);
        assert!(Atmosphere::at(0.5).sun.red > 1.0);
    }

    #[test]
    fn lamps_are_on_at_night_and_nearly_off_at_noon() {
        assert!(Atmosphere::at(0.0).lamp_gain() > 1.0);
        assert!(Atmosphere::at(0.5).lamp_gain() < 0.2);
    }

    #[test]
    fn the_day_is_continuous() {
        // Nothing jumps from one step to the next, midnight and the sun's setting included.
        let mut last = Atmosphere::at(0.0);
        for step in 1..=2000 {
            let now = Atmosphere::at(step as f32 / 2000.0);
            let jump = (now.sun - last.sun).red.abs() + (now.ambient - last.ambient).red.abs();
            assert!(jump < 0.08, "step {step}: {jump}");
            last = now;
        }
    }

    #[test]
    fn rain_darkens_and_shortens_the_view() {
        let clear = Atmosphere::at(0.5);
        let rainy = clear.weathered(levels(Weather::Rain), 0.0);
        assert!(rainy.sun.red < clear.sun.red * 0.4);
        assert!(rainy.fog_end < clear.fog_end * 0.5);
        assert_eq!(rainy.cloud_cover, 1.0);
        assert_eq!(
            clear.weathered(Levels::default(), 0.0).fog_end,
            clear.fog_end
        );
    }

    #[test]
    fn fog_closes_the_view_without_rain() {
        let clear = Atmosphere::at(0.5);
        let foggy = clear.weathered(levels(Weather::Fog), 0.0);
        assert!(foggy.fog_end < clear.fog_end * 0.1, "{}", foggy.fog_end);
        assert!(foggy.fog_start < clear.fog_start);
        assert!(foggy.fog_end < clear.weathered(levels(Weather::Rain), 0.0).fog_end);
        assert_eq!(levels(Weather::Fog).rain, 0.0, "fog isn't rain");
    }

    #[test]
    fn the_fog_round_a_town_hides_the_end_of_its_ground() {
        use sukid_shared::relief::{FOG, Patch};
        use sukid_shared::terrain::Terrain;
        let town = Patch {
            at: Vec2::ZERO,
            yaw: 0.0,
            terrain: Terrain::flat(10.0, 31, 31).unwrap(),
            sky: None,
        };
        // As it snows over Kedrovy, up to where the fog lets players go.
        let snowy = Atmosphere::at(0.95).weathered(levels(Weather::Snow), 1.0);
        for step in 0..=20 {
            let to_the_end = FOG - step as f32 / 20.0 * FOG / 2.0;
            let seen = snowy.in_fog(town.fog(Vec2::X * (150.0 - to_the_end)));
            assert!(
                seen.fog_end < to_the_end,
                "{} at {to_the_end}",
                seen.fog_end
            );
        }
        let lost = snowy.in_fog(1.0);
        assert!((lost.fog_end - FOG_SIGHT).abs() < 1e-3);
        assert_eq!((lost.fog_start, lost.fog_max), (0.0, 1.0));
        assert_eq!(snowy.in_fog(0.0).fog_end, snowy.fog_end);
    }

    #[test]
    fn weather_eases_in() {
        let mut clock = SkyClock::default();
        clock.sky.weather = Weather::Rain;
        clock.advance(WEATHER_BLEND_SECONDS / 2.0);
        assert!((clock.rain - 0.5).abs() < 1e-4);
        clock.advance(WEATHER_BLEND_SECONDS);
        assert_eq!(clock.rain, 1.0);
    }

    #[test]
    fn snow_shortens_the_view_and_whitens_the_ground() {
        let clear = Atmosphere::at(0.5);
        let snowy = clear.weathered(levels(Weather::Snow), 1.0);
        assert!(snowy.fog_end < clear.fog_end * 0.2, "{}", snowy.fog_end);
        assert_eq!(snowy.snow_cover, 1.0);
        assert_eq!(clear.snow_cover, 0.0);
        // The snow lights the grey sky up: brighter than the rain's.
        let rainy = clear.weathered(levels(Weather::Rain), 0.0);
        assert!(
            snowy.sky_zenith.to_linear().luminance() > rainy.sky_zenith.to_linear().luminance()
        );
    }

    #[test]
    fn snow_settles_slowly_and_melts_away_when_the_weather_changes() {
        let mut clock = SkyClock::default();
        clock.sky.weather = Weather::Snow;
        clock.advance(SETTLE_SECONDS / 2.0);
        assert!((clock.cover - 0.5).abs() < 1e-4, "{}", clock.cover);
        assert_eq!(clock.snow, 1.0);
        clock.advance(SETTLE_SECONDS);
        assert_eq!(clock.cover, 1.0);
        // The snow stops falling at once, the ground melts over a much longer time.
        clock.sky.weather = Weather::Clear;
        clock.advance(WEATHER_BLEND_SECONDS);
        assert_eq!(clock.snow, 0.0);
        assert!(clock.cover > 0.8, "{}", clock.cover);
        clock.advance(MELT_SECONDS);
        assert_eq!(clock.cover, 0.0);
    }

    #[test]
    fn a_towns_sky_eases_in_and_out() {
        let mut clock = SkyClock {
            town: Some(MapSky {
                time: 0.95,
                weather: Weather::Snow,
                frozen: true,
                permanent_snow: true,
            }),
            in_town: true,
            ..default()
        };
        clock.advance(TOWN_BLEND_SECONDS / 2.0);
        assert!((clock.inside - 0.5).abs() < 1e-4, "{}", clock.inside);
        assert_eq!(clock.winter(), 0.5);
        clock.advance(WEATHER_BLEND_SECONDS);
        assert_eq!(
            clock.atmosphere().sun,
            Atmosphere::at(0.95)
                .weathered(clock.levels(), clock.cover)
                .sun
        );
        assert_eq!(clock.snow, 1.0, "it snows there");
        clock.in_town = false;
        clock.advance(WEATHER_BLEND_SECONDS);
        assert_eq!((clock.inside, clock.snow, clock.winter()), (0.0, 0.0, 0.0));
    }

    #[test]
    fn the_snow_of_a_snowy_map_never_melts() {
        let mut clock = SkyClock::default();
        clock.sky.permanent_snow = true;
        clock.sky.weather = Weather::Clear;
        // White from the first word, under clear skies, and for good.
        clock.settle();
        assert_eq!(clock.cover, 1.0);
        clock.advance(MELT_SECONDS * 3.0);
        assert_eq!(clock.cover, 1.0);
        assert_eq!(
            clock.snow, 0.0,
            "no flakes, though: only the ground is white"
        );
    }
}
