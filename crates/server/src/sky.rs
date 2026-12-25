//! The time of day and the weather: the server keeps the clock and decides when it rains.
//!
//! Clients are told ([`Sky`]) when they join, when the weather changes and every
//! [`RESYNC_SECONDS`], and run the clock by themselves in between (see `sukid_shared::sky`).

use crate::settings::ServerSettings;
use bevy::prelude::*;
use lightyear::prelude::server::ClientOf;
use lightyear::prelude::{Connected, MessageSender};
use sukid_shared::explosions::EventChannel;
use sukid_shared::map::Map;
use sukid_shared::sky::{Sky, Weather};

/// How often every client hears the time again, in seconds: clocks drift apart slowly, and a
/// message can't be lost (the channel is reliable), so this only mends a client that was paused.
const RESYNC_SECONDS: f32 = 15.0;
/// A weather lasts between these many seconds.
const WEATHER_SECONDS: core::ops::Range<f32> = 90.0..240.0;

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<Clock>();
    app.add_systems(FixedUpdate, run_clock);
}

#[derive(Resource)]
pub(crate) struct Clock {
    pub(crate) sky: Sky,
    /// Until the weather changes, in seconds.
    weather_left: f32,
    /// Until clients are told the time again, in seconds.
    resync_left: f32,
}

impl Clock {
    /// Changes the sky, which clients are told at once.
    pub(crate) fn change(&mut self, change: impl FnOnce(&mut Sky)) {
        change(&mut self.sky);
        self.resync_left = 0.0;
    }
}

impl FromWorld for Clock {
    fn from_world(world: &mut World) -> Self {
        let day_seconds = world.resource::<ServerSettings>().day_seconds;
        let sky = world.resource::<Map>().sky;
        Self {
            sky: Sky::starting(sky, day_seconds),
            weather_left: weather_duration(rand::random()),
            resync_left: RESYNC_SECONDS,
        }
    }
}

/// Marks a client that knows the sky.
#[derive(Component)]
struct KnowsSky;

/// How long a weather lasts, given a `roll` between 0 and 1.
fn weather_duration(roll: f32) -> f32 {
    WEATHER_SECONDS.start + (WEATHER_SECONDS.end - WEATHER_SECONDS.start) * roll.clamp(0.0, 1.0)
}

/// What the weather becomes after `weather`, given a `roll` between 0 and 1: it never goes from
/// clear to rain, or the other way, without clouding over first, and fog and snow only come from clouds.
fn next_weather(weather: Weather, roll: f32) -> Weather {
    match weather {
        Weather::Clear | Weather::Rain | Weather::Snow => Weather::Overcast,
        // The fog lifts, it doesn't turn to rain.
        Weather::Fog => Weather::Clear,
        Weather::Overcast if roll < 0.3 => Weather::Clear,
        Weather::Overcast if roll < 0.55 => Weather::Rain,
        Weather::Overcast if roll < 0.75 => Weather::Fog,
        Weather::Overcast => Weather::Snow,
    }
}

fn run_clock(
    time: Res<Time>,
    mut clock: ResMut<Clock>,
    mut senders: Query<
        (Entity, &mut MessageSender<Sky>, Has<KnowsSky>),
        (With<ClientOf>, With<Connected>),
    >,
    mut commands: Commands,
) {
    let seconds = time.delta_secs();
    clock.sky.advance(seconds);
    clock.resync_left -= seconds;
    let mut tell_everyone = false;
    // A map can keep its weather for good.
    if !clock.sky.frozen {
        clock.weather_left -= seconds;
    }
    if clock.weather_left <= 0.0 {
        clock.sky.weather = next_weather(clock.sky.weather, rand::random());
        clock.weather_left = weather_duration(rand::random());
        tell_everyone = true;
    }
    if clock.resync_left <= 0.0 {
        clock.resync_left = RESYNC_SECONDS;
        tell_everyone = true;
    }
    for (client, mut sender, knows) in &mut senders {
        if tell_everyone || !knows {
            sender.send::<EventChannel>(clock.sky);
            commands.entity(client).insert(KnowsSky);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_never_goes_from_clear_to_rain_at_once() {
        for roll in [0.0, 0.3, 0.5, 0.99] {
            assert_eq!(next_weather(Weather::Clear, roll), Weather::Overcast);
            assert_eq!(next_weather(Weather::Rain, roll), Weather::Overcast);
        }
        assert_eq!(next_weather(Weather::Overcast, 0.1), Weather::Clear);
        assert_eq!(next_weather(Weather::Overcast, 0.4), Weather::Rain);
        assert_eq!(next_weather(Weather::Overcast, 0.7), Weather::Fog);
        assert_eq!(next_weather(Weather::Overcast, 0.9), Weather::Snow);
        assert_eq!(next_weather(Weather::Snow, 0.9), Weather::Overcast);
        assert_eq!(next_weather(Weather::Fog, 0.9), Weather::Clear);
    }

    #[test]
    fn weathers_last_as_long_as_promised() {
        assert_eq!(weather_duration(0.0), WEATHER_SECONDS.start);
        assert_eq!(weather_duration(1.0), WEATHER_SECONDS.end);
    }
}
