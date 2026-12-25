//! Shows the doors where the server swings them (interpolated, like props), and plays their
//! sounds: opening, shutting, and the rattle of a locked one, heard from how they move.
//!
//! A door's leaf is a Blender model (`models/fixtures/door_<style>.glb`), lit per vertex as it
//! moves, hung at its doorway (see [`sukid_shared::doors`]).

use super::city::surface_uv;
use super::materials::material_look;
use super::render::{Lighting, RetroMaterial, RetroWorld};
use super::textures::TextureLibrary;
use crate::audio::{PlaySound, SoundEffect, distance_volume};
use bevy::gltf::{Gltf, GltfMaterial, GltfMesh};
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use bevy::transform::TransformSystems;
use std::collections::HashMap;
use sukid_shared::arena::Arena;
use sukid_shared::doors::{CLOSED, Door, DoorKnocks, DoorStyle, DoorSwing};

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Startup, load_models);
    app.add_systems(Update, (prepare_models, spawn_visuals, hear_doors).chain());
    app.add_systems(PostUpdate, place_doors.before(TransformSystems::Propagate));
}

/// The leaves' models: their files, then, once loaded, their parts ready to draw.
#[derive(Resource)]
struct DoorModels {
    files: Vec<Handle<Gltf>>,
    parts: Option<Vec<Vec<(Handle<Mesh>, Handle<RetroMaterial>)>>>,
}

/// Marks the doors whose leaf was given its model, and remembers how they were last heard.
#[derive(Component)]
struct DoorVisuals {
    swing: f32,
    knocks: u8,
}

fn load_models(assets: Res<AssetServer>, mut commands: Commands) {
    let files = DoorStyle::ALL
        .iter()
        .map(|style| assets.load(format!("models/fixtures/door_{}.glb", style.name())))
        .collect();
    commands.insert_resource(DoorModels { files, parts: None });
}

/// Once the files are loaded: each part of each leaf, with its texture projected by position and
/// its material lit per vertex.
#[allow(clippy::too_many_arguments)]
fn prepare_models(
    mut models: ResMut<DoorModels>,
    assets: Res<AssetServer>,
    gltfs: Res<Assets<Gltf>>,
    gltf_meshes: Res<Assets<GltfMesh>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<RetroMaterial>>,
    world: Res<RetroWorld>,
    textures: Res<TextureLibrary>,
) {
    if models.parts.is_some()
        || !models
            .files
            .iter()
            .all(|file| assets.is_loaded_with_dependencies(file))
    {
        return;
    }
    let mut looks: HashMap<String, Handle<RetroMaterial>> = HashMap::new();
    let mut leaves = Vec::new();
    for file in &models.files {
        let mut parts = Vec::new();
        let Some(gltf) = gltfs.get(file) else {
            leaves.push(parts);
            continue;
        };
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
                Color::srgb(0.5, 0.5, 0.5),
                None,
                Lighting::Dynamic,
            ));
            let material = looks
                .entry(name.clone())
                .or_insert_with(|| {
                    let lighting = match lighting {
                        Lighting::Prelit => Lighting::Dynamic,
                        other => other,
                    };
                    let mut material = world
                        .material(tint, lighting)
                        .with_texture(texture.map(|texture| textures.get(texture)))
                        .with_finish_of(texture);
                    if name == "glass_clear" {
                        material = world
                            .material(Color::srgba(0.5, 0.6, 0.72, 0.32), Lighting::Dynamic)
                            .with_alpha_mode(AlphaMode::Blend);
                    }
                    materials.add(material)
                })
                .clone();
            let metres = texture.map_or(1.0, |texture| texture.metres());
            parts.push((meshes.add(with_projected_uvs(mesh, metres)), material));
        }
        leaves.push(parts);
    }
    models.parts = Some(leaves);
}

