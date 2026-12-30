//! What a map places from the game's own fixtures, and the marks only an editor sees: invisible
//! walls and sounds.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use super::{Build, one};
use crate::city::builder::CityBuilder;
use crate::city::{AmbientSound, FixtureKind, Model};

/// A fixture (see [`FixtureKind`]) standing where the map says, turned around its origin. It
/// keeps its size: its stairs and doors are made for a player's.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fixture {
    pub kind: FixtureKind,
    /// Where its origin stands on the ground plane.
    pub at: Vec2,
    /// How far it is turned around its origin, in radians.
    #[serde(default)]
    pub yaw: f32,
    /// How high above the ground it floats, in meters.
    #[serde(default)]
    pub height: f32,
}

impl Build for Fixture {
    fn build(&self, b: &mut CityBuilder) {
        b.place(self.yaw, 1.0, self.at);
        let g = b.group(Transform::from_xyz(self.at.x, 0.0, self.at.y));
        b.model_at(g, Model::Fixture(self.kind), Transform::IDENTITY);
        let layout = self.kind.layout();
        for piece in &layout.solids {
            b.turned_block(g, piece.center, piece.size, piece.yaw);
        }
        for slope in &layout.slopes {
            b.slope(g, slope.center, slope.size, slope.yaw, slope.rise);
        }
        for piece in &layout.clips {
            b.clip(g, piece.center, piece.size, piece.yaw);
        }
        for lamp in &layout.lamps {
            let t = Transform::from_translation(lamp.at);
            b.lamp(g, lamp.intensity, lamp.range, t, lamp.kind);
        }
        for part in &self.kind.pieces().parts {
            if let Some(material) = part.shines() {
                b.glow(g, part.at, material);
            }
        }
        for door in &layout.doors {
            b.door(g, door);
        }
        for &perch in &layout.perches {
            b.perch(g, perch);
        }
        for emitter in &layout.sounds {
            b.sound(g, emitter.at, emitter.sound);
        }
    }
}

/// A wall only bodies meet, standing on the ground: it stops players and creatures, not props
/// nor shots, and the game doesn't draw it. Maps put them where the terrain could be climbed out.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    /// Where its middle stands on the ground plane.
    pub at: Vec2,
    #[serde(default)]
    pub yaw: f32,
    /// How many times bigger than `size` it is (see [`super::SCALES`]).
    #[serde(default = "one")]
    pub scale: f32,
    /// How high above the ground it starts, in meters.
    #[serde(default)]
    pub height: f32,
    /// Its length (along its yaw), height and thickness, in meters.
    pub size: Vec3,
}

impl Build for Clip {
    fn build(&self, b: &mut CityBuilder) {
        b.place(self.yaw, self.scale, self.at);
        let g = b.group(Transform::from_xyz(self.at.x, 0.0, self.at.y));
        b.clip(g, Vec3::Y * self.size.y / 2.0, self.size, 0.0);
    }
}

/// A sound looping where it stands, heard around it (see [`AmbientSound`]).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ambient {
    pub sound: AmbientSound,
    pub at: Vec2,
    /// How high above the ground it is, in meters.
    #[serde(default)]
    pub height: f32,
}

impl Build for Ambient {
    fn build(&self, b: &mut CityBuilder) {
        let g = b.group(Transform::from_xyz(self.at.x, 0.0, self.at.y));
        b.sound(g, Vec3::ZERO, self.sound);
    }
}
