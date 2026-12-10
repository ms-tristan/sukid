//! Water that flows: a river's rapids, a waterfall down a mountain. It is drawn flowing, and it is
//! deadly: whoever goes into it deeper than [`DROWNING_DEPTH`] is swept away (the server decides,
//! see its combat). Nothing stops bodies at its edge: a map uses it where it would otherwise need
//! an invisible wall.

use bevy::math::{Quat, Vec3};

/// How deep under the surface a body's feet can go before the current takes it, in meters: a
/// wade, not a swim.
pub const DROWNING_DEPTH: f32 = 0.4;

/// A body of flowing water, in the world: a slab under a surface that drops along its length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Water {
    /// The middle of its surface, halfway along it.
    pub at: Vec3,
    /// Which way it flows: along its local `x`, turned by `yaw` around the vertical axis.
    pub yaw: f32,
    /// Its length (along the flow), depth under the surface, and width, in meters.
    pub size: Vec3,
    /// How far its surface drops from where it comes in to where it goes out, in meters: a
    /// river's is small, a waterfall's steep.
    pub drop: f32,
    /// How fast it flows, in meters per second.
    pub speed: f32,
}

impl Water {
    /// A point in the water's own frame: `x` along the flow, from the middle.
    fn local(&self, point: Vec3) -> Vec3 {
        Quat::from_rotation_y(-self.yaw) * (point - self.at)
    }

    /// The height of the surface `x` meters along the flow from the middle, from the middle's.
    fn surface(&self, x: f32) -> f32 {
        -x * self.drop / self.size.x
    }

    /// How deep under the surface `point` is, if it is in the water.
    pub fn depth(&self, point: Vec3) -> Option<f32> {
        let local = self.local(point);
        let inside = local.x.abs() <= self.size.x / 2.0 && local.z.abs() <= self.size.z / 2.0;
        let depth = self.surface(local.x) - local.y;
        (inside && (0.0..=self.size.y).contains(&depth)).then_some(depth)
    }

    /// Where the water goes, in meters per second: along its surface, downhill.
    pub fn current(&self) -> Vec3 {
        let along = Vec3::new(self.size.x, -self.drop, 0.0).normalize_or_zero();
        Quat::from_rotation_y(self.yaw) * along * self.speed
    }

    /// Whether it falls rather than flows: steep enough to throw up spray at its foot.
    pub fn falls(&self) -> bool {
        self.drop > self.size.x * 0.6
    }

    /// The four corners of its surface, in the world, counter-clockwise seen from above: in
    /// first, then out.
    pub fn surface_corners(&self) -> [Vec3; 4] {
        let turn = Quat::from_rotation_y(self.yaw);
        let (half_length, half_width) = (self.size.x / 2.0, self.size.z / 2.0);
        let corner = |x: f32, z: f32| self.at + turn * Vec3::new(x, self.surface(x), z);
        [
            corner(-half_length, -half_width),
            corner(-half_length, half_width),
            corner(half_length, half_width),
            corner(half_length, -half_width),
        ]
    }

    /// The middle of where it goes out, on its surface: the foot of a fall.
    pub fn outlet(&self) -> Vec3 {
        let x = self.size.x / 2.0;
        self.at + Quat::from_rotation_y(self.yaw) * Vec3::new(x, self.surface(x), 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fall() -> Water {
        Water {
            at: Vec3::new(0.0, 10.0, 0.0),
            yaw: 0.0,
            size: Vec3::new(10.0, 3.0, 6.0),
            drop: 20.0,
            speed: 6.0,
        }
    }

    #[test]
    fn the_surface_drops_along_the_flow() {
        let water = fall();
        // Upstream the surface is 10 m higher than the middle's; downstream 10 m lower.
        assert_eq!(water.depth(Vec3::new(-5.0, 19.5, 0.0)), Some(0.5));
        assert_eq!(water.depth(Vec3::new(5.0, -0.5, 0.0)), Some(0.5));
        // Above the surface, under the bed, or beside it: not in the water.
        assert_eq!(water.depth(Vec3::new(0.0, 10.5, 0.0)), None);
        assert_eq!(water.depth(Vec3::new(0.0, 6.0, 0.0)), None);
        assert_eq!(water.depth(Vec3::new(0.0, 9.0, 4.0)), None);
        assert!(water.falls());
        assert!(water.current().y < 0.0 && water.current().x > 0.0);
        assert!((water.current().length() - 6.0).abs() < 1e-4);
    }

    #[test]
    fn a_turned_river_flows_its_way() {
        let river = Water {
            yaw: core::f32::consts::FRAC_PI_2,
            drop: 0.5,
            ..fall()
        };
        // A quarter turn: its x runs towards -z.
        assert!(river.current().z < -5.9);
        assert!(river.depth(Vec3::new(0.0, 9.5, -4.0)).is_some());
        assert!(river.depth(Vec3::new(4.0, 9.5, 0.0)).is_none());
        assert!(!river.falls());
        let [a, b, c, _] = river.surface_corners();
        assert!((b - a).cross(c - a).y > 0.0, "seen from above");
    }
}
