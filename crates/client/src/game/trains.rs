//! The trains' looks (see [`sukid_shared::train`]): each car where the server puts it
//! (interpolated, like a door), its Blender model (`models/fixtures/train_car.glb`) lit per vertex
//! as it moves, its doors' leaves (`train_door.glb`) sliding as far open as the server says, and
//! its lamps, which light it and what is around it wherever it goes.
//!
//! A passenger is drawn where it stands in its car, wherever this client sees the car this frame
//! (see `players::sync_transforms`), and the local player's view turns with the car it rides.

use super::camera::PlayerCamera;
use super::coronas::Corona;
use super::doors::with_projected_uvs;
use super::draw_distance::DrawDistance;
use super::materials::material_look;
use super::players::LocalPlayer;
use super::render::{CarriedLamps, Lamp, Lighting, RetroMaterial, RetroWorld, hash};
use super::textures::TextureLibrary;
use crate::audio::{PlaySound, SoundEffect, distance_volume};
use bevy::gltf::{Gltf, GltfMaterial, GltfMesh};
use bevy::prelude::*;
use bevy::transform::TransformSystems;
use std::collections::HashMap;
use sukid_shared::city::tunnel::car;
use sukid_shared::protocol::FramePosition;
use sukid_shared::train::{Car, CarDoors, CarPlace, SHUT, Side, layout};

/// The parts of a model: each mesh with its material.
type Parts = Vec<(Handle<Mesh>, Handle<RetroMaterial>)>;

/// The car's and the leaf's models: their files, then, once loaded, their parts.
#[derive(Resource)]
struct TrainModels {
    car: Handle<Gltf>,
    leaf: Handle<Gltf>,
    parts: Option<(Parts, Parts)>,
}

/// Marks the cars whose model is on, and how far their doors were open when last heard.
#[derive(Component)]
struct Dressed {
    heard: CarDoors,
}

/// The glow of a car's lamp, which follows it: the car, and the lamp of its layout.
#[derive(Component, Clone, Copy)]
struct CarCorona {
    car: Entity,
    lamp: usize,
}

/// A leaf of a car's doors: the doorway of the car's layout, and which of its two leaves.
#[derive(Component, Clone, Copy)]
struct Leaf {
    door: usize,
    which: usize,
}

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Startup, load_models);
    app.add_systems(
        Update,
        (
            prepare_models,
            dress,
            hear_doors,
            carry_lamps,
            carry_coronas,
            turn_with_car,
        )
            .chain(),
    );
    app.add_systems(PostUpdate, place_cars.before(TransformSystems::Propagate));
}

fn load_models(assets: Res<AssetServer>, mut commands: Commands) {
    commands.insert_resource(TrainModels {
        car: assets.load("models/fixtures/train_car.glb"),
        leaf: assets.load("models/fixtures/train_door.glb"),
        parts: None,
    });
}

/// Once the files are loaded: each part with its texture projected by position and its material
/// lit per vertex; the glass, see-through.
#[allow(clippy::too_many_arguments)]
fn prepare_models(
    mut models: ResMut<TrainModels>,
    assets: Res<AssetServer>,
    gltfs: Res<Assets<Gltf>>,
    gltf_meshes: Res<Assets<GltfMesh>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<RetroMaterial>>,
    world: Res<RetroWorld>,
    textures: Res<TextureLibrary>,
) {
    let loaded = [&models.car, &models.leaf]
        .iter()
        .all(|file| assets.is_loaded_with_dependencies(*file));
    if models.parts.is_some() || !loaded {
        return;
    }
    let mut looks: HashMap<String, Handle<RetroMaterial>> = HashMap::new();
    let mut parts_of = |file: &Handle<Gltf>| -> Parts {
        let Some(gltf) = gltfs.get(file) else {
            return Vec::new();
        };
        let names: HashMap<AssetId<GltfMaterial>, String> = gltf
            .named_materials
            .iter()
            .map(|(name, material)| (material.id(), name.to_string()))
            .collect();
        let mut parts = Vec::new();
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
                Lighting::Dynamic,
            ));
            let material = looks
                .entry(name.clone())
                .or_insert_with(|| {
                    let material = if name.starts_with("glass") {
                        world
                            .material(Color::srgba(0.32, 0.4, 0.46, 0.45), Lighting::Dynamic)
                            .with_alpha_mode(AlphaMode::Blend)
                    } else {
                        // What moves is lit as it goes: nothing of a car is baked.
                        let lighting = match lighting {
                            Lighting::Prelit => Lighting::Dynamic,
                            other => other,
                        };
                        world
                            .material(tint, lighting)
                            .with_texture(texture.map(|texture| textures.get(texture)))
                    };
                    materials.add(material)
                })
                .clone();
            let metres = texture.map_or(1.0, |texture| texture.metres());
            parts.push((meshes.add(with_projected_uvs(mesh, metres)), material));
        }
        parts
    };
    let car = parts_of(&models.car);
    let leaf = parts_of(&models.leaf);
    models.parts = Some((car, leaf));
}

/// Where a leaf is in its car, as open as `doors` says: its outer face out of the car.
fn leaf_transform(leaf: Leaf, doors: CarDoors) -> Transform {
    let doorway = &layout().doors[leaf.door];
    let middle = doorway.leaves(doors.side(doorway.side))[leaf.which];
    let turn = match doorway.side {
        Side::Right => 0.0,
        Side::Left => core::f32::consts::PI,
    };
    Transform::from_translation(middle).with_rotation(Quat::from_rotation_y(turn))
}

