//! How a train moves, as the server decides: its middle is a place on the track (see [`rail`]), its
//! speed a pace along it, and its cars stand where that puts them, their front bogies leading
//! through the bends.
//!
//! Until it has a pump (see [`super::pump`]) or an engine, players move it by hand, as they drag a heavy prop: grabbing a car and
//! pulling it with their strength, of which only what goes along the track counts. It is heavy and
//! rolls hard, so a player gets a short train going slowly, and a long one hardly at all alone.
//! Left alone, it slows down, unless it rolls into a station: then it eases onto the middle of the
//! platform, and stops there.
//!
//! An engine set on a car's mount drives its train by itself, as fast as its lever says (see
//! [`driven`]): faster than any hand, so it never eases onto a platform; its driver stops it there, with its
//! lever, or shorter with the brakes (see [`braked`]).

use super::CarKind;
use super::rail::{self, RailPlace, Track};
use crate::city::tunnel::heading;
use serde::{Deserialize, Serialize};

/// How fast players move a train by hand at most, in meters per second.
pub const PUSH_SPEED: f32 = 1.5;
/// How heavy a metro car is, in kilograms: a bare shell on its bogies.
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

/// How hard a train slows down when its lever asks for less, in meters per second squared.
pub const BRAKING: f32 = 2.0;
/// How fast an engine drives its train, its lever at slow and at full, in meters per second...
/// Even slow, it goes faster than one walks, and full, nobody on foot keeps up.
pub const SLOW_SPEED: f32 = 5.0;
pub const FULL_SPEED: f32 = 13.0;
/// ...and how hard it pulls, in newtons: a car alone gets going at 1 m/s², four at a quarter of
/// that. A train slows down with its brakes, at [`BRAKING`], however long.
const ENGINE_FORCE: f32 = CAR_MASS;
/// How fast one pumping alone drives a train, and two, in meters per second: faster than anybody walks, and two
/// faster than anybody runs, slower than any engine at full...
pub const PUMPED: [f32; 2] = [6.5, 9.0];
/// ...how hard each pumps, in newtons: a metro car takes some ten seconds to get going, two pumping it seven...
const PUMP_FORCE: f32 = 2000.0;
/// ...and at most how fast that speeds up a light one, in meters per second squared.
const PUMP_RATE: f32 = 1.5;
/// How fast what is pumped slows down once nobody does, in meters per second squared: its gears turn with it, and a
/// handcar has no brake. Let go of some fifteen meters before a place by who pumps alone, it stops there.
const COASTING: f32 = 1.5;
/// How hard a handcar rolls, pushed by hand, in meters per second squared.
const STIFFNESS: f32 = 0.35;
/// How hard a train brakes with its brakes on, in meters per second squared: from full ahead, it stands
/// some twenty meters further, its wheels locked.
pub const HARD_BRAKING: f32 = 4.0;

/// Where a train is on the track and how fast it goes along it, in meters per second (positive
/// towards its front).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Run {
    pub middle: RailPlace,
    pub speed: f32,
}

/// A train of `cars` `dt` seconds later, pulled along the track by `force` newtons (towards its
/// front if positive): what its players' pulls put along it.
///
/// Pulled harder than it resists, it speeds up, up to [`PUSH_SPEED`]; the more cars, the slower.
/// Left alone, it slows down, or, still rolling within [`STOP_REACH`] of one of `stops` (the
/// platforms' middles), it eases onto it and stops there. It never runs off the track.
pub fn advanced(
    rails: &Track,
    stops: &[RailPlace],
    cars: &[CarKind],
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
            let pulled = run.speed + force / mass(cars) * dt;
            approach(pulled, 0.0, resistance(cars) * dt).clamp(-PUSH_SPEED, PUSH_SPEED)
        }
    };
    rolled(rails, cars, run.middle, speed, dt)
}

/// A train of `cars` `dt` seconds later, driven by `engines` engines whose levers ask for
/// `speed` between them (the average of theirs): pulled towards it, the harder the more engines and
/// the fewer cars, or braked down to it. It never runs off the track.
pub fn driven(rails: &Track, cars: &[CarKind], engines: u8, run: Run, speed: f32, dt: f32) -> Run {
    let faster = run.speed * speed >= 0.0 && speed.abs() > run.speed.abs();
    let rate = if faster {
        ENGINE_FORCE * f32::from(engines) / mass(cars)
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

/// A train of `cars` `dt` seconds later, `hands` players pumping it along: the way it goes, or from a
/// standstill, `way` (towards its front if positive).
pub fn pumped(rails: &Track, cars: &[CarKind], hands: u8, run: Run, way: f32, dt: f32) -> Run {
    let speed = match PUMPED[..usize::from(hands).min(PUMPED.len())].last() {
        Some(speed) => speed.copysign(if run.speed == 0.0 { way } else { run.speed }),
        None => 0.0,
    };
    let rate = if speed.abs() > run.speed.abs() {
        (PUMP_FORCE * f32::from(hands) / mass(cars)).min(PUMP_RATE)
    } else {
        COASTING
    };
    let speed = approach(run.speed, speed, rate * dt);
    rolled(rails, cars, run.middle, speed, dt)
}

/// A train of `cars` `dt` seconds later, its brakes on: they stop it, and hold it against any engine
/// and any hand.
pub fn braked(rails: &Track, cars: &[CarKind], run: Run, dt: f32) -> Run {
    let speed = approach(run.speed, 0.0, HARD_BRAKING * dt);
    rolled(rails, cars, run.middle, speed, dt)
}

/// A train of `cars` from `middle` at `speed` for `dt` seconds: stopped where the track ends.
fn rolled(rails: &Track, cars: &[CarKind], middle: RailPlace, speed: f32, dt: f32) -> Run {
    match rail::rolled(rails, middle, rail::half_length(cars), speed * dt) {
        Some(middle) => Run { middle, speed },
        None => Run { middle, speed: 0.0 },
    }
}

/// How fast a train of `cars` slows down by itself, in meters per second squared.
fn resistance(cars: &[CarKind]) -> f32 {
    match cars.contains(&CarKind::Handcar) {
        true => STIFFNESS,
        false => RESISTANCE,
    }
}

/// How heavy a train of `cars` is, in kilograms.
pub fn mass(cars: &[CarKind]) -> f32 {
    cars.iter().map(|car| car.mass()).sum()
}

/// `value` moved towards `target` by at most `step`.
fn approach(value: f32, target: f32, step: f32) -> f32 {
    value + (target - value).clamp(-step, step)
}
