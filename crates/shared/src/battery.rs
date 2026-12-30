//! What everything runs on: the crew's charger, and each player's own battery, robots that they are.
//!
//! A battery is a prop ([`crate::props::PropKind::Battery`]), which works once clipped on a charger
//! ([`Charger`]), a prop too: a crew carries it along, on its train or by hand. Robots stand against it to charge,
//! and it is where they wake and come back to, wherever it is. Set on its mount in a train's car (see
//! [`crate::train::seat`]), it lights the train and drives its engines. Its batteries drain all the time and
//! nothing fills them: players look for others in the stations. A train without power stands in the dark
//! ([`crate::uses::SwitchedOff`] on its cars), its engines dead, and a flat charger brings nobody back
//! ([`Stranded`]).
//!
//! A robot gives its own power to a teammate as well ([`Giving`]), to the last of it if it wants: who
//! went down for want of any can't be revived before.

use crate::life::{DeathCause, Down, Life};
use crate::obstacles;
use crate::player;
use crate::props::PropKind;
use crate::protocol::Stance;
use crate::train::motion::CAR_MASS;
use bevy::prelude::*;
use lightyear::prelude::PeerId;
use serde::{Deserialize, Serialize};

/// How long a full battery lights a train as heavy as a metro car, in seconds. All of a train's batteries give to
/// all of it, and what it draws goes with the weight of all its cars (see [`load`]): one of two lasts half as long,
/// whichever car they are in.
pub const LIGHTS: f32 = 20.0 * 60.0;
/// How long it drives the same at full speed, in seconds, were it to do that alone: with the lights, six minutes.
pub const DRIVE: f32 = 8.5 * 60.0;
/// How long a robot goes on its own battery, full, in seconds, and how many times faster it drains as it runs or
/// pumps.
pub const ROBOT: f32 = 12.0 * 60.0;
pub const EFFORT: f32 = 2.0;
/// How long a robot takes to charge, flat, in seconds, and the share of a train's battery it takes.
pub const RECHARGE: f32 = 20.0;
pub const COST: f32 = 0.06;
/// What a robot its train brings back has at least, and what one that ran out must be given before it is
/// revived: enough to walk to a charger.
pub const REVIVED: f32 = 0.2;
/// The share of a battery its charger spends to bring a robot back from the dead: much more than what it wakes with,
/// for dying to cost.
pub const REBIRTH: f32 = 0.1;
/// How long a robot would take to give another a whole battery, in seconds.
pub const GIFT: f32 = 10.0;
/// From there on, nobody gives a robot more: it drains all the time, and would never quite be full.
const FULL: f32 = 0.98;
/// Under this, a robot is warned, and a battery all but flat.
pub const LOW: f32 = 0.2;
/// How long nobody is left and no train can bring anybody back before the players start over, in
/// seconds: the time to read why.
pub const GAME_OVER: f32 = 12.0;
/// How far from where it stands against a charger a robot still charges, in meters.
const CONTACT: f32 = 0.45;
/// How near a free place of a charger a battery let go of is clipped in it, in meters: against its side or its back,
/// or on the ground beside the deck it stands on.
const CLIPS: f32 = 1.25;

/// What is left in a battery that lies by itself, from 0 to 1.
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Reflect)]
pub struct Charge(pub f32);

/// How many times what a metro car does a train of `mass` kilograms draws: nothing lighter draws less.
pub fn load(mass: f32) -> f32 {
    (mass / CAR_MASS).max(1.0)
}

impl Default for Charge {
    fn default() -> Self {
        Self(1.0)
    }
}

/// What a train's car can still draw on, as every client sees its lamps say it: what is left in all the
/// batteries of the cars coupled together, in full ones, 1 at most.
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Reflect)]
pub struct Supply(pub f32);

/// On a charger: what is left in each battery clipped on it, the lower one first, from 0 to 1, and the robot that
/// stands against it and charges, if one does.
///
/// Drawn along `x`, its front, from its middle: robots stand before it, its batteries are behind.
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub struct Charger {
    pub batteries: [Option<f32>; 2],
    pub robot: Option<PeerId>,
}