/// Texture coordinates projected by position, as the city's (see [`surface_uv`]).
pub(super) fn with_projected_uvs(mut mesh: Mesh, metres: f32) -> Mesh {
    let (
        Some(VertexAttributeValues::Float32x3(positions)),
        Some(VertexAttributeValues::Float32x3(normals)),
    ) = (
        mesh.attribute(Mesh::ATTRIBUTE_POSITION),
        mesh.attribute(Mesh::ATTRIBUTE_NORMAL),
    )
    else {
        return mesh;
    };
    let uvs: Vec<[f32; 2]> = positions
        .iter()
        .zip(normals)
        .map(|(p, n)| (surface_uv(Vec3::from(*p), Vec3::from(*n)) / metres).to_array())
        .collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh
}

/// Hangs a leaf's model on every door that has none, once the models are ready.
fn spawn_visuals(
    models: Res<DoorModels>,
    arena: Option<Res<Arena>>,
    doors: Query<(Entity, &Door, &DoorSwing, Option<&DoorKnocks>), Without<DoorVisuals>>,
    mut commands: Commands,
) {
    let (Some(parts), Some(arena)) = (&models.parts, arena) else {
        return;
    };
    for (entity, door, swing, knocks) in &doors {
        let Some(doorway) = arena.doors().get(usize::from(door.0)) else {
            continue;
        };
        commands
            .entity(entity)
            .insert((
                DoorVisuals {
                    swing: swing.0,
                    knocks: knocks.map_or(0, |knocks| knocks.0),
                },
                leaf_transform(doorway.hinge, doorway.yaw + swing.0),
                Visibility::default(),
            ))
            .with_children(|leaf| {
                for (mesh, material) in &parts[doorway.style as usize] {
                    leaf.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone())));
                }
            });
    }
}

fn leaf_transform(hinge: Vec3, yaw: f32) -> Transform {
    Transform::from_translation(hinge).with_rotation(Quat::from_rotation_y(yaw))
}

/// Turns the leaves to the swing the server says (interpolated).
fn place_doors(
    arena: Option<Res<Arena>>,
    mut doors: Query<(&Door, &DoorSwing, &mut Transform), With<DoorVisuals>>,
) {
    let Some(arena) = arena else {
        return;
    };
    for (door, swing, mut transform) in &mut doors {
        if let Some(doorway) = arena.doors().get(usize::from(door.0)) {
            transform.set_if_neq(leaf_transform(doorway.hinge, doorway.yaw + swing.0));
        }
    }
}

/// A door that starts opening creaks or clicks, one that closes shuts, a locked one rattles.
fn hear_doors(
    arena: Option<Res<Arena>>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut doors: Query<(&Door, &DoorSwing, Option<&DoorKnocks>, &mut DoorVisuals)>,
    mut commands: Commands,
) {
    let (Some(arena), Some(listener)) = (arena, listener) else {
        return;
    };
    for (door, swing, knocks, mut heard) in &mut doors {
        let knocks = knocks.map_or(0, |knocks| knocks.0);
        let was_closed = heard.swing.abs() < CLOSED;
        let is_closed = swing.0.abs() < CLOSED;
        let knocked = knocks != heard.knocks;
        if was_closed == is_closed && !knocked {
            heard.swing = swing.0;
            continue;
        }
        heard.swing = swing.0;
        heard.knocks = knocks;
        let Some(doorway) = arena.doors().get(usize::from(door.0)) else {
            continue;
        };
        let style = doorway.style;
        let heavy = matches!(style, DoorStyle::Garage | DoorStyle::Blast);
        let effect = if knocked {
            SoundEffect::DoorRattle
        } else if !is_closed && heavy {
            SoundEffect::DoorHeavy
        } else if !is_closed && doorway.locked {
            // Nobody opens it but by breaking it down.
            SoundEffect::WallBreak
        } else if !is_closed {
            SoundEffect::DoorOpen
        } else {
            SoundEffect::DoorClose
        };
        let (middle, _) = doorway.leaf(swing.0);
        let volume = distance_volume(listener.translation(), middle);
        if volume > 0.0 {
            // Metal sounds lower and longer than wood.
            let speed = if style.is_metal() { 0.85 } else { 1.0 };
            commands.trigger(
                PlaySound::new(effect)
                    .at(middle)
                    .with_volume(volume)
                    .with_speed(speed),
            );
        }
    }
}
