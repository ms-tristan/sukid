//! The sky: the time of day and the weather.
//!
//! The server owns both (see its `sky.rs`) and tells clients with a [`Sky`] when they join, when
//! the weather changes and now and then after, to keep their clocks together. Between two
//! messages each client lets the time run by itself ([`Sky::advance`]): the time of day moves
//! slowly enough that nobody can tell, and it costs no bandwidth.

use serde::{Deserialize, Serialize};

/// How long a day lasts by default, from one noon to the next, in seconds.
pub const DEFAULT_DAY_SECONDS: f32 = 1200.0;

/// When a server starts, as a fraction of the day: late afternoon, the light the city was tuned for.
pub const START_TIME: f32 = 0.70;

/// What the sky is doing.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Weather {
    #[default]
    Clear,
    Overcast,
    Rain,
    /// A thick fog: the view shrinks to a few dozen meters.
    Fog,
    /// Snow falls and, unless the map says otherwise, settles on the ground.
    Snow,
}

/// The sky a map starts with, and whether it stays that way: a map can be set at night, or under
/// the rain for good.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct MapSky {
    /// The time of day when the server starts, as in [`Sky::time`].
    pub time: f32,
    pub weather: Weather,
    /// Time stops and the weather stays: the sky never changes from what the map says.
    pub frozen: bool,
    /// The ground is covered with snow for good, whatever the weather: a map made for the snow. Without
    /// it, the snow that falls melts away when the weather changes.
    #[serde(default)]
    pub permanent_snow: bool,
}

impl MapSky {
    /// Whether the map's sky can be played: a time within the day.
    pub fn is_sound(&self) -> bool {
        (0.0..1.0).contains(&self.time)
    }
}

impl Default for MapSky {
    fn default() -> Self {
        Self {
            time: START_TIME,
            weather: Weather::Clear,
            frozen: false,
            permanent_snow: false,
        }
    }
}

/// The time of day and the weather, as the server says.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Sky {
    /// How far into the day it is: 0 is midnight, 0.25 dawn, 0.5 noon, 0.75 dusk.
    pub time: f32,
    /// How long a whole day lasts, in seconds.
    pub day_seconds: f32,
    pub weather: Weather,
    /// The time doesn't pass (see [`MapSky::frozen`]).
    pub frozen: bool,
    /// The snow on the ground never melts (see [`MapSky::permanent_snow`]).
    pub permanent_snow: bool,
}

impl Sky {
    /// The sky a server starts with for a map, a day lasting `day_seconds`.
    pub fn starting(map: MapSky, day_seconds: f32) -> Self {
        Self {
            time: map.time,
            day_seconds,
            weather: map.weather,
            frozen: map.frozen,
            permanent_snow: map.permanent_snow,
        }
    }

    /// Lets `seconds` go by.
    pub fn advance(&mut self, seconds: f32) {
        if self.frozen {
            return;
        }
        // A server could say anything: a day shorter than a second would only flicker.
        let time = self.time + seconds / self.day_seconds.max(1.0);
        self.time = if time.is_finite() {
            time.rem_euclid(1.0)
        } else {
            START_TIME
        };
    }
}

impl Default for Sky {
    fn default() -> Self {
        Self::starting(MapSky::default(), DEFAULT_DAY_SECONDS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_day_wraps_around() {
        let mut sky = Sky {
            time: 0.9,
            day_seconds: 100.0,
            weather: Weather::Clear,
            frozen: false,
            permanent_snow: false,
        };
        sky.advance(20.0);
        assert!((sky.time - 0.1).abs() < 1e-5, "{}", sky.time);
    }

    #[test]
    fn a_frozen_sky_stays_put() {
        let mut sky = Sky::starting(
            MapSky {
                time: 0.0,
                weather: Weather::Rain,
                frozen: true,
                permanent_snow: false,
            },
            60.0,
        );
        sky.advance(1_000.0);
        assert_eq!(sky.time, 0.0);
        assert!(
            !MapSky {
                time: 1.0,
                ..MapSky::default()
            }
            .is_sound()
        );
        assert!(
            !MapSky {
                time: f32::NAN,
                ..MapSky::default()
            }
            .is_sound()
        );
    }

    #[test]
    fn nonsense_never_breaks_the_clock() {
        let mut sky = Sky {
            time: 0.5,
            day_seconds: 0.0,
            weather: Weather::Rain,
            frozen: false,
            permanent_snow: false,
        };
        sky.advance(0.5);
        assert!((0.0..1.0).contains(&sky.time));
        sky.day_seconds = f32::NAN;
        sky.advance(f32::INFINITY);
        assert!((0.0..1.0).contains(&sky.time));
    }
}
