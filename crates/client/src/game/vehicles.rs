//! The vehicles' looks (see [`sukid_shared::vehicles`]): their Blender models
//! (`models/fixtures/vehicle_<name>.glb`), lit as they move, and what is left of one
//! that went off: burnt black, its glass gone, burning a while.

use super::doors::with_projected_uvs;
use super::effects::Effects;
use super::materials::material_look;
use super::mirrors::Mirror;
use super::render::{Lighting, RetroMaterial, RetroWorld};
use super::textures::TextureLibrary;
use bevy::gltf::{Gltf, GltfMaterial, GltfMesh};
use bevy::prelude::*;
use std::collections::HashMap;
use sukid_shared::arena::Arena;
use sukid_shared::vehicles::{VehicleKind, Wrecked};

/// How long a wreck burns, in seconds.
const BURNS: f32 = 45.0;
/// How many tongues of fire a burning wreck throws up a second.
const FLAMES_PER_SECOND: f32 = 9.0;
/// How dark a wreck is, from its colors.
const CHARRED: f32 = 0.2;

/// Asks for the model of a vehicle on this entity, which has a `Transform` and a `Visibility`
/// (a prop of the game, or of an editor).
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct VehicleLook(pub VehicleKind);

/// A part of a vehicle's model: the material it takes in a wreck, none if it is glass.
#[derive(Component)]
struct VehiclePart(Option<Handle<RetroMaterial>>);

/// Marks the vehicles whose model is on, and whether they are drawn as wrecks.
#[derive(Component)]
struct Dressed {
    wrecked: bool,
}

/// A wreck burning: how long it has left, and the flames it owes.
#[derive(Component)]
struct Burning {
    left: f32,
    owed: f32,
}

/// The models, then, once loaded, their parts: each mesh with its material as new and burnt.
#[derive(Resource)]
struct VehicleModels {
    files: Vec<Handle<Gltf>>,
    parts: Option<Vec<Vec<ModelPart>>>,
}

#[derive(Clone)]
struct ModelPart {
    mesh: Handle<Mesh>,
    material: Handle<RetroMaterial>,
    wreck: Option<Handle<RetroMaterial>>,
}

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Startup, load_models);
    app.add_systems(
        Update,
        (
            prepare_models,
            dress,
            // Broken glass and flames are effects, which stand on the map: none before it arrives.
            (wreck, burn).chain().run_if(resource_exists::<Arena>),
        )
            .chain(),
    );
}

fn load_models(assets: Res<AssetServer>, mut commands: Commands) {
    let files = VehicleKind::ALL
        .iter()
        .map(|kind| assets.load(format!("models/fixtures/vehicle_{}.glb", kind.name())))
        .collect();
    commands.insert_resource(VehicleModels { files, parts: None });
}

/// Once the files are loaded: each part with its texture projected by position, its material
/// and its burnt one.
#[allow(clippy::too_many_arguments)]
fn prepare_models(
    mut models: ResMut<VehicleModels>,
    assets: Res<AssetServer>,
    gltfs: Res<Assets<Gltf>>,
    gltf_meshes: Res<Assets<GltfMesh>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<RetroMaterial>>,
    world: Res<RetroWorld>,
    textures: Res<TextureLibrary>,
) {
    let loaded = models
        .files
        .iter()
        .all(|file| assets.is_loaded_with_dependencies(file));
    if models.parts.is_some() || !loaded {
        return;
    }
    let mut looks: HashMap<String, (Handle<RetroMaterial>, Option<Handle<RetroMaterial>>)> =
        HashMap::new();
    let mut all = Vec::new();
    for file in &models.files {
        let mut parts = Vec::new();
        if let Some(gltf) = gltfs.get(file) {
            let names: HashMap<AssetId<GltfMaterial>, String> = gltf
                .named_materials
                .iter()
                .map(|(name, material)| (material.id(), name.to_string()))
                .collect();
            for primitive in gltf
                .meshes
                .iter()
                .filter_map(|mesh| gltf_meshes.get(mesh))
                .flat_map(|mesh| &mesh.primitives)
            {
                let Some(mesh) = meshes.get(&primitive.mesh).cloned() else {
                    continue;
                };
                let name = primitive
                    .material
                    .as_ref()
                    .and_then(|material| names.get(&material.id()))
                    .cloned()
                    .unwrap_or_default();
                let (tint, texture, lighting) = material_look(&name).unwrap_or((
                    Color::srgb(0.5, 0.5, 0.55),
                    None,
                    Lighting::Moving,
                ));
                let glass = name.starts_with("glass");
                let (material, wreck) = looks
                    .entry(name.clone())
                    .or_insert_with(|| {
                        let lighting = match lighting {
                            Lighting::Still => Lighting::Moving,
                            other => other,
                        };
                        let image = texture.map(|texture| textures.get(texture));
                        let new = if glass {
                            world.glass(Color::srgb(0.32, 0.38, 0.44), Lighting::Moving)
                        } else {
                            world
                                .material(tint, lighting)
                                .with_texture(image.clone())
                                .with_finish_of(texture)
                        };
                        // Glass is gone from a wreck; what glowed is out; the rest is burnt.
                        let burnt = (!glass).then(|| {
                            let charred = Color::from(tint.to_linear() * CHARRED).with_alpha(1.0);
                            materials.add(
                                world
                                    .material(charred, Lighting::Moving)
                                    .with_texture(image),
                            )
                        });
                        (materials.add(new), burnt)
                    })
                    .clone();
                let metres = texture.map_or(1.0, |texture| texture.metres());
                parts.push(ModelPart {
                    mesh: meshes.add(with_projected_uvs(mesh, metres)),
                    material,
                    wreck,
                });
            }
        }
        all.push(parts);
    }
    models.parts = Some(all);
}

