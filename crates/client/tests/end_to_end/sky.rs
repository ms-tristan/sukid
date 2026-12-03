//! The time of day and the weather: the server owns them, and tells every client when it joins.

use bevy::prelude::*;
use core::time::Duration;
use sukid_shared::map::Map;
use sukid_shared::sky::{DEFAULT_DAY_SECONDS, MapSky, START_TIME, Weather};

use crate::harness::Harness;

#[test]
fn every_client_is_told_the_sky_when_it_joins() {
    let mut harness = Harness::new();
    let (first, _) = harness.join();
    harness.run_until("the first client to hear the sky", |h| {
        !h.skies(first).is_empty()
    });
    let sky = harness.skies(first)[0];
    assert_eq!(sky.weather, Weather::Clear);
    assert_eq!(sky.day_seconds, DEFAULT_DAY_SECONDS);
    assert!(sky.time >= START_TIME, "{}", sky.time);

    // Someone arriving later hears it too, a little further into the day.
    harness.run_for(Duration::from_millis(500));
    let (second, _) = harness.join();
    harness.run_until("the second client to hear the sky", |h| {
        !h.skies(second).is_empty()
    });
    assert!(harness.skies(second)[0].time > sky.time);
    // Told once each, until the weather changes or the next resync.
    assert_eq!(harness.skies(first).len(), 1);
}

#[test]
fn a_map_sets_the_time_and_the_weather_for_good() {
    let mut map = Map::empty(Vec2::splat(30.0));
    map.sky = MapSky {
        time: 0.02,
        weather: Weather::Snow,
        frozen: true,
        permanent_snow: true,
    };
    let mut harness = Harness::with_map(map);
    let (client, _) = harness.join();
    harness.run_until("the client to hear the sky", |h| {
        !h.skies(client).is_empty()
    });
    let sky = harness.skies(client)[0];
    assert_eq!((sky.weather, sky.frozen), (Weather::Snow, true));
    // And the snow on its ground never melts.
    assert!(sky.permanent_snow);
    // Time doesn't pass on a map that keeps its night.
    assert_eq!(sky.time, 0.02);
}
