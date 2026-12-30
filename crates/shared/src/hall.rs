//! Great rooms above the ground (see [`crate::city::PartShape::Interior`]): a department store's nave, whose air,
//! light and power are its own, whatever the sky is doing outside.
//!
//! A hall has power once a [`PropKind::Breaker`] in it isn't switched off: both sides ask [`Hall::contains`] of the
//! breaker's place. Its lamps wait for that, but those which burn by themselves (see [`needs_power`]).

use crate::city::LampKind;
use crate::terrain::Hole;
use bevy::math::{Vec3, Vec4};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hall {
    pub room: Hole,
    /// Where its roof is gone, from the middle of its top: the least `x` and `z`, then the greatest, in its own
    /// frame. All of them 0 if it is whole.
    pub gap: Vec4,
}

impl Hall {
    pub fn contains(&self, p: Vec3) -> bool {
        self.room.contains(p)
    }

    /// The middle of what is gone of its roof, in the world, and half its size along its sides, if some is.
    pub fn gap(&self) -> Option<(Vec3, bevy::math::Vec2)> {
        let [x0, z0, x1, z1] = self.gap.to_array();
        let half = bevy::math::Vec2::new(x1 - x0, z1 - z0) / 2.0;
        half.cmpgt(bevy::math::Vec2::ZERO).all().then(|| {
            let middle = Vec3::new((x0 + x1) / 2.0, self.room.half.y, (z0 + z1) / 2.0);
            (self.room.world(middle), half)
        })
    }
}

/// Whether a lamp of this kind in a hall waits for its power: signals have a battery, lanterns and fires need
/// nobody.
pub const fn needs_power(kind: LampKind) -> bool {
    matches!(kind, LampKind::Sodium | LampKind::Bulb | LampKind::Tube)
}
