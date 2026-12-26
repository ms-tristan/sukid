//! Shows the doors where the server swings them (interpolated, like props), and plays their
//! sounds: opening, shutting, and the rattle of a locked one, heard from how they move.
//!
//! A door's leaf is a Blender model (`models/fixtures/door_<style>.glb`), lit as it
//! moves, hung at its doorway (see [`sukid_shared::doors`]), and so is its handle
//! (`handle_<style>.glb`), on both its faces (see [`super::handles`]). Used, the handle turns, and the door
//! swings; or it doesn't: locked, the handle jerks and the leaf shudders, and so it does when a body keeps
//! it shut.

use super::city::surface_uv;
use super::handles::{self, DoorHandle, JERKED};
use super::materials::material_look;
use super::render::{Lighting, RetroMaterial, RetroWorld};
use super::textures::TextureLibrary;
use crate::audio::{PlaySound, SoundEffect, distance_volume};
use bevy::gltf::{Gltf, GltfMaterial, GltfMesh};
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use bevy::transform::TransformSystems;
use core::f32::consts::{FRAC_PI_2, PI};
use std::collections::HashMap;
use sukid_shared::arena::Arena;
use sukid_shared::city::FIXTURE_SCALE;
use sukid_shared::doors::{CLOSED, Door, DoorStyle, DoorSwing, DoorTries};

/// How long after its latch let it go a door that hasn't moved is held shut by something, in seconds:
/// clients see it move a little after its handle.
const HELD_SHUT: f32 = 0.4;
/// How far the leaf of a door tried for nothing shudders, in radians, and how fast.
const SHUDDER: f32 = 0.008;
const SHUDDERS: f32 = 70.0;

/// Where the spindle of a style's handle is on its leaf (from the foot of its hinged edge, at the size it
/// was designed), how far it turns, in radians, and whether it stays so while the door is open.
fn handle(style: DoorStyle) -> (Vec2, f32, bool) {
    match style {
        DoorStyle::Flat => (Vec2::new(0.8, 1.0), 0.75, false),
        DoorStyle::Entrance => (Vec2::new(0.88, 1.08), 0.75, false),
        DoorStyle::Glazed => (Vec2::new(0.955, 1.14), 0.75, false),
        DoorStyle::Plank => (Vec2::new(0.78, 1.03), 1.2, false),
        DoorStyle::Garage => (Vec2::new(1.14, 1.15), FRAC_PI_2, true),
        DoorStyle::Hatch => (Vec2::new(0.76, 0.625), 1.2, true),
        DoorStyle::Blast => (Vec2::new(0.55, 1.0), 1.5 * PI, true),
    }
}

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Startup, load_models);
    app.add_systems(
        Update,
        (
            prepare_models,
            spawn_visuals,
            try_doors,
            hear_doors,
            handles::turn,
        )
            .chain(),
    );
    app.add_systems(PostUpdate, place_doors.before(TransformSystems::Propagate));
}

/// The parts of a model: each mesh with its material.
type Parts = Vec<(Handle<Mesh>, Handle<RetroMaterial>)>;

/// The leaves' models, then their handles': their files, then, once loaded, their parts ready to draw.
#[derive(Resource)]
struct DoorModels {
    files: Vec<Handle<Gltf>>,
    parts: Option<Vec<Parts>>,
}

/// Marks the doors whose leaf was given its model, with their handle, and remembers how they were last
/// heard.
#[derive(Component)]
struct DoorVisuals {
    handle: Entity,
    swing: f32,
    tries: u8,
    /// How long ago its handle was last turned, in seconds, until it opens or is known to be held shut.
    tried: Option<f32>,
    /// How long it still shudders, in seconds.
    shudders: f32,
}

fn load_models(assets: Res<AssetServer>, mut commands: Commands) {
    let files = ["door", "handle"]
        .into_iter()
        .flat_map(|part| DoorStyle::ALL.map(|style| (part, style.name())))
        .map(|(part, style)| assets.load(format!("models/fixtures/{part}_{style}.glb")))
        .collect();
    commands.insert_resource(DoorModels { files, parts: None });
}

