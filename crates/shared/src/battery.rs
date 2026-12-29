//! What everything runs on: a train's batteries, and each player's own, robots that they are.
//!
//! A battery is a prop ([`crate::props::PropKind::Battery`]), which works on its mount in a train's car
//! (see [`crate::train::seat`]). It lights the car, drives its engines, and charges the robots who stand
//! at a car's charger ([`crate::train::CarLayout::charger`]). It drains all the time and nothing fills it:
//! players look for another in the stations. A train whose batteries are flat stands in the dark
//! ([`crate::uses::SwitchedOff`] on its cars), its engines dead, and brings nobody back ([`Stranded`]).
//!
//! A robot gives its own power to a teammate as well ([`Giving`]), to the last of it if it wants: who
//! went down for want of any can't be revived before.

use crate::life::{DeathCause, Down, Life};
use crate::obstacles;
use crate::protocol::Stance;
use crate::train::CarKind;
use bevy::prelude::*;
use lightyear::prelude::PeerId;
use serde::{Deserialize, Serialize};

/// How long a full battery lights a car, in seconds.
pub const LIGHTS: f32 = 40.0 * 60.0;
/// How long it drives an engine at full speed, in seconds, were it alone to draw on it.
pub const DRIVE: f32 = 12.0 * 60.0;
/// How long a robot goes on its own battery, full, in seconds.
pub const ROBOT: f32 = 12.0 * 60.0;
/// How long a robot takes to charge, flat, in seconds, and the share of a train's battery it takes.
pub const RECHARGE: f32 = 20.0;
pub const COST: f32 = 0.06;
/// What a robot its train brings back has at least, and what one that ran out must be given before it is
/// revived: enough to walk to a charger.
pub const REVIVED: f32 = 0.2;
/// The share of a battery its train spends to bring a robot back from the dead: what it wakes with.
pub const REBIRTH: f32 = REVIVED * COST;
/// How long a robot would take to give another a whole battery, in seconds.
pub const GIFT: f32 = 10.0;
/// From there on, nobody gives a robot more: it drains all the time, and would never quite be full.
const FULL: f32 = 0.98;
/// Under this, a robot is warned, and a battery all but flat.
pub const LOW: f32 = 0.2;
/// How long nobody is left and no train can bring anybody back before the players start over, in
/// seconds: the time to read why.
pub const GAME_OVER: f32 = 12.0;
/// How far from the middle of a car's charger a robot still charges, in meters.
const CONTACT: f32 = 0.5;

/// What is left in a train's battery, from 0 to 1.
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Reflect)]
pub struct Charge(pub f32);

impl Default for Charge {
    fn default() -> Self {
        Self(1.0)
    }
}

/// What a train's car can still draw on, as every client sees its lamps say it: what is left in all the
/// batteries of the cars coupled together, in full ones, 1 at most.
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Reflect)]
pub struct Supply(pub f32);

/// What is left in a player's own battery, from 0 to 1. It drains from the first step, wherever there is a
/// train to charge it at.
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Reflect)]
pub struct Power(pub f32);

impl Default for Power {
    fn default() -> Self {
        Self(1.0)
    }
}

/// On a dead player whose train is flat: it stays dead until somebody brings the train a battery. Once
/// every player is, the game is over.
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub struct Stranded;

/// Whom a player gives its own power to, if it does. Decided by the server, shown by every client.
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub struct Giving(pub Option<PeerId>);

/// Whether a player takes power from another: standing, until it is full; down, only if it ran out, until
/// it has enough to be revived.
pub fn takes(life: &Life, power: Power) -> bool {
    match life {
        Life::Alive => power.0 < FULL,
        Life::Downed(down) => is_too_flat(down, power),
        Life::Dead(_) => false,
    }
}

/// Whether a downed player went out of battery, and wasn't given enough since to be revived.
pub fn is_too_flat(down: &Down, power: Power) -> bool {
    down.cause == DeathCause::Drained && power.0 < REVIVED
}

/// Gives what `from` has to `to` for `dt` seconds, as much as there is and it takes.
pub fn give(from: &mut Power, to: &mut Power, dt: f32) {
    let given = (dt / GIFT).min(from.0).min(1.0 - to.0).max(0.0);
    from.0 -= given;
    to.0 += given;
}

/// The first of `standing` players (each with its feet) whose body is on the line from the eyes `eye`
/// along `direction` (a unit vector), up to `reach`.
pub fn teammate<T>(
    eye: Vec3,
    direction: Vec3,
    reach: f32,
    standing: impl Iterator<Item = (T, Vec3, Stance)>,
) -> Option<T> {
    standing
        .filter_map(|(player, feet, stance)| {
            let distance = obstacles::cast_body(feet, stance, eye, direction, reach, 0.0)?;
            Some((player, distance))
        })
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(player, _)| player)
}

/// Whether a player whose feet are at `feet`, in the frame of its `car`, is at the car's charger.
pub fn is_at_charger(car: CarKind, feet: Vec3) -> bool {
    (car.layout().charger).is_some_and(|charger| {
        feet.xz().distance(charger.xz()) < CONTACT && (feet.y - charger.y).abs() < CONTACT
    })
}

/// Charges a robot for `dt` seconds from a train's battery, as much as it has and the robot takes.
pub fn recharge(charge: &mut Charge, power: &mut Power, dt: f32) {
    let given = (dt / RECHARGE).min(1.0 - power.0).min(charge.0 / COST);
    if given > 0.0 {
        power.0 += given;
        charge.0 = (charge.0 - given * COST).max(0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_robot_takes_what_it_lacks_and_what_there_is() {
        let (mut charge, mut power) = (Charge(1.0), Power(0.0));
        for _ in 0..RECHARGE as u32 + 5 {
            recharge(&mut charge, &mut power, 1.0);
        }
        assert!((power.0 - 1.0).abs() < 1e-3, "{power:?}");
        // Full, it takes nothing more.
        assert!((charge.0 - (1.0 - COST)).abs() < 1e-3, "{charge:?}");
        // The last of a battery goes into it, and no more.
        let (mut charge, mut power) = (Charge(COST / 100.0), Power(0.5));
        recharge(&mut charge, &mut power, 1.0);
        assert!((power.0 - 0.51).abs() < 1e-4 && charge.0 < 1e-6);
        recharge(&mut charge, &mut power, 1.0);
        assert!((power.0 - 0.51).abs() < 1e-4 && charge.0 >= 0.0);
    }

    #[test]
    fn a_robot_gives_to_its_last_and_never_to_who_is_full() {
        let (mut from, mut to) = (Power(0.3), Power(0.0));
        for _ in 0..100 {
            give(&mut from, &mut to, GIFT / 50.0);
        }
        assert!(
            from.0.abs() < 1e-6 && (to.0 - 0.3).abs() < 1e-4,
            "{from:?} {to:?}"
        );
        let (mut from, mut to) = (Power(1.0), Power(0.9));
        give(&mut from, &mut to, GIFT);
        assert!((from.0 - 0.9).abs() < 1e-6 && (to.0 - 1.0).abs() < 1e-6);

        assert!(takes(&Life::Alive, Power(0.5)) && !takes(&Life::Alive, Power(1.0)));
        let down = |cause| {
            Life::Downed(Down {
                cause,
                until: lightyear::prelude::Tick(0),
                corpse: 0,
                revival: None,
            })
        };
        assert!(takes(&down(DeathCause::Drained), Power(0.0)));
        assert!(!takes(&down(DeathCause::Drained), Power(REVIVED)));
        // Who fell otherwise is revived with what it has.
        assert!(!takes(&down(DeathCause::Fall), Power(0.05)));
    }
}
