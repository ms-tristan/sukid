//! What props and items look like.
//!
//! Models are assembled from simple shapes, but those of what players hold and take and of what drives
//! a train, which are Blender's ([`modelled`]). They're only looks: collisions follow the prop's
//! [definition](sukid_shared::props::PropDefinition), which is the same on every side.

use super::render::{Lighting, RetroMaterial, RetroWorld};
use super::textures::{Texture, TextureLibrary};
use bevy::camera::visibility::RenderLayers;
use bevy::math::Isometry3d;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use core::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
use sukid_shared::city::rng::Rng;
use sukid_shared::decorations::DecorationKind;
use sukid_shared::items::ItemKind;
use sukid_shared::pickups::PickupKind;
use sukid_shared::props::{PropKind, PropShape};
use sukid_shared::vehicles::VehicleKind;

/// Where the nozzle of a can of paint is, from its center, in the space of its model.
pub(super) const NOZZLE: Vec3 = Vec3::new(0.0, 0.105, -0.012);

/// The sheet of the map of the lines (see `super::line_map`): its size, and its middle in the prop's frame.
pub(super) const SHEET: Vec2 = Vec2::new(0.98, 0.74);
pub(super) const SHEET_AT: Vec3 = Vec3::new(0.0, 0.24, 0.012);

/// What a part is made of: a texture (if any) tinted by a color.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Look {
    color: Color,
    texture: Option<Texture>,
}

impl Look {
    pub const fn flat(color: Color) -> Self {
        Self {
            color,
            texture: None,
        }
    }

    pub const fn textured(color: Color, texture: Texture) -> Self {
        Self {
            color,
            texture: Some(texture),
        }
    }
}

const WOOD: Look = Look::textured(Color::srgb(1.0, 0.92, 0.82), Texture::Planks);
const DARK_WOOD: Look = Look::textured(Color::srgb(0.6, 0.5, 0.42), Texture::Planks);
const STEEL: Look = Look::textured(Color::linear_rgb(1.5, 1.55, 1.65), Texture::Iron);
const DARK_STEEL: Look = Look::textured(Color::srgb(0.62, 0.64, 0.68), Texture::Iron);
const RED: Look = Look::textured(Color::srgb(0.95, 0.38, 0.30), Texture::Planks);
const ORANGE: Look = Look::flat(Color::srgb(0.95, 0.5, 0.15));
const GREEN: Look = Look::textured(Color::srgb(0.55, 0.75, 0.55), Texture::Planks);
const YELLOW: Look = Look::flat(Color::srgb(0.9, 0.72, 0.15));
/// The metal of the radio's front.
const GUNMETAL: Look = Look::textured(Color::srgb(0.3, 0.31, 0.34), Texture::Iron);
const OLIVE: Look = Look::textured(Color::srgb(0.42, 0.48, 0.3), Texture::Iron);
const WHITE: Look = Look::flat(Color::srgb(0.9, 0.89, 0.85));
// What is held and taken is made of: the photographs of metal and wood are dark, hence colours over 1.
/// Blued steel: the metal of guns, light enough for its edges to be printed in ink.
const BLUED: Look = Look::textured(Color::linear_rgb(0.95, 1.0, 1.15), Texture::Iron);
const WORN: Look = Look::textured(Color::linear_rgb(3.2, 3.15, 3.0), Texture::Iron);
const VARNISH: Look = Look::textured(Color::linear_rgb(2.7, 2.6, 2.3), Texture::Wood);
const BAKELITE: Look = Look::textured(Color::srgb(0.46, 0.24, 0.15), Texture::Paint);
const AMBER_BAKELITE: Look = Look::textured(Color::srgb(0.86, 0.42, 0.16), Texture::Paint);
const TAPE: Look = Look::textured(Color::srgb(0.76, 0.7, 0.54), Texture::Canvas);
const LACQUER: Look = Look::textured(Color::srgb(0.82, 0.2, 0.13), Texture::Paint);
const TIN: Look = Look::textured(Color::srgb(0.5, 0.56, 0.32), Texture::Paint);
const BAND: Look = Look::textured(Color::srgb(0.95, 0.74, 0.18), Texture::Paint);
const COPPER: Look = Look::textured(Color::linear_rgb(2.6, 1.2, 0.6), Texture::Iron);
const ENAMEL: Look = Look::textured(Color::srgb(0.98, 0.96, 0.88), Texture::Paint);
const CROSS: Look = Look::textured(Color::srgb(0.86, 0.12, 0.09), Texture::Paint);
// What drives a train: a workshop's enamel, cast iron, a hot exhaust, rubber, a dial's face.
const MACHINE: Look = Look::textured(Color::srgb(0.44, 0.62, 0.5), Texture::Paint);
const CAST: Look = Look::textured(Color::linear_rgb(1.5, 1.42, 1.3), Texture::Iron);
const EXHAUST: Look = Look::textured(Color::linear_rgb(1.7, 0.95, 0.62), Texture::Iron);
const RUBBER: Look = Look::flat(Color::srgb(0.12, 0.12, 0.125));
/// A lens, coated: violet where it isn't black.
const LENS: Look = Look::flat(Color::srgb(0.2, 0.14, 0.34));
/// The glass of a lamp, which shines while it is on.
const WARM_GLASS: Look = Look::flat(Color::srgb(1.0, 0.93, 0.76));
const DIAL: Look = Look::flat(Color::srgb(0.93, 0.9, 0.8));
// What trains are decorated with: worn fabric, fur, clay, leaves, a lampshade lit from inside.
const FABRIC: Look = Look::textured(Color::srgb(0.55, 0.22, 0.2), Texture::Canvas);
const CUSHION: Look = Look::textured(Color::srgb(0.8, 0.62, 0.4), Texture::Canvas);
const FUR: Look = Look::textured(Color::srgb(0.7, 0.48, 0.28), Texture::Fur);
const TAN: Look = Look::flat(Color::srgb(0.88, 0.75, 0.55));
const CLAY: Look = Look::textured(Color::srgb(0.8, 0.45, 0.3), Texture::Plaster);
const SOIL: Look = Look::textured(Color::srgb(0.4, 0.3, 0.22), Texture::Dirt);
const LEAVES: Look = Look::textured(Color::srgb(0.45, 0.7, 0.35), Texture::Foliage);
const SHADE: Look = Look::flat(Color::srgb(1.0, 0.85, 0.55));
const BLUE: Look = Look::flat(Color::srgb(0.25, 0.35, 0.75));
const BRASS: Look = Look::textured(Color::linear_rgb(1.5, 1.02, 0.38), Texture::Iron);
const SAFE: Look = Look::textured(Color::srgb(0.36, 0.44, 0.38), Texture::Iron);
const AMBER: Look = Look::flat(Color::srgb(1.0, 0.62, 0.15));
const CORRODED: Look = Look::textured(Color::linear_rgb(0.95, 1.5, 2.6), Texture::Rust);
/// What came down from a tunnel's ceiling: rock, the concrete that held it, earth.
const ROCK: Look = Look::textured(Color::srgb(0.74, 0.7, 0.66), Texture::Stone);
const DARK_ROCK: Look = Look::textured(Color::srgb(0.5, 0.47, 0.45), Texture::Stone);
const RUSTED: Look = Look::textured(Color::linear_rgb(1.2, 0.6, 0.38), Texture::Iron);
const LINING: Look = Look::textured(Color::srgb(0.7, 0.71, 0.72), Texture::Concrete);
const PAPER: Look = Look::flat(Color::srgb(0.86, 0.82, 0.7));
const SKIN: Look = Look::flat(Color::srgb(0.95, 0.75, 0.62));

