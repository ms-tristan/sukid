//! The monuments: the town hall with its statue, and the Council palace.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::city::{Paint, Shape};

use super::{Build, one};
use crate::city::builder::CityBuilder;

/// North of the square, the town hall. Its ground floor has a vaulted
/// passage the north avenue goes through, with arcaded loggias on both sides; above it rise four great storeys,
/// the last one opening onto the balcony where the statue stands; the stair turrets on the corners lead up to it.
/// The sizes below mirror the Blender model, for the colliders.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "MonumentFile<TownHall>")]
pub struct TownHall {
    /// Where the middle of its front stands on the ground plane.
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

impl TownHall {
    pub const WIDTH: f32 = 72.0;
    pub const DEPTH: f32 = 45.0;
    const PASSAGE_WIDTH: f32 = 14.0;
    const ARCHES_PER_SIDE: usize = 5;
    /// Depth of the arcade screen and gallery.
    const LOGGIA_BACK: f32 = 6.2;
    /// The great hall sits on the 16 m ground floor and three 15 m storeys; the balcony is level with its floor.
    const HALL_FLOOR: f32 = 61.0;
    const BALCONY_FLOOR: f32 = 61.8;
    const HALL_HEIGHT: f32 = 30.0;
    const WALL: f32 = 2.5;
    const GALLERY_HEIGHT: f32 = 12.0;
    const GALLERY_DEPTH: f32 = 5.0;
    const STEP_RISE: f32 = 0.3;
    const STEP_RUN: f32 = 0.5;
}

impl Build for TownHall {
    fn build(&self, b: &mut CityBuilder) {
        // Laid out around x = 0, turned around its middle.
        b.shift(Vec2::new(self.at.x, 0.0));
        b.place(
            self.yaw,
            self.scale,
            Vec2::new(0.0, self.at.y - TownHall::DEPTH / 2.0),
        );
        let z = self.at.y;
        b.prop("town_hall", Transform::from_xyz(0.0, 0.0, z));
        // A statue big enough to be read from the square, sixty metres below
        b.prop(
            "statue",
            Transform::from_xyz(0.0, TownHall::BALCONY_FLOOR, z + 2.8).with_scale(Vec3::splat(2.0)),
        );
        // The passage stays free; the loggias can be walked under, between their pillars
        let side_x0 = TownHall::PASSAGE_WIDTH / 2.0 + 1.5;
        let side_width = TownHall::WIDTH / 2.0 - side_x0;
        let back = TownHall::LOGGIA_BACK;
        for s in [-1.0f32, 1.0] {
            let cx = s * (side_x0 + side_width / 2.0);
            b.solid(
                Vec2::new(cx, z - back - (TownHall::DEPTH - back) / 2.0),
                Vec2::new(side_width / 2.0, (TownHall::DEPTH - back) / 2.0),
            );
            for i in 0..=TownHall::ARCHES_PER_SIDE {
                let x = s * (side_x0 + side_width * i as f32 / TownHall::ARCHES_PER_SIDE as f32);
                b.solid(Vec2::new(x, z - 0.6), Vec2::new(0.8, 0.6));
            }
            b.solid(
                Vec2::new(
                    s * (TownHall::PASSAGE_WIDTH / 2.0 + 0.75),
                    z - TownHall::DEPTH / 2.0,
                ),
                Vec2::new(0.75, TownHall::DEPTH / 2.0),
            );
            b.round_solid(Vec2::new(s * (TownHall::WIDTH / 2.0 - 1.5), z + 0.8), 3.0);
        }
        self.great_hall(b);
    }
}

impl TownHall {
    /// The great hall on the last storey: its floor, walls, galleries and
    /// staircases are walkable, and a few lights hang inside. Sizes mirror the Blender model.
    fn great_hall(&self, b: &mut CityBuilder) {
        let g = b.group(Transform::from_xyz(0.0, 0.0, self.at.y));
        let (w, d, h) = (Self::WIDTH, Self::DEPTH, Self::HALL_HEIGHT);
        let (floor, wall) = (Self::HALL_FLOOR, Self::WALL);
        let mid = floor + h / 2.0;
        // The floor (the roof of the storeys below), the balcony, the walls with the doorway onto the balcony
        b.solid_block(
            g,
            Vec3::new(0.0, floor - 0.5, -d / 2.0),
            Vec3::new(w, 1.0, d),
        );
        b.solid_block(
            g,
            Vec3::new(0.0, floor + 0.45, 2.75),
            Vec3::new(18.0, 0.7, 5.5),
        );
        b.solid_block(
            g,
            Vec3::new(0.0, floor + 1.4, 5.3),
            Vec3::new(18.0, 1.4, 0.4),
        );
        for s in [-1.0f32, 1.0] {
            b.solid_block(
                g,
                Vec3::new(s * (w / 4.0 + 1.1), mid, -wall / 2.0),
                Vec3::new(w / 2.0 - 2.2, h, wall),
            );
            b.solid_block(
                g,
                Vec3::new(s * (w / 2.0 - wall / 2.0), mid, -d / 2.0),
                Vec3::new(wall, h, d),
            );
            b.solid_block(
                g,
                Vec3::new(s * 9.0, floor + 0.7, 2.75),
                Vec3::new(0.4, 1.4, 5.5),
            );
        }
        b.solid_block(
            g,
            Vec3::new(0.0, floor + 4.4 + h / 2.0, -wall / 2.0),
            Vec3::new(4.4, h - 8.8, wall),
        );
        b.solid_block(
            g,
            Vec3::new(0.0, mid, -(d - wall / 2.0)),
            Vec3::new(w, h, wall),
        );
        // The galleries, their rails and the staircases up to them
        let (inner_w, inner_d) = (w - 2.0 * wall, d - 2.0 * wall);
        let gz = floor + Self::GALLERY_HEIGHT;
        let gd = Self::GALLERY_DEPTH;
        b.solid_block(
            g,
            Vec3::new(0.0, gz - 0.4, -(d - wall - gd / 2.0)),
            Vec3::new(inner_w, 0.8, gd),
        );
        b.solid_block(
            g,
            Vec3::new(0.0, gz + 0.55, -(d - wall - gd)),
            Vec3::new(inner_w - 2.0 * gd, 1.1, 0.3),
        );
        let steps = (Self::GALLERY_HEIGHT / Self::STEP_RISE) as i32;
        let stair_z = -(d - wall - gd - 1.6);
        for s in [-1.0f32, 1.0] {
            let gx = s * (w / 2.0 - wall - gd / 2.0);
            b.solid_block(
                g,
                Vec3::new(gx, gz - 0.4, -(d / 2.0 - gd / 2.0)),
                Vec3::new(gd, 0.8, inner_d - gd),
            );
            let rail_len = inner_d - gd - 3.4;
            b.solid_block(
                g,
                Vec3::new(
                    s * (w / 2.0 - wall - gd),
                    gz + 0.55,
                    -(wall + rail_len / 2.0),
                ),
                Vec3::new(0.3, 1.1, rail_len),
            );
            for k in 0..steps {
                let x = s
                    * (inner_w / 2.0 - gd - steps as f32 * Self::STEP_RUN
                        + k as f32 * Self::STEP_RUN
                        + Self::STEP_RUN / 2.0);
                let rise = (k + 1) as f32 * Self::STEP_RISE;
                b.solid_block(
                    g,
                    Vec3::new(x, floor + rise / 2.0, stair_z),
                    Vec3::new(Self::STEP_RUN, rise, 3.0),
                );
            }
        }
        // Lights hanging in the hall
        for (x, zz) in [
            (-18.0, -12.0),
            (18.0, -12.0),
            (-18.0, -30.0),
            (18.0, -30.0),
            (0.0, -21.0),
        ] {
            b.light(
                g,
                2_000_000.0,
                30.0,
                Transform::from_xyz(x, floor + 20.0, zz),
            );
        }
    }
}

/// The Council palace, at the end of the north avenue: a nave, two spired towers and a central spire that
/// dominate the whole city.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "MonumentFile<CouncilPalace>")]
pub struct CouncilPalace {
    /// Where the middle of its front stands on the ground plane.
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

impl CouncilPalace {
    /// How wide its nave is along `x`, and how deep along `z`, in meters (before any turn).
    pub const WIDTH: f32 = 100.0;
    pub const DEPTH: f32 = 50.0;
}

impl Build for CouncilPalace {
    fn build(&self, b: &mut CityBuilder) {
        // Laid out around x = 0, turned around its middle.
        b.shift(Vec2::new(self.at.x, 0.0));
        b.place(
            self.yaw,
            self.scale,
            Vec2::new(0.0, self.at.y - CouncilPalace::DEPTH / 2.0),
        );
        let g = b.group(Transform::from_xyz(0.0, 0.0, self.at.y));
        let stone = Paint::Stone;
        let slate = Paint::Slate;
        // The nave and its roof
        b.block(
            g,
            stone,
            Vec3::new(0.0, 16.0, -25.0),
            Vec3::new(100.0, 32.0, 50.0),
        );
        let gable = Shape::Prism {
            width: 50.0,
            height: 24.0,
            depth: 100.0,
        };
        b.shape(
            g,
            stone,
            gable,
            Transform::from_xyz(50.0, 32.0, -25.0).with_rotation(Quat::from_rotation_y(FRAC_PI_2)),
        );
        let a = 24.0f32.atan2(25.0);
        for s in [-1.0f32, 1.0] {
            let normal = Vec3::new(0.0, a.cos(), s * a.sin());
            let c = Vec3::new(0.0, 44.0, -25.0 + s * 12.5) + normal * 0.3;
            let t = Transform::from_translation(c).with_rotation(Quat::from_rotation_x(s * a));
            b.block_at(
                g,
                slate,
                t,
                Vec3::new(101.0, 0.6, 25.0f32.hypot(24.0) + 1.0),
            );
        }
        // The nave windows, between buttresses
        for x in [-44.0, -35.0, 35.0, 44.0] {
            b.pointed_arch(g, Paint::StainedGlass, Vec3::new(x, 7.0, 0.02), 4.0, 16.0);
        }
        let pinnacle = Shape::Cone {
            radius: 1.3,
            height: 6.0,
            resolution: 4,
        };
        for x in [-48.0, -39.5, -30.5, 30.5, 39.5, 48.0] {
            b.block(g, stone, Vec3::new(x, 12.0, 1.5), Vec3::new(2.4, 24.0, 3.0));
            b.shape(
                g,
                stone,
                pinnacle,
                Transform::from_xyz(x, 27.0, 1.5).with_rotation(Quat::from_rotation_y(FRAC_PI_4)),
            );
        }
        // The central facade: the portal, the rose window, the pediment
        b.block(
            g,
            stone,
            Vec3::new(0.0, 22.0, 2.0),
            Vec3::new(30.0, 44.0, 6.0),
        );
        b.pointed_arch(g, Paint::Wood, Vec3::new(0.0, 0.0, 5.05), 9.0, 17.0);
        let rot = Quat::from_rotation_x(FRAC_PI_2);
        let rose = Shape::Cylinder {
            radius: 6.0,
            height: 0.4,
            resolution: 24,
        };
        b.flat_shape(
            g,
            Paint::StainedGlass,
            rose,
            Transform::from_xyz(0.0, 29.0, 5.0).with_rotation(rot),
        );
        b.shape(
            g,
            stone,
            Shape::Torus {
                minor: 6.0,
                major: 7.2,
            },
            Transform::from_xyz(0.0, 29.0, 5.1).with_rotation(rot),
        );
        let pediment = Shape::Prism {
            width: 30.0,
            height: 14.0,
            depth: 6.0,
        };
        b.shape(g, stone, pediment, Transform::from_xyz(0.0, 44.0, 5.0));
        // The two towers, their spires and pinnacles
        let spire = Shape::Cone {
            radius: 8.5,
            height: 42.0,
            resolution: 8,
        };
        let pinnacle = Shape::Cone {
            radius: 1.2,
            height: 7.0,
            resolution: 4,
        };
        for s in [-1.0, 1.0] {
            let x = s * 22.0;
            b.block(
                g,
                stone,
                Vec3::new(x, 37.5, -2.0),
                Vec3::new(14.0, 75.0, 14.0),
            );
            for y in [20.0, 40.0, 58.0] {
                b.pointed_arch(g, Paint::Glass, Vec3::new(x, y, 5.02), 3.0, 9.0);
            }
            b.shape(
                g,
                slate,
                spire,
                Transform::from_xyz(x, 75.0 + 21.0, -2.0)
                    .with_rotation(Quat::from_rotation_y(TAU / 16.0)),
            );
            for (dx, dz) in [(-6.0, 5.0), (6.0, 5.0), (-6.0, -9.0), (6.0, -9.0)] {
                b.shape(
                    g,
                    stone,
                    pinnacle,
                    Transform::from_xyz(x + dx, 78.5, dz)
                        .with_rotation(Quat::from_rotation_y(FRAC_PI_4)),
                );
            }
        }
        // The central spire, over the crossing
        b.block(
            g,
            stone,
            Vec3::new(0.0, 48.0, -30.0),
            Vec3::new(12.0, 34.0, 12.0),
        );
        let great = Shape::Cone {
            radius: 7.0,
            height: 72.0,
            resolution: 8,
        };
        b.shape(
            g,
            slate,
            great,
            Transform::from_xyz(0.0, 65.0 + 36.0, -30.0)
                .with_rotation(Quat::from_rotation_y(TAU / 16.0)),
        );
    }
}

/// A monument as the files write it: placed by `at`, or as they did before (`x` and `z`).
#[derive(Deserialize)]
struct MonumentFile<T> {
    at: Option<Vec2>,
    #[serde(default)]
    x: f32,
    z: Option<f32>,
    #[serde(default)]
    yaw: f32,
    #[serde(default = "one")]
    scale: f32,
    #[serde(default)]
    height: f32,
    #[serde(skip)]
    _monument: core::marker::PhantomData<T>,
}

impl<T> MonumentFile<T> {
    fn place(&self) -> Vec2 {
        self.at
            .unwrap_or_else(|| Vec2::new(self.x, self.z.unwrap_or(0.0)))
    }
}

impl From<MonumentFile<TownHall>> for TownHall {
    fn from(file: MonumentFile<TownHall>) -> Self {
        Self {
            at: file.place(),
            yaw: file.yaw,
            scale: file.scale,
            height: file.height,
        }
    }
}

impl From<MonumentFile<CouncilPalace>> for CouncilPalace {
    fn from(file: MonumentFile<CouncilPalace>) -> Self {
        Self {
            at: file.place(),
            yaw: file.yaw,
            scale: file.scale,
            height: file.height,
        }
    }
}
