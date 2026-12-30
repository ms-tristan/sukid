//! Whether players and creatures are alive, how they die, and how much what happens to them hurts.
//!
//! A player whose health runs out while another still stands is only downed: a ragdoll that keeps
//! what it carries and can talk and look around, for a teammate to carry, and to revive within
//! [`BLEED_OUT`]. Alone, it dies at once.
//!
//! Only the server applies damage and decides deaths: [`Health`](crate::protocol::Health) and
//! [`Life`] are replicated, never written by a client. The client predicts its own movement and
//! uses, and must stop both while its player is dead, so [`Life`] reaches it like any other state.

use crate::config::TICK_RATE_HZ;
use crate::items::ItemKind;
use crate::npc::NpcKind;
use crate::player::MAX_HEALTH;
use crate::props::PropKind;
use bevy::prelude::*;
use lightyear::prelude::{PeerId, Tick};
use serde::{Deserialize, Serialize};

/// How long a dead player waits before it can come back, pressing Jump, in ticks (3 seconds).
pub const RESPAWN_DELAY: u32 = 3 * TICK_RATE_HZ as u32;

/// How long a downed player lasts before it dies for good, in ticks (60 seconds).
pub const BLEED_OUT: u32 = 60 * TICK_RATE_HZ as u32;
/// How long holding Jump takes all of it away, for who gives up, in ticks (2 seconds).
pub const GIVE_UP_TIME: u32 = 2 * TICK_RATE_HZ as u32;
/// How long a teammate takes to revive it, holding the pick-up button, in ticks (3 seconds).
pub const REVIVE_TIME: u32 = 3 * TICK_RATE_HZ as u32;
/// The health it gets up with.
pub const REVIVED_HEALTH: f32 = 0.4 * MAX_HEALTH;

/// Landing slower than this doesn't hurt, in meters per second: a fall of about 4.7 m. Jumping
/// down from two stacked crates, or from the top of a 3 m wall, is safe.
pub const SAFE_FALL_SPEED: f32 = 15.0;
/// Landing this fast kills, in meters per second: a fall of about 10 m.
pub const LETHAL_FALL_SPEED: f32 = 22.0;

/// Running into something slower than this, carried on off a train (see
/// [`crate::protocol::Momentum`]), doesn't hurt, in meters per second: a train pushed by hand.
pub const SAFE_SMASH_SPEED: f32 = 2.0;
/// Running into something this fast kills, in meters per second: a train at full speed
/// ([`crate::train::motion::FULL_SPEED`]), or that sped up all along a station.
pub const LETHAL_SMASH_SPEED: f32 = 10.0;

/// A prop with less kinetic energy than this (towards the player) doesn't hurt, in joules: a ball
/// kicked hard, a thrown item, a heavy crate dragged along.
pub const SAFE_IMPACT_ENERGY: f32 = 400.0;
/// A prop with this much kinetic energy kills, in joules: a heavy crate falling 2 m, a steel
/// block falling about 1 m.
pub const LETHAL_IMPACT_ENERGY: f32 = 4_400.0;

/// Whether a player or a creature is alive.
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub enum Life {
    #[default]
    Alive,
    /// A player only: neither alive to the rules nor dead for good.
    Downed(Down),
    Dead(Death),
}

/// How and when a player went down, and who is reviving it.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Reflect)]
pub struct Down {
    pub cause: DeathCause,
    /// The server tick it dies for good, if nobody revives it before.
    pub until: Tick,
    /// The [`Corpse`](crate::ragdoll::Corpse) id of its body.
    pub corpse: u32,
    pub revival: Option<Revival>,
}

/// A teammate reviving a downed player.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Reflect)]
pub struct Revival {
    pub by: PeerId,
    /// The server tick it started.
    pub since: Tick,
}

/// How and when a player or a creature died.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Reflect)]
pub struct Death {
    pub cause: DeathCause,
    /// The server tick of the death.
    pub tick: Tick,
    /// The [`Corpse`](crate::ragdoll::Corpse) id of the body it left.
    pub corpse: u32,
}