/// A shape of a model, centered on `center` and turned by `rotation`, in the local space of the
/// prop.
pub(super) struct Part {
    shape: PartShape,
    center: Vec3,
    rotation: Quat,
    look: Look,
    finish: Finish,
}

pub(super) enum PartShape {
    Cuboid(Vec3),
    Sphere {
        radius: f32,
    },
    Cylinder {
        radius: f32,
        height: f32,
    },
    /// Narrower at the bottom.
    Frustum {
        bottom: f32,
        top: f32,
        height: f32,
    },
    /// A sphere stretched to these radii.
    Ellipsoid(Vec3),
    /// Pointing up.
    Cone {
        radius: f32,
        height: f32,
    },
}

pub(super) enum Finish {
    /// Lit like the rest of the world.
    Matte,
    /// A light source.
    Glowing,
}

impl Part {
    pub fn new(shape: PartShape, center: Vec3, look: Look) -> Self {
        Self {
            shape,
            center,
            rotation: Quat::IDENTITY,
            look,
            finish: Finish::Matte,
        }
    }

    pub fn finish(self, finish: Finish) -> Self {
        Self { finish, ..self }
    }

    pub fn rotated(self, rotation: Quat) -> Self {
        Self { rotation, ..self }
    }

    /// The same part, `factor` times bigger, as far from the origin.
    pub fn scaled(self, factor: f32) -> Self {
        let shape = match self.shape {
            PartShape::Cuboid(size) => PartShape::Cuboid(size * factor),
            PartShape::Sphere { radius } => PartShape::Sphere {
                radius: radius * factor,
            },
            PartShape::Cylinder { radius, height } => PartShape::Cylinder {
                radius: radius * factor,
                height: height * factor,
            },
            PartShape::Frustum {
                bottom,
                top,
                height,
            } => PartShape::Frustum {
                bottom: bottom * factor,
                top: top * factor,
                height: height * factor,
            },
            PartShape::Ellipsoid(radii) => PartShape::Ellipsoid(radii * factor),
            PartShape::Cone { radius, height } => PartShape::Cone {
                radius: radius * factor,
                height: height * factor,
            },
        };
        Self {
            shape,
            center: self.center * factor,
            ..self
        }
    }

    /// The same part, in the space of a body part posed at `frame`: models of creatures are
    /// drawn in the creature's space, then cut into the parts of its body.
    pub fn relative_to(self, frame: Isometry3d) -> Self {
        let local = frame.inverse() * Isometry3d::new(self.center, self.rotation);
        Self {
            center: local.translation.into(),
            rotation: local.rotation,
            ..self
        }
    }

    /// The shape of the prop itself.
    fn whole(kind: PropKind, look: Look) -> Self {
        let shape = match kind.definition().shape {
            PropShape::Cuboid { size } | PropShape::Basket { size, .. } => PartShape::Cuboid(size),
            PropShape::Sphere { radius } => PartShape::Sphere { radius },
            PropShape::Cylinder { radius, height } => PartShape::Cylinder { radius, height },
            PropShape::Capsule { radius, length } => PartShape::Cylinder {
                radius,
                height: length + 2.0 * radius,
            },
        };
        Self::new(shape, Vec3::ZERO, look)
    }

    pub fn cuboid(size: Vec3, center: Vec3, look: Look) -> Self {
        Self::new(PartShape::Cuboid(size), center, look)
    }

    pub fn ball(radius: f32, center: Vec3, look: Look) -> Self {
        Self::new(PartShape::Sphere { radius }, center, look)
    }

    pub fn cylinder(radius: f32, height: f32, center: Vec3, look: Look) -> Self {
        Self::new(PartShape::Cylinder { radius, height }, center, look)
    }

    fn mesh(&self) -> Mesh {
        match self.shape {
            PartShape::Cuboid(size) => Cuboid::from_size(size).into(),
            PartShape::Sphere { radius } => Sphere::new(radius).into(),
            PartShape::Cylinder { radius, height } => Cylinder::new(radius, height).into(),
            PartShape::Frustum {
                bottom,
                top,
                height,
            } => ConicalFrustum {
                radius_top: top,
                radius_bottom: bottom,
                height,
            }
            .into(),
            PartShape::Ellipsoid(radii) => Sphere::new(1.0).mesh().uv(10, 7).scaled_by(radii),
            PartShape::Cone { radius, height } => {
                Cone { radius, height }.mesh().resolution(8).into()
            }
        }
    }

    fn material(&self, world: &RetroWorld, textures: &TextureLibrary) -> RetroMaterial {
        let lighting = match self.finish {
            Finish::Matte => Lighting::Moving,
            Finish::Glowing => Lighting::Fullbright,
        };
        world
            .material(self.look.color, lighting)
            .with_texture(self.look.texture.map(|texture| textures.get(texture)))
            .with_finish_of(self.look.texture)
    }
}