impl Charger {
    /// Where the middle of each battery is, from its own.
    pub const PLACES: [Vec3; 2] = [Vec3::new(-0.14, -0.36, 0.0), Vec3::new(-0.14, 0.4, 0.0)];

    /// One with a full battery.
    pub const fn full() -> Self {
        Self {
            batteries: [Some(1.0), None],
            robot: None,
        }
    }

    /// What it can still give, in full batteries.
    pub fn left(&self) -> f32 {
        self.batteries.iter().flatten().sum()
    }

    /// Takes up to `wanted` out of it, in full batteries, and says how much it had of that: out of the one with
    /// the least left first, for the other to go on while that is replaced.
    pub fn draw(&mut self, wanted: f32) -> f32 {
        let mut drawn = 0.0;
        while drawn < wanted {
            let left = (self.batteries.iter_mut().flatten()).filter(|left| **left > 0.0);
            let Some(least) = left.min_by(|a, b| a.total_cmp(b)) else {
                break;
            };
            let taken = least.min(wanted - drawn);
            *least -= taken;
            drawn += taken;
            if taken <= 0.0 {
                break;
            }
        }
        drawn
    }

    /// Puts up to `given` back in it, in full batteries, and says how much it had room for.
    pub fn fill(&mut self, given: f32) -> f32 {
        let mut left = given;
        for battery in self.batteries.iter_mut().flatten() {
            let taken = left.min(1.0 - *battery).max(0.0);
            *battery += taken;
            left -= taken;
        }
        given - left
    }

    /// Takes out the battery with the least left: which it was, and what is left in it.
    pub fn take_out(&mut self) -> Option<(usize, f32)> {
        let on =
            (self.batteries.iter().enumerate()).filter_map(|(place, left)| Some((place, (*left)?)));
        let out = on.min_by(|(_, a), (_, b)| a.total_cmp(b))?;
        self.batteries[out.0] = None;
        Some(out)
    }

    /// The free place of the charger at `at`, turned by `turn`, that a battery let go of at `battery` is
    /// clipped in, if it is near enough.
    pub fn clips(&self, (at, turn): (Vec3, Quat), battery: Vec3) -> Option<usize> {
        let away = |place: &usize| (at + turn * Self::PLACES[*place]).distance(battery);
        (0..Self::PLACES.len())
            .filter(|place| self.batteries[*place].is_none() && away(place) < CLIPS)
            .min_by(|a, b| away(a).total_cmp(&away(b)))
    }
}

/// Where the feet of a robot are against the charger at `at`, turned by `turn`: none if that lies.
pub fn stands_at((at, turn): (Vec3, Quat)) -> Option<Vec3> {
    let size = PropKind::Charger.definition().shape.size();
    let foot = Vec3::new(size.x / 2.0 + player::RADIUS + 0.03, -size.y / 2.0, 0.0);
    ((turn * Vec3::Y).y > 0.85).then_some(at + turn * foot)
}

/// What is left in a player's own battery, from 0 to 1. It drains from the first step, wherever there is a
/// train to find.
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Reflect)]
pub struct Power(pub f32);

impl Default for Power {
    fn default() -> Self {
        Self(1.0)
    }
}

/// On a dead player whose charger is flat: it stays dead until somebody brings that a battery. Once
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

/// Whether a player whose feet are at `feet` stands against the charger that is there.
pub fn is_at_charger(charger: (Vec3, Quat), feet: Vec3) -> bool {
    stands_at(charger).is_some_and(|there| {
        feet.xz().distance(there.xz()) < CONTACT && (feet.y - there.y).abs() < CONTACT
    })
}

