//! Glass that breaks: the panes of windows, a shop's front, a car's windscreen. Every box of a
//! map's parts made of a glass material is a pane (see [`crate::city::Material::is_glass`]).
//!
//! The server breaks panes where shots and blows go through them, and around blasts, and keeps
//! which are broken in one replicated component ([`BrokenPanes`]) on one entity, whatever their
//! number: a pane is its place among the arena's ([`crate::arena::Arena::panes`]). Clients stop
//! drawing a broken pane, and show it shatter. Breaking a pane changes nothing of what stops
//! bodies: a window is as solid as its wall, broken or not, which keeps the movement's prediction
//! out of it.

use bevy::math::{Quat, Vec3};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::city::Material;

/// How far behind the city's surface a shot still breaks a pane, in meters: the glass sits in the
/// middle of its wall, which the city's colliders cover.
pub const BEHIND_SURFACE: f32 = 0.45;

/// A pane of glass, in the world: a box around `center`, `half` its size along its sides, turned
/// by `yaw` (and tilted, for a windscreen, which its box takes in).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pane {
    pub center: Vec3,
    pub half: Vec3,
    pub yaw: f32,
    pub material: Material,
}

impl Pane {
    /// How far along the line from `origin` along `direction` (a unit vector) it is met, up to
    /// `range`.
    pub fn cast(&self, origin: Vec3, direction: Vec3, range: f32) -> Option<f32> {
        let unturn = Quat::from_rotation_y(-self.yaw);
        let (o, d) = (unturn * (origin - self.center), unturn * direction);
        let (mut enter, mut leave) = (0.0_f32, range);
        for axis in 0..3 {
            let h = self.half[axis].max(0.01);
            if d[axis].abs() < 1e-9 {
                if o[axis].abs() > h {
                    return None;
                }
                continue;
            }
            let (a, b) = ((-h - o[axis]) / d[axis], (h - o[axis]) / d[axis]);
            enter = enter.max(a.min(b));
            leave = leave.min(a.max(b));
        }
        (enter <= leave).then_some(enter)
    }
}

/// Which panes of the arena are broken, a bit each: on one entity the server spawns, replicated to
/// every client.
#[derive(Component, Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, Reflect)]
pub struct BrokenPanes(pub Vec<u64>);

impl BrokenPanes {
    pub fn is_broken(&self, pane: usize) -> bool {
        self.0
            .get(pane / 64)
            .is_some_and(|bits| bits & (1 << (pane % 64)) != 0)
    }

    /// Breaks a pane: returns whether it was whole.
    pub fn break_pane(&mut self, pane: usize) -> bool {
        if self.is_broken(pane) {
            return false;
        }
        let word = pane / 64;
        if self.0.len() <= word {
            self.0.resize(word + 1, 0);
        }
        self.0[word] |= 1 << (pane % 64);
        true
    }

    /// The broken panes, in order.
    pub fn broken(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.0.len() * 64).filter(|&pane| self.is_broken(pane))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panes_break_once_and_stay_broken() {
        let mut broken = BrokenPanes::default();
        assert!(broken.break_pane(3) && broken.break_pane(130));
        assert!(!broken.break_pane(3));
        assert_eq!(broken.broken().collect::<Vec<_>>(), vec![3, 130]);
        assert!(!broken.is_broken(64));
    }

    #[test]
    fn a_line_through_a_window_meets_its_pane() {
        let pane = Pane {
            center: Vec3::new(0.0, 1.5, 0.0),
            half: Vec3::new(0.6, 0.7, 0.005),
            yaw: 0.0,
            material: Material::Glass,
        };
        let hit = pane
            .cast(Vec3::new(0.2, 1.4, 5.0), Vec3::NEG_Z, 10.0)
            .unwrap();
        // A pane is at least 2 cm thick to a line: glass drawn flat is still met.
        assert!((hit - 4.99).abs() < 1e-4, "{hit}");
        assert_eq!(pane.cast(Vec3::new(2.0, 1.4, 5.0), Vec3::NEG_Z, 10.0), None);
        assert_eq!(pane.cast(Vec3::new(0.2, 1.4, 5.0), Vec3::NEG_Z, 3.0), None);
    }
}