/// A thin band around a box, at some height.
fn band(width: f32, height: f32, y: f32, look: Look) -> Part {
    Part::cuboid(Vec3::new(width, height, width), Vec3::Y * y, look)
}

/// The zone of a Blender model that shines, if it has one.
const LIT: &str = "lit";

/// What a zone of a Blender model is made of, by the zone's name.
type Zone = (&'static str, Look);

/// Blender models (`models/items/<name>.glb`, by `tools/blender/items.py`): their names, and what their
/// zones are made of, in the order the file has them.
mod zones {
    use super::*;
    pub const STEEL: Zone = ("steel", BLUED);
    pub const BRIGHT: Zone = ("bright", WORN);
    pub const BORE: Zone = ("bore", Look::flat(Color::BLACK));
    pub const CLOTH: Zone = ("cloth", TAPE);
    pub const PAINT: Zone = ("paint", MACHINE);
    pub const ENAMELLED: Zone = ("red", LACQUER);
    pub const BRASS: Zone = ("brass", super::BRASS);
    pub const COPPER: Zone = ("copper", super::COPPER);
}

/// What moves on a prop: a model of its own, around its pivot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Piece {
    /// The flywheel an engine turns, around `z`.
    EngineWheel,
    /// The lever of an engine, upright at stop, thrown along `x`.
    EngineLever,
    /// The bells of a horn, from where its chambers let the air out, along `x`.
    HornBells,
}

impl Piece {
    #[cfg(test)]
    const ALL: [Self; 3] = [Self::EngineWheel, Self::EngineLever, Self::HornBells];

    fn model(self) -> (&'static str, &'static [Zone]) {
        use zones::*;
        const MOVED: &[Zone] = &[STEEL, BRIGHT, ENAMELLED];
        match self {
            Self::EngineWheel => ("engine_wheel", MOVED),
            Self::EngineLever => ("engine_lever", MOVED),
            Self::HornBells => ("horn_bells", &[BRASS, BORE, STEEL]),
        }
    }

    pub fn load(self, world: &mut World) -> Vec<PartAssets> {
        let (name, zones) = self.model();
        load(name, zones, world)
    }
}

/// The props with a Blender model.
fn modelled(kind: PropKind) -> Option<(&'static str, &'static [Zone])> {
    use zones::{BORE, BRIGHT, CLOTH, STEEL};
    Some(match kind {
        PropKind::Engine => {
            let zones = &[
                zones::PAINT,
                ("cast", CAST),
                STEEL,
                BRIGHT,
                zones::ENAMELLED,
                zones::BRASS,
                zones::COPPER,
                ("rust", EXHAUST),
                ("rubber", RUBBER),
                ("dial", DIAL),
                BORE,
            ];
            ("engine", zones)
        }
        PropKind::Horn => {
            let zones = &[zones::PAINT, STEEL, BRIGHT, zones::BRASS, zones::COPPER];
            ("horn", zones)
        }
        PropKind::Battery => {
            let zones = &[
                zones::PAINT,
                STEEL,
                BRIGHT,
                zones::ENAMELLED,
                zones::BRASS,
                zones::COPPER,
                ("rubber", RUBBER),
                BORE,
            ];
            ("battery", zones)
        }
        PropKind::Item(ItemKind::Rifle) => {
            let zones = &[
                STEEL,
                BRIGHT,
                BORE,
                ("wood", VARNISH),
                ("bakelite", BAKELITE),
                ("magazine", AMBER_BAKELITE),
                CLOTH,
            ];
            ("rifle", zones)
        }
        PropKind::Item(ItemKind::Pistol) => {
            ("pistol", &[STEEL, BRIGHT, BORE, ("bakelite", BAKELITE)])
        }
        PropKind::Item(ItemKind::Bat) => ("bat", &[("wood", VARNISH), CLOTH, STEEL, BRIGHT]),
        PropKind::Item(ItemKind::Hammer) => {
            let zones = &[("wood", VARNISH), ("paint", LACQUER), BRIGHT, STEEL, CLOTH];
            ("hammer", zones)
        }
        PropKind::Item(ItemKind::Part) => {
            let zones = &[
                STEEL,
                BRIGHT,
                zones::BRASS,
                zones::COPPER,
                zones::ENAMELLED,
                ("rubber", RUBBER),
            ];
            ("part", zones)
        }
        PropKind::Item(ItemKind::Camera) => {
            let zones = &[
                BRIGHT,
                STEEL,
                ("leather", RUBBER),
                BORE,
                ("glass", LENS),
                ("lamp", ENAMEL),
                zones::ENAMELLED,
                CLOTH,
            ];
            ("camera", zones)
        }
        PropKind::Item(ItemKind::Flashlight) => {
            let zones = &[
                zones::PAINT,
                BRIGHT,
                STEEL,
                ("rubber", RUBBER),
                BORE,
                CLOTH,
                (LIT, WARM_GLASS),
            ];
            ("flashlight", zones)
        }
        PropKind::Pickup(PickupKind::Ammo) => {
            let zones = &[
                ("tin", TIN),
                ("band", BAND),
                STEEL,
                zones::BRASS,
                zones::COPPER,
                CLOTH,
            ];
            ("ammo", zones)
        }
        PropKind::Pickup(PickupKind::FirstAid) => {
            let zones = &[("enamel", ENAMEL), STEEL, ("cross", CROSS), CLOTH];
            ("first_aid", zones)
        }
        _ => return None,
    })
}

