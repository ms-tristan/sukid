//! How a train moves, as the server decides: its middle is a place on the track (see [`rail`]), its
//! speed a pace along it, and its cars stand where that puts them, their front bogies leading
//! through the bends.
//!
//! Until it has an engine, players move it by hand, as they drag a heavy prop: grabbing a car and
//! pulling it with their strength, of which only what goes along the track counts. It is heavy and
//! rolls hard, so a player gets a short train going slowly, and a long one hardly at all alone.
//! Left alone, it slows down, unless it rolls into a station: then it eases onto the middle of the
//! platform, and stops there.
//!
//! An engine set on a car's mount drives its train by itself, as fast as its lever says (see
//! [`driven`]): faster than any hand, so it never eases onto a platform; its driver stops it there, with its
//! lever, or shorter with the brakes (see [`braked`]).
//!
//! A newcomer's train arrives by itself, through the tunnels, to couple to the trains of the
//! players it joins: fast, then braking to meet them gently (see [`arriving`]).

use super::rail::{self, RailPlace, Track};
use crate::city::tunnel::heading;

/// How fast players move a train by hand at most, in meters per second.
pub const PUSH_SPEED: f32 = 1.5;
/// How heavy a car is, in kilograms: a bare shell on its bogies.
pub const CAR_MASS: f32 = 3000.0;
/// How fast a train slows down by itself, in meters per second squared: what a pull must beat to
/// get it going.
const RESISTANCE: f32 = 0.08;
/// How near a platform's middle a train left alone must roll to stop there, in meters.
pub const STOP_REACH: f32 = 3.0;
/// How fast a train eases onto a platform's middle, in meters per second per meter left.
const STOP_EASE: f32 = 1.5;
/// A train this near a platform's middle is there, in meters.
const STOPPED: f32 = 0.005;

/// How fast a newcomer's train arrives, in meters per second...
pub const ARRIVAL_SPEED: f32 = 12.0;
/// ...how hard it brakes before the trains it couples to, in meters per second squared...
pub const BRAKING: f32 = 1.2;
/// ...and how fast it meets them, in meters per second.
pub const COUPLING_SPEED: f32 = 0.4;

/// How fast an engine drives its train, its lever at slow and at full, in meters per second...
pub const SLOW_SPEED: f32 = 3.0;
pub const FULL_SPEED: f32 = 8.0;
/// ...and how hard it pulls, in newtons: a car alone gets going at 0.6 m/s², four at a quarter of
/// that. A train slows down with its brakes, at [`BRAKING`], however long.
const ENGINE_FORCE: f32 = 0.6 * CAR_MASS;
/// How hard a train brakes with its brakes on, in meters per second squared: from full ahead, it stands
/// some twelve meters further, its wheels locked.
pub const HARD_BRAKING: f32 = 2.6;

/// How fast a train arriving to couple goes `left` meters short of the trains it couples to: at
/// full speed, then braking in time to meet them at [`COUPLING_SPEED`].
pub fn arriving(left: f32) -> f32 {
    (2.0 * BRAKING * left.max(0.0))
        .sqrt()
        .clamp(COUPLING_SPEED, ARRIVAL_SPEED)
}

/// Where a train is on the track and how fast it goes along it, in meters per second (positive
/// towards its front).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    pub middle: RailPlace,
    pub speed: f32,
}

/// A train of `cars` cars `dt` seconds later, pulled along the track by `force` newtons (towards its
/// front if positive): what its players' pulls put along it.
///
/// Pulled harder than it resists, it speeds up, up to [`PUSH_SPEED`]; the more cars, the slower.
/// Left alone, it slows down, or, still rolling within [`STOP_REACH`] of one of `stops` (the
/// platforms' middles), it eases onto it and stops there. It never runs off the track.
pub fn advanced(
    rails: &Track,
    stops: &[RailPlace],
    cars: u8,
    run: Run,
    force: f32,
    dt: f32,
) -> Run {
    let here = rail::point(rails, run.middle);
    let stop = (force == 0.0 && run.speed != 0.0)
        .then(|| {
            stops
                .iter()
                .map(|&stop| (stop, rail::point(rails, stop)))
                .filter(|(_, at)| at.distance(here) < STOP_REACH)
                .min_by(|(_, a), (_, b)| a.distance(here).total_cmp(&b.distance(here)))
        })
        .flatten();
    let speed = match stop {
        Some((stop, at)) => {
            let ahead = heading(rails[run.middle.stretch].yaw_at(run.middle.along));
            let left = (at - here).dot(ahead);
            if left.abs() < STOPPED {
                return Run {
                    middle: stop,
                    speed: 0.0,
                };
            }
            (left * STOP_EASE).clamp(-PUSH_SPEED, PUSH_SPEED)
        }
        None => {
            let pulled = run.speed + force / (f32::from(cars) * CAR_MASS) * dt;
            approach(pulled, 0.0, RESISTANCE * dt).clamp(-PUSH_SPEED, PUSH_SPEED)
        }
    };
    rolled(rails, cars, run.middle, speed, dt)
}

/// A train of `cars` cars `dt` seconds later, driven by `engines` engines whose levers ask for
/// `speed` between them (the average of theirs): pulled towards it, the harder the more engines and
/// the fewer cars, or braked down to it. It never runs off the track.
pub fn driven(rails: &Track, cars: u8, engines: u8, run: Run, speed: f32, dt: f32) -> Run {
    let faster = run.speed * speed >= 0.0 && speed.abs() > run.speed.abs();
    let rate = if faster {
        ENGINE_FORCE * f32::from(engines) / (f32::from(cars) * CAR_MASS)
    } else {
        BRAKING
    };
    rolled(
        rails,
        cars,
        run.middle,
        approach(run.speed, speed, rate * dt),
        dt,
    )
}

/// A train of `cars` cars `dt` seconds later, its brakes on: they stop it, and hold it against any engine
/// and any hand.
pub fn braked(rails: &Track, cars: u8, run: Run, dt: f32) -> Run {
    let speed = approach(run.speed, 0.0, HARD_BRAKING * dt);
    rolled(rails, cars, run.middle, speed, dt)
}

/// A train of `cars` cars from `middle` at `speed` for `dt` seconds: stopped where the track ends.
fn rolled(rails: &Track, cars: u8, middle: RailPlace, speed: f32, dt: f32) -> Run {
    match rail::rolled(rails, middle, cars, speed * dt) {
        Some(middle) => Run { middle, speed },
        None => Run { middle, speed: 0.0 },
    }
}

/// `value` moved towards `target` by at most `step`.
fn approach(value: f32, target: f32, step: f32) -> f32 {
    value + (target - value).clamp(-step, step)
}