/// Charges a robot for `dt` seconds from a charger, as much as it has and the robot takes.
pub fn recharge(charger: &mut Charger, power: &mut Power, dt: f32) {
    let wanted = (dt / RECHARGE).min(1.0 - power.0).max(0.0);
    power.0 = (power.0 + charger.draw(wanted * COST) / COST).min(1.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::train::CarKind;
    use crate::train::motion::mass;

    #[test]
    fn a_robot_takes_what_it_lacks_and_what_there_is() {
        let (mut charger, mut power) = (Charger::full(), Power(0.0));
        for _ in 0..RECHARGE as u32 + 5 {
            recharge(&mut charger, &mut power, 1.0);
        }
        assert!((power.0 - 1.0).abs() < 1e-3, "{power:?}");
        // Full, it takes nothing more.
        assert!((charger.left() - (1.0 - COST)).abs() < 1e-3, "{charger:?}");
        // The last of a battery goes into it, and no more.
        charger.batteries = [Some(COST / 100.0), Some(0.0)];
        power.0 = 0.5;
        for _ in 0..2 {
            recharge(&mut charger, &mut power, 1.0);
            assert!((power.0 - 0.51).abs() < 1e-4 && charger.left() < 1e-6);
        }
    }

    #[test]
    fn a_battery_lasts_twenty_minutes_six_at_full_speed_and_half_of_it_with_twice_the_weight() {
        let lasts = |cars: &[CarKind], drive: f32| {
            1.0 / (load(mass(cars)) * (1.0 / LIGHTS + drive / DRIVE)) / 60.0
        };
        assert!((lasts(&[CarKind::Metro], 0.0) - 20.0).abs() < 1e-3);
        assert!((lasts(&[CarKind::Metro], 1.0) - 6.0).abs() < 0.1);
        assert!((lasts(&[CarKind::Metro; 2], 0.0) - 10.0).abs() < 1e-3);
        // Light as it is, a handcar's lamp takes as much.
        assert!((lasts(&[CarKind::Handcar], 0.0) - 20.0).abs() < 1e-3);
    }

    #[test]
    fn a_charger_empties_one_battery_before_the_other_and_gives_it_up_first() {
        let mut charger = Charger {
            batteries: [Some(0.5), Some(0.2)],
            robot: None,
        };
        assert!((charger.draw(0.1) - 0.1).abs() < 1e-6);
        assert_eq!(charger.batteries[0], Some(0.5));
        assert!((charger.draw(0.3) - 0.3).abs() < 1e-6);
        assert_eq!(charger.batteries[1], Some(0.0));
        assert!((charger.left() - 0.3).abs() < 1e-6);
        assert_eq!(charger.take_out(), Some((1, 0.0)));
        assert!((charger.draw(9.0) - 0.3).abs() < 1e-6 && charger.left() == 0.0);
        assert!(charger.take_out().is_some() && charger.take_out().is_none());
        assert_eq!(charger.draw(1.0), 0.0);
    }

    #[test]
    fn a_battery_is_clipped_where_there_is_room_and_robots_stand_before_the_charger() {
        let there = (Vec3::new(3.0, 0.8, -2.0), Quat::from_rotation_y(1.0));
        let on = |place: usize| there.0 + there.1 * (Charger::PLACES[place] + Vec3::Z * 0.6);
        let mut charger = Charger::default();
        assert_eq!(charger.clips(there, on(0)), Some(0));
        assert_eq!(charger.clips(there, on(1)), Some(1));
        charger.batteries[0] = Some(0.3);
        assert_eq!(charger.clips(there, on(0)), Some(1));
        charger.batteries[1] = Some(0.3);
        assert_eq!(charger.clips(there, on(0)), None);
        assert_eq!(Charger::default().clips(there, on(0) + Vec3::X * 3.0), None);

        let feet = stands_at(there).unwrap();
        assert!(feet.y.abs() < 1e-4 && is_at_charger(there, feet));
        assert!(!is_at_charger(there, feet + there.1 * Vec3::X));
        // On its side, it is no use to anybody.
        assert_eq!(stands_at((there.0, Quat::from_rotation_x(1.5))), None);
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
