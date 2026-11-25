//! Draws the city of [`sukid_shared::city`] (the town square): the Blender
//! models of houses, props and landmarks, and simple shapes for the rest.
//!
//! Static scenery never moves, so instead of thousands of entities it is merged into one mesh per
//! material, per 80 m zone (small enough for the GPU to skip what is off screen), per
//! shadow/outline flag.

use std::collections::HashMap;

use super::render::{INK, Pattern, ShadowArea, ToonMaterial, emissive, flat, patterned};
use crate::AppState;
use bevy::asset::RenderAssetUsages;
use bevy::gltf::{Gltf, GltfMaterial, GltfMesh};
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;
use bevy_mod_outline::{OutlineMode, OutlineVolume};
use sukid_shared::city::{self, Canvas, HouseKind, Model, PLASTERS, Paint, Shape};

const ZONE: f32 = 80.0;

/// The props and landmarks, by name and file (under `models/`).
const PROPS: [(&str, &str); 13] = [
    ("lantern", "props/lantern"),
    ("fountain", "props/fountain"),
    ("stall_red", "props/stall_red"),
    ("stall_ochre", "props/stall_ochre"),
    ("barrel", "props/barrel"),
    ("crate", "props/crate"),
    ("bench", "props/bench"),
    ("well", "props/well"),
    ("tree_0", "props/tree_0"),
    ("tree_1", "props/tree_1"),
    ("tree_2", "props/tree_2"),
    ("statue", "props/statue"),
    ("town_hall", "landmarks/town_hall"),
];

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Startup, load_models);
    app.add_systems(
        Update,
        build_city
            .run_if(in_state(AppState::InGame))
            .run_if(models_ready),
    );
}

/// One entry of houses.json, written by the Blender export.
#[derive(serde::Deserialize)]
struct HouseSheet {
    file: String,
    width: f32,
    style: String,
}

