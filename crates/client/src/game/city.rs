//! Draws the city of [`sukid_shared::city`] (the town square): the Blender
//! models of houses, props and landmarks, and simple shapes for the rest.
//!
//! Static scenery never moves, so instead of thousands of entities it is merged into one mesh per
//! material, per 80 m zone (small enough for the GPU to skip what is off screen). Its light is the
//! shader's (see [`super::render`]); its vertices only say what is over them, a roof or the earth.

use std::collections::HashMap;

use super::coronas::Corona;
use super::flames::Fires;
use super::glass::PaneVisual;
use super::imported::{Imports, mesh_of};
use super::materials::named_surfaces;
use super::mirrors::Mirror;
use super::render::{Lamp, Lighting, RetroMaterial, RetroWorld, city_lamps};
use super::textures::{Texture, TextureLibrary};
use super::title::Title;
use crate::AppState;
use bevy::asset::RenderAssetUsages;
use bevy::gltf::{Gltf, GltfMaterial, GltfMesh};
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::city::{
    self, AmbientSound, Canvas, Element, FixtureKind, HouseKind, Mark, Material, Model, PLASTERS,
    Paint, Shape, Swing, Water,
};
use sukid_shared::map::Map;
use sukid_shared::pack::{AssetKind, MapAssets};
use sukid_shared::relief::Grid;
use sukid_shared::terrain;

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
    app.init_resource::<Imports>();
    app.init_resource::<ShowMarks>();
    app.add_systems(
        Update,
        (
            forget_city.run_if(resource_exists_and_changed::<Map>),
            build_city
                .run_if(in_state(AppState::InGame).or_else(resource_exists::<Title>))
                .run_if(resource_exists::<Map>.and_then(resource_exists::<Arena>))
                .run_if(models_ready),
        )
            .chain()
            .in_set(CityBuilding),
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
    fixtures: Vec<(FixtureKind, Handle<Gltf>)>,
    /// The models of the fixtures' parts that aren't boxes (see [`Model::Part`]).
    part_models: Vec<(FixtureKind, Handle<Gltf>)>,
}

/// When the city of a new map takes the place of the last one's.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct CityBuilding;

/// The city's entities, despawned when leaving the game.
#[derive(Component)]
pub(super) struct CityPart;

/// Inserted once the city of the map is drawn (and again after each change): what a tool waits
/// for before looking at it.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct CityBuilt;

/// Whether to show what the game hides: invisible walls and where sounds come from. Editors do.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShowMarks(pub bool);

/// A sound of the city looping where it is (see [`crate::audio`]).
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct AmbientEmitter(pub AmbientSound);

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
    let fixtures = FixtureKind::ALL
        .iter()
        .map(|&kind| {
            let path = format!("models/fixtures/{}.glb", kind.name());
            (kind, assets.load(path))
        })
        .collect();
    let part_models = FixtureKind::ALL
        .iter()
        .filter(|kind| kind.has_part_models())
        .map(|&kind| {
            let path = format!("models/fixtures/{}.parts.glb", kind.name());
            (kind, assets.load(path))
        })
        .collect();
    commands.insert_resource(CityModels {
        houses,
        props,
        fixtures,
        part_models,
    });
}

/// A new or edited map: the city is built again.
fn forget_city(parts: Query<Entity, With<CityPart>>, mut commands: Commands) {
    commands.remove_resource::<CityBuilt>();
    for part in &parts {
        commands.entity(part).despawn();
    }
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
            .chain(models.fixtures.iter().map(|(_, h)| h))
            .chain(models.part_models.iter().map(|(_, h)| h))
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
    gltf.meshes
        .iter()
        .flat_map(|m| mesh_parts(gltf, m, gltf_meshes, meshes))
        .collect()
}

/// The primitives of one mesh of a Blender model, each with the name of its material.
fn mesh_parts(
    gltf: &Gltf,
    mesh: &Handle<GltfMesh>,
    gltf_meshes: &Assets<GltfMesh>,
    meshes: &Assets<Mesh>,
) -> ModelParts {
    let names: HashMap<AssetId<GltfMaterial>, String> = gltf
        .named_materials
        .iter()
        .map(|(name, m)| (m.id(), name.to_string()))
        .collect();
    gltf_meshes
        .get(mesh)
        .into_iter()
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

/// The models of a fixture's parts, by their number (the meshes `part<n>` of its file).
fn part_models(
    kind: FixtureKind,
    handle: &Handle<Gltf>,
    gltfs: &Assets<Gltf>,
    gltf_meshes: &Assets<GltfMesh>,
    meshes: &Assets<Mesh>,
) -> HashMap<(FixtureKind, u16), ModelParts> {
    let Some(gltf) = gltfs.get(handle) else {
        return HashMap::new();
    };
    gltf.named_meshes
        .iter()
        .filter_map(|(name, mesh)| {
            let index = name.strip_prefix("part")?.parse().ok()?;
            Some(((kind, index), mesh_parts(gltf, mesh, gltf_meshes, meshes)))
        })
        .collect()
}

fn build_city(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<RetroMaterial>>,
    world: Res<RetroWorld>,
    textures: Res<TextureLibrary>,
    models: Res<CityModels>,
    gltfs: Res<Assets<Gltf>>,
    gltf_meshes: Res<Assets<GltfMesh>>,
    map: Res<Map>,
    arena: Res<Arena>,
    assets: Option<Res<MapAssets>>,
    mut imports: ResMut<Imports>,
    mut images: ResMut<Assets<Image>>,
    marks: Res<ShowMarks>,
) {
    let assets = assets.as_deref().cloned().unwrap_or_default();
    let lamps = city_lamps(&map);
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
        fixtures: models
            .fixtures
            .iter()
            .map(|(kind, h)| (*kind, model_parts(h, &gltfs, &gltf_meshes, &meshes)))
            .collect(),
        part_models: models
            .part_models
            .iter()
            .flat_map(|(kind, h)| part_models(*kind, h, &gltfs, &gltf_meshes, &meshes))
            .collect(),
        palette: Palette::create(&world, &textures, &mut materials, map.sky.permanent_snow),
        imported: HashMap::new(),
        custom_ground: HashMap::new(),
        shapes: HashMap::new(),
        batches: HashMap::new(),
        lamps,
        sounds: Vec::new(),
        marks: Vec::new(),
        waters: Vec::new(),
        panes: Vec::new(),
        mirrors: Vec::new(),
        swings: Vec::new(),
        underground: false,
        fires: Fires::default(),
    };
    let mut bringer = Bringer {
        assets: &assets,
        imports: &mut imports,
        images: &mut images,
        materials: &mut materials,
        world: &world,
    };
    bringer.prepare(&map, &mut canvas);
    city::build(&map, &mut canvas);
    let mut maker = SurfaceMaker {
        world: &world,
        textures: &textures,
        materials: &mut materials,
    };
    canvas.draw_waters(&mut maker);
    super::swings::spawn(
        &core::mem::take(&mut canvas.swings),
        &mut maker,
        &mut meshes,
        &mut commands,
    );
    canvas.fires.light(&mut commands);
    canvas.finish(&mut commands, &mut meshes, &arena, *marks);
    commands.insert_resource(CityBuilt);
}