/// Puts its model on every vehicle that has none, once the models are ready: as a wreck if it
/// is one already.
fn dress(
    models: Res<VehicleModels>,
    vehicles: Query<(Entity, &VehicleLook, Has<Wrecked>), Without<Dressed>>,
    mut commands: Commands,
) {
    let Some(parts) = &models.parts else {
        return;
    };
    for (entity, look, wrecked) in &vehicles {
        commands
            .entity(entity)
            .insert(Dressed { wrecked })
            .with_children(|vehicle| {
                for part in &parts[look.0 as usize] {
                    let material = match (&part.wreck, wrecked) {
                        (None, true) => continue,
                        (Some(burnt), true) => burnt.clone(),
                        _ => part.material.clone(),
                    };
                    vehicle.spawn((
                        Mesh3d(part.mesh.clone()),
                        MeshMaterial3d(material),
                        VehiclePart(part.wreck.clone()),
                    ));
                }
            });
    }
}

/// A vehicle that went off while seen: its glass breaks, the rest burns black, and it burns.
fn wreck(
    mut vehicles: Query<(Entity, &mut Dressed, &Children), With<Wrecked>>,
    mut parts: Query<(
        &VehiclePart,
        &mut MeshMaterial3d<RetroMaterial>,
        &GlobalTransform,
        &Mesh3d,
    )>,
    meshes: Res<Assets<Mesh>>,
    mut effects: Effects,
    mut commands: Commands,
) {
    for (entity, mut dressed, children) in &mut vehicles {
        if dressed.wrecked {
            continue;
        }
        dressed.wrecked = true;
        for &child in children {
            if let Ok((part, mut material, place, mesh)) = parts.get_mut(child) {
                match &part.0 {
                    Some(burnt) => material.0 = burnt.clone(),
                    None => {
                        // Its windows are one mesh: each breaks, by its outer face.
                        let windows = (meshes.get(&mesh.0))
                            .map(|mesh| Mirror::of_mesh(mesh, &place.compute_transform()));
                        let middle = place.translation();
                        for window in windows.into_iter().flatten() {
                            let out = window.normal;
                            if out.with_y(0.0).dot(window.center - middle) > 0.0 {
                                let half = (window.size / 2.0).extend(0.0);
                                effects.shatter(window.center, half, out.x.atan2(out.z), None);
                            }
                        }
                        commands.entity(child).despawn();
                    }
                }
            }
        }
        commands.entity(entity).insert(Burning {
            left: BURNS,
            owed: 0.0,
        });
    }
}

/// Burning wrecks throw up flames and soot, fewer as the fire dies down.
fn burn(
    time: Res<Time>,
    mut wrecks: Query<(Entity, &GlobalTransform, &mut Burning)>,
    mut effects: Effects,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    for (entity, transform, mut burning) in &mut wrecks {
        burning.left -= dt;
        if burning.left <= 0.0 {
            commands.entity(entity).remove::<Burning>();
            continue;
        }
        let strength = (burning.left / BURNS).sqrt();
        burning.owed += dt * FLAMES_PER_SECOND * strength;
        while burning.owed >= 1.0 {
            burning.owed -= 1.0;
            effects.flame(transform.translation(), strength);
        }
    }
}