/// Puts its model and its leaves on every car that has none, once the models are ready.
fn dress(
    models: Res<TrainModels>,
    cars: Query<(Entity, &Car, &CarPlace, &CarDoors), Without<Dressed>>,
    mut commands: Commands,
) {
    let Some((body, leaf)) = &models.parts else {
        return;
    };
    for (entity, car, place, doors) in &cars {
        // The glows of its lamps stand in the world, apart from it: they follow it.
        for (lamp, _) in layout().lamps.iter().enumerate() {
            commands.spawn((
                Name::new("Car lamp's corona"),
                CarCorona { car: entity, lamp },
                Corona::lamp(&carried_lamp(car, place, lamp)),
            ));
        }
        commands
            .entity(entity)
            .insert((
                Dressed { heard: *doors },
                place.transform(),
                Visibility::default(),
                DrawDistance::of_size(car::LENGTH),
            ))
            .with_children(|car| {
                for (mesh, material) in body {
                    car.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone())));
                }
                for door in 0..layout().doors.len() {
                    for which in 0..2 {
                        let at = Leaf { door, which };
                        car.spawn((at, leaf_transform(at, *doors), Visibility::default()))
                            .with_children(|parts| {
                                for (mesh, material) in leaf {
                                    parts.spawn((
                                        Mesh3d(mesh.clone()),
                                        MeshMaterial3d(material.clone()),
                                    ));
                                }
                            });
                    }
                }
            });
    }
}

/// Moves the cars where the server says (interpolated), and slides their leaves.
fn place_cars(
    mut cars: Query<(&CarPlace, &CarDoors, &mut Transform, &Children), With<Dressed>>,
    mut leaves: Query<(&Leaf, &mut Transform), Without<Dressed>>,
) {
    for (place, doors, mut transform, children) in &mut cars {
        transform.set_if_neq(place.transform());
        for &child in children {
            if let Ok((leaf, mut transform)) = leaves.get_mut(child) {
                transform.set_if_neq(leaf_transform(*leaf, *doors));
            }
        }
    }
}

/// A side's doors that start opening hiss open, those that start closing shut, heard from their
/// middle doorway.
fn hear_doors(
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut cars: Query<(&CarPlace, &CarDoors, &mut Dressed)>,
    mut commands: Commands,
) {
    let Some(listener) = listener else {
        return;
    };
    for (place, doors, mut dressed) in &mut cars {
        let heard = dressed.heard;
        if heard == *doors {
            continue;
        }
        dressed.heard = *doors;
        for side in Side::BOTH {
            let (was, is) = (heard.side(side), doors.side(side));
            let effect = if was < SHUT && is > was {
                SoundEffect::DoorHeavy
            } else if is < was && was >= 1.0 {
                SoundEffect::DoorClose
            } else {
                continue;
            };
            let at = place.to_world(Vec3::new(0.0, 2.0, side.sign() * car::WIDTH / 2.0));
            let volume = distance_volume(listener.translation(), at);
            if volume > 0.0 {
                commands.trigger(
                    PlaySound::new(effect)
                        .at(at)
                        .with_volume(volume)
                        .with_speed(0.8),
                );
            }
        }
    }
}

/// The `index`th lamp of a car, where the car is: it flickers the same wherever it goes.
fn carried_lamp(car: &Car, place: &CarPlace, index: usize) -> Lamp {
    let lamp = &layout().lamps[index];
    let transform = Transform::from_translation(place.to_world(lamp.at));
    let key = (u32::from(car.train) << 16) | (u32::from(car.index) << 8) | index as u32;
    Lamp {
        flicker: lamp.flicker,
        // Its own light, day and night.
        underground: true,
        key: Some(hash(key)),
        ..Lamp::new(&transform, lamp.intensity, lamp.range, lamp.kind)
    }
}

/// The lamps of every car where it is now, for the light every material reads.
fn carry_lamps(cars: Query<(&Car, &CarPlace)>, mut carried: ResMut<CarriedLamps>) {
    let mut cars: Vec<_> = cars.iter().collect();
    // In the same order on every frame, whatever the order of the entities.
    cars.sort_by_key(|(car, _)| (car.train, car.index));
    let lamps: Vec<Lamp> = cars
        .into_iter()
        .flat_map(|(car, place)| {
            (0..layout().lamps.len()).map(move |index| carried_lamp(car, place, index))
        })
        .collect();
    if carried.0 != lamps {
        carried.0 = lamps;
    }
}

/// Moves the glows of the cars' lamps with them, and puts out those of cars gone.
fn carry_coronas(
    cars: Query<&CarPlace>,
    mut coronas: Query<(Entity, &CarCorona, &mut Corona)>,
    mut commands: Commands,
) {
    for (entity, corona, mut glow) in &mut coronas {
        match cars.get(corona.car) {
            Ok(place) => glow.follow(place.to_world(layout().lamps[corona.lamp].at)),
            Err(_) => commands.entity(entity).despawn(),
        }
    }
}

/// Where the car a player rides is, as this client sees it now, if it rides one.
pub(super) fn ridden(frame: &FramePosition, cars: &Query<(&Car, &CarPlace)>) -> Option<CarPlace> {
    let car = frame.car?;
    cars.iter()
        .find(|(other, _)| **other == car)
        .map(|(_, place)| *place)
}

/// Turns the local player's view as the car it rides turns: a passenger looks the same way in
/// the car through a bend.
fn turn_with_car(
    player: Query<&FramePosition, LocalPlayer>,
    cars: Query<(&Car, &CarPlace)>,
    mut camera: Single<&mut PlayerCamera>,
    mut last: Local<Option<(Car, f32)>>,
) {
    let ride = player.single().ok().and_then(|frame| {
        let place = ridden(frame, &cars)?;
        Some((frame.car?, place.yaw))
    });
    if let (Some((car, yaw)), Some((was, then))) = (ride, *last)
        && car == was
        && yaw != then
    {
        camera.yaw += yaw - then;
    }
    *last = ride;
}