fn parts(kind: PropKind) -> Vec<Part> {
    match kind {
        // Bodies are drawn with the model of who they were (see `super::corpses` and
        // `super::npcs::looks`).
        PropKind::Body(_) => Vec::new(),
        // Never drawn without its Blender model.
        PropKind::Item(ItemKind::Camera) => Vec::new(),
        // Vehicles are Blender models (see `super::vehicles`): these boxes only stand in for one
        // in the editor's drawer, whose pictures are taken before the models are loaded.
        PropKind::Vehicle(vehicle) => vehicle_stand_in(vehicle),
        PropKind::Crate => vec![
            Part::whole(kind, WOOD),
            band(0.82, 0.1, 0.34, DARK_WOOD),
            band(0.82, 0.1, -0.34, DARK_WOOD),
        ],
        PropKind::Barrel => vec![
            Part::whole(kind, RED),
            Part::cylinder(0.365, 0.05, Vec3::Y * 0.3, DARK_STEEL),
            Part::cylinder(0.365, 0.05, Vec3::Y * -0.3, DARK_STEEL),
            Part::cylinder(0.3, 0.01, Vec3::Y * 0.5, DARK_STEEL),
        ],
        // The stripes show how it rolls.
        PropKind::Ball => vec![
            Part::whole(kind, ORANGE),
            Part::cylinder(0.302, 0.05, Vec3::ZERO, DARK_STEEL),
        ],
        PropKind::Plank => vec![Part::whole(kind, WOOD)],
        PropKind::HeavyCrate => vec![
            Part::whole(kind, GREEN),
            band(1.12, 0.12, 0.48, DARK_STEEL),
            band(1.12, 0.12, -0.48, DARK_STEEL),
            band(1.11, 0.14, 0.0, YELLOW),
        ],
        PropKind::SteelBlock => vec![Part::whole(kind, STEEL)],
        PropKind::Samovar => samovar(),
        // Its door faces `+Z`: a dial, a handle, hinges, a maker's plate.
        PropKind::Strongbox => vec![
            Part::whole(kind, SAFE),
            Part::cuboid(
                Vec3::new(0.62, 0.8, 0.02),
                Vec3::new(0.0, 0.0, 0.355),
                DARK_STEEL,
            ),
            Part::cuboid(Vec3::new(0.56, 0.74, 0.03), Vec3::new(0.0, 0.0, 0.36), SAFE),
            Part::cylinder(0.07, 0.05, Vec3::new(-0.08, 0.12, 0.385), STEEL)
                .rotated(Quat::from_rotation_x(FRAC_PI_2)),
            Part::cuboid(
                Vec3::new(0.24, 0.035, 0.04),
                Vec3::new(-0.06, -0.08, 0.4),
                BRASS,
            ),
            Part::cuboid(
                Vec3::new(0.05, 0.14, 0.05),
                Vec3::new(0.29, 0.25, 0.37),
                STEEL,
            ),
            Part::cuboid(
                Vec3::new(0.05, 0.14, 0.05),
                Vec3::new(0.29, -0.25, 0.37),
                STEEL,
            ),
            Part::cuboid(
                Vec3::new(0.2, 0.07, 0.01),
                Vec3::new(-0.08, 0.29, 0.378),
                BRASS,
            ),
        ],
        PropKind::Rockfall => rockfall(kind.definition().shape.size()),
        PropKind::Decoration(decoration) => decoration_parts(decoration),
        // Modelled (see `modelled`).
        PropKind::Item(
            ItemKind::Bat
            | ItemKind::Hammer
            | ItemKind::Pistol
            | ItemKind::Rifle
            | ItemKind::Part
            | ItemKind::Flashlight,
        )
        | PropKind::Pickup(_)
        | PropKind::Engine
        | PropKind::Horn
        | PropKind::Battery => Vec::new(),
        // Drawn as the trains are (see `handcar`, `charger` and `merchant`).
        PropKind::Axle
        | PropKind::Pallet
        | PropKind::Pump
        | PropKind::Headlamp
        | PropKind::Side
        | PropKind::Telephone
        | PropKind::Breaker
        | PropKind::Shutter
        | PropKind::Trolley
        | PropKind::Fuse
        | PropKind::FuseBoard
        | PropKind::GateLeaf
        | PropKind::Upgrade(_)
        | PropKind::Charger => Vec::new(),
        // Upright, its nozzle facing `-Z`: where it sprays from is `held_items::NOZZLE`.
        PropKind::Item(ItemKind::Spray(paint)) => {
            let paint = Look::flat(super::paint::color(paint));
            vec![
                Part::cylinder(0.033, 0.15, Vec3::Y * -0.025, DARK_STEEL),
                Part::cylinder(0.034, 0.07, Vec3::Y * -0.03, paint),
                Part::new(
                    PartShape::Frustum {
                        bottom: 0.033,
                        top: 0.018,
                        height: 0.03,
                    },
                    Vec3::Y * 0.065,
                    DARK_STEEL,
                ),
                Part::cylinder(0.02, 0.03, Vec3::Y * 0.09, paint),
                Part::cuboid(Vec3::new(0.012, 0.012, 0.016), NOZZLE, WHITE),
            ]
        }
        // Lying, its open end along `-Z`: a loudspeaker's horn on its ribbed hose.
        PropKind::Item(ItemKind::Throat) => {
            let along = Quat::from_rotation_x(FRAC_PI_2);
            let ring = |z: f32, radius: f32| {
                Part::cylinder(radius, 0.022, Vec3::Z * z, WORN).rotated(along)
            };
            vec![
                Part::cylinder(0.034, 0.26, Vec3::Z * 0.04, CORRODED).rotated(along),
                Part::new(
                    PartShape::Frustum {
                        bottom: 0.074,
                        top: 0.034,
                        height: 0.09,
                    },
                    Vec3::Z * -0.133,
                    CORRODED,
                )
                .rotated(along),
                Part::cylinder(0.058, 0.004, Vec3::Z * -0.178, RUBBER).rotated(along),
                ring(-0.075, 0.046),
                ring(-0.03, 0.042),
                ring(0.015, 0.042),
                ring(0.06, 0.042),
                ring(0.105, 0.042),
                // Torn off there, its wires bare.
                Part::cuboid(
                    Vec3::new(0.03, 0.05, 0.05),
                    Vec3::new(0.018, -0.02, 0.15),
                    COPPER,
                ),
                Part::cuboid(
                    Vec3::new(0.02, 0.03, 0.04),
                    Vec3::new(-0.022, 0.01, 0.155),
                    RUBBER,
                ),
            ]
        }
    }
}