/// The Blender models, loaded at startup.
#[derive(Resource)]
struct CityModels {
    houses: Vec<(HouseKind, Handle<Gltf>)>,
    props: Vec<(&'static str, Handle<Gltf>)>,
}

/// The city's entities, despawned when leaving the game.
#[derive(Component)]
struct CityPart;

fn load_models(mut commands: Commands, assets: Res<AssetServer>) {
    let sheets: Vec<HouseSheet> =
        serde_json::from_str(include_str!("../../assets/models/houses/houses.json"))
            .expect("houses.json is not valid");
    let houses = sheets
        .into_iter()
        .map(|s| {
            let kind = HouseKind {
                width: s.width,
                stone: s.style == "stone",
            };
            (kind, assets.load(format!("models/houses/{}", s.file)))
        })
        .collect();
    let props = PROPS
        .iter()
        .map(|&(name, file)| (name, assets.load(format!("models/{file}.glb"))))
        .collect();
    commands.insert_resource(CityModels { houses, props });
}

/// Once every model is loaded, and the city isn't built yet.
fn models_ready(
    models: Res<CityModels>,
    assets: Res<AssetServer>,
    built: Query<(), With<CityPart>>,
) -> bool {
    built.is_empty()
        && models
            .houses
            .iter()
            .map(|(_, h)| h)
            .chain(models.props.iter().map(|(_, h)| h))
            .all(|h| assets.is_loaded_with_dependencies(h))
}

/// The parts of a Blender model, each with the name of its material.
type ModelParts = Vec<(String, Mesh)>;

fn model_parts(
    handle: &Handle<Gltf>,
    gltfs: &Assets<Gltf>,
    gltf_meshes: &Assets<GltfMesh>,
    meshes: &Assets<Mesh>,
) -> ModelParts {
    let Some(gltf) = gltfs.get(handle) else {
        return Vec::new();
    };
    let names: HashMap<AssetId<GltfMaterial>, String> = gltf
        .named_materials
        .iter()
        .map(|(name, m)| (m.id(), name.to_string()))
        .collect();
    gltf.meshes
        .iter()
        .filter_map(|m| gltf_meshes.get(m))
        .flat_map(|m| &m.primitives)
        .filter_map(|p| {
            let name = p
                .material
                .as_ref()
                .and_then(|m| names.get(&m.id()))
                .cloned()
                .unwrap_or_default();
            Some((name, meshes.get(&p.mesh)?.clone()))
        })
        .collect()
}

fn build_city(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ToonMaterial>>,
    models: Res<CityModels>,
    gltfs: Res<Assets<Gltf>>,
    gltf_meshes: Res<Assets<GltfMesh>>,
) {
    let mut canvas = CityCanvas {
        houses: models.houses.iter().map(|(kind, _)| *kind).collect(),
        house_parts: models
            .houses
            .iter()
            .map(|(_, h)| model_parts(h, &gltfs, &gltf_meshes, &meshes))
            .collect(),
        props: models
            .props
            .iter()
            .map(|(name, h)| (*name, model_parts(h, &gltfs, &gltf_meshes, &meshes)))
            .collect(),
        palette: Palette::create(&mut materials),
        shapes: HashMap::new(),
        batches: HashMap::new(),
        lights: Vec::new(),
    };
    city::build(&mut canvas);
    canvas.finish(&mut commands, &mut meshes);
}

/// The scenery materials, created once.
struct Palette {
    stone: Handle<ToonMaterial>,
    dark_stone: Handle<ToonMaterial>,
    light_stone: Handle<ToonMaterial>,
    plasters: Vec<Handle<ToonMaterial>>,
    wood: Handle<ToonMaterial>,
    slate: Handle<ToonMaterial>,
    tile: Handle<ToonMaterial>,
    square: Handle<ToonMaterial>,
    ground_inlay: Handle<ToonMaterial>,
    road: Handle<ToonMaterial>,
    foliage: Handle<ToonMaterial>,
    iron: Handle<ToonMaterial>,
    red: Handle<ToonMaterial>,
    ochre: Handle<ToonMaterial>,
    produce: Handle<ToonMaterial>,
    water: Handle<ToonMaterial>,
    bronze: Handle<ToonMaterial>,
    glass: Handle<ToonMaterial>,
    lit_window: Handle<ToonMaterial>,
    lantern: Handle<ToonMaterial>,
    stained_glass: Handle<ToonMaterial>,
}

impl Palette {
    fn create(materials: &mut Assets<ToonMaterial>) -> Self {
        let mut add = |m: ToonMaterial| materials.add(m);
        let srgb = Color::srgb;
        let plasters = [
            srgb(0.52, 0.48, 0.42),
            srgb(0.48, 0.42, 0.33),
            srgb(0.38, 0.40, 0.43),
            srgb(0.46, 0.36, 0.31),
            srgb(0.50, 0.48, 0.45),
        ];
        debug_assert_eq!(plasters.len(), PLASTERS);
        Self {
            stone: add(patterned(srgb(0.50, 0.48, 0.46), Pattern::Stone)),
            dark_stone: add(patterned(srgb(0.30, 0.29, 0.30), Pattern::Stone)),
            light_stone: add(patterned(srgb(0.58, 0.56, 0.52), Pattern::Stone)),
            plasters: plasters
                .map(|c| add(patterned(c, Pattern::Plaster)))
                .to_vec(),
            wood: add(patterned(srgb(0.19, 0.13, 0.10), Pattern::Wood)),
            slate: add(patterned(srgb(0.22, 0.24, 0.29), Pattern::Slate)),
            tile: add(patterned(srgb(0.38, 0.23, 0.18), Pattern::Tile)),
            square: add(patterned(srgb(0.36, 0.34, 0.33), Pattern::Cobbles)),
            ground_inlay: add(flat(srgb(0.25, 0.24, 0.24))),
            road: add(patterned(srgb(0.29, 0.28, 0.29), Pattern::Flagstones)),
            foliage: add(flat(srgb(0.13, 0.17, 0.12))),
            iron: add(flat(srgb(0.08, 0.08, 0.09))),
            red: add(flat(srgb(0.62, 0.07, 0.06))),
            ochre: add(flat(srgb(0.70, 0.50, 0.20))),
            produce: add(flat(srgb(0.45, 0.30, 0.12))),
            water: add(ToonMaterial {
                base: StandardMaterial {
                    base_color: srgb(0.05, 0.07, 0.09),
                    perceptual_roughness: 0.08,
                    reflectance: 0.6,
                    ..default()
                },
                ..flat(Color::BLACK)
            }),
            bronze: add(flat(srgb(0.20, 0.27, 0.25))),
            glass: add(flat(srgb(0.06, 0.07, 0.09))),
            lit_window: add(emissive(LinearRgba::rgb(120.0, 62.0, 22.0))),
            lantern: add(emissive(LinearRgba::rgb(450.0, 235.0, 80.0))),
            stained_glass: add(emissive(LinearRgba::rgb(180.0, 80.0, 36.0))),
        }
    }