/// How a surface of the city looks.
#[derive(Clone)]
pub(super) struct Surface {
    pub(super) material: Handle<RetroMaterial>,
    lighting: Lighting,
    /// How many meters one repetition of its texture covers.
    metres: f32,
}

/// The scenery's surfaces, created once.
struct Palette {
    stone: Surface,
    dark_stone: Surface,
    light_stone: Surface,
    plasters: Vec<Surface>,
    wood: Surface,
    slate: Surface,
    tile: Surface,
    square: Surface,
    ground_inlay: Surface,
    road: Surface,
    /// The relief of the terrain, one surface for each thing it can be painted with.
    ground: Vec<Surface>,
    foliage: Surface,
    bark: Surface,
    iron: Surface,
    red: Surface,
    ochre: Surface,
    produce: Surface,
    water: Surface,
    bronze: Surface,
    glass: Surface,
    lit_window: Surface,
    lantern: Surface,
    stained_glass: Surface,
    /// The materials of the fixtures, by name (see [`MATERIALS`]).
    named: HashMap<&'static str, Surface>,
    /// What shows an editor the walls only bodies meet, the colliders without a drawing, and the
    /// stairs as bodies walk them.
    clip: Surface,
    solid_mark: Surface,
    slope_mark: Surface,
    portal_mark: Surface,
}

/// Makes the surfaces of the palette.
pub(super) struct SurfaceMaker<'a> {
    pub(super) world: &'a RetroWorld,
    textures: &'a TextureLibrary,
    materials: &'a mut Assets<RetroMaterial>,
}

impl SurfaceMaker<'_> {
    pub(super) fn make(
        &mut self,
        tint: Color,
        texture: Option<Texture>,
        lighting: Lighting,
    ) -> Surface {
        let material = self
            .world
            .material(tint, lighting)
            .with_texture(texture.map(|t| self.textures.get(t)))
            .with_finish_of(texture);
        self.add(material, lighting, texture)
    }

    /// A textured surface of the scenery.
    fn still(&mut self, tint: Color, texture: Texture) -> Surface {
        self.make(tint, Some(texture), Lighting::Still)
    }

    pub(super) fn add(
        &mut self,
        material: RetroMaterial,
        lighting: Lighting,
        texture: Option<Texture>,
    ) -> Surface {
        Surface {
            material: self.materials.add(material),
            lighting,
            metres: texture.map_or(1.0, Texture::metres),
        }
    }
}

