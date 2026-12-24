//! A stretch of path: a straight line or an arc of a circle on the ground plane, as a tunnel's shell
//! and its rails follow it.

use bevy::math::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

/// A bend smaller than this is straight: its radius would be larger than the world.
const STRAIGHT: f32 = 1e-5;

/// A stretch of a path on the ground plane: it starts at `start` heading along `yaw` (along `+x`
/// when 0, turned as [`crate::city::turn_by`] turns), goes `length` meters and turns by `bend`
/// radians on its way, steadily (positive to the left, as the yaw turns). It stays at the height
/// of its start.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stretch {
    pub start: Vec3,
    pub yaw: f32,
    pub length: f32,
    pub bend: f32,
}

/// The unit vector along `yaw` on the ground plane.
pub fn heading(yaw: f32) -> Vec3 {
    let (sin, cos) = yaw.sin_cos();
    Vec3::new(cos, 0.0, -sin)
}

/// The unit vector to the right of `yaw` on the ground plane.
pub fn right_of(yaw: f32) -> Vec3 {
    let (sin, cos) = yaw.sin_cos();
    Vec3::new(sin, 0.0, cos)
}

impl Stretch {
    /// Whether it bends at all.
    pub fn is_straight(&self) -> bool {
        self.bend.abs() < STRAIGHT
    }

    /// Which way it heads `s` meters along.
    pub fn yaw_at(&self, s: f32) -> f32 {
        self.yaw + self.bend * self.fraction(s)
    }

    /// Where it is `s` meters along.
    pub fn point(&self, s: f32) -> Vec3 {
        if self.is_straight() {
            return self.start + heading(self.yaw) * s;
        }
        // Around the middle of the circle, `radius` to the left (negative: to the right).
        let radius = self.length / self.bend;
        let (sin0, cos0) = self.yaw.sin_cos();
        let (sin, cos) = self.yaw_at(s).sin_cos();
        self.start + Vec3::new(sin - sin0, 0.0, cos - cos0) * radius
    }

    /// Where it ends, and which way it heads there.
    pub fn end(&self) -> (Vec3, f32) {
        (self.point(self.length), self.yaw + self.bend)
    }

    /// The same stretch run the other way: from its end back to its start.
    pub fn reversed(&self) -> Self {
        let (end, yaw) = self.end();
        Self {
            start: end,
            yaw: yaw + core::f32::consts::PI,
            length: self.length,
            bend: -self.bend,
        }
    }

    /// The radius of its circle, signed as its bend: `None` when straight.
    pub fn radius(&self) -> Option<f32> {
        (!self.is_straight()).then_some(self.length / self.bend)
    }

    /// How many straight pieces it is cut into to draw and collide, each turning by `max_turn`
    /// radians at most.
    pub fn pieces(&self, max_turn: f32) -> usize {
        ((self.bend.abs() / max_turn).ceil() as usize).max(1)
    }

    /// The point `s` meters along, moved `side` meters to its right and `up` meters up.
    pub fn beside(&self, s: f32, side: f32, up: f32) -> Vec3 {
        self.point(s) + right_of(self.yaw_at(s)) * side + Vec3::Y * up
    }

    /// The stretch moved by `by` and turned by `yaw` around `pivot` on the ground plane, as a
    /// part placed with a module (see [`crate::city::Part::placed`]).
    pub fn placed(&self, pivot: Vec3, yaw: f32) -> Self {
        let flat = crate::city::turn_by(Vec2::new(self.start.x, self.start.z), yaw);
        Self {
            start: Vec3::new(flat.x, self.start.y, flat.y) + pivot,
            yaw: self.yaw + yaw,
            ..*self
        }
    }

    /// How far along `s` is, from 0 to 1.
    fn fraction(&self, s: f32) -> f32 {
        if self.length > 0.0 {
            s / self.length
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f32::consts::{FRAC_PI_2, PI};

    fn close(a: Vec3, b: Vec3) -> bool {
        a.distance(b) < 1e-3
    }

    #[test]
    fn a_reversed_stretch_runs_back_along_the_same_path() {
        let arc = Stretch {
            start: Vec3::new(1.0, 2.0, 3.0),
            yaw: 0.3,
            length: 12.0,
            bend: FRAC_PI_2,
        };
        let back = arc.reversed();
        for s in [0.0, 3.0, 6.0, 12.0] {
            assert!(close(back.point(s), arc.point(arc.length - s)), "{s}");
        }
        assert!((back.end().1 - (arc.yaw + PI)).abs() < 1e-5);
    }

    #[test]
    fn a_straight_stretch_heads_along_its_yaw() {
        let stretch = Stretch {
            start: Vec3::new(1.0, 2.0, 3.0),
            yaw: 0.0,
            length: 10.0,
            bend: 0.0,
        };
        assert!(close(stretch.end().0, Vec3::new(11.0, 2.0, 3.0)));
        // Turned a quarter to the left, `+x` becomes `-z`, as `turn_by` turns.
        let turned = Stretch {
            yaw: FRAC_PI_2,
            ..stretch
        };
        assert!(close(turned.end().0, Vec3::new(1.0, 2.0, -7.0)));
        let flat = crate::city::turn_by(Vec2::X, FRAC_PI_2);
        assert!(close(heading(FRAC_PI_2), Vec3::new(flat.x, 0.0, flat.y)));
    }

    #[test]
    fn a_quarter_bend_ends_a_radius_along_and_a_radius_aside() {
        let radius = 30.0;
        let left = Stretch {
            start: Vec3::ZERO,
            yaw: 0.0,
            length: radius * FRAC_PI_2,
            bend: FRAC_PI_2,
        };
        let (end, yaw) = left.end();
        // To the left of `+x` is `-z`.
        assert!(close(end, Vec3::new(radius, 0.0, -radius)), "{end}");
        assert!((yaw - FRAC_PI_2).abs() < 1e-6);
        assert!((left.radius().unwrap() - radius).abs() < 1e-3);
        let right = Stretch {
            bend: -FRAC_PI_2,
            ..left
        };
        assert!(close(right.end().0, Vec3::new(radius, 0.0, radius)));
        // Every point is on the circle.
        let middle = Vec3::new(0.0, 0.0, -radius);
        for i in 0..=10 {
            let s = left.length * i as f32 / 10.0;
            assert!((left.point(s).distance(middle) - radius).abs() < 1e-3);
        }
    }

    #[test]
    fn the_path_heads_where_it_goes() {
        let stretch = Stretch {
            start: Vec3::new(4.0, 0.0, -2.0),
            yaw: 0.4,
            length: 40.0,
            bend: -PI / 4.0,
        };
        for i in 0..10 {
            let s = stretch.length * i as f32 / 10.0;
            let ahead = (stretch.point(s + 0.01) - stretch.point(s)) / 0.01;
            assert!(close(ahead, heading(stretch.yaw_at(s))), "{ahead} at {s}");
        }
    }

    #[test]
    fn a_placed_stretch_is_the_same_path_moved() {
        let stretch = Stretch {
            start: Vec3::new(3.0, 1.0, 0.0),
            yaw: 0.0,
            length: 20.0,
            bend: 0.5,
        };
        let pivot = Vec3::new(10.0, 2.0, -5.0);
        let placed = stretch.placed(pivot, FRAC_PI_2);
        let flat = |p: Vec3| crate::city::turn_by(Vec2::new(p.x, p.z), FRAC_PI_2);
        let moved = |p: Vec3| {
            let f = flat(p);
            Vec3::new(f.x, p.y, f.y) + pivot
        };
        assert!(close(placed.end().0, moved(stretch.end().0)));
    }
}