    fn paint(&self, paint: Paint) -> Handle<ToonMaterial> {
        match paint {
            Paint::Stone => self.stone.clone(),
            Paint::DarkStone => self.dark_stone.clone(),
            Paint::Plaster(i) => self.plasters[i % self.plasters.len()].clone(),
            Paint::Wood => self.wood.clone(),
            Paint::Slate => self.slate.clone(),
            Paint::Tile => self.tile.clone(),
            Paint::Square => self.square.clone(),
            Paint::GroundInlay => self.ground_inlay.clone(),
            Paint::Road => self.road.clone(),
            Paint::Foliage => self.foliage.clone(),
            Paint::Water => self.water.clone(),
            Paint::Glass => self.glass.clone(),
            Paint::StainedGlass => self.stained_glass.clone(),
        }
    }

    /// The game material carrying this name in Blender.
    fn by_name(&self, name: &str) -> Handle<ToonMaterial> {
        match name {
            "stone" => self.stone.clone(),
            "dark_stone" => self.dark_stone.clone(),
            "light_stone" => self.light_stone.clone(),
            "wood" | "bark" => self.wood.clone(),
            "slate" => self.slate.clone(),
            "tile" => self.tile.clone(),
            "glass" => self.glass.clone(),
            "lit_window" => self.lit_window.clone(),
            "iron" => self.iron.clone(),
            "water" => self.water.clone(),
            "bronze" => self.bronze.clone(),
            "lantern_glass" => self.lantern.clone(),
            "canvas_red" | "canvas" => self.red.clone(),
            "canvas_ochre" => self.ochre.clone(),
            "produce" => self.produce.clone(),
            "foliage" => self.foliage.clone(),
            n if n.starts_with("plaster_") => {
                let i: usize = n["plaster_".len()..].parse().unwrap_or(0);
                self.plasters[i % self.plasters.len()].clone()
            }
            _ => self.stone.clone(),
        }
    }
}

/// Vertices gathered from many shapes, which become a single mesh.
#[derive(Default)]
struct Batch {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    indices: Vec<u32>,
}

impl Batch {
    fn add(&mut self, mesh: &Mesh, t: &Transform) {
        let (
            Some(VertexAttributeValues::Float32x3(pos)),
            Some(VertexAttributeValues::Float32x3(nor)),
        ) = (
            mesh.attribute(Mesh::ATTRIBUTE_POSITION),
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL),
        )
        else {
            return;
        };
        let base = self.positions.len() as u32;
        let matrix = t.to_matrix();
        let inverse_scale = t.scale.recip();
        self.positions.extend(
            pos.iter()
                .map(|p| matrix.transform_point3(Vec3::from(*p)).to_array()),
        );
        self.normals.extend(nor.iter().map(|n| {
            (t.rotation * (Vec3::from(*n) * inverse_scale))
                .normalize_or_zero()
                .to_array()
        }));
        match mesh.indices() {
            Some(Indices::U16(i)) => self.indices.extend(i.iter().map(|i| base + *i as u32)),
            Some(Indices::U32(i)) => self.indices.extend(i.iter().map(|i| base + i)),
            None => self.indices.extend(base..base + pos.len() as u32),
        }
    }