/// What killed a player or a creature.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum DeathCause {
    /// It hit the ground too hard.
    Fall,
    /// A prop hit it too hard.
    Crushed(PropKind),
    /// Another player hit it with an item.
    Killed {
        by: PeerId,
        /// `None`: with bare hands.
        item: Option<ItemKind>,
    },
    /// A creature attacked it.
    Attacked(NpcKind),
    /// It was caught in an explosion (see [`crate::explosions`]).
    Exploded,
    /// It went into flowing water, which took it (see [`crate::city::Water`]).
    Drowned,
    /// It ran into something at a train's speed: a tunnel's mouth, riding on a roof.
    Smashed,
    /// Its battery ran out (see [`crate::battery`]).
    Drained,
}

impl Life {
    pub fn is_alive(&self) -> bool {
        matches!(self, Self::Alive)
    }

    /// The death, if the player is dead.
    pub fn death(&self) -> Option<&Death> {
        match self {
            Self::Alive | Self::Downed(_) => None,
            Self::Dead(death) => Some(death),
        }
    }

    /// How the player went down, if it's downed.
    pub fn down(&self) -> Option<&Down> {
        match self {
            Self::Downed(down) => Some(down),
            Self::Alive | Self::Dead(_) => None,
        }
    }

    /// The [`Corpse`](crate::ragdoll::Corpse) id of the body that stands for it, dead or downed.
    pub fn corpse(&self) -> Option<u32> {
        match self {
            Self::Alive => None,
            Self::Downed(down) => Some(down.corpse),
            Self::Dead(death) => Some(death.corpse),
        }
    }

    /// Dying and coming back happen at once: they show when the interpolation timeline reaches
    /// them, in step with the interpolated position (a respawn moves the player across the map).
    pub(crate) fn interpolate(start: Self, end: Self, t: f32) -> Self {
        if t < 1.0 { start } else { end }
    }
}

impl Down {
    /// How long it still lasts at `now`, in ticks, if nobody revives it.
    pub fn ticks_left(&self, now: Tick) -> i32 {
        (self.until - now).max(0)
    }

    /// The same, a tick nearer its end for who holds on to giving up: what is left runs out as fast
    /// as [`GIVE_UP_TIME`] says.
    pub fn giving_up(self) -> Self {
        Self {
            until: self.until - BLEED_OUT / GIVE_UP_TIME,
            ..self
        }
    }
}

impl Revival {
    /// How far it is at `now`, from 0 to 1.
    pub fn progress(&self, now: Tick) -> f32 {
        ((now - self.since) as f32 / REVIVE_TIME as f32).clamp(0.0, 1.0)
    }
}

impl Death {
    /// The server tick from which the player can come back.
    pub fn respawn_tick(&self) -> Tick {
        self.tick + RESPAWN_DELAY as i32
    }
}

/// How much landing at `speed` meters per second hurts.
pub fn fall_damage(speed: f32) -> f32 {
    damage_between(speed, SAFE_FALL_SPEED, LETHAL_FALL_SPEED)
}

/// How much running into something at `speed` meters per second, carried on, hurts.
pub fn smash_damage(speed: f32) -> f32 {
    damage_between(speed, SAFE_SMASH_SPEED, LETHAL_SMASH_SPEED)
}

/// How much a prop of `mass` kilograms coming at `speed` meters per second hurts: going away, not at all.
pub fn impact_damage(mass: f32, speed: f32) -> f32 {
    let energy = 0.5 * mass * speed.max(0.0).powi(2);
    damage_between(energy, SAFE_IMPACT_ENERGY, LETHAL_IMPACT_ENERGY)
}

