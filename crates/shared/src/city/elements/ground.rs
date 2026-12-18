//! The ground: the road everywhere and the relief of the terrain; the slightly raised square with
//! its single stone inlay, and puddles; and the invisible walls at the ends of the avenues.

use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;

use crate::city::{Paint, Shape};

use super::Build;
use crate::city::builder::{CityBuilder, Group};
use crate::city::{AVENUE, AVENUE_END, SQUARE};

pub struct Ground;

/// Half the size of the road, around the origin.
const ROAD: f32 = 800.0;

impl Build for Ground {
    fn build(&self, b: &mut CityBuilder) {
        // Only around a terrain: under it, it would cut through what is underground.
        let hole = b
            .terrain_half_size()
            .unwrap_or(Vec2::ZERO)
            .min(Vec2::splat(ROAD));
        let strips = [
            (Vec2::new(0.0, -1.0), Vec2::new(ROAD, (ROAD - hole.y) / 2.0)),
            (Vec2::new(0.0, 1.0), Vec2::new(ROAD, (ROAD - hole.y) / 2.0)),
            (
                Vec2::new(-1.0, 0.0),
                Vec2::new((ROAD - hole.x) / 2.0, hole.y),
            ),
            (
                Vec2::new(1.0, 0.0),
                Vec2::new((ROAD - hole.x) / 2.0, hole.y),
            ),
        ];
        let whole = [(Vec2::ZERO, Vec2::splat(ROAD))];
        let pieces: &[(Vec2, Vec2)] = if hole == Vec2::ZERO { &whole } else { &strips };
        for &(side, half) in pieces.iter().filter(|(_, half)| half.min_element() > 0.0) {
            let center = side * (hole + half);
            b.flat_shape(
                Group::WORLD,
                Paint::Road,
                Shape::Cuboid(Vec3::new(2.0 * half.x, 1.0, 2.0 * half.y)),
                Transform::from_xyz(center.x, -0.5, center.y),
            );
        }
        b.terrain();
    }
}

/// The raised square of the town square, with its inlays, and the puddles around it: laid out for
/// that map, at the lowest ground.
pub struct Plaza;

impl Build for Plaza {
    fn build(&self, b: &mut CityBuilder) {
        let g = Group::WORLD;
        b.block(
            g,
            Paint::Square,
            Vec3::ZERO,
            Vec3::new(SQUARE.x, 0.3, SQUARE.y),
        );
        // Its top, 15 cm up, is solid too (a step bevy_ahoy climbs on its own)
        b.solid_block(g, Vec3::ZERO, Vec3::new(SQUARE.x, 0.3, SQUARE.y));

        // A single dark stone inlay on the square, never repeated: a border, two paths towards the avenues,
        // a circle in the middle and around each fountain. No ink line on the ground.
        let inlay = Paint::GroundInlay;
        let y = 0.16;
        for (c, size) in [
            (
                Vec3::new(0.0, y, SQUARE.y / 2.0 - 2.5),
                Vec3::new(SQUARE.x - 3.0, 0.02, 1.2),
            ),
            (
                Vec3::new(0.0, y, -SQUARE.y / 2.0 + 2.5),
                Vec3::new(SQUARE.x - 3.0, 0.02, 1.2),
            ),
            (
                Vec3::new(SQUARE.x / 2.0 - 2.5, y, 0.0),
                Vec3::new(1.2, 0.02, SQUARE.y - 3.0),
            ),
            (
                Vec3::new(-SQUARE.x / 2.0 + 2.5, y, 0.0),
                Vec3::new(1.2, 0.02, SQUARE.y - 3.0),
            ),
            (Vec3::new(0.0, y, 27.0), Vec3::new(1.6, 0.02, 28.0)),
            (Vec3::new(0.0, y, -27.0), Vec3::new(1.6, 0.02, 28.0)),
        ] {
            let mesh = Shape::Cuboid(size);
            b.flat_shape(g, inlay, mesh, Transform::from_translation(c));
        }
        let lying = Quat::from_rotation_x(-FRAC_PI_2);
        for (center, r) in [
            (Vec2::ZERO, 12.0),
            (Vec2::ZERO, 5.0),
            (Vec2::new(-30.0, 0.0), 9.0),
            (Vec2::new(30.0, 0.0), 9.0),
        ] {
            let ring = Shape::Ring {
                inner: r,
                outer: r + 1.2,
            };
            b.flat_shape(
                g,
                inlay,
                ring,
                Transform::from_xyz(center.x, y, center.y).with_rotation(lying),
            );
        }

        // Puddles
        let puddle = Shape::Cylinder {
            radius: 1.0,
            height: 0.02,
            resolution: 12,
        };
        for _ in 0..90 {
            let p = Vec2::new(
                b.rng.range(-AVENUE_END, AVENUE_END),
                b.rng.range(-AVENUE_END, AVENUE_END),
            );
            if !(p.x.abs() < AVENUE / 2.0 - 2.0 || p.y.abs() < AVENUE / 2.0 - 2.0) {
                continue;
            }
            let t = Transform::from_xyz(p.x, 0.02, p.y).with_scale(Vec3::new(
                b.rng.range(0.6, 2.0),
                1.0,
                b.rng.range(0.4, 1.2),
            ));
            b.flat_shape(g, Paint::Water, puddle, t);
        }
    }
}

/// Invisible walls at the ends of the avenues.
pub struct Boundaries;

impl Build for Boundaries {
    fn build(&self, b: &mut CityBuilder) {
        for (c, size) in [
            (Vec2::new(0.0, -AVENUE_END), Vec2::new(AVENUE, 1.0)),
            (Vec2::new(0.0, AVENUE_END), Vec2::new(AVENUE, 1.0)),
            (Vec2::new(-AVENUE_END, 0.0), Vec2::new(1.0, AVENUE)),
            (Vec2::new(AVENUE_END, 0.0), Vec2::new(1.0, AVENUE)),
        ] {
            b.solid(c, size / 2.0);
        }
    }
}