    fn into_mesh(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct BatchKey {
    material: AssetId<ToonMaterial>,
    zone: (i32, i32),
    casts_shadow: bool,
    outlined: bool,
}

struct CityCanvas {
    houses: Vec<HouseKind>,
    house_parts: Vec<ModelParts>,
    props: HashMap<&'static str, ModelParts>,
    palette: Palette,
    /// Each shape is meshed once per size.
    shapes: HashMap<String, Mesh>,
    batches: HashMap<BatchKey, (Handle<ToonMaterial>, Batch)>,
    lights: Vec<(Transform, f32, f32)>,
}

impl CityCanvas {
    fn add(&mut self, material: Handle<ToonMaterial>, mesh: &Mesh, t: &Transform, outlined: bool) {
        // Small outlined shapes (stones, sills, shutters...) cast no shadow: it would barely show,
        // and every caster in the shadow map has a cost.
        let mut casts_shadow = outlined;
        if outlined
            && let Some(VertexAttributeValues::Float32x3(vertices)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        {
            let (min, max) = vertices.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), p| {
                (a.min(Vec3::from(*p)), b.max(Vec3::from(*p)))
            });
            let size = (max - min) * t.scale;
            casts_shadow = size.max_element() >= 2.5 && size.min_element() >= 0.2;
        }
        let zone = (
            (t.translation.x / ZONE).floor() as i32,
            (t.translation.z / ZONE).floor() as i32,
        );
        let key = BatchKey {
            material: material.id(),
            zone,
            casts_shadow,
            outlined,
        };
        self.batches
            .entry(key)
            .or_insert_with(|| (material, Batch::default()))
            .1
            .add(mesh, t);
    }

    /// Spawns the merged meshes (outlined with bevy_mod_outline) and the lights.
    fn finish(self, commands: &mut Commands, meshes: &mut Assets<Mesh>) {
        // The sun's shadow map covers exactly what casts a shadow.
        let (min, max) = self
            .batches
            .iter()
            .filter(|(key, _)| key.casts_shadow)
            .flat_map(|(_, (_, batch))| &batch.positions)
            .fold((Vec3::MAX, Vec3::MIN), |(a, b), p| {
                (a.min(Vec3::from(*p)), b.max(Vec3::from(*p)))
            });
        commands.insert_resource(ShadowArea { min, max });
        for (key, (material, batch)) in self.batches {
            let mut e = commands.spawn((
                CityPart,
                DespawnOnExit(AppState::InGame),
                Mesh3d(meshes.add(batch.into_mesh())),
                MeshMaterial3d(material),
                // The ink line, computed in screen space (jump flood): the same width everywhere.
                OutlineVolume {
                    visible: key.outlined,
                    width: 2.0,
                    colour: INK,
                },
                OutlineMode::FloodFlat,
            ));
            if !key.casts_shadow {
                e.insert(NotShadowCaster);
            }
        }
        for (transform, intensity, range) in self.lights {
            commands.spawn((
                CityPart,
                DespawnOnExit(AppState::InGame),
                PointLight {
                    color: Color::srgb(1.0, 0.62, 0.3),
                    intensity,
                    range,
                    ..default()
                },
                transform,
            ));
        }
    }
}

impl Canvas for CityCanvas {
    fn houses(&self) -> &[HouseKind] {
        &self.houses
    }

    fn shape(&mut self, paint: Paint, shape: Shape, transform: Transform, outlined: bool) {
        let mesh = self
            .shapes
            .entry(format!("{shape:?}"))
            .or_insert_with(|| mesh(shape))
            .clone();
        let material = self.palette.paint(paint);
        self.add(material, &mesh, &transform, outlined);
    }

    fn model(&mut self, model: Model, transform: Transform) {
        let parts = match model {
            Model::House(i) => self.house_parts.get(i),
            Model::Prop(name) => self.props.get(name),
        };
        // Water and glass are not outlined.
        for (name, mesh) in parts.cloned().unwrap_or_default() {
            let outlined = !matches!(name.as_str(), "water" | "lantern_glass" | "lit_window");
            let material = self.palette.by_name(&name);
            self.add(material, &mesh, &transform, outlined);
        }
    }