impl Palette {
    fn create(
        world: &RetroWorld,
        textures: &TextureLibrary,
        materials: &mut Assets<RetroMaterial>,
        snowy: bool,
    ) -> Self {
        let mut s = SurfaceMaker {
            world,
            textures,
            materials,
        };
        let srgb = Color::srgb;
        let plasters = [
            srgb(0.95, 0.88, 0.76),
            srgb(0.90, 0.76, 0.56),
            srgb(0.78, 0.80, 0.82),
            srgb(0.90, 0.72, 0.64),
            srgb(0.94, 0.92, 0.88),
        ];
        debug_assert_eq!(plasters.len(), PLASTERS);
        let water = world
            .material(Color::srgba(1.0, 1.0, 1.0, 0.78), Lighting::Still)
            .with_texture(Some(textures.get(Texture::Water)))
            .with_alpha_mode(AlphaMode::Blend)
            .with_scroll(Vec2::new(0.03, 0.017));
        Self {
            stone: s.still(Color::WHITE, Texture::Stone),
            dark_stone: s.still(srgb(0.62, 0.60, 0.62), Texture::Stone),
            light_stone: s.still(Color::linear_rgb(1.25, 1.2, 1.12), Texture::Stone),
            plasters: plasters
                .map(|tint| s.still(tint, Texture::Plaster))
                .to_vec(),
            wood: s.still(Color::WHITE, Texture::Wood),
            slate: s.still(Color::WHITE, Texture::Slate),
            tile: s.still(Color::WHITE, Texture::Tile),
            square: s.still(Color::WHITE, Texture::Cobbles),
            ground_inlay: s.still(srgb(0.55, 0.55, 0.58), Texture::Flagstones),
            // Under the snow for good on a map made for it.
            road: if snowy {
                s.still(srgb(0.9, 0.92, 0.98), Texture::Snow)
            } else {
                s.still(Color::WHITE, Texture::Flagstones)
            },
            ground: terrain::Surface::BUILT_IN
                .map(|surface| match surface {
                    terrain::Surface::Grass => s.still(srgb(0.62, 0.74, 0.5), Texture::Foliage),
                    terrain::Surface::Dirt => s.still(Color::WHITE, Texture::Dirt),
                    terrain::Surface::Sand => s.still(Color::WHITE, Texture::Sand),
                    terrain::Surface::Rock => s.still(srgb(0.78, 0.76, 0.74), Texture::Stone),
                    terrain::Surface::Cobbles => s.still(Color::WHITE, Texture::Cobbles),
                    terrain::Surface::Flagstones => s.still(Color::WHITE, Texture::Flagstones),
                    terrain::Surface::Custom(_) => s.still(Color::WHITE, Texture::Foliage),
                })
                .to_vec(),
            foliage: s.still(Color::WHITE, Texture::Foliage),
            bark: s.still(Color::WHITE, Texture::Bark),
            iron: s.still(Color::WHITE, Texture::Iron),
            red: s.still(srgb(0.86, 0.22, 0.16), Texture::Canvas),
            ochre: s.still(srgb(0.92, 0.70, 0.32), Texture::Canvas),
            produce: s.make(srgb(0.55, 0.38, 0.18), None, Lighting::Still),
            water: s.add(water, Lighting::Still, Some(Texture::Water)),
            bronze: s.still(srgb(0.48, 0.66, 0.58), Texture::Iron),
            glass: s.still(srgb(0.30, 0.33, 0.38), Texture::Window),
            lit_window: s.make(
                srgb(1.0, 0.80, 0.48),
                Some(Texture::Window),
                Lighting::Fullbright,
            ),
            lantern: s.make(srgb(1.0, 0.88, 0.60), None, Lighting::Fullbright),
            stained_glass: s.make(
                srgb(0.95, 0.48, 0.26),
                Some(Texture::Window),
                Lighting::Fullbright,
            ),
            named: named_surfaces(&mut s),
            clip: s.add(
                world
                    .material(Color::srgba(1.0, 0.45, 0.1, 0.35), Lighting::Fullbright)
                    .with_alpha_mode(AlphaMode::Blend),
                Lighting::Fullbright,
                None,
            ),
            solid_mark: s.add(
                world
                    .material(Color::srgba(0.2, 0.55, 1.0, 0.3), Lighting::Fullbright)
                    .with_alpha_mode(AlphaMode::Blend),
                Lighting::Fullbright,
                None,
            ),
            slope_mark: s.add(
                world
                    .material(Color::srgba(0.3, 1.0, 0.4, 0.3), Lighting::Fullbright)
                    .with_alpha_mode(AlphaMode::Blend),
                Lighting::Fullbright,
                None,
            ),
            portal_mark: s.add(
                world
                    .material(Color::srgba(1.0, 0.2, 0.8, 0.3), Lighting::Fullbright)
                    .with_alpha_mode(AlphaMode::Blend),
                Lighting::Fullbright,
                None,
            ),
        }
    }

    fn paint(&self, paint: Paint) -> &Surface {
        match paint {
            Paint::Stone => &self.stone,
            Paint::DarkStone => &self.dark_stone,
            Paint::Plaster(i) => &self.plasters[i % self.plasters.len()],
            Paint::Wood => &self.wood,
            Paint::Slate => &self.slate,
            Paint::Tile => &self.tile,
            Paint::Square => &self.square,
            Paint::GroundInlay => &self.ground_inlay,
            Paint::Road => &self.road,
            Paint::Foliage => &self.foliage,
            Paint::Water => &self.water,
            Paint::Glass => &self.glass,
            Paint::StainedGlass => &self.stained_glass,
        }
    }

    /// The surface of the material carrying this name in Blender.
    fn by_name(&self, name: &str) -> &Surface {
        if let Some(surface) = self.named.get(name) {
            return surface;
        }
        match name {
            "stone" => &self.stone,
            "dark_stone" => &self.dark_stone,
            "light_stone" => &self.light_stone,
            "wood" => &self.wood,
            "bark" => &self.bark,
            "slate" => &self.slate,
            "tile" => &self.tile,
            "glass" => &self.glass,
            "lit_window" => &self.lit_window,
            "iron" => &self.iron,
            "water" => &self.water,
            "bronze" => &self.bronze,
            "lantern_glass" => &self.lantern,
            "canvas_red" | "canvas" => &self.red,
            "canvas_ochre" => &self.ochre,
            "produce" => &self.produce,
            "foliage" => &self.foliage,
            n if n.starts_with("plaster_") => {
                let i: usize = n["plaster_".len()..].parse().unwrap_or(0);
                &self.plasters[i % self.plasters.len()]
            }
            _ => &self.stone,
        }
    }
}

