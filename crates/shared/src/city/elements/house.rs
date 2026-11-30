//! Town houses, in rows along the streets, and the plain rooftops of the city behind them.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::city::{Model, PLASTERS, Paint, Shape};

use super::Build;
use crate::city::HOUSE_DEPTH;
use crate::city::builder::CityBuilder;

/// The widths the Blender house variants come in.
const WIDTHS: [f32; 3] = [7.0, 8.5, 10.0];

/// A town house facing the street: a Blender variant of the right width. `foot` is the middle of the facade on
/// the ground, `facing` the direction of the street (one of the four axes).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct House {
    pub foot: Vec2,
    pub facing: Vec2,
    pub width: f32,
}

impl Build for House {
    fn build(&self, b: &mut CityBuilder) {
        let House {
            foot,
            facing,
            width,
        } = *self;
        b.stand_on_ground_at(foot);
        let half = if facing.x.abs() > 0.5 {
            Vec2::new(HOUSE_DEPTH, width) / 2.0
        } else {
            Vec2::new(width, HOUSE_DEPTH) / 2.0
        };
        b.solid(foot - facing * HOUSE_DEPTH / 2.0, half);
        // One house in three is all stone, the others are timber-framed
        let stone = b.rng.chance(0.3);
        let candidates: Vec<usize> = b
            .houses()
            .iter()
            .enumerate()
            .filter(|(_, house)| house.width == width && house.stone == stone)
            .map(|(i, _)| i)
            .collect();
        // Drawn even without candidates (on the server): the colliders that follow must not depend on the models
        let pick = b.rng.pick(candidates.len().max(1));
        let Some(&variant) = candidates.get(pick) else {
            return;
        };
        // Neighbours keep a 3 cm gap: two walls in the same plane would flicker (z-fighting) along the corners
        let g = b.group(
            Transform::from_xyz(foot.x, 0.0, foot.y)
                .with_rotation(Quat::from_rotation_y(facing.x.atan2(facing.y)))
                .with_scale(Vec3::new((width - 0.03) / width, 1.0, 1.0)),
        );
        b.model(g, Model::House(variant));
    }
}

/// A row of houses of varied widths, facades aligned from `start` to `end`, facing `facing`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub start: Vec2,
    pub end: Vec2,
    pub facing: Vec2,
    /// How high above the ground it floats, in meters.
    #[serde(default)]
    pub height: f32,
}

impl Row {
    /// Turns the row a quarter turn around its middle, its houses with it: they are lined up
    /// along the axes.
    pub fn quarter_turn(&mut self) {
        let middle = (self.start + self.end) / 2.0;
        self.start = middle + (self.start - middle).perp();
        self.end = middle + (self.end - middle).perp();
        self.facing = self.facing.perp();
    }
}

impl Build for Row {
    fn build(&self, b: &mut CityBuilder) {
        let dir = (self.end - self.start).normalize();
        let length = (self.end - self.start).length();
        let mut t = 0.0;
        while t < length - 4.0 {
            let width = WIDTHS[b.rng.pick(WIDTHS.len())];
            let width = if width > length - t { WIDTHS[0] } else { width };
            House {
                foot: self.start + dir * (t + width / 2.0),
                facing: self.facing,
                width,
            }
            .build(b);
            t += width;
        }
    }
}

/// The rooftops of the city behind the streets: plain houses, without detail.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rooftops {
    pub x0: f32,
    pub x1: f32,
    pub z0: f32,
    pub z1: f32,
    /// How high above the ground it floats, in meters.
    #[serde(default)]
    pub height: f32,
}

impl Build for Rooftops {
    fn build(&self, b: &mut CityBuilder) {
        let mut x = self.x0;
        while x < self.x1 - 6.0 {
            let mut z = self.z0;
            let width = b.rng.range(8.0, 13.0);
            while z < self.z1 - 6.0 {
                let depth = b.rng.range(8.0, 13.0);
                let height = b.rng.range(9.0, 18.0);
                b.stand_on_ground_at(Vec2::new(x + width / 2.0, z + depth / 2.0));
                let g = b.group(Transform::from_xyz(x + width / 2.0, 0.0, z + depth));
                let wall = Paint::Plaster(b.rng.pick(PLASTERS));
                b.block(
                    g,
                    wall,
                    Vec3::new(0.0, height / 2.0, -depth / 2.0),
                    Vec3::new(width - 1.0, height, depth - 1.0),
                );
                let gable = Shape::Prism {
                    width: width - 1.0,
                    height: width * 0.7,
                    depth: depth - 1.0,
                };
                b.shape(g, wall, gable, Transform::from_xyz(0.0, height, -0.5));
                let roofing = if b.rng.chance(0.7) {
                    Paint::Slate
                } else {
                    Paint::Tile
                };
                b.roof(
                    g,
                    roofing,
                    height,
                    -0.5,
                    width - 1.0,
                    width * 0.7,
                    depth - 1.0,
                );
                z += depth;
            }
            x += width;
        }
    }
}