/// A station's samovar, from its foot to its teapot: a square base on four feet, a turned stem, the
/// urn and its shoulders, two handles, a tap towards `+Z`, the crown and the pot keeping warm on it.
fn samovar() -> Vec<Part> {
    let frustum = |bottom, top, height, y, look| {
        let shape = PartShape::Frustum {
            bottom,
            top,
            height,
        };
        Part::new(shape, Vec3::Y * y, look)
    };
    let mut parts = vec![
        Part::cuboid(Vec3::new(0.36, 0.05, 0.36), Vec3::Y * -0.47, BRASS),
        // The fire in its stem, behind the bars that hold the urn.
        Part::cylinder(0.1, 0.08, Vec3::Y * -0.41, AMBER).finish(Finish::Glowing),
        Part::cylinder(0.17, 0.02, Vec3::Y * -0.365, DARK_STEEL),
        frustum(0.17, 0.3, 0.42, -0.145, BRASS),
        Part::cylinder(0.305, 0.03, Vec3::Y * 0.075, STEEL),
        frustum(0.3, 0.16, 0.1, 0.14, BRASS),
        Part::cylinder(0.09, 0.09, Vec3::Y * 0.23, DARK_STEEL),
        Part::cylinder(0.15, 0.02, Vec3::Y * 0.285, BRASS),
        // The teapot: its belly, its lid, its spout.
        Part::new(
            PartShape::Ellipsoid(Vec3::new(0.12, 0.09, 0.12)),
            Vec3::Y * 0.37,
            WHITE,
        ),
        Part::new(PartShape::Sphere { radius: 0.03 }, Vec3::Y * 0.475, RED),
        Part::cylinder(0.016, 0.14, Vec3::new(0.14, 0.4, 0.0), WHITE)
            .rotated(Quat::from_rotation_z(-0.9)),
        // The tap and its key.
        Part::cylinder(0.022, 0.16, Vec3::new(0.0, -0.22, 0.27), BRASS)
            .rotated(Quat::from_rotation_x(FRAC_PI_2)),
        Part::cuboid(
            Vec3::new(0.09, 0.025, 0.025),
            Vec3::new(0.0, -0.17, 0.32),
            DARK_WOOD,
        ),
    ];
    for bar in 0..8 {
        let around = Quat::from_rotation_y(bar as f32 * FRAC_PI_4);
        let at = around * Vec3::new(0.115, -0.41, 0.0);
        parts.push(Part::cuboid(Vec3::new(0.025, 0.08, 0.04), at, BRASS).rotated(around));
    }
    for side in [-1.0, 1.0] {
        let x = 0.32 * side;
        parts.push(Part::cuboid(
            Vec3::new(0.025, 0.14, 0.05),
            Vec3::new(x + 0.03 * side, 0.0, 0.0),
            DARK_WOOD,
        ));
        for y in [-0.07, 0.07] {
            parts.push(Part::cuboid(
                Vec3::new(0.09, 0.02, 0.03),
                Vec3::new(x, y, 0.0),
                BRASS,
            ));
        }
        for z in [-0.14, 0.14] {
            parts.push(Part::new(
                PartShape::Sphere { radius: 0.035 },
                Vec3::new(0.14 * side, -0.5, z),
                BRASS,
            ));
        }
    }
    parts
}

/// A rockfall filling a box of `size`, across `z`: earth behind courses of rocks and pieces of the lining,
/// steeper than they would lie, scree at its feet on both sides. What sticks out of the tunnel's walls is
/// in the ground.
fn rockfall(size: Vec3) -> Vec<Part> {
    const COURSES: usize = 5;
    const ACROSS: usize = 5;
    // Any seed: every rockfall is the same one, turned.
    let mut rng = Rng::new(11);
    let mut parts = vec![Part::cuboid(
        size * Vec3::new(0.7, 1.0, 1.0),
        Vec3::ZERO,
        SOIL,
    )];
    let (high, wide) = (size.y / COURSES as f32, size.z / ACROSS as f32);
    let turn = |rng: &mut Rng, most: f32| {
        let mut angle = || rng.range(-most, most);
        Quat::from_euler(EulerRot::YXZ, angle(), angle(), angle())
    };
    for side in [-1.0, 1.0] {
        for course in 0..COURSES {
            // Its feet further out than its top.
            let face = size.x / 2.0 + 0.25 - 0.13 * course as f32;
            for i in 0..ACROSS {
                let shift = if course % 2 == 0 { 0.0 } else { 0.5 };
                let block = Vec3::new(
                    rng.range(0.9, 1.3),
                    high * rng.range(0.95, 1.35),
                    wide * rng.range(0.8, 1.25),
                );
                let at = Vec3::new(
                    side * (face - block.x / 2.0 + rng.range(-0.12, 0.12)),
                    (course as f32 + 0.5) * high - size.y / 2.0,
                    (i as f32 + 0.5 + shift) * wide - size.z / 2.0,
                );
                let look = match rng.pick(4) {
                    0 => LINING,
                    1 => DARK_ROCK,
                    _ => ROCK,
                };
                parts.push(Part::cuboid(block, at, look).rotated(turn(&mut rng, 0.45)));
            }
        }
        // Two slabs of the ceiling, their bars showing, and what rolled down.
        for (z, lean) in [(-1.5, 0.75), (1.3, -0.6)] {
            let at = Vec3::new(side * (size.x / 2.0 + 0.2), z * 0.4 - 0.5, z);
            let slab = Quat::from_euler(EulerRot::ZXY, side * 0.5, lean, 0.0);
            parts.push(Part::cuboid(Vec3::new(0.28, 2.0, 1.3), at, LINING).rotated(slab));
            for bar in [-0.4, 0.0, 0.35] {
                let end = at + slab * Vec3::new(0.0, 1.15, bar);
                parts.push(Part::cylinder(0.018, 0.7, end, RUSTED).rotated(slab));
            }
        }
        for _ in 0..9 {
            let stone = Vec3::splat(rng.range(0.14, 0.42)) * Vec3::new(1.0, 0.7, 1.2);
            let at = Vec3::new(
                side * (size.x / 2.0 + rng.range(0.2, 0.9)),
                stone.y * 0.35 - size.y / 2.0,
                rng.range(-0.45, 0.45) * size.z,
            );
            parts.push(Part::cuboid(stone, at, ROCK).rotated(turn(&mut rng, 0.9)));
        }
    }
    parts
}

