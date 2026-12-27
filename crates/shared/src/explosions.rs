//! Explosions: a red barrel shot goes off, hurting whoever is around and blowing props away. A
//! blast sets off the barrels it reaches, a moment later.
//!
//! The server decides all of it (see its `explosions.rs` and `combat.rs`), and tells every client
//! where each one happened ([`Explosion`]), for them to see and hear it: nothing else of it is
//! replicated, besides its effects (the barrel gone, props flying, health lost).

use crate::props::PropKind;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

/// How far a blast reaches, in meters.
pub const BLAST_RADIUS: f32 = 6.0;
/// How much a blast hurts at its center, in health points: more than a player has.
pub const BLAST_DAMAGE: f32 = 130.0;
/// How hard a blast pushes at its center, in newton-seconds.
pub const BLAST_IMPULSE: f32 = 900.0;
/// How near a rockfall something must go off to clear it, in meters from its face.
pub const CLEARING_DISTANCE: f32 = 2.5;
/// How long a barrel caught in a blast takes to go off, in ticks, besides the time the blast
/// takes to reach it ([`CHAIN_TICKS_PER_METER`]): chains go off one after the other.
pub const CHAIN_DELAY: u32 = 8;
pub const CHAIN_TICKS_PER_METER: f32 = 2.0;

/// How much of its strength a blast keeps at `distance` meters from its center: all of it at the
/// center, none from [`BLAST_RADIUS`], falling off quickly at first.
pub fn blast_falloff(distance: f32) -> f32 {
    let left = (1.0 - distance / BLAST_RADIUS).clamp(0.0, 1.0);
    // 0 for NaN, as `clamp` keeps it.
    if left.is_nan() { 0.0 } else { left * left }
}

/// How much a blast hurts a body whose center is `distance` meters away.
pub fn blast_damage(distance: f32) -> f32 {
    BLAST_DAMAGE * blast_falloff(distance)
}

/// Whether what goes off at `at` clears the rockfall whose middle is at `position`, turned by `turn`.
pub fn clears(at: Vec3, position: Vec3, turn: Quat) -> bool {
    let half = PropKind::Rockfall.definition().shape.size() / 2.0;
    let local = turn.inverse() * (at - position);
    (local.abs() - half).max(Vec3::ZERO).length() < CLEARING_DISTANCE
}

/// The server tells clients an explosion happened here, for them to show it.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Explosion {
    pub position: Vec3,
}

/// Events of the world the server tells clients about: they must all arrive, in any order.
pub struct EventChannel;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::MAX_HEALTH;
    use core::f32::consts::FRAC_PI_2;

    #[test]
    fn a_blast_beside_a_rockfall_clears_it_and_one_down_the_tunnel_does_not() {
        // Across a tunnel along z, a barrel on the track before it.
        let (middle, turn) = (Vec3::new(40.0, 2.5, 7.0), Quat::from_rotation_y(-FRAC_PI_2));
        let barrel = |along: f32| Vec3::new(40.0, 0.7, 7.0 + along);
        assert!(clears(barrel(1.7), middle, turn) && clears(barrel(-1.7), middle, turn));
        assert!(clears(barrel(3.5) + Vec3::X * 3.0, middle, turn));
        assert!(!clears(barrel(4.5), middle, turn));
    }

    #[test]
    fn blasts_kill_close_by_and_spare_those_far_away() {
        assert!(blast_damage(0.0) > MAX_HEALTH);
        assert!(blast_damage(1.0) > MAX_HEALTH * 0.8);
        let middle = blast_damage(BLAST_RADIUS / 2.0);
        assert!(middle > 20.0 && middle < 60.0, "{middle}");
        assert_eq!(blast_damage(BLAST_RADIUS), 0.0);
        assert_eq!(blast_damage(BLAST_RADIUS * 3.0), 0.0);
        assert_eq!(blast_damage(f32::NAN), 0.0);
        // Closer always hurts more.
        let damages: Vec<f32> = (0..12)
            .map(|step| blast_damage(step as f32 * 0.5))
            .collect();
        assert!(damages.is_sorted_by(|a, b| a >= b), "{damages:?}");
    }
}