/// Once the files are loaded: each part of each leaf, with its texture projected by position.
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
                Lighting::Moving,
            ));
            let material = looks
                .entry(name.clone())
                .or_insert_with(|| {
                    let lighting = match lighting {
                        Lighting::Still => Lighting::Moving,
                        other => other,
                    };
                    let mut material = world
                        .material(tint, lighting)
                        .with_texture(texture.map(|texture| textures.get(texture)))
                        .with_finish_of(texture);
                    if name == "glass_clear" {
                        material = world
                            .material(Color::srgba(0.5, 0.6, 0.72, 0.32), Lighting::Moving)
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
    doors: Query<(Entity, &Door, &DoorSwing, Option<&DoorTries>), Without<DoorVisuals>>,
    mut commands: Commands,
) {
    let (Some(parts), Some(arena)) = (&models.parts, arena) else {
        return;
    };
    for (entity, door, swing, tries) in &doors {
        let Some(doorway) = arena.doors().get(usize::from(door.0)) else {
            continue;
        };
        let style = doorway.style;
        draw(&mut commands, entity, &parts[style as usize]);
        let (spindle, turn, stays) = handle(style);
        let mut moves = DoorHandle::new(turn, style.latch(), Quat::IDENTITY);
        if stays && swing.0.abs() >= CLOSED {
            moves = moves.thrown();
        }
        let at = (spindle * FIXTURE_SCALE).extend(0.0);
        let handle = commands
            .spawn((
                ChildOf(entity),
                moves,
                Transform::from_translation(at),
                Visibility::default(),
            ))
            .id();
        let model = &parts[DoorStyle::ALL.len() + style as usize];
        draw(&mut commands, handle, model);
        commands.entity(entity).insert((
            DoorVisuals {
                handle,
                swing: swing.0,
                tries: tries.map_or(0, |tries| tries.0),
                tried: None,
                shudders: 0.0,
            },
            leaf_transform(doorway.hinge, doorway.yaw + swing.0),
            Visibility::default(),
        ));
    }
}

fn draw(commands: &mut Commands, on: Entity, model: &Parts) {
    commands.entity(on).with_children(|on| {
        for (mesh, material) in model {
            on.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone())));
        }
    });
}

fn leaf_transform(hinge: Vec3, yaw: f32) -> Transform {
    Transform::from_translation(hinge).with_rotation(Quat::from_rotation_y(yaw))
}

/// Turns the leaves to the swing the server says (interpolated); one that won't open shudders.
fn place_doors(
    arena: Option<Res<Arena>>,
    mut doors: Query<(&Door, &DoorSwing, &DoorVisuals, &mut Transform)>,
) {
    let Some(arena) = arena else {
        return;
    };
    for (door, swing, visuals, mut transform) in &mut doors {
        if let Some(doorway) = arena.doors().get(usize::from(door.0)) {
            let shudder = SHUDDER * visuals.shudders / JERKED;
            let yaw = doorway.yaw + swing.0 + shudder * (visuals.shudders * SHUDDERS).sin();
            transform.set_if_neq(leaf_transform(doorway.hinge, yaw));
        }
    }
}