/// The longest a triangle's edge may be at `position`: in the open, vertices say whether a roof is
/// over them, so big triangles are cut where the camera can come close. Underground, all are.
fn max_edge(underground: bool) -> impl Fn(Vec3) -> f32 {
    move |position| {
        if underground {
            return f32::MAX;
        }
        let from_city = position.x.abs().max(position.z.abs()) - 240.0;
        8.0 + 0.12 * from_city.max(0.0)
    }
}

/// The middle of a zone, at the height of the old flat floor: where its meshes stand.
fn zone_middle(zone: (i32, i32)) -> Vec3 {
    Vec3::new(
        (zone.0 as f32 + 0.5) * ZONE,
        0.0,
        (zone.1 as f32 + 0.5) * ZONE,
    )
}

impl Palette {
    /// Whether `surface` shines in a great hall by its power alone (see [`super::hall`]): what is lit by a battery
    /// or a wick doesn't.
    fn waits_for_power(&self, surface: &Surface, arena: &Arena) -> bool {
        const BY_THEMSELVES: [&str; 6] = [
            "red_light",
            "sodium",
            "flame",
            "curtain_lit",
            "curtain_lit_green",
            "curtain_lit_red",
        ];
        surface.lighting == Lighting::Fullbright
            && !arena.halls().is_empty()
            && !BY_THEMSELVES
                .iter()
                .any(|name| self.by_name(name).material == surface.material)
    }
}

/// What the alpha of a vertex in a great hall says (see [`sheltered`]).
const IN_A_HALL: f32 = 1.5;

/// Whether the scenery of `surface` is lit, not a light itself.
fn is_lit(surface: &Surface) -> bool {
    surface.lighting == Lighting::Still
}

/// What is over each vertex of `batch`, for its material: white, and in the alpha 0 in the open, 1
/// under a roof (no snow settles there, the sky hardly lights it), 1.5 under a great hall's (see
/// [`super::hall`]), 2 underground.
fn sheltered(batch: &Batch, arena: &Arena, underground: bool, shines: bool) -> Vec<[f32; 4]> {
    (batch.positions.iter())
        .map(|p| {
            let over = match underground {
                true => 2.0,
                false => match Vec3::from(*p) {
                    // A lamp under what is gone of its roof is still the hall's.
                    p if !shines && arena.is_open_sky(p) => 0.0,
                    p if arena.hall(p).is_some() => IN_A_HALL,
                    _ => 1.0,
                },
            };
            [1.0, 1.0, 1.0, over]
        })
        .collect()
}

/// Vertices gathered from many shapes, which become a single mesh.
#[derive(Default)]
struct Batch {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

impl Batch {
    /// Adds a mesh placed by `t`, cutting its triangles longer than `max_edge` says.
    fn add(&mut self, mesh: &Mesh, t: &Transform, metres: f32, max_edge: impl Fn(Vec3) -> f32) {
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
        let matrix = t.to_matrix();
        let inverse_scale = t.scale.recip();
        let positions: Vec<Vec3> = pos
            .iter()
            .map(|p| matrix.transform_point3(Vec3::from(*p)))
            .collect();
        let normals: Vec<Vec3> = nor
            .iter()
            .map(|n| (t.rotation * (Vec3::from(*n) * inverse_scale)).normalize_or_zero())
            .collect();
        let indices: Vec<u32> = match mesh.indices() {
            Some(Indices::U16(i)) => i.iter().map(|i| u32::from(*i)).collect(),
            Some(Indices::U32(i)) => i.clone(),
            None => (0..pos.len() as u32).collect(),
        };
        let triangles = indices.as_chunks::<3>().0.to_vec();
        self.add_triangles(positions, normals, triangles, metres, max_edge);
    }

    /// Adds a flat face through four corners in the world, counter-clockwise seen from its
    /// front.
    fn add_quad(&mut self, corners: [Vec3; 4], metres: f32, max_edge: impl Fn(Vec3) -> f32) {
        let [a, b, c, d] = corners;
        let normal = (b - a).cross(c - a).normalize_or_zero();
        let normal = if normal == Vec3::ZERO {
            (c - a).cross(d - a).normalize_or_zero()
        } else {
            normal
        };
        self.add_triangles(
            corners.to_vec(),
            vec![normal; 4],
            vec![[0, 1, 2], [0, 2, 3]],
            metres,
            max_edge,
        );
    }

    /// Adds triangles over vertices in the world, cutting first those with an edge longer than
    /// `max_edge` says.
    fn add_triangles(
        &mut self,
        mut positions: Vec<Vec3>,
        mut normals: Vec<Vec3>,
        triangles: Vec<[u32; 3]>,
        metres: f32,
        max_edge: impl Fn(Vec3) -> f32,
    ) {
        let triangles = subdivide(&mut positions, &mut normals, triangles, max_edge);
        let base = self.positions.len() as u32;
        for (p, n) in positions.iter().zip(&normals) {
            self.positions.push(p.to_array());
            self.normals.push(n.to_array());
            self.uvs.push((surface_uv(*p, *n) / metres).to_array());
        }
        self.indices
            .extend(triangles.iter().flatten().map(|index| base + index));
    }

    /// Adds some triangles of a grid of terrain: the vertices they use, with their normals.
    /// The texture is projected from above, whatever the slope, so that it doesn't tear where a
    /// slope meets flat ground.
    fn add_terrain(
        &mut self,
        vertices: &[Vec3],
        normals: &[Vec3],
        triangles: &[[u32; 3]],
        metres: f32,
    ) {
        let mut added: HashMap<u32, u32> = HashMap::new();
        for triangle in triangles {
            for &vertex in triangle {
                let index = *added.entry(vertex).or_insert_with(|| {
                    let (position, normal) = (vertices[vertex as usize], normals[vertex as usize]);
                    self.positions.push(position.to_array());
                    self.normals.push(normal.to_array());
                    self.uvs.push((position.xz() / metres).to_array());
                    self.positions.len() as u32 - 1
                });
                self.indices.push(index);
            }
        }
    }

