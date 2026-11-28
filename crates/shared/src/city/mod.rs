//! The town square and the city around it, at real scale (1 unit = 1 meter).
//!
//! The square is about 120 × 86 m, with a boulevard around it and four avenues lined with houses.
//! `CityPlan` (layout) lists the `Element`s; each element builds itself into the `CityBuilder`.
//! The builder keeps the colliders (`Solid`s) and hands everything visible to a [`Canvas`]:
//! - the server and the simulation use no canvas, only the colliders (see [`solids`]);
//! - the client's canvas turns shapes and models into meshes.
//!
//! The layout is deterministic (seeded random generator), and the colliders never depend on what
//! the canvas does, so every machine computes the same city.

mod builder;
mod elements;
mod layout;
pub mod rng;

use std::sync::OnceLock;

use bevy::math::{Vec2, Vec3};
use bevy::transform::components::Transform;

use builder::CityBuilder;
pub use builder::Solid;
pub use elements::{
    DROP_LEDGE_TOP, DROP_TOWER_TOP, GENTLE_RAMP_DEGREES, STEEP_RAMP_DEGREES, TRAINING_WALL_HEIGHTS,
    gentle_ramp, steep_ramp, training_wall_foot,
};
use layout::CityPlan;

pub const SQUARE: Vec2 = Vec2::new(120.0, 86.0);
pub const BOULEVARD: f32 = 20.0;
pub const AVENUE: f32 = 24.0;
pub const AVENUE_END: f32 = 220.0;
/// Depth of the houses lining the streets.
pub const HOUSE_DEPTH: f32 = 12.0;

/// A scenery material, which the client maps to a real one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Paint {
    Stone,
    DarkStone,
    Plaster(usize),
    Wood,
    Slate,
    Tile,
    Square,
    GroundInlay,
    Road,
    Foliage,
    Water,
    Glass,
    StainedGlass,
}

/// The number of plaster colors [`Paint::Plaster`] picks from.
pub const PLASTERS: usize = 5;

/// A shape the client knows how to mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Cuboid(Vec3),
    /// A gable: a triangular prism of base `width` and height `height`, from z = 0 to z = -depth.
    Prism {
        width: f32,
        height: f32,
        depth: f32,
    },
    /// A pointed (equilateral) arch, 0.2 m thick, standing on y = 0.
    PointedArch {
        width: f32,
        height: f32,
    },
    Cone {
        radius: f32,
        height: f32,
        resolution: u32,
    },
    Cylinder {
        radius: f32,
        height: f32,
        resolution: u32,
    },
    /// A unit icosphere.
    Hill,
    /// A flat ring lying in the xy plane.
    Ring {
        inner: f32,
        outer: f32,
    },
    Torus {
        minor: f32,
        major: f32,
    },
    /// A ramp: a box `length` long (along x) and `width` wide (along z), standing on y = 0, whose
    /// top rises from `low` at -x to `high` at +x.
    Ramp {
        length: f32,
        width: f32,
        low: f32,
        high: f32,
    },
}

/// A model made in Blender.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Model {
    /// The index of a house variant in [`Canvas::houses`].
    House(usize),
    /// A prop or landmark, by name.
    Prop(&'static str),
}

/// A house variant: its facade width, and whether it's all stone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HouseKind {
    pub width: f32,
    pub stone: bool,
}

/// What draws the city. Every call gives a world transform.
pub trait Canvas {
    /// The house variants available.
    fn houses(&self) -> &[HouseKind] {
        &[]
    }
    /// `outlined`: inked and casting shadows if big enough; otherwise flat (ground, water, haze).
    fn shape(&mut self, _paint: Paint, _shape: Shape, _transform: Transform, _outlined: bool) {}
    fn model(&mut self, _model: Model, _transform: Transform) {}
    /// A warm lamp.
    fn light(&mut self, _transform: Transform, _intensity: f32, _range: f32) {}
}

/// Draws nothing: for the colliders alone.
struct NoCanvas;

impl Canvas for NoCanvas {}

/// Builds the city onto `canvas`, and returns its colliders.
pub fn build(canvas: &mut dyn Canvas) -> Vec<Solid> {
    builder(canvas).solids
}

fn builder(canvas: &mut dyn Canvas) -> CityBuilder<'_> {
    let mut builder = CityBuilder::new(canvas);
    CityPlan::town_square().run(&mut builder);
    builder
}

/// What the city is made of, besides its looks: computed once.
struct Frame {
    solids: Vec<Solid>,
    perches: Vec<Vec3>,
}

fn frame() -> &'static Frame {
    static FRAME: OnceLock<Frame> = OnceLock::new();
    FRAME.get_or_init(|| {
        let mut canvas = NoCanvas;
        let builder = builder(&mut canvas);
        Frame {
            solids: builder.solids,
            perches: builder.perches,
        }
    })
}

/// The city's colliders.
pub fn solids() -> &'static [Solid] {
    &frame().solids
}

/// Where birds can land: high edges and rims of the city.
pub fn perches() -> &'static [Vec3] {
    &frame().perches
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A canvas with house variants, like the client's.
    struct WithHouses(Vec<HouseKind>, usize);

    impl Canvas for WithHouses {
        fn houses(&self) -> &[HouseKind] {
            &self.0
        }
        fn model(&mut self, _model: Model, _transform: Transform) {
            self.1 += 1;
        }
    }

    #[test]
    fn the_colliders_do_not_depend_on_the_canvas() {
        let houses = [7.0, 8.5, 10.0]
            .into_iter()
            .flat_map(|width| [false, true].map(|stone| HouseKind { width, stone }))
            .collect();
        let mut canvas = WithHouses(houses, 0);
        assert_eq!(build(&mut canvas), solids());
        assert!(canvas.1 > 200, "only {} models", canvas.1);
    }

    #[test]
    fn there_are_perches_all_over_the_city() {
        let perches = perches();
        assert!(perches.len() > 50, "{} perches", perches.len());
        assert!(
            perches
                .iter()
                .all(|perch| perch.is_finite() && perch.y > 0.5)
        );
        let spread = perches
            .iter()
            .map(|perch| Vec2::new(perch.x, perch.z).length())
            .fold(0.0_f32, f32::max);
        assert!(spread > 60.0, "all within {spread} m");
    }
}