/// Nothing up to `safe`, all the health at `lethal`, linearly in between. Never negative, and 0
/// for NaN.
fn damage_between(value: f32, safe: f32, lethal: f32) -> f32 {
    let fraction = ((value - safe) / (lethal - safe)).clamp(0.0, 1.0);
    if fraction.is_nan() {
        0.0
    } else {
        fraction * MAX_HEALTH
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::{GRAVITY, JUMP_SPEED};

    /// The speed of a body that fell `height` meters.
    fn speed_after_falling(height: f32) -> f32 {
        (2.0 * GRAVITY * height).sqrt()
    }

    #[test]
    fn short_falls_are_safe_and_long_ones_kill() {
        // Jumping on the spot, or down from two crates (1.6 m, plus the jump's 1.3 m).
        assert_eq!(fall_damage(JUMP_SPEED), 0.0);
        assert_eq!(fall_damage(speed_after_falling(1.6 + 1.3)), 0.0);
        assert_eq!(fall_damage(speed_after_falling(3.15 + 1.3)), 0.0);
        let six_meters = fall_damage(speed_after_falling(6.0));
        assert!(six_meters > 10.0 && six_meters < 60.0, "{six_meters}");
        assert_eq!(fall_damage(speed_after_falling(12.5)), MAX_HEALTH);
        assert_eq!(fall_damage(f32::NAN), 0.0);
    }

    #[test]
    fn heavy_falling_props_kill_and_light_ones_do_not() {
        let mass = |kind: PropKind| kind.definition().mass;
        // A ball shot as fast as a hit allows, a thrown hammer.
        assert_eq!(impact_damage(mass(PropKind::Ball), 14.0), 0.0);
        assert_eq!(
            impact_damage(mass(PropKind::Item(ItemKind::Hammer)), 10.0),
            0.0
        );
        // A crate falling from a stack hurts a little.
        let crate_falls = impact_damage(mass(PropKind::Crate), speed_after_falling(2.0));
        assert!(crate_falls > 0.0 && crate_falls < 30.0, "{crate_falls}");
        // A heavy crate, or a steel block, falling from a ledge kills.
        let heavy = impact_damage(mass(PropKind::HeavyCrate), speed_after_falling(2.5));
        assert_eq!(heavy, MAX_HEALTH);
        let block = impact_damage(mass(PropKind::SteelBlock), speed_after_falling(1.0));
        assert_eq!(block, MAX_HEALTH);
        // A steel block pushed by a hammer only bruises.
        assert!(impact_damage(mass(PropKind::SteelBlock), 1.5) < 5.0);
        // The charger a train carries away from who stands behind it.
        assert_eq!(impact_damage(mass(PropKind::SteelBlock), -8.0), 0.0);
    }

    #[test]
    fn deaths_show_at_the_end_of_interpolation() {
        let death = Life::Dead(Death {
            cause: DeathCause::Fall,
            tick: Tick(10),
            corpse: 0,
        });
        assert_eq!(Life::interpolate(Life::Alive, death, 0.99), Life::Alive);
        assert_eq!(Life::interpolate(Life::Alive, death, 1.0), death);
        assert_eq!(
            death.death().unwrap().respawn_tick(),
            Tick(10 + RESPAWN_DELAY)
        );
    }

    #[test]
    fn the_downed_last_a_while_and_are_neither_alive_nor_dead() {
        let revival = Revival {
            by: PeerId::Local(1),
            since: Tick(100),
        };
        let down = Down {
            cause: DeathCause::Fall,
            until: Tick(500),
            corpse: 3,
            revival: Some(revival),
        };
        let life = Life::Downed(down);
        assert!(!life.is_alive() && life.death().is_none());
        assert_eq!(life.corpse(), Some(3));
        assert_eq!(down.ticks_left(Tick(10)), 490);
        assert_eq!(down.ticks_left(Tick(501)), 0);
        assert!(down.giving_up().ticks_left(Tick(10)) < 490);
        assert_eq!(revival.progress(Tick(90)), 0.0);
        assert_eq!(revival.progress(Tick(100 + REVIVE_TIME / 2)), 0.5);
        assert_eq!(revival.progress(Tick(101 + REVIVE_TIME)), 1.0);
    }
}
