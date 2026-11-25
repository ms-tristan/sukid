//! What props and items look like.
//!
//! Models are assembled from simple shapes. They're only looks: collisions follow the prop's
//! [definition](sukid_shared::props::PropDefinition), which is the same on every side.

use super::render::{INK, ToonMaterial, emissive, flat};
use bevy::camera::visibility::RenderLayers;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy_mod_outline::{
    GenerateOutlineNormalsSettings, OutlineMeshExt, OutlineMode, OutlineVolume,
};
use sukid_shared::items::ItemKind;
use sukid_shared::props::{PropKind, PropShape};

const WOOD: Color = Color::srgb(0.62, 0.43, 0.24);
const DARK_WOOD: Color = Color::srgb(0.4, 0.26, 0.14);
const STEEL: Color = Color::srgb(0.55, 0.58, 0.62);
const DARK_STEEL: Color = Color::srgb(0.2, 0.22, 0.26);
const RED: Color = Color::srgb(0.72, 0.2, 0.16);
const ORANGE: Color = Color::srgb(0.95, 0.5, 0.15);
const GREEN: Color = Color::srgb(0.25, 0.36, 0.28);
const YELLOW: Color = Color::srgb(0.9, 0.72, 0.15);
/// How bright glowing parts are.
const GLOW: f32 = 60.0;
const CYAN: Color = Color::srgb(0.2, 0.85, 0.95);

/// A shape of a model, centered on `center`, in the local space of the prop.
struct Part {
    shape: PartShape,
    center: Vec3,
    color: Color,
    finish: Finish,
}

enum PartShape {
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
}

enum Finish {
    /// Cel-shaded and outlined, like the rest of the game.
    Matte,
    /// A light source.
    Glowing,
}

impl Part {
    fn new(shape: PartShape, center: Vec3, color: Color) -> Self {
        Self {
            shape,
            center,
            color,
            finish: Finish::Matte,
        }
    }

    fn finish(self, finish: Finish) -> Self {
        Self { finish, ..self }
    }

    /// The shape of the prop itself.
    fn whole(kind: PropKind, color: Color) -> Self {
        let shape = match kind.definition().shape {
            PropShape::Cuboid { size } => PartShape::Cuboid(size),
            PropShape::Sphere { radius } => PartShape::Sphere { radius },
            PropShape::Cylinder { radius, height } => PartShape::Cylinder { radius, height },
        };
        Self::new(shape, Vec3::ZERO, color)
    }

    fn cuboid(size: Vec3, center: Vec3, color: Color) -> Self {
        Self::new(PartShape::Cuboid(size), center, color)
    }

    fn cylinder(radius: f32, height: f32, center: Vec3, color: Color) -> Self {
        Self::new(PartShape::Cylinder { radius, height }, center, color)
    }

    fn mesh(&self) -> Mesh {
        let mut mesh: Mesh = match self.shape {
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
        };
        // Extruding along the normals of a hard edge would split the outline there.
        if let Err(error) =
            mesh.generate_outline_normals(&GenerateOutlineNormalsSettings::default())
        {
            warn!("Cannot outline a model: {error}");
        }
        mesh
    }

    fn material(&self) -> ToonMaterial {
        match self.finish {
            Finish::Matte => flat(self.color),
            Finish::Glowing => emissive(self.color.to_linear() * GLOW),
        }
    }
}

/// A thin band around a box, at some height.
fn band(width: f32, height: f32, y: f32, color: Color) -> Part {
    Part::cuboid(Vec3::new(width, height, width), Vec3::Y * y, color)
}

fn parts(kind: PropKind) -> Vec<Part> {
    match kind {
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
        PropKind::Item(ItemKind::Bat) => vec![
            Part::new(
                PartShape::Frustum {
                    bottom: 0.03,
                    top: 0.06,
                    height: 0.9,
                },
                Vec3::ZERO,
                WOOD,
            ),
            Part::cylinder(0.037, 0.2, Vec3::Y * -0.33, DARK_STEEL),
            Part::cylinder(0.05, 0.03, Vec3::Y * -0.435, DARK_WOOD),
        ],
        PropKind::Item(ItemKind::Hammer) => vec![
            Part::cylinder(0.035, 0.95, Vec3::Y * -0.02, DARK_WOOD),
            Part::cuboid(Vec3::new(0.36, 0.18, 0.18), Vec3::Y * 0.41, STEEL),
            Part::cuboid(Vec3::new(0.06, 0.19, 0.19), Vec3::Y * 0.41, DARK_STEEL),
        ],
        PropKind::Item(ItemKind::Blaster) => vec![
            Part::cuboid(
                Vec3::new(0.1, 0.13, 0.5),
                Vec3::new(0.0, 0.07, -0.03),
                DARK_STEEL,
            ),
            Part::cuboid(
                Vec3::new(0.08, 0.2, 0.11),
                Vec3::new(0.0, -0.05, 0.15),
                DARK_WOOD,
            ),
            Part::cuboid(
                Vec3::new(0.11, 0.04, 0.3),
                Vec3::new(0.0, 0.08, -0.05),
                CYAN,
            )
            .finish(Finish::Glowing),
            Part::cuboid(
                Vec3::new(0.06, 0.06, 0.04),
                Vec3::new(0.0, 0.07, -0.29),
                CYAN,
            )
            .finish(Finish::Glowing),
        ],
    }
}

struct PartAssets {
    mesh: Handle<Mesh>,
    material: Handle<ToonMaterial>,
    center: Vec3,
    outlined: bool,
}

/// The models of every kind of prop: the ones of a kind share their meshes and materials.
#[derive(Resource)]
pub(super) struct Models(HashMap<PropKind, Vec<PartAssets>>);

impl FromWorld for Models {
    fn from_world(world: &mut World) -> Self {
        let mut models = HashMap::default();
        for kind in PropKind::all() {
            let assets = parts(kind)
                .into_iter()
                .map(|part| PartAssets {
                    mesh: world.resource_mut::<Assets<Mesh>>().add(part.mesh()),
                    material: world
                        .resource_mut::<Assets<ToonMaterial>>()
                        .add(part.material()),
                    center: part.center,
                    outlined: matches!(part.finish, Finish::Matte),
                })
                .collect();
            models.insert(kind, assets);
        }
        Self(models)
    }
}

/// How a model is drawn.
#[derive(Clone, Debug)]
pub(super) struct ModelStyle {
    pub layers: RenderLayers,
    /// In logical pixels.
    pub outline_width: f32,
}

impl Default for ModelStyle {
    fn default() -> Self {
        Self {
            layers: RenderLayers::default(),
            outline_width: 2.0,
        }
    }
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
        for part in self.0.get(&kind).into_iter().flatten() {
            let mut spawned = commands.spawn((
                ChildOf(parent),
                Mesh3d(part.mesh.clone()),
                MeshMaterial3d(part.material.clone()),
                Transform::from_translation(part.center),
                style.layers.clone(),
            ));
            if part.outlined {
                spawned.insert((
                    OutlineVolume {
                        visible: true,
                        width: style.outline_width,
                        colour: INK,
                    },
                    // Not a flood outline, as on the scenery: each would cost several passes over
                    // the whole screen, and there can be hundreds of props.
                    OutlineMode::ExtrudeReal,
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_prop_has_a_model() {
        for kind in PropKind::all() {
            assert!(!parts(kind).is_empty(), "{kind:?}");
        }
    }
}
