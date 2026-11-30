//! Street furniture: trees, street lamps, fountains, market stalls.

use std::f32::consts::TAU;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use super::{Build, one};
use crate::city::builder::CityBuilder;

/// The radius of a tree's trunk, of a lamp post and of a fountain's basin: what stops players.
pub const TREE_RADIUS: f32 = 0.4;
pub const LANTERN_RADIUS: f32 = 0.35;
pub const FOUNTAIN_RADIUS: f32 = 7.15;
/// The box of a stall, along its sides, and how far behind the middle it stands (meters).
pub const STALL_HALF: Vec2 = Vec2::new(1.9, 1.3);
pub const STALL_OFFSET: Vec2 = Vec2::new(0.0, 0.4);
/// About how far a bench reaches round its middle: it has no collider, only a model.
pub const BENCH_RADIUS: f32 = 1.4;

/// How high the cap of a street lamp is (lantern.glb).
const LANTERN_CAP: f32 = 5.18;
/// The rims of a fountain (fountain.glb): their radius and height, and how many birds they hold.
const FOUNTAIN_RIMS: [(f32, f32, usize); 2] = [(2.4, 4.72, 6), (7.1, 1.04, 10)];

/// A town tree (one of the Blender variants), turned and sized at random.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tree {
    pub at: Vec2,
    /// How far it is turned around its middle, in radians (see [`CityBuilder::turn`]).
    #[serde(default)]
    pub yaw: f32,
    /// How many times bigger than it is laid out (see [`SCALES`]).
    #[serde(default = "one")]
    pub scale: f32,
    /// How high above the ground it floats, in meters.
    #[serde(default)]
    pub height: f32,
}

impl Build for Tree {
    fn build(&self, b: &mut CityBuilder) {
        b.place(self.yaw, self.scale, self.at);
        let variant = ["tree_0", "tree_1", "tree_2"][b.rng.pick(3)];
        let t = Transform::from_xyz(self.at.x, 0.0, self.at.y)
            .with_rotation(Quat::from_rotation_y(b.rng.range(0.0, TAU)))
            .with_scale(Vec3::splat(b.rng.range(0.9, 1.25)));
        b.prop(variant, t);
        b.round_solid(self.at, TREE_RADIUS);
    }
}

/// A street lamp; `lit` means it really lights its surroundings (a light has a cost, so they are limited).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lantern {
    pub at: Vec2,
    pub lit: bool,
    /// How far it is turned around its middle, in radians (see [`CityBuilder::turn`]).
    #[serde(default)]
    pub yaw: f32,
    /// How many times bigger than it is laid out (see [`SCALES`]).
    #[serde(default = "one")]
    pub scale: f32,
    /// How high above the ground it floats, in meters.
    #[serde(default)]
    pub height: f32,
}

impl Build for Lantern {
    fn build(&self, b: &mut CityBuilder) {
        b.place(self.yaw, self.scale, self.at);
        let g = b.prop("lantern", Transform::from_xyz(self.at.x, 0.0, self.at.y));
        b.round_solid(self.at, LANTERN_RADIUS);
        // On the lamp's cap, beside its finial.
        b.perch(g, Vec3::new(0.3, LANTERN_CAP, 0.0));
        if self.lit {
            b.light(g, 350_000.0, 14.0, Transform::from_xyz(0.0, 4.8, 0.0));
        }
    }
}

/// An octagonal fountain with a basin on a column.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fountain {
    #[serde(alias = "center")]
    pub at: Vec2,
    /// How far it is turned around its middle, in radians (see [`CityBuilder::turn`]).
    #[serde(default)]
    pub yaw: f32,
    /// How many times bigger than it is laid out (see [`SCALES`]).
    #[serde(default = "one")]
    pub scale: f32,
    /// How high above the ground it floats, in meters.
    #[serde(default)]
    pub height: f32,
}

impl Build for Fountain {
    fn build(&self, b: &mut CityBuilder) {
        b.place(self.yaw, self.scale, self.at);
        let g = b.prop("fountain", Transform::from_xyz(self.at.x, 0.0, self.at.y));
        b.round_solid(self.at, FOUNTAIN_RADIUS);
        // Around the rims of the upper bowl and of the basin.
        for (radius, height, count) in FOUNTAIN_RIMS {
            for i in 0..count {
                let angle = TAU * (i as f32 + 0.5) / count as f32;
                let at = Vec3::new(radius * angle.cos(), height, radius * angle.sin());
                b.perch(g, at);
            }
        }
    }
}

/// The colour of a stall's awning.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Awning {
    Red,
    Ochre,
}

/// A market stall under its awning.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stall {
    pub at: Vec2,
    pub awning: Awning,
    /// How far it is turned around `at`, in radians (see [`CityBuilder::turn`]).
    #[serde(default)]
    pub yaw: f32,
    /// How many times bigger than it is laid out (see [`SCALES`]).
    #[serde(default = "one")]
    pub scale: f32,
    /// How high above the ground it floats, in meters.
    #[serde(default)]
    pub height: f32,
}

impl Build for Stall {
    fn build(&self, b: &mut CityBuilder) {
        let name = match self.awning {
            Awning::Red => "stall_red",
            Awning::Ochre => "stall_ochre",
        };
        b.place(self.yaw, self.scale, self.at);
        b.prop(name, Transform::from_xyz(self.at.x, 0.0, self.at.y));
        // A few barrels and crates behind the stall, never twice the same
        for _ in 0..b.rng.pick(3) + 1 {
            let prop = if b.rng.chance(0.5) { "barrel" } else { "crate" };
            let at = self.at + Vec2::new(b.rng.range(-1.6, 1.6), b.rng.range(1.0, 1.6));
            let turn = Quat::from_rotation_y(b.rng.range(0.0, TAU));
            b.prop(
                prop,
                Transform::from_xyz(at.x, 0.0, at.y).with_rotation(turn),
            );
        }
        b.solid(self.at + STALL_OFFSET, STALL_HALF);
    }
}

/// A stone bench, facing `facing`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "BenchFile")]
pub struct Bench {
    pub at: Vec2,
    /// Which way it faces, around the vertical axis, in radians (0 faces `+z`).
    pub yaw: f32,
    /// How many times bigger than it is laid out (see [`SCALES`]).
    #[serde(default = "one")]
    pub scale: f32,
    /// How high above the ground it floats, in meters.
    #[serde(default)]
    pub height: f32,
}

impl Build for Bench {
    fn build(&self, b: &mut CityBuilder) {
        b.place(0.0, self.scale, self.at);
        let t = Transform::from_xyz(self.at.x, 0.15, self.at.y)
            .with_rotation(Quat::from_rotation_y(self.yaw));
        b.prop("bench", t);
    }
}

/// A bench as the files write it: with an angle, or as they did before it (a direction).
#[derive(Deserialize)]
struct BenchFile {
    at: Vec2,
    yaw: Option<f32>,
    facing: Option<Vec2>,
    #[serde(default = "one")]
    scale: f32,
    #[serde(default)]
    height: f32,
}

impl From<BenchFile> for Bench {
    fn from(file: BenchFile) -> Self {
        let yaw = file
            .yaw
            .or_else(|| file.facing.map(|f| f.x.atan2(f.y)))
            .unwrap_or(0.0);
        Self {
            at: file.at,
            yaw,
            scale: file.scale,
            height: file.height,
        }
    }
}