/// The four lamps of a car of this `size`, lit, a hair out of its body.
pub(super) fn alarm_lamps(size: Vec3) -> Vec<Part> {
    let mut lamps = Vec::new();
    for x in [-1.0, 1.0] {
        for z in [-1.0, 1.0] {
            let at = Vec3::new(x * size.x * 0.38, -size.y * 0.06, z * (size.z / 2.0 + 0.01));
            lamps
                .push(Part::cuboid(Vec3::new(0.26, 0.16, 0.05), at, AMBER).finish(Finish::Glowing));
        }
    }
    lamps
}

/// A vehicle as a few boxes and its wheels: its body, its cab, the glass round it.
fn vehicle_stand_in(vehicle: VehicleKind) -> Vec<Part> {
    let size = vehicle.size();
    let (paint, cab_z, cab_length) = match vehicle {
        VehicleKind::Zhiguli => (Color::srgb(0.9, 0.84, 0.68), -0.05, 0.5),
        VehicleKind::Lorry => (Color::srgb(0.46, 0.6, 0.74), 0.22, 0.25),
    };
    let paint = Look::textured(paint, Texture::Paint);
    let glass = Look::flat(Color::srgb(0.3, 0.36, 0.42));
    let tyre = Look::flat(Color::srgb(0.13, 0.13, 0.14));
    let mut parts = vec![
        Part::cuboid(
            Vec3::new(size.x, size.y * 0.38, size.z),
            Vec3::new(0.0, -size.y * 0.09, 0.0),
            paint,
        ),
        Part::cuboid(
            Vec3::new(size.x * 0.86, size.y * 0.4, size.z * cab_length),
            Vec3::new(0.0, size.y * 0.3, size.z * cab_z),
            paint,
        ),
        Part::cuboid(
            Vec3::new(size.x * 0.88, size.y * 0.26, size.z * cab_length * 0.9),
            Vec3::new(0.0, size.y * 0.3, size.z * cab_z),
            glass,
        ),
    ];
    let radius = size.y * 0.21;
    for x in [-1.0, 1.0] {
        for z in [-1.0, 1.0] {
            let at = Vec3::new(x * size.x * 0.42, -size.y / 2.0 + radius, z * size.z * 0.3);
            parts.push(
                Part::cylinder(radius, size.x * 0.16, at, tyre)
                    .rotated(Quat::from_rotation_z(FRAC_PI_2)),
            );
        }
    }
    parts
}

/// What a part that shines is made of, and once its lamp is out (see `super::carried_lamps`).
#[derive(Component, Clone)]
pub(super) struct Shining {
    pub on: Handle<RetroMaterial>,
    pub off: Handle<RetroMaterial>,
}

/// A part of a model, ready to be drawn.
pub(super) struct PartAssets {
    mesh: Handle<Mesh>,
    material: Handle<RetroMaterial>,
    /// If it shines.
    shining: Option<Shining>,
    center: Vec3,
    rotation: Quat,
}

