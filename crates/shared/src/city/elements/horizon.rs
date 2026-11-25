//! What lies beyond the streets: towers, hills, and a castle on its hill, in the haze.

use std::f32::consts::{FRAC_PI_4, TAU};

use bevy::prelude::*;

use crate::city::{Paint, Shape};

use super::Element;
use crate::city::builder::{CityBuilder, Group};

pub struct Horizon;

impl Element for Horizon {
    fn build(&self, b: &mut CityBuilder) {
        let dark = Paint::DarkStone;
        let slate = Paint::Slate;
        for i in 0..46 {
            let angle = i as f32 / 46.0 * TAU + b.rng.range(-0.04, 0.04);
            let d = b.rng.range(360.0, 620.0);
            let height = b.rng.range(30.0, 90.0);
            let w = b.rng.range(14.0, 30.0);
            let g = b.group(Transform::from_xyz(angle.cos() * d, 0.0, angle.sin() * d));
            b.block(
                g,
                dark,
                Vec3::new(0.0, height / 2.0, 0.0),
                Vec3::new(w, height, w),
            );
            if b.rng.chance(0.6) {
                let cone = Shape::Cone {
                    radius: w * 0.62,
                    height: w * 1.8,
                    resolution: 8,
                };
                b.shape(
                    g,
                    slate,
                    cone,
                    Transform::from_xyz(0.0, height + w * 0.9, 0.0),
                );
            }
        }
        let hill = Shape::Hill;
        for i in 0..9 {
            let angle = i as f32 / 9.0 * TAU + 0.3;
            let t = Transform::from_xyz(angle.cos() * 1150.0, -70.0, angle.sin() * 1150.0)
                .with_scale(Vec3::new(420.0, 240.0, 420.0));
            b.flat_shape(Group::WORLD, Paint::Foliage, hill, t);
        }
        // The castle, to the north-east, on its hill
        let (cx, cz) = (640.0, -460.0);
        let t = Transform::from_xyz(cx, -150.0, cz).with_scale(Vec3::new(330.0, 320.0, 330.0));
        b.flat_shape(Group::WORLD, Paint::Foliage, hill, t);
        let g = b.group(Transform::from_xyz(cx, 165.0, cz));
        b.block(
            g,
            dark,
            Vec3::new(0.0, 12.0, 0.0),
            Vec3::new(110.0, 24.0, 90.0),
        );
        b.block(
            g,
            dark,
            Vec3::new(0.0, 45.0, 0.0),
            Vec3::new(30.0, 90.0, 30.0),
        );
        let tower = Shape::Cylinder {
            radius: 9.0,
            height: 50.0,
            resolution: 8,
        };
        let spire = Shape::Cone {
            radius: 11.0,
            height: 30.0,
            resolution: 8,
        };
        for (x, z) in [(-55.0, -45.0), (55.0, -45.0), (-55.0, 45.0), (55.0, 45.0)] {
            b.shape(g, dark, tower, Transform::from_xyz(x, 25.0, z));
            b.shape(g, slate, spire, Transform::from_xyz(x, 65.0, z));
        }
        let keep_roof = Shape::Cone {
            radius: 19.0,
            height: 50.0,
            resolution: 4,
        };
        b.shape(
            g,
            slate,
            keep_roof,
            Transform::from_xyz(0.0, 115.0, 0.0).with_rotation(Quat::from_rotation_y(FRAC_PI_4)),
        );
    }
}