/// Turns the handle of a door used while it was shut, with its click; or jerks it if it is locked, or
/// held shut by what stands in its way, and it rattles.
fn try_doors(
    time: Res<Time>,
    arena: Option<Res<Arena>>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut doors: Query<(&Door, &DoorSwing, &DoorTries, &mut DoorVisuals)>,
    mut handles: Query<&mut DoorHandle>,
    mut commands: Commands,
) {
    let Some(arena) = arena else {
        return;
    };
    let dt = time.delta_secs();
    for (door, swing, tries, mut visuals) in &mut doors {
        let used = tries.0 != visuals.tries;
        if !used && visuals.tried.is_none() && visuals.shudders <= 0.0 {
            continue;
        }
        visuals.shudders = (visuals.shudders - dt).max(0.0);
        visuals.tries = tries.0;
        let Some(doorway) = arena.doors().get(usize::from(door.0)) else {
            continue;
        };
        let style = doorway.style;
        let is_shut = swing.0.abs() < CLOSED;
        let tried = match used {
            true => Some(0.0),
            false => visuals.tried.map(|since| since + dt),
        };
        visuals.tried = tried.filter(|_| is_shut && !doorway.locked);
        let held = tried.is_some_and(|since| since > style.latch() + HELD_SHUT) && is_shut;
        let Ok(mut handle) = handles.get_mut(visuals.handle) else {
            continue;
        };
        let (effect, loudness) = if (used && doorway.locked) || held {
            visuals.tried = None;
            visuals.shudders = JERKED;
            handle.jerk();
            (SoundEffect::DoorRattle, 1.0)
        } else if used {
            match self::handle(style) {
                (.., true) => handle.throw(),
                _ => handle.press(),
            }
            match style {
                DoorStyle::Blast => (SoundEffect::DoorWheel, 1.0),
                _ => (SoundEffect::DoorHandle, 0.8),
            }
        } else {
            continue;
        };
        let (middle, _) = doorway.leaf(swing.0);
        sound(
            &mut commands,
            listener.as_deref(),
            style,
            effect,
            middle,
            loudness,
        );
    }
}

/// A sound of a door of this style at `at`: metal sounds lower and longer than wood.
fn sound(
    commands: &mut Commands,
    listener: Option<&&GlobalTransform>,
    style: DoorStyle,
    effect: SoundEffect,
    at: Vec3,
    loudness: f32,
) {
    let volume = listener.map_or(0.0, |listener| distance_volume(listener.translation(), at));
    if volume > 0.0 {
        commands.trigger(
            PlaySound::new(effect)
                .at(at)
                .with_volume(volume * loudness)
                .with_speed(if style.is_metal() { 0.85 } else { 1.0 }),
        );
    }
}

/// A door that starts opening creaks or clicks, one that closes shuts, its bolts drawn again.
fn hear_doors(
    arena: Option<Res<Arena>>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut doors: Query<(&Door, &DoorSwing, &mut DoorVisuals)>,
    mut handles: Query<&mut DoorHandle>,
    mut commands: Commands,
) {
    let Some(arena) = arena else {
        return;
    };
    for (door, swing, mut heard) in &mut doors {
        let was_closed = heard.swing.abs() < CLOSED;
        let is_closed = swing.0.abs() < CLOSED;
        if heard.swing != swing.0 {
            heard.swing = swing.0;
        }
        let Some(doorway) = arena.doors().get(usize::from(door.0)) else {
            continue;
        };
        if was_closed == is_closed {
            continue;
        }
        let style = doorway.style;
        let heavy = matches!(style, DoorStyle::Garage | DoorStyle::Blast);
        let effect = if !is_closed && heavy {
            SoundEffect::DoorHeavy
        } else if !is_closed && doorway.locked {
            // Nobody opens it but by breaking it down.
            SoundEffect::WallBreak
        } else if !is_closed {
            SoundEffect::DoorOpen
        } else {
            SoundEffect::DoorClose
        };
        if is_closed
            && handle(style).2
            && let Ok(mut handle) = handles.get_mut(heard.handle)
        {
            handle.draw();
        }
        let (middle, _) = doorway.leaf(swing.0);
        sound(
            &mut commands,
            listener.as_deref(),
            style,
            effect,
            middle,
            1.0,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_handle_is_on_its_leaf_near_the_edge_that_opens() {
        for style in DoorStyle::ALL {
            let (spindle, turn, _) = handle(style);
            let size = style.size() / FIXTURE_SCALE;
            assert!(spindle.x < size.x && spindle.y < size.y, "{style:?}");
            assert!(spindle.x >= size.x / 2.0 && turn > 0.5, "{style:?}");
        }
    }
}