/// A decoration, around its middle; each one faces `+Z`.
fn decoration_parts(decoration: DecorationKind) -> Vec<Part> {
    let sphere = |radius, center, look| Part::new(PartShape::Sphere { radius }, center, look);
    match decoration {
        DecorationKind::Armchair => vec![
            Part::cuboid(Vec3::new(0.8, 0.35, 0.8), Vec3::Y * -0.275, FABRIC),
            Part::cuboid(
                Vec3::new(0.8, 0.55, 0.18),
                Vec3::new(0.0, 0.175, -0.31),
                FABRIC,
            ),
            Part::cuboid(
                Vec3::new(0.15, 0.25, 0.62),
                Vec3::new(-0.325, 0.025, 0.09),
                FABRIC,
            ),
            Part::cuboid(
                Vec3::new(0.15, 0.25, 0.62),
                Vec3::new(0.325, 0.025, 0.09),
                FABRIC,
            ),
            Part::cuboid(
                Vec3::new(0.5, 0.08, 0.6),
                Vec3::new(0.0, -0.06, 0.08),
                CUSHION,
            ),
        ],
        DecorationKind::StandingLamp => vec![
            Part::cylinder(0.18, 0.04, Vec3::Y * -0.78, DARK_STEEL),
            Part::cylinder(0.02, 1.25, Vec3::Y * -0.15, DARK_STEEL),
            Part::new(
                PartShape::Frustum {
                    bottom: 0.22,
                    top: 0.13,
                    height: 0.32,
                },
                Vec3::Y * 0.62,
                SHADE,
            )
            .finish(Finish::Glowing),
        ],
        DecorationKind::PottedPlant => vec![
            Part::new(
                PartShape::Frustum {
                    bottom: 0.16,
                    top: 0.22,
                    height: 0.35,
                },
                Vec3::Y * -0.275,
                CLAY,
            ),
            Part::cylinder(0.2, 0.02, Vec3::Y * -0.09, SOIL),
            Part::new(
                PartShape::Ellipsoid(Vec3::new(0.24, 0.28, 0.24)),
                Vec3::Y * 0.15,
                LEAVES,
            ),
            sphere(0.12, Vec3::new(0.08, 0.33, -0.04), LEAVES),
        ],
        DecorationKind::TeddyBear => vec![
            Part::new(
                PartShape::Ellipsoid(Vec3::new(0.15, 0.14, 0.12)),
                Vec3::Y * -0.08,
                FUR,
            ),
            sphere(0.1, Vec3::Y * 0.12, FUR),
            sphere(0.035, Vec3::new(-0.07, 0.2, 0.0), FUR),
            sphere(0.035, Vec3::new(0.07, 0.2, 0.0), FUR),
            sphere(0.04, Vec3::new(0.0, 0.1, 0.09), TAN),
            sphere(0.05, Vec3::new(-0.08, -0.18, 0.06), FUR),
            sphere(0.05, Vec3::new(0.08, -0.18, 0.06), FUR),
        ],
        // Its case, its panel with two dials and a lamp, its handset on top, its aerial.
        DecorationKind::Radio => vec![
            Part::cuboid(Vec3::new(0.45, 0.35, 0.22), Vec3::Z * -0.01, OLIVE),
            Part::cuboid(
                Vec3::new(0.39, 0.29, 0.02),
                Vec3::new(0.0, 0.0, 0.11),
                GUNMETAL,
            ),
            Part::cylinder(0.05, 0.02, Vec3::new(-0.1, 0.05, 0.125), WHITE)
                .rotated(Quat::from_rotation_x(FRAC_PI_2)),
            Part::cylinder(0.035, 0.03, Vec3::new(0.04, 0.05, 0.125), DARK_STEEL)
                .rotated(Quat::from_rotation_x(FRAC_PI_2)),
            Part::cuboid(
                Vec3::new(0.03, 0.03, 0.02),
                Vec3::new(0.14, 0.08, 0.125),
                AMBER,
            )
            .finish(Finish::Glowing),
            Part::cuboid(
                Vec3::new(0.3, 0.06, 0.02),
                Vec3::new(0.0, -0.08, 0.12),
                DARK_STEEL,
            ),
            Part::cuboid(
                Vec3::new(0.22, 0.04, 0.05),
                Vec3::new(-0.05, 0.195, 0.0),
                GUNMETAL,
            ),
            Part::cylinder(0.006, 0.9, Vec3::new(0.19, 0.6, -0.08), STEEL),
        ],
        // A sheet pinned on a board between two posts, the lines on it drawn by `super::line_map`.
        DecorationKind::LineMap => {
            let (wide, high) = (SHEET.x + 0.06, SHEET.y + 0.06);
            let mut parts = vec![
                Part::cuboid(
                    Vec3::new(wide, high, 0.03),
                    SHEET_AT - Vec3::Z * 0.018,
                    WOOD,
                ),
                Part::cuboid(SHEET.extend(0.004), SHEET_AT - Vec3::Z * 0.002, PAPER),
                Part::cuboid(Vec3::new(0.98, 0.05, 0.04), Vec3::Y * -0.42, DARK_WOOD),
            ];
            for side in [-1.0, 1.0] {
                let x = side * 0.52;
                let post = Vec3::new(0.05, 1.32, 0.05);
                parts.push(Part::cuboid(post, Vec3::new(x, 0.015, -0.02), DARK_WOOD));
                let foot = Vec3::new(0.06, 0.05, 0.5);
                parts.push(Part::cuboid(foot, Vec3::new(x, -0.65, 0.0), DARK_WOOD));
                for up in [-1.0, 1.0] {
                    let corner = Vec2::new(side, up) * (SHEET / 2.0 - Vec2::splat(0.02));
                    parts.push(sphere(0.009, SHEET_AT + corner.extend(0.003), BRASS));
                }
            }
            parts
        }
        DecorationKind::Gnome => vec![
            Part::new(
                PartShape::Frustum {
                    bottom: 0.12,
                    top: 0.09,
                    height: 0.2,
                },
                Vec3::Y * -0.125,
                BLUE,
            ),
            sphere(0.07, Vec3::Y * 0.02, SKIN),
            Part::new(
                PartShape::Cone {
                    radius: 0.07,
                    height: 0.12,
                },
                Vec3::new(0.0, -0.03, 0.04),
                WHITE,
            )
            .rotated(Quat::from_rotation_x(PI)),
            Part::new(
                PartShape::Cone {
                    radius: 0.085,
                    height: 0.16,
                },
                Vec3::Y * 0.145,
                RED,
            ),
        ],
    }
}

/// The lever of a junction's switch, from its pivot up: its shaft and its knob.
pub(super) fn lever() -> Vec<Part> {
    vec![
        Part::cylinder(0.02, 0.4, Vec3::Y * 0.2, DARK_STEEL),
        Part::cuboid(Vec3::splat(0.08), Vec3::Y * 0.42, RED),
    ]
}

/// The stand of a junction's switch (see `super::switches`), from its foot: what its lever moves is
/// in the box.
pub(super) fn switch_stand() -> Vec<Part> {
    vec![
        Part::cuboid(Vec3::new(0.3, 0.5, 0.3), Vec3::Y * 0.25, YELLOW),
        Part::cuboid(Vec3::new(0.34, 0.06, 0.34), Vec3::Y * 0.52, DARK_STEEL),
    ]
}

/// What holds the introduction's car up (see `super::introduction`): a hook, and a meter of cable.
pub(super) fn hook() -> Vec<Part> {
    vec![
        Part::cuboid(Vec3::new(0.2, 0.26, 0.12), Vec3::Y * 0.13, YELLOW),
        Part::cuboid(Vec3::new(0.12, 0.3, 0.16), Vec3::NEG_Y * 0.1, DARK_STEEL),
    ]
}

pub(super) fn cable() -> Vec<Part> {
    vec![Part::cylinder(0.025, 1.0, Vec3::Y * 0.5, DARK_STEEL)]
}

/// The lamp over a train's brake, facing out along `x`: red once it is on.
pub(super) fn warning_lamp() -> Vec<Part> {
    let across = Quat::from_rotation_z(FRAC_PI_2);
    let glass = Look::flat(Color::srgb(0.95, 0.12, 0.07));
    vec![
        Part::cylinder(0.022, 0.016, Vec3::ZERO, glass)
            .rotated(across)
            .finish(Finish::Glowing),
    ]
}

/// The light in the slot of a battery's gauge, full, from its foot up.
pub(super) fn gauge() -> Vec<Part> {
    let size = Vec3::new(0.036, 0.2, 0.004);
    let light = Look::flat(Color::srgb(0.72, 0.95, 0.36));
    vec![Part::cuboid(size, Vec3::Y * size.y / 2.0, light).finish(Finish::Glowing)]
}

/// One of its blades, from its heel along `x`: a rail worn bright, a hair over the others it meets.
pub(super) fn switch_blade() -> Vec<Part> {
    use sukid_shared::city::tunnel::{BLADE, RAIL_TOP};
    let size = Vec3::new(BLADE, 0.12, 0.08);
    let middle = Vec3::new(BLADE / 2.0, RAIL_TOP + 0.004 - size.y / 2.0, 0.0);
    vec![Part::cuboid(size, middle, STEEL)]
}

