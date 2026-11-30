//! A model the map brings: a static object, standing where the map says, solid from its bounds.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use super::{Build, one};
use crate::city::Model;
use crate::city::builder::CityBuilder;

/// A model that came with the map (see [`crate::pack`]), placed in one spot. It doesn't move and
/// nobody can pick it up: what stops a player is the box around it, measured when it was imported.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Imported {
    /// Which of the pack's models it is: its place among the assets of kind
    /// [`Model`](crate::pack::AssetKind::Model).
    pub asset: u8,
    /// Where its origin stands on the ground plane.
    pub at: Vec2,
    /// How far it is turned around its origin, in radians.
    #[serde(default)]
    pub yaw: f32,
    /// How many times bigger than in its file it is (see [`super::SCALES`]).
    #[serde(default = "one")]
    pub scale: f32,
    /// How high above the ground it floats, in meters.
    #[serde(default)]
    pub height: f32,
    /// The box around the model as its file lays it out, in meters (before `scale`).
    pub min: Vec3,
    pub max: Vec3,
    /// A texture of the pack to cover it with, in place of the colors of its file: its place among
    /// the assets of kind [`Texture`](crate::pack::AssetKind::Texture).
    #[serde(default)]
    pub texture: Option<u8>,
}

impl Imported {
    /// An imported model of a pack, with the box around it, at `at`.
    pub fn new(asset: u8, at: Vec2, min: Vec3, max: Vec3) -> Self {
        Self {
            asset,
            at,
            yaw: 0.0,
            scale: 1.0,
            height: 0.0,
            min,
            max,
            texture: None,
        }
    }

    /// The size of the box around it, once scaled, in meters.
    pub fn size(&self) -> Vec3 {
        (self.max - self.min) * self.scale
    }

    /// The middle of the box around it, once scaled, relative to its origin and before it is
    /// turned.
    pub fn middle(&self) -> Vec3 {
        (self.max + self.min) / 2.0 * self.scale
    }
}

impl Build for Imported {
    fn build(&self, b: &mut CityBuilder) {
        b.place(self.yaw, self.scale, self.at);
        let g = b.group(Transform::from_xyz(self.at.x, 0.0, self.at.y));
        b.model_at(
            g,
            Model::Imported {
                asset: self.asset,
                texture: self.texture,
            },
            Transform::IDENTITY,
        );
        let size = self.max - self.min;
        if size.min_element() > 0.0 {
            b.solid_block(g, (self.max + self.min) / 2.0, size);
        }
    }
}