    /// The mesh of the batch, to stand at `origin` (its vertices are in the world).
    fn into_mesh(self, over: Option<Vec<[f32; 4]>>, origin: Vec3) -> Mesh {
        let positions: Vec<[f32; 3]> = self
            .positions
            .into_iter()
            .map(|p| (Vec3::from(p) - origin).to_array())
            .collect();
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
        .with_inserted_indices(Indices::U32(self.indices));
        if let Some(over) = over {
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, over);
        }
        mesh
    }
}

/// Texture coordinates projected on a surface from its position and normal, in meters: u
/// horizontal along the face, v downwards (or down the slope). Seen from the side, flat ground
/// uses x and z.
pub(super) fn surface_uv(p: Vec3, n: Vec3) -> Vec2 {
    if n.y.abs() > 0.97 {
        return Vec2::new(p.x, p.z);
    }
    let t = Vec3::Y.cross(n).normalize_or_zero();
    let b = n.cross(t);
    Vec2::new(p.dot(t), -p.dot(b))
}

/// Cuts every triangle whose longest edge is longer than `max_edge` (at its middle) in two, until
/// none is. New vertices are shared between the triangles on both sides of a cut edge.
fn subdivide(
    positions: &mut Vec<Vec3>,
    normals: &mut Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
    max_edge: impl Fn(Vec3) -> f32,
) -> Vec<[u32; 3]> {
    let mut middles: HashMap<(u32, u32), u32> = HashMap::new();
    let mut pending = triangles;
    let mut done = Vec::with_capacity(pending.len());
    while let Some(triangle) = pending.pop() {
        let edge_length = |i: usize| {
            let (a, b) = (triangle[i], triangle[(i + 1) % 3]);
            positions[a as usize].distance(positions[b as usize])
        };
        let longest = (0..3)
            .max_by(|a, b| edge_length(*a).total_cmp(&edge_length(*b)))
            .unwrap_or(0);
        let (a, b, c) = (
            triangle[longest],
            triangle[(longest + 1) % 3],
            triangle[(longest + 2) % 3],
        );
        let middle_position = (positions[a as usize] + positions[b as usize]) / 2.0;
        if edge_length(longest) <= max_edge(middle_position) {
            done.push(triangle);
            continue;
        }
        let middle = *middles.entry((a.min(b), a.max(b))).or_insert_with(|| {
            let normal = (normals[a as usize] + normals[b as usize])
                .try_normalize()
                .unwrap_or(normals[a as usize]);
            positions.push(middle_position);
            normals.push(normal);
            positions.len() as u32 - 1
        });
        // The same winding as the original triangle.
        pending.push([a, middle, c]);
        pending.push([middle, b, c]);
    }
    done
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct BatchKey {
    material: AssetId<RetroMaterial>,
    zone: (i32, i32),
    /// See [`Canvas::underground`].
    underground: bool,
}

struct CityCanvas {
    houses: Vec<HouseKind>,
    house_parts: Vec<ModelParts>,
    props: HashMap<&'static str, ModelParts>,
    fixtures: HashMap<FixtureKind, ModelParts>,
    /// The models of the fixtures' parts, by fixture and number.
    part_models: HashMap<(FixtureKind, u16), ModelParts>,
    palette: Palette,
    /// The models the map brings, by their place among its models and the texture covering them:
    /// each part with its surface.
    imported: HashMap<(u8, Option<u8>), Vec<(Surface, Mesh)>>,
    /// The ground painted with the map's own textures, by slot.
    custom_ground: HashMap<u8, Surface>,
    /// Each shape is meshed once per size.
    shapes: HashMap<String, Mesh>,
    batches: HashMap<BatchKey, (Surface, Batch)>,
    /// The map's lamps, known before the city is drawn.
    lamps: Vec<Lamp>,
    sounds: Vec<(Vec3, AmbientSound)>,
    /// What the game doesn't draw, to show it when asked.
    marks: Vec<(Mark, Transform, Vec3)>,
    /// The waters, drawn once the rest is (each flows its way: a material of its own).
    waters: Vec<Water>,
    /// The panes of glass, each drawn on its own (it breaks), by their place among the arena's.
    panes: Vec<(usize, Vec<(Material, [Vec3; 4])>)>,
    /// The mirrors of the fixtures placed whole: they don't break, as their windows don't.
    mirrors: Vec<Mirror>,
    /// The swings, drawn moving (see `swings`).
    swings: Vec<Swing>,
    /// Whether what is drawn now is underground (see [`Canvas::underground`]).
    underground: bool,
    /// Where fires burn: what is of the flames' material isn't drawn itself.
    fires: Fires,
}

impl CityCanvas {
    /// Draws the waters, each with its rapids flowing along it: the texture slides the way the
    /// current goes, as fast.
    fn draw_waters(&mut self, maker: &mut SurfaceMaker) {
        for water in core::mem::take(&mut self.waters) {
            let corners = water.surface_corners();
            let [a, b, c, _] = corners;
            let normal = (b - a).cross(c - a).normalize_or(Vec3::Y);
            let metres = Texture::Rapids.metres();
            // The texture coordinates are projected from the position (see `surface_uv`), so a
            // move along the current moves them by its projection; the shader adds the scroll.
            let scroll = -surface_uv(water.current(), normal) / metres;
            let material = maker
                .world
                .material(Color::WHITE, Lighting::Still)
                .with_texture(Some(maker.textures.get(Texture::Rapids)))
                .with_scroll(scroll);
            let surface = maker.add(material, Lighting::Still, Some(Texture::Rapids));
            self.add_quad(surface, corners);
        }
    }

    /// Adds a face through four corners in the world, of `surface`.
    fn add_quad(&mut self, surface: Surface, corners: [Vec3; 4]) {
        let middle = corners.iter().sum::<Vec3>() / 4.0;
        let zone = (
            (middle.x / ZONE).floor() as i32,
            (middle.z / ZONE).floor() as i32,
        );
        let key = BatchKey {
            material: surface.material.id(),
            zone,
            underground: self.underground,
        };
        let metres = surface.metres;
        self.batches
            .entry(key)
            .or_insert_with(|| (surface, Batch::default()))
            .1
            .add_quad(corners, metres, max_edge(self.underground));
    }

    fn add(&mut self, surface: Surface, mesh: &Mesh, t: &Transform) {
        let zone = (
            (t.translation.x / ZONE).floor() as i32,
            (t.translation.z / ZONE).floor() as i32,
        );
        let key = BatchKey {
            material: surface.material.id(),
            zone,
            underground: self.underground,
        };
        let metres = surface.metres;
        self.batches
            .entry(key)
            .or_insert_with(|| (surface, Batch::default()))
            .1
            .add(mesh, t, metres, max_edge(self.underground));
    }

    /// Spawns the merged meshes, with the lamps' glows and the city's sounds.
    fn finish(
        mut self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        arena: &Arena,
        marks: ShowMarks,
    ) {
        if marks.0 {
            let cube = Cuboid::from_size(Vec3::ONE).into();
            for (mark, t, size) in core::mem::take(&mut self.marks) {
                let surface = match mark {
                    Mark::Clip => self.palette.clip.clone(),
                    Mark::Solid => self.palette.solid_mark.clone(),
                    Mark::Slope => self.palette.slope_mark.clone(),
                    Mark::Portal => self.palette.portal_mark.clone(),
                };
                self.add(surface, &cube, &t.with_scale(size));
            }
        }
        for (key, (surface, batch)) in self.batches {
            let origin = zone_middle(key.zone);
            let told = is_lit(&surface) || self.palette.waits_for_power(&surface, arena);
            let over = told.then(|| sheltered(&batch, arena, key.underground, !is_lit(&surface)));
            commands.spawn((
                CityPart,
                DespawnOnExit(AppState::InGame),
                Transform::from_translation(origin),
                Mesh3d(meshes.add(batch.into_mesh(over, origin))),
                MeshMaterial3d(surface.material.clone()),
            ));
        }
        for (index, faces) in core::mem::take(&mut self.panes) {
            let mut parts: HashMap<Material, Batch> = HashMap::new();
            for (material, corners) in faces {
                if material == Material::Mirror
                    && let Some(mirror) = Mirror::between(corners)
                {
                    commands.spawn((
                        CityPart,
                        DespawnOnExit(AppState::InGame),
                        PaneVisual(index),
                        mirror,
                    ));
                    continue;
                }
                let metres = self.palette.by_name(material.name()).metres;
                parts
                    .entry(material)
                    .or_default()
                    .add_quad(corners, metres, max_edge(false));
            }
            for (material, batch) in parts {
                let surface = self.palette.by_name(material.name());
                let over = is_lit(surface).then(|| sheltered(&batch, arena, false, false));
                commands.spawn((
                    Name::new("Pane"),
                    CityPart,
                    DespawnOnExit(AppState::InGame),
                    PaneVisual(index),
                    Mesh3d(meshes.add(batch.into_mesh(over, Vec3::ZERO))),
                    MeshMaterial3d(surface.material.clone()),
                ));
            }
        }
        for mirror in self.mirrors {
            commands.spawn((CityPart, DespawnOnExit(AppState::InGame), mirror));
        }
        for corona in self.lamps.iter().filter_map(Corona::lamp) {
            commands.spawn((CityPart, DespawnOnExit(AppState::InGame), corona));
        }
        for (at, sound) in self.sounds {
            commands.spawn((
                Name::new("Ambient sound"),
                CityPart,
                DespawnOnExit(AppState::InGame),
                AmbientEmitter(sound),
                Transform::from_translation(at),
            ));
        }
    }
}

impl Canvas for CityCanvas {
    fn houses(&self) -> &[HouseKind] {
        &self.houses
    }

    fn shape(&mut self, paint: Paint, shape: Shape, transform: Transform, _outlined: bool) {
        let mesh = self
            .shapes
            .entry(format!("{shape:?}"))
            .or_insert_with(|| mesh(shape))
            .clone();
        let surface = self.palette.paint(paint).clone();
        self.add(surface, &mesh, &transform);
    }

    fn model(&mut self, model: Model, transform: Transform) {
        if let Model::Imported { asset, texture } = model {
            for (surface, mesh) in self
                .imported
                .get(&(asset, texture))
                .cloned()
                .unwrap_or_default()
            {
                self.add(surface, &mesh, &transform);
            }
            return;
        }
        let parts = match model {
            Model::House(i) => self.house_parts.get(i),
            Model::Prop(name) => self.props.get(name),
            Model::Fixture(kind) => self.fixtures.get(&kind),
            Model::Part { fixture, index } => self.part_models.get(&(fixture, index)),
            Model::Imported { .. } => None,
        };
        for (name, mesh) in parts.cloned().unwrap_or_default() {
            if name == Material::Flame.name() {
                self.fires.add_mesh(&mesh, &transform);
                continue;
            }
            if name == Material::Mirror.name() {
                self.mirrors.extend(Mirror::of_mesh(&mesh, &transform));
            }
            let surface = self.palette.by_name(&name).clone();
            self.add(surface, &mesh, &transform);
        }
    }

    fn sound(&mut self, at: Vec3, sound: AmbientSound) {
        self.sounds.push((at, sound));
    }

    fn quad(&mut self, material: Material, corners: [Vec3; 4]) {
        if material == Material::Flame {
            self.fires.add(&corners);
            return;
        }
        let surface = self.palette.by_name(material.name()).clone();
        self.add_quad(surface, corners);
    }

    fn water(&mut self, water: &Water) {
        self.waters.push(*water);
    }

    fn pane(&mut self, index: usize, faces: &[(Material, [Vec3; 4])]) {
        self.panes.push((index, faces.to_vec()));
    }

    fn swing(&mut self, swing: &Swing) {
        self.swings.push(*swing);
    }

    fn underground(&mut self, below: bool) {
        self.underground = below;
    }

    fn mark(&mut self, mark: Mark, transform: Transform, size: Vec3) {
        self.marks.push((mark, transform, size));
    }

    fn terrain(&mut self, grid: &Grid) {
        let terrain = grid.terrain;
        let (mut vertices, mut triangles) = terrain.mesh(&grid.holes);
        let columns = terrain.columns();
        let nodes = columns * terrain.rows();
        let cut = vertices.len();
        // A patch's edge hangs down, from both sides, lit as the ground it hangs from.
        for quad in grid.skirt() {
            let first = vertices.len() as u32;
            vertices.extend(quad);
            let [a, b, c, d] = [0, 1, 2, 3].map(|k| first + k);
            triangles.extend([[a, b, c], [a, c, d], [a, c, b], [a, d, c]]);
        }
        // Where holes cut the ground, the vertices are its own, past the grid's; the skirt's last.
        let normals: Vec<Vec3> = (0..vertices.len())
            .map(|i| {
                grid.turned(if i < nodes {
                    terrain.smooth_normal(i % columns, i / columns)
                } else if i < cut {
                    terrain.normal_at(vertices[i].xz())
                } else {
                    Vec3::Y
                })
            })
            .collect();
        // What it is painted with is read on the grid; where it lies, on the map.
        let painted: Vec<Vec3> = vertices.clone();
        let vertices: Vec<Vec3> = vertices.into_iter().map(|v| grid.world(v)).collect();
        // One mesh per zone, as the rest of the scenery, so that the GPU can skip what is off
        // screen.
        let mut zones: HashMap<((i32, i32), terrain::Surface), Vec<[u32; 3]>> = HashMap::new();
        for triangle in triangles {
            let middle = triangle.iter().map(|&i| vertices[i as usize]).sum::<Vec3>() / 3.0;
            let zone = (
                (middle.x / ZONE).floor() as i32,
                (middle.z / ZONE).floor() as i32,
            );
            // The middle of a triangle is in its cell.
            let on_grid = triangle.iter().map(|&i| painted[i as usize]).sum::<Vec3>() / 3.0;
            let surface = terrain.surface_at(on_grid.xz());
            zones.entry((zone, surface)).or_default().push(triangle);
        }
        for ((zone, painted), triangles) in zones {
            let surface = match painted.custom_slot() {
                Some(slot) => self.custom_ground.get(&slot).cloned(),
                None => self.palette.ground.get(builtin_index(painted)).cloned(),
            }
            .unwrap_or_else(|| self.palette.ground[0].clone());
            let key = BatchKey {
                material: surface.material.id(),
                zone,
                underground: false,
            };
            let metres = surface.metres;
            self.batches
                .entry(key)
                .or_insert_with(|| (surface.clone(), Batch::default()))
                .1
                .add_terrain(&vertices, &normals, &triangles, metres);
        }
    }
}

/// The place of a built-in surface among [`terrain::Surface::BUILT_IN`].
fn builtin_index(surface: terrain::Surface) -> usize {
    terrain::Surface::BUILT_IN
        .iter()
        .position(|&candidate| candidate == surface)
        .unwrap_or(0)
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
        Shape::Ramp {
            length,
            width,
            low,
            high,
        } => {
            let l = length / 2.0;
            let profile = [
                Vec2::new(-l, 0.0),
                Vec2::new(l, 0.0),
                Vec2::new(l, high),
                Vec2::new(-l, low),
            ];
            extrusion(&profile, width)
        }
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

/// Makes what a map brings ready to draw: the models that stand in it, the textures it paints with.
struct Bringer<'a> {
    assets: &'a MapAssets,
    imports: &'a mut Imports,
    images: &'a mut Assets<Image>,
    materials: &'a mut Assets<RetroMaterial>,
    world: &'a RetroWorld,
}

impl Bringer<'_> {
    fn prepare(&mut self, map: &Map, canvas: &mut CityCanvas) {
        for element in &map.elements {
            let Element::Imported(model) = element else {
                continue;
            };
            let key = (model.asset, model.texture);
            if canvas.imported.contains_key(&key) {
                continue;
            }
            let covering = model.texture.and_then(|n| self.texture(n, 2.0));
            let parts = self.model(usize::from(model.asset), covering);
            canvas.imported.insert(key, parts);
        }
        if let Some(painted) = map.relief().highest_custom_slot() {
            for slot in 0..=painted {
                if let Some(surface) = self.texture(slot, 4.0) {
                    canvas.custom_ground.insert(slot, surface);
                }
            }
        }
    }

    /// A surface covered with the `n`th texture of the pack.
    fn texture(&mut self, n: u8, metres: f32) -> Option<Surface> {
        let bytes = &self.assets.nth(AssetKind::Texture, usize::from(n))?.bytes;
        let image = self.imports.image(bytes, self.images)?;
        let material = self
            .world
            .material(Color::WHITE, Lighting::Still)
            .with_texture(Some(image));
        Some(Surface {
            material: self.materials.add(material),
            lighting: Lighting::Still,
            metres,
        })
    }

    /// The parts of the `n`th model of the pack: in the colors of its file, or all in `covering`.
    fn model(&mut self, n: usize, covering: Option<Surface>) -> Vec<(Surface, Mesh)> {
        let Some(asset) = self.assets.nth(AssetKind::Model, n) else {
            return Vec::new();
        };
        let Some(data) = self.imports.model(&asset.bytes) else {
            return Vec::new();
        };
        data.parts
            .iter()
            .map(|part| {
                let surface = covering.clone().unwrap_or_else(|| {
                    let color =
                        Color::linear_rgba(part.color.x, part.color.y, part.color.z, part.color.w);
                    Surface {
                        material: self
                            .materials
                            .add(self.world.material(color, Lighting::Still)),
                        lighting: Lighting::Still,
                        metres: 1.0,
                    }
                });
                (surface, mesh_of(part))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_edges_are_cut_until_short_enough() {
        // A 10 m square of two triangles.
        let mut positions = vec![
            Vec3::ZERO,
            Vec3::new(10.0, 0.0, 0.0),
            Vec3::new(10.0, 0.0, 10.0),
            Vec3::new(0.0, 0.0, 10.0),
        ];
        let mut normals = vec![Vec3::Y; 4];
        let triangles = subdivide(
            &mut positions,
            &mut normals,
            vec![[0, 2, 1], [0, 3, 2]],
            |_| 3.0,
        );
        assert!(triangles.len() > 8);
        let mut area = 0.0;
        for [a, b, c] in &triangles {
            let (a, b, c) = (
                positions[*a as usize],
                positions[*b as usize],
                positions[*c as usize],
            );
            for (from, to) in [(a, b), (b, c), (c, a)] {
                assert!(from.distance(to) <= 3.0 + 1e-4);
            }
            let cross = (b - a).cross(c - a);
            // Wound the same way as the original triangles.
            assert!(cross.y > 0.0);
            area += cross.length() / 2.0;
        }
        assert!((area - 100.0).abs() < 1e-2, "{area}");
        assert!(normals.iter().all(|n| *n == Vec3::Y));
    }

    #[test]
    fn cut_edges_share_their_new_vertex() {
        let mut positions = vec![
            Vec3::ZERO,
            Vec3::new(10.0, 0.0, 0.0),
            Vec3::new(10.0, 0.0, 10.0),
            Vec3::new(0.0, 0.0, 10.0),
        ];
        let mut normals = vec![Vec3::Y; 4];
        subdivide(
            &mut positions,
            &mut normals,
            vec![[0, 2, 1], [0, 3, 2]],
            |_| 12.0,
        );
        // Only the shared diagonal (14 m) is cut, once.
        assert_eq!(positions.len(), 5);
    }

    /// A 40 m wall, as the city has many.
    fn wall() -> [Vec3; 4] {
        [
            Vec3::ZERO,
            Vec3::new(40.0, 0.0, 0.0),
            Vec3::new(40.0, 10.0, 0.0),
            Vec3::new(0.0, 10.0, 0.0),
        ]
    }

    #[test]
    fn zone_meshes_stand_at_their_zone_middle() {
        let mut batch = Batch::default();
        batch.add_quad(wall(), 1.0, max_edge(false));
        let origin = zone_middle((0, 0));
        assert_eq!(origin, Vec3::new(40.0, 0.0, 40.0));
        let mesh = batch.into_mesh(None, origin);
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("positions");
        };
        assert!(positions.contains(&[-40.0, 0.0, -40.0]));
    }

    #[test]
    fn triangles_are_coarser_far_from_the_city_and_whole_underground() {
        assert_eq!(max_edge(false)(Vec3::new(100.0, 0.0, -200.0)), 8.0);
        assert!(max_edge(false)(Vec3::new(800.0, 0.0, 0.0)) > 50.0);
        let mut batch = Batch::default();
        batch.add_quad(wall(), 1.0, max_edge(true));
        assert_eq!(batch.indices.len(), 6);
    }

    #[test]
    fn textures_follow_the_faces() {
        // On a wall facing +Z, u runs along x and v downwards.
        let a = surface_uv(Vec3::new(0.0, 2.0, 0.0), Vec3::Z);
        let b = surface_uv(Vec3::new(1.0, 1.0, 0.0), Vec3::Z);
        assert!((a.x - b.x).abs() == 1.0);
        assert_eq!(b.y - a.y, 1.0);
        // On the ground, x and z.
        assert_eq!(
            surface_uv(Vec3::new(3.0, 0.0, 4.0), Vec3::Y),
            Vec2::new(3.0, 4.0)
        );
    }
}