/// The meshes of a Blender model, one a zone, and their materials.
fn load(name: &str, zones: &[Zone], world: &mut World) -> Vec<PartAssets> {
    (zones.iter().enumerate())
        .map(|(primitive, &(zone, look))| {
            let mesh = GltfAssetLabel::Primitive { mesh: 0, primitive };
            let mesh = mesh.from_asset(format!("models/items/{name}.glb"));
            // Only its material is taken of it: the shape is the file's.
            let part = Part::new(PartShape::Cuboid(Vec3::ONE), Vec3::ZERO, look);
            let part = part.finish(match zone {
                LIT => Finish::Glowing,
                _ => Finish::Matte,
            });
            let mut assets = prepare(vec![part], world).remove(0);
            assets.mesh = world.resource::<AssetServer>().load(mesh);
            assets
        })
        .collect()
}

/// Makes the meshes and materials of a model's parts.
pub(super) fn prepare(parts: Vec<Part>, world: &mut World) -> Vec<PartAssets> {
    parts
        .into_iter()
        .map(|part| {
            let mut material = |part: &Part| {
                let material = part.material(
                    world.resource::<RetroWorld>(),
                    world.resource::<TextureLibrary>(),
                );
                world.resource_mut::<Assets<RetroMaterial>>().add(material)
            };
            let (center, rotation) = (part.center, part.rotation);
            let mesh = part.mesh();
            let on = material(&part);
            let shining = matches!(part.finish, Finish::Glowing).then(|| Shining {
                on: on.clone(),
                off: material(&part.finish(Finish::Matte)),
            });
            PartAssets {
                mesh: world.resource_mut::<Assets<Mesh>>().add(mesh),
                material: on,
                shining,
                center,
                rotation,
            }
        })
        .collect()
}

/// The same, those that look the same in one mesh: for a model of many small parts.
pub(super) fn merged(parts: Vec<Part>, world: &mut World) -> Vec<PartAssets> {
    let mut whole: Vec<(Part, Mesh)> = Vec::new();
    for part in parts {
        let placed = Transform::from_translation(part.center).with_rotation(part.rotation);
        let mesh = part.mesh().transformed_by(placed);
        match whole.iter_mut().find(|(other, _)| other.look == part.look) {
            Some((_, all)) => {
                if let Err(error) = all.merge(&mesh) {
                    error!("A part of a model is left out: {error}");
                }
            }
            None => whole.push((part, mesh)),
        }
    }
    let (looks, meshes): (Vec<Part>, Vec<Mesh>) = whole.into_iter().unzip();
    let looks = looks.into_iter().map(|part| Part {
        center: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        ..part
    });
    let mut assets = prepare(looks.collect(), world);
    for (part, mesh) in assets.iter_mut().zip(meshes) {
        part.mesh = world.resource_mut::<Assets<Mesh>>().add(mesh);
    }
    assets
}

/// Adds the parts of a model to `parent`, which must have a `Transform` and a `Visibility`.
pub(super) fn attach(
    commands: &mut Commands,
    parent: Entity,
    parts: &[PartAssets],
    style: &ModelStyle,
) {
    for part in parts {
        let mut drawn = commands.spawn((
            ChildOf(parent),
            Mesh3d(part.mesh.clone()),
            MeshMaterial3d(part.material.clone()),
            Transform::from_translation(part.center).with_rotation(part.rotation),
            style.layers.clone(),
        ));
        if let Some(shining) = &part.shining {
            drawn.insert(shining.clone());
        }
    }
}

/// The models of every kind of prop: the ones of a kind share their meshes and materials.
#[derive(Resource)]
pub(super) struct Models(HashMap<PropKind, Vec<PartAssets>>);

impl FromWorld for Models {
    fn from_world(world: &mut World) -> Self {
        let mut models = HashMap::default();
        for kind in PropKind::all() {
            let assets = match modelled(kind) {
                Some((name, zones)) => load(name, zones, world),
                None => prepare(parts(kind), world),
            };
            models.insert(kind, assets);
        }
        Self(models)
    }
}

/// How a model is drawn.
#[derive(Clone, Debug, Default)]
pub(super) struct ModelStyle {
    pub layers: RenderLayers,
}

impl Models {
    /// Adds the parts of a model to `parent`, which must have a `Transform` and a `Visibility`.
    pub fn attach(
        &self,
        commands: &mut Commands,
        parent: Entity,
        kind: PropKind,
        style: &ModelStyle,
    ) {
        if let Some(parts) = self.0.get(&kind) {
            attach(commands, parent, parts, style);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::materials::material_names;
    use super::*;
    use std::path::Path;

    #[test]
    fn every_prop_has_a_model() {
        // The handcar's, the store's and the gate's are drawn as the trains are (see `handcar`, `store` and `gate`).
        let elsewhere = [
            PropKind::Axle,
            PropKind::Pallet,
            PropKind::Pump,
            PropKind::Headlamp,
            PropKind::Side,
            PropKind::Charger,
            PropKind::Telephone,
            PropKind::Breaker,
            PropKind::Shutter,
            PropKind::Trolley,
            PropKind::Fuse,
            PropKind::FuseBoard,
            PropKind::GateLeaf,
        ];
        let is_elsewhere =
            |kind: &PropKind| elsewhere.contains(kind) || matches!(kind, PropKind::Upgrade(_));
        for kind in PropKind::all().filter(|kind| !is_elsewhere(kind)) {
            let drawn = parts(kind).is_empty();
            assert_eq!(drawn, modelled(kind).is_some(), "{kind:?}");
        }
    }

    #[test]
    fn the_modelled_have_the_zones_of_their_files() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/models/items");
        let props = PropKind::all().filter_map(modelled);
        for (name, zones) in props.chain(Piece::ALL.map(Piece::model)) {
            let names = material_names(&folder.join(format!("{name}.glb")));
            let expected: Vec<_> = zones.iter().map(|(zone, _)| *zone).collect();
            assert_eq!(names, expected, "{name}");
        }
    }
}