    fn light(&mut self, transform: Transform, intensity: f32, range: f32) {
        self.lights.push((transform, intensity, range));
    }
}

fn mesh(shape: Shape) -> Mesh {
    match shape {
        Shape::Cuboid(size) => Cuboid::from_size(size).into(),
        Shape::Prism {
            width,
            height,
            depth,
        } => prism(width, height, depth),
        Shape::PointedArch { width, height } => pointed_arch(width, height, 0.2),
        Shape::Cone {
            radius,
            height,
            resolution,
        } => Cone { radius, height }.mesh().resolution(resolution).into(),
        Shape::Cylinder {
            radius,
            height,
            resolution,
        } => Cylinder::new(radius, height)
            .mesh()
            .resolution(resolution)
            .into(),
        Shape::Hill => Sphere::new(1.0).mesh().ico(3).expect("a small icosphere"),
        Shape::Ring { inner, outer } => Extrusion::new(Annulus::new(inner, outer), 0.02)
            .mesh()
            .resolution(64)
            .into(),
        Shape::Torus { minor, major } => Torus::new(minor, major).into(),
    }
}

fn pointed_arch(width: f32, height: f32, thickness: f32) -> Mesh {
    let w = width / 2.0;
    let straight = (height - width * 0.866).max(0.0);
    let mut outline = vec![Vec2::new(-w, 0.0), Vec2::new(w, 0.0)];
    for i in 0..=6 {
        // The right-hand arc, centered on the left springing point.
        let a = (i as f32 / 6.0) * 60f32.to_radians();
        outline.push(Vec2::new(-w + width * a.cos(), straight + width * a.sin()));
    }
    for i in (0..6).rev() {
        let a = (i as f32 / 6.0) * 60f32.to_radians();
        outline.push(Vec2::new(w - width * a.cos(), straight + width * a.sin()));
    }
    extrusion(&outline, thickness)
}

/// A polygon (counter-clockwise in the xy plane, star-shaped around its first point) extruded
/// along z, from -thickness/2 to +thickness/2.
fn extrusion(outline: &[Vec2], thickness: f32) -> Mesh {
    let (front, back) = (thickness / 2.0, -thickness / 2.0);
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut tri = |a: Vec3, b: Vec3, c: Vec3, n: Vec3| {
        for v in [a, b, c] {
            positions.push(v.to_array());
            normals.push(n.to_array());
        }
    };
    let n = outline.len();
    for i in 1..n - 1 {
        let (a, b, c) = (outline[0], outline[i], outline[i + 1]);
        tri(a.extend(front), b.extend(front), c.extend(front), Vec3::Z);
        tri(a.extend(back), c.extend(back), b.extend(back), -Vec3::Z);
    }
    for i in 0..n {
        let (a, b) = (outline[i], outline[(i + 1) % n]);
        let d = b - a;
        let normal = Vec3::new(d.y, -d.x, 0.0).normalize_or_zero();
        tri(a.extend(front), a.extend(back), b.extend(front), normal);
        tri(b.extend(front), a.extend(back), b.extend(back), normal);
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
}

/// A gable: a triangular prism of base `width` and height `height`, from z = 0 to z = -depth.
fn prism(width: f32, height: f32, depth: f32) -> Mesh {
    let (l, h, p) = (width / 2.0, height, depth);
    let a = [-l, 0.0, 0.0];
    let b = [l, 0.0, 0.0];
    let c = [0.0, h, 0.0];
    let a2 = [-l, 0.0, -p];
    let b2 = [l, 0.0, -p];
    let c2 = [0.0, h, -p];
    let left = Vec3::new(-h, l, 0.0).normalize().to_array();
    let right = Vec3::new(h, l, 0.0).normalize().to_array();
    let faces: [([[f32; 3]; 3], [f32; 3]); 8] = [
        ([a, b, c], [0.0, 0.0, 1.0]),
        ([a2, c2, b2], [0.0, 0.0, -1.0]),
        ([a, c, a2], left),
        ([c, c2, a2], left),
        ([b, b2, c], right),
        ([c, b2, c2], right),
        ([a, a2, b], [0.0, -1.0, 0.0]),
        ([b, a2, b2], [0.0, -1.0, 0.0]),
    ];
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    for (tri, n) in faces {
        for v in tri {
            positions.push(v);
            normals.push(n);
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
}
