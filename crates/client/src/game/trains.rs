//! The trains' looks (see [`sukid_shared::train`]): each car where the server puts it
//! (interpolated, like a door), its Blender model (`models/fixtures/train_car.glb`) lit
//! as it moves, its doors' leaves (`train_door.glb`) sliding as far open as the server says, and
//! its lamps, which light it and what is around it wherever it goes.
//!
//! A passenger is drawn where it stands in its car, wherever this client sees the car this frame
//! (see `players::sync_transforms`), and the local player's view turns with the car it rides. A
//! player who joins wakes in the team's: it gets up from the floor as the world comes slowly out of
//! the black, then out of the grey, and the car creaks.
//!
//! A car rolls louder and higher the faster it goes, its wheels clacking over each joint of the
//! rails. A train arriving squeals and throws
//! sparks under its wheels as it brakes; two cars coupling clank, throw sparks and shake whoever
//! stands near, as a car's end doors open onto its gangway (their leaves are only drawn shut).
//!
//! A car's glass is drawn from its layout, a pane at a time, and breaks as the city's does (see
//! [`super::glass`]), its pieces falling in the car. A train hitting something ([`Crash`]) booms, throws sparks and dust, and
//! shakes whoever is near.

use super::PresentationSystems;
use super::camera::{CameraShake, PlayerCamera};
use super::carried_lamps::Carries;
use super::charger;
use super::coupling::{self, Joints};
use super::doors::with_projected_uvs;
use super::draw_distance::DrawDistance;
use super::driving::{self, Post};
use super::effects::Effects;
use super::gears;
use super::glass::Glass;
use super::handcar::{self, Piece};
use super::handles::DoorHandle;
use super::materials::material_look;
use super::merchant;
use super::models::Shining;
use super::players::LocalPlayer;
use super::render::{Lamp, Lighting, RetroMaterial, RetroWorld};
use super::rumble::Rumble;
use super::textures::TextureLibrary;
use crate::audio::{PlaySound, SoundEffect, TRAIN_ROLLING, WorldLoop, distance_volume};
use crate::screen::ScreenEffects;
use crate::settings::{AudioSettings, Settings};
use bevy::ecs::system::SystemParam;
use bevy::gltf::{Gltf, GltfMaterial, GltfMesh};
use bevy::prelude::*;
use lightyear::prelude::{Client, MessageReceiver};
use std::collections::HashMap;
use sukid_shared::arena::Arena;
use sukid_shared::city::tunnel::car;
use sukid_shared::config::TICK_DURATION;
use sukid_shared::player::{DAZED_TICKS, GET_UP_TICKS, UNDOCK_TICKS};
use sukid_shared::protocol::{FramePosition, Heading, Traversal};
use sukid_shared::train::motion::{FULL_SPEED, PUSH_SPEED};
use sukid_shared::train::{self, Block, Car, CarDoors, CarKind, CarPlace, Crash, SHUT, Side};

/// How long a player takes to get up from the floor, in seconds: then the mouse has the view again...
const WAKING: f32 = GET_UP_TICKS as f32 * TICK_DURATION.as_secs_f32();
/// ...after lying there this long.
const LYING: f32 = 0.35;
/// How long the world takes to come out of the grey as a player gets up, in seconds, well after it
/// is on its feet...
const OUT_OF_THE_GREY: f32 = 4.6;
/// ...and out of the black, sooner.
const OUT_OF_THE_BLACK: f32 = DAZED_TICKS as f32 * TICK_DURATION.as_secs_f32();
/// How far up a player waking on its back looks, in radians: at the car's roof...
const WAKING_PITCH: f32 = 1.4;
/// ...until it gets up, looking ahead then.
const AWAKE_PITCH: f32 = -0.1;
/// What a robot that wakes in its charger sees: when, in seconds, how far up it looks and how far to its left, in
/// radians, eased from one to the next. Its head hangs until its power comes back, which jolts it; it comes up in two
/// goes, looks on either side, then at the harness on its chest, and follows it up as it throws it over its head. The
/// clip `undock` and the harness go by the same (see [`super::charger`]).
const UNDOCKING: [(f32, f32, f32); 16] = [
    (charger::TWITCHES, -1.2, 0.0),
    (0.62, -0.85, 0.1),
    (0.75, -1.2, -0.03),
    (charger::LIFTS[0], -1.15, 0.0),
    (1.08, -0.5, 0.0),
    (charger::LIFTS[1], -0.7, 0.0),
    (1.36, 0.0, 0.0),
    (1.5, 0.0, 0.42),
    (1.56, 0.0, 0.42),
    (1.76, -0.1, -0.38),
    (charger::HOLD_ON, -1.05, -0.08),
    (charger::STRAINS, -1.2, 0.0),
    (charger::THROWS, -1.05, 0.0),
    (2.72, 0.35, 0.0),
    (2.86, 0.3, 0.0),
    (UNDOCKED, AWAKE_PITCH, 0.0),
];
const UNDOCKED: f32 = UNDOCK_TICKS as f32 * TICK_DURATION.as_secs_f32();
/// A train braking or coupling is heard this far, in meters, louder than the rest...
const TRAIN_HEARING: f32 = 120.0;
/// ...and two cars coupling shake whoever stands this near them, in meters.
const COUPLING_FELT: f32 = 25.0;
/// How long a car's measured speed takes to follow its moves, in seconds: what this client sees of
/// it is interpolated, frame after frame unevenly.
const SPEED_SMOOTHING: f32 = 0.15;
/// How fast a train that comes by itself arrives, in meters per second: faster than players' engines go.
const ARRIVAL_SPEED: f32 = 12.0;
/// How often a braking train squeals again, and throws sparks, in seconds.
const SQUEAL_EVERY: f32 = 3.4;
const SPARKS_EVERY: f32 = 0.05;
/// How long a rail is, in meters: a car's wheels clack over a joint each time it goes this far.
const RAIL_LENGTH: f32 = 12.5;
/// Below this speed, in meters per second, a car's wheels roll too slowly to clack.
const CLACKING_SPEED: f32 = 0.5;
/// Where the handle of a leaf is: over the car's floor, and from the edge that meets the other leaf, in
/// meters; how far it turns, in radians, and how long that takes, in seconds.
const HANDLE: f32 = 0.98;
const HANDLE_EDGE: f32 = 0.075;
const HANDLE_TURN: f32 = 0.75;
const HANDLE_LATCH: f32 = 0.12;
/// How loud a car's wheels roll at full speed, over the rest of the world's sounds.
const ROLLING: f32 = 1.2;

/// The parts of a model: each mesh with its material, and what goes out with the car's power.
type Parts = Vec<Drawn>;
pub(super) type Drawn = (Handle<Mesh>, Handle<RetroMaterial>, Option<Shining>);

/// The models of each kind of car, of a leaf of its doors, and of what moves on it: their files, then, once
/// loaded, their parts.
#[derive(Resource)]
pub(super) struct TrainModels {
    files: Vec<Handle<Gltf>>,
    parts: Option<TrainParts>,
}

impl TrainModels {
    /// Whether every model is loaded.
    pub fn are_ready(&self) -> bool {
        self.parts.is_some()
    }

    /// The parts of a piece of the handcar: none until they are loaded.
    pub fn piece(&self, piece: Piece) -> &[Drawn] {
        let parts = self.parts.as_ref();
        parts.map_or(&[], |parts| &parts.pieces[piece as usize])
    }

    /// Those of a figure of the merchant's (see [`merchant::FIGURES`]).
    pub fn figure(&self, name: &str) -> &[Drawn] {
        let index = merchant::FIGURES.iter().position(|figure| *figure == name);
        debug_assert!(index.is_some(), "no figure {name}");
        let parts = self.parts.as_ref().zip(index);
        parts.map_or(&[], |(parts, index)| &parts.figures[index])
    }
}

struct TrainParts {
    car: Parts,
    leaf: Parts,
    brake: Parts,
    button: Parts,
    handle: Parts,
    /// Those of the handcar and what is found for it, in the order of [`Piece::ALL`].
    pieces: Vec<Parts>,
    /// The merchant's, in the order of [`merchant::FIGURES`].
    figures: Vec<Parts>,
    /// The panes of its windows, in the layout's order, and a leaf's.
    windows: Vec<Handle<Mesh>>,
    leaf_pane: Handle<Mesh>,
    glass: Handle<RetroMaterial>,
}

/// A pane of a car, by its bit in [`CarDoors::broken`].
#[derive(Component)]
#[require(Glass)]
struct CarPane {
    car: Entity,
    index: usize,
}

/// Marks the cars whose model is on: how far their doors were open when last heard, where the car
/// was last frame and how fast it goes, and, while it brakes from an arrival's speed, how long
/// until it squeals again.
#[derive(Component)]
pub(super) struct Dressed {
    heard: CarDoors,
    was: CarPlace,
    speed: f32,
    /// How far it went since it was dressed, in meters: where its wheels are on the rails' joints.
    travelled: f32,
    /// And towards its front, less what it went back.
    pub(super) rolled: f32,
    fast: bool,
    braking: Option<f32>,
}

/// The loop of a car's wheels rolling, on an entity of its own under the car.
#[derive(Component)]
struct Rolling;

/// A leaf of a car's doors: the doorway of the car's layout, and which of its two leaves.
#[derive(Component, Clone, Copy)]
struct Leaf {
    door: usize,
    which: usize,
}

/// A handle of a car's doors, on a side of it or at an end: they are turned together.
#[derive(Component, Clone, Copy, PartialEq)]
pub(super) enum CarHandle {
    Side(Entity, Side),
    End(Entity, usize),
}

/// A leaf of a car's end door, at its rear (0) or its front (1): which of its two leaves.
#[derive(Component, Clone, Copy)]
struct EndLeaf {
    end: usize,
    which: usize,
}

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Startup, load_models);
    app.add_systems(
        Update,
        (
            prepare_models,
            dress,
            // Effects need the map; the editor's scene shakes no camera.
            (hear_doors, break_glass, brake, crash).run_if(resource_exists::<Arena>),
            // Only the game plays loops: an editor's scene has no sound settings.
            (start_rolling, roll)
                .run_if(resource_exists::<Arena>.and_then(resource_exists::<Settings>)),
            turn_with_car,
            // Only the game wakes: an editor's scene has no screen to fade.
            wake_up.run_if(resource_exists::<ScreenEffects>),
        )
            .chain(),
    );
    app.add_systems(
        PostUpdate,
        place_cars.in_set(PresentationSystems::SyncTransforms),
    );
}

fn load_models(assets: Res<AssetServer>, mut commands: Commands) {
    let files = (["car", "door", "brake", "button", "handle"].into_iter())
        .chain(Piece::ALL.map(Piece::file))
        .chain(merchant::FIGURES.iter().copied())
        .map(|name| assets.load(format!("models/fixtures/train_{name}.glb")))
        .collect();
    commands.insert_resource(TrainModels { files, parts: None });
}

/// Once the files are loaded: each part with its texture projected by position; and the glass,
/// see-through.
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
    let loaded = (models.files.iter()).all(|file| assets.is_loaded_with_dependencies(file));
    if models.parts.is_some() || !loaded {
        return;
    }
    let mut looks: HashMap<String, (Handle<RetroMaterial>, Option<Shining>)> = HashMap::new();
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
                Lighting::Moving,
            ));
            let (material, shining) = looks
                .entry(name.clone())
                .or_insert_with(|| {
                    // A shop's window, or a jar: it doesn't show what is before it, but what is behind.
                    if name == "glass_clear" {
                        let clear = Color::srgba(0.5, 0.55, 0.52, 0.08);
                        let glass = world.material(clear, Lighting::Moving);
                        let glass = glass.with_finish_of(None).with_alpha_mode(AlphaMode::Blend);
                        return (materials.add(glass), None);
                    }
                    let mut look = |lighting| {
                        let material = world.material(tint, lighting).with_finish_of(texture);
                        let texture = texture.map(|texture| textures.get(texture));
                        materials.add(material.with_texture(texture))
                    };
                    match lighting {
                        Lighting::Still => (look(Lighting::Moving), None),
                        Lighting::Fullbright => {
                            let (on, off) = (look(lighting), look(Lighting::Moving));
                            (on.clone(), Some(Shining { on, off }))
                        }
                        other => (look(other), None),
                    }
                })
                .clone();
            let metres = texture.map_or(1.0, |texture| texture.metres());
            // One drawn with its own coordinates keeps them.
            let mesh = match mesh.contains_attribute(Mesh::ATTRIBUTE_UV_0) {
                true => mesh,
                false => with_projected_uvs(mesh, metres),
            };
            let mesh = meshes.add(mesh);
            parts.push((mesh, material, shining));
        }
        parts
    };
    let mut files = models.files.iter();
    let [car, leaf, brake, button, handle] =
        core::array::from_fn(|_| files.next().map_or_else(Vec::new, &mut parts_of));
    let pieces = (files.by_ref().take(Piece::ALL.len()))
        .map(&mut parts_of)
        .collect();
    let figures = files.map(&mut parts_of).collect();
    let glass = world.glass(Color::srgba(0.32, 0.4, 0.46, 0.28), Lighting::Moving);
    // Coloured as its broken pieces are: they are drawn the same way, which is ready when they fall.
    let mut pane = |pane: &Block| {
        let mesh = Mesh::from(Cuboid::from_size(pane.size));
        let white = vec![[1.0, 1.0, 1.0, 0.0]; mesh.count_vertices()];
        meshes.add(mesh.with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, white))
    };
    let metro = CarKind::Metro.layout();
    models.parts = Some(TrainParts {
        car,
        leaf,
        brake,
        button,
        handle,
        pieces,
        figures,
        windows: metro.panes.iter().map(&mut pane).collect(),
        leaf_pane: pane(&metro.leaf_pane),
        glass: materials.add(glass),
    });
}

/// Where a leaf is in its car, of a `kind`, as open as `doors` says: its outer face out of the car.
fn leaf_transform(kind: CarKind, leaf: Leaf, doors: CarDoors) -> Transform {
    let doorway = &kind.layout().doors[leaf.door];
    let middle = doorway.leaves(doors.side(doorway.side))[leaf.which];
    let turn = match doorway.side {
        Side::Right => 0.0,
        Side::Left => core::f32::consts::PI,
    };
    Transform::from_translation(middle).with_rotation(Quat::from_rotation_y(turn))
}

/// Where a leaf of an end door is in its car: in the opening of its end wall, its outer face out.
fn end_leaf_transform(kind: CarKind, leaf: EndLeaf) -> Option<Transform> {
    let sign = if leaf.end == 0 { -1.0 } else { 1.0 };
    let at = kind.layout().end_leaves(leaf.end)?[leaf.which];
    let turn = Quat::from_rotation_y(sign * core::f32::consts::FRAC_PI_2);
    Some(Transform::from_translation(at).with_rotation(turn))
}

pub(super) fn draw_parts(on: &mut ChildSpawnerCommands, parts: &[Drawn]) {
    for (mesh, material, shining) in parts {
        let mut part = on.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone())));
        if let Some(shining) = shining {
            part.insert(shining.clone());
        }
    }
}

/// How the handle by the edge of a leaf at `edge`, from its middle, lies: its lever away from that edge.
fn handle_lies(edge: f32) -> Quat {
    Quat::from_rotation_y(if edge > 0.0 {
        0.0
    } else {
        core::f32::consts::PI
    })
}

/// Puts its model and its leaves on every car that has none, once the models are ready.
pub(super) fn dress(
    models: Res<TrainModels>,
    cars: Query<(Entity, &CarPlace, &CarDoors), Without<Dressed>>,
    mut commands: Commands,
) {
    let Some(parts) = &models.parts else {
        return;
    };
    let glass = |car: Entity, index: usize, mesh: &Handle<Mesh>, at: Vec3| {
        (
            CarPane { car, index },
            Mesh3d(mesh.clone()),
            MeshMaterial3d(parts.glass.clone()),
            Transform::from_translation(at),
        )
    };
    for (entity, place, doors) in &cars {
        let layout = place.kind.layout();
        commands
            .entity(entity)
            .insert((
                Dressed {
                    heard: *doors,
                    was: *place,
                    speed: 0.0,
                    travelled: 0.0,
                    rolled: 0.0,
                    fast: false,
                    braking: None,
                },
                car_lamps(place.kind),
                place.transform(),
                Visibility::default(),
                DrawDistance::of_size(place.kind.length()),
            ))
            .with_children(|car| {
                match place.kind {
                    CarKind::Metro => draw_parts(car, &parts.car),
                    CarKind::Handcar => handcar::fit_car(car, &models),
                    CarKind::Flat => handcar::fit_flat(car, &models),
                    CarKind::Merchant => merchant::fit(car, &models),
                }
                for (index, (mesh, pane)) in parts.windows.iter().zip(&layout.panes).enumerate() {
                    car.spawn(glass(entity, index, mesh, pane.center));
                }
                // The leaves' panes come after the windows', in the order they are spawned here.
                let mut index = parts.windows.len();
                let mut draw = |leaf: &mut ChildSpawnerCommands, door: CarHandle, edge: f32| {
                    draw_parts(leaf, &parts.leaf);
                    let at = layout.leaf_pane.center;
                    leaf.spawn(glass(entity, index, &parts.leaf_pane, at));
                    index += 1;
                    let handle = DoorHandle::new(HANDLE_TURN, HANDLE_LATCH, handle_lies(edge));
                    let at = Vec3::new(edge, HANDLE - layout.leaf.y / 2.0, 0.0);
                    let at = Transform::from_translation(at).with_rotation(handle_lies(edge));
                    leaf.spawn((door, handle, at, Visibility::default()))
                        .with_children(|handle| draw_parts(handle, &parts.handle));
                };
                for door in 0..layout.doors.len() {
                    for which in 0..2 {
                        let at = Leaf { door, which };
                        let side = layout.doors[door].side;
                        let edge = if which == 0 { 1.0 } else { -1.0 } * side.sign();
                        let edge = edge * (layout.leaf.x / 2.0 - HANDLE_EDGE);
                        car.spawn((
                            at,
                            leaf_transform(place.kind, at, *doors),
                            Visibility::default(),
                        ))
                        .with_children(|leaf| draw(leaf, CarHandle::Side(entity, side), edge));
                    }
                }
                let gangway = layout.gangway.map_or(0.0, |gangway| gangway.width);
                for end in 0..2 {
                    for which in 0..2 {
                        let at = EndLeaf { end, which };
                        let Some(stands) = end_leaf_transform(place.kind, at) else {
                            continue;
                        };
                        let edge = if which == end { 1.0 } else { -1.0 };
                        let edge = edge * (gangway / 4.0 - HANDLE_EDGE);
                        car.spawn((at, stands, Visibility::default()))
                            .with_children(|leaf| draw(leaf, CarHandle::End(entity, end), edge));
                    }
                }
                coupling::fit(car, place.kind, &models);
                gears::fit(car, place.kind, &models);
                driving::fit_post(car, (entity, place.kind), |on, part| {
                    draw_parts(
                        on,
                        match part {
                            Post::Brake => &parts.brake,
                            Post::Button => &parts.button,
                        },
                    );
                });
            });
    }
}

/// Moves the cars where the server says (interpolated), slides their leaves, and shows the end
/// doors shut.
fn place_cars(
    mut cars: Query<
        (
            &CarPlace,
            &CarDoors,
            Option<&Joints>,
            &mut Transform,
            &Children,
        ),
        With<Dressed>,
    >,
    mut leaves: Query<(&Leaf, &mut Transform), Without<Dressed>>,
    mut end_leaves: Query<(&EndLeaf, &mut Visibility)>,
) {
    for (place, doors, joints, mut transform, children) in &mut cars {
        // Jolted by what it couples to, as it is seen alone.
        let jolt = Vec3::X * joints.map_or(0.0, Joints::jolt);
        transform.set_if_neq(place.transform().with_translation(place.to_world(jolt)));
        for &child in children {
            if let Ok((leaf, mut transform)) = leaves.get_mut(child) {
                transform.set_if_neq(leaf_transform(place.kind, *leaf, *doors));
            }
            if let Ok((leaf, mut visibility)) = end_leaves.get_mut(child) {
                visibility.set_if_neq(if doors.ends[leaf.end] {
                    Visibility::Hidden
                } else {
                    Visibility::Inherited
                });
            }
        }
    }
}

/// How loud a train's sound at `at` is for a listener at `listener`: heard further than the rest.
pub(super) fn train_volume(listener: Vec3, at: Vec3) -> f32 {
    (1.0 - listener.distance(at) / TRAIN_HEARING).max(0.0)
}

/// A side's doors that start opening hiss open, those that start closing shut, heard from their
/// middle doorway, their handles turned.
fn hear_doors(
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut cars: Query<(Entity, &CarPlace, &CarDoors, &mut Dressed)>,
    mut handles: Query<(&CarHandle, &mut DoorHandle)>,
    mut effects: Effects,
    mut commands: Commands,
) {
    let Some(listener) = listener else {
        return;
    };
    for (car, place, doors, mut dressed) in &mut cars {
        let heard = dressed.heard;
        if heard == *doors {
            continue;
        }
        dressed.heard = *doors;
        for (_, pane) in train::panes(place.kind, *doors)
            .filter(|(index, _)| doors.broken & !heard.broken & (1 << index) != 0)
        {
            let at = place.to_world(pane.center);
            let frame = place.transform();
            effects.shatter(pane.center, pane.size / 2.0, 0.0, Some((car, &frame)));
            commands.trigger(
                PlaySound::new(SoundEffect::GlassBreak)
                    .at(at)
                    .with_volume(distance_volume(listener.translation(), at)),
            );
        }
        for side in Side::BOTH {
            let (was, is) = (heard.side(side), doors.side(side));
            let effect = if was < SHUT && is > was {
                SoundEffect::TrainDoorOpen
            } else if is < was && was >= 1.0 {
                SoundEffect::TrainDoorClose
            } else {
                continue;
            };
            for (_, mut handle) in
                (handles.iter_mut()).filter(|(which, _)| **which == CarHandle::Side(car, side))
            {
                handle.press();
            }
            let at = place.to_world(Vec3::new(0.0, 2.0, side.sign() * car::WIDTH / 2.0));
            let volume = distance_volume(listener.translation(), at);
            if volume > 0.0 {
                commands.trigger(PlaySound::new(effect).at(at).with_volume(volume));
            }
        }
    }
}

/// Shakes the local player, for what jolts the train.
#[derive(SystemParam)]
pub(super) struct Jolt<'w, 's> {
    player: Query<'w, 's, &'static Transform, LocalPlayer>,
    shake: Option<ResMut<'w, CameraShake>>,
    commands: Commands<'w, 's>,
}

impl Jolt<'_, '_> {
    /// The less, the further the player is from `at`: `strength` there, out of 1.
    pub fn feel(&mut self, at: Vec3, strength: f32) {
        let (Ok(player), Some(shake)) = (self.player.single(), &mut self.shake) else {
            return;
        };
        let felt = (1.0 - player.translation.distance(at) / COUPLING_FELT).max(0.0) * strength;
        if felt > 0.0 {
            shake.add(felt);
            self.commands.trigger(Rumble::Blast(felt));
        }
    }
}

/// Breaks the cars' panes.
fn break_glass(cars: Query<&CarDoors>, mut panes: Query<(&CarPane, &mut Glass)>) {
    for (pane, mut glass) in &mut panes {
        let broken = (cars.get(pane.car)).is_ok_and(|doors| doors.broken & (1 << pane.index) != 0);
        glass.set_if_neq(Glass { broken });
    }
}

/// Shows, makes heard and makes felt what the trains hit, as hard as they go.
fn crash(
    mut receivers: Query<&mut MessageReceiver<Crash>, With<Client>>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut jolt: Jolt,
    mut effects: Effects,
    mut commands: Commands,
) {
    for Crash { position, speed } in receivers
        .iter_mut()
        .flat_map(|mut r| r.receive().collect::<Vec<_>>())
    {
        let strength = (speed / FULL_SPEED).clamp(0.3, 1.0);
        effects.sparks(position, (60.0 * strength) as usize);
        // Dust thrown all round, as wide as a car.
        for eighth in 0..16 {
            let side =
                Quat::from_rotation_y(eighth as f32 * core::f32::consts::FRAC_PI_4) * Vec3::X;
            effects.impact(position + side * (0.4 + 1.1 * strength), side, false);
        }
        jolt.feel(position, strength);
        let volume = listener
            .as_ref()
            .map_or(0.0, |at| train_volume(at.translation(), position));
        // A clank lower than two cars coupling, and the thud of its weight.
        for (effect, pitch) in [
            (SoundEffect::Coupling, 0.7),
            (SoundEffect::ImpactMetal, 0.5),
        ] {
            commands.trigger(
                PlaySound::new(effect)
                    .at(position)
                    .with_volume(volume * (0.5 + strength))
                    .with_speed(pitch),
            );
        }
    }
}

/// Whether a car's `bogie` (0 or 1, a bogie length apart) went over a joint of the rails as the car
/// went from `before` to `after` meters.
fn over_a_joint(kind: CarKind, before: f32, after: f32, bogie: usize) -> bool {
    let behind = bogie as f32 * kind.bogies();
    ((after - behind) / RAIL_LENGTH).floor() != ((before - behind) / RAIL_LENGTH).floor()
}

/// How loud the effects are, all settings considered.
pub(super) fn effects_gain(settings: &Settings, global: &GlobalVolume) -> f32 {
    global.volume.to_linear() * AudioSettings::gain(settings.audio.effects_volume)
}

/// Gives each car the loop of its wheels, silent until it moves.
fn start_rolling(
    assets: Res<AssetServer>,
    cars: Query<Entity, (With<Dressed>, Without<Rolling>)>,
    mut commands: Commands,
) {
    for car in &cars {
        commands.entity(car).insert(Rolling).with_child((
            Name::new("Rolling"),
            Rolling,
            Transform::default(),
            WorldLoop::new(assets.load(TRAIN_ROLLING)),
        ));
    }
}

/// A car's wheels roll louder and higher the faster it goes.
fn roll(
    settings: Res<Settings>,
    global: Res<GlobalVolume>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    cars: Query<(&Dressed, &CarPlace)>,
    mut loops: Query<(&ChildOf, &mut WorldLoop), With<Rolling>>,
) {
    let Some(listener) = listener else {
        return;
    };
    let gain = effects_gain(&settings, &global);
    for (parent, mut world_loop) in &mut loops {
        let Ok((dressed, place)) = cars.get(parent.parent()) else {
            continue;
        };
        let ratio = (dressed.speed / FULL_SPEED).min(1.5);
        // Loud as soon as it rolls, even pulled by hand at a walk.
        let moving = (dressed.speed / CLACKING_SPEED).min(1.0);
        let loudness = ROLLING * moving * (0.45 + 0.55 * ratio.sqrt());
        let volume = gain * train_volume(listener.translation(), place.position) * loudness;
        world_loop.set(volume, 0.75 + 0.35 * ratio);
    }
}

/// Measures how fast every car goes, as this client sees it. One braking from an arrival's speed
/// squeals now and then and throws sparks under its wheels, until it has nearly stopped.
fn brake(
    time: Res<Time>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut cars: Query<(&CarPlace, &mut Dressed)>,
    mut effects: Effects,
    mut commands: Commands,
    mut sparks_in: Local<f32>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    *sparks_in -= dt;
    let spark = *sparks_in <= 0.0;
    if spark {
        *sparks_in = SPARKS_EVERY;
    }
    for (place, mut dressed) in &mut cars {
        let half = place.kind.bogies() / 2.0;
        let moved = dressed.was.position.distance(place.position);
        dressed.was = *place;
        dressed.speed += (moved / dt - dressed.speed) * (1.0 - (-dt / SPEED_SMOOTHING).exp());
        let speed = dressed.speed;
        let before = dressed.travelled;
        dressed.travelled += moved;
        dressed.rolled += moved * place.speed.signum();
        if let Some(listener) = listener.as_ref().filter(|_| speed > CLACKING_SPEED) {
            let ratio = (speed / FULL_SPEED).min(1.5);
            for (bogie, x) in [-half, half].into_iter().enumerate() {
                if !over_a_joint(place.kind, before, dressed.travelled, bogie) {
                    continue;
                }
                let at = place.to_world(Vec3::new(x, 0.1, 0.0));
                commands.trigger(
                    PlaySound::new(SoundEffect::RailClack)
                        .at(at)
                        .with_volume(train_volume(listener.translation(), at) * (0.8 + 0.5 * ratio))
                        .with_speed(0.9 + 0.15 * ratio),
                );
            }
        }
        // Running at an arrival's speed, then slowing down: it brakes.
        if speed > ARRIVAL_SPEED * 0.95 {
            dressed.fast = true;
        } else if dressed.fast && speed < ARRIVAL_SPEED * 0.9 {
            dressed.fast = false;
            dressed.braking = Some(0.0);
        }
        let Some(squeal_in) = dressed.braking.as_mut() else {
            continue;
        };
        if speed < PUSH_SPEED / 2.0 {
            dressed.braking = None;
            continue;
        }
        *squeal_in -= dt;
        if *squeal_in <= 0.0 {
            *squeal_in = SQUEAL_EVERY;
            if let Some(listener) = &listener {
                let at = place.position;
                commands.trigger(
                    PlaySound::new(SoundEffect::Brakes)
                        .at(at)
                        .with_volume(1.3 * train_volume(listener.translation(), at)),
                );
            }
        }
        if spark {
            // Behind the wheels of both bogies, on either rail.
            let back = place.rotation() * Vec3::X * -place.speed.signum();
            for x in [-half, half] {
                for z in [-0.75, 0.75] {
                    effects.grind(place.to_world(Vec3::new(x, 0.1, z)), back, speed, 1);
                }
            }
        }
    }
}

/// The light in a car: warm, whatever the zone outside is lit with.
const HOME: Vec3 = Vec3::new(1.35, 0.92, 0.52);

/// The lamps of a car of a `kind`, in its frame: none is failing, only its batteries make them falter.
fn car_lamps(kind: CarKind) -> Carries {
    let lamps = kind.layout().lamps.iter().enumerate().map(|(index, lamp)| {
        let at = Transform::from_translation(lamp.at);
        let shines = Lamp::new(&at, lamp.intensity, lamp.range, lamp.kind);
        Lamp {
            // Its own light, day and night, the colour of home.
            underground: true,
            color: HOME,
            carried: true,
            aim: match (kind, index) {
                (CarKind::Merchant, merchant::FOOTLIGHTS) => merchant::STAGE,
                // Its headlamps, down the track.
                (CarKind::Merchant, 4..) => Vec3::new(lamp.at.x.signum(), -0.12, 0.0),
                _ => shines.aim,
            },
            ..shines
        }
    });
    Carries(lamps.collect())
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

/// As a player wakes, on the floor or in its charger (see [`Traversal::waking`]), the world comes slowly out of the
/// black, then out of the grey (the death's fade, which the death screen lets go of afterwards), as the old iron
/// creaks. On the floor, its eyes open on the roof, and its view comes down as it stands; in a charger, on its own
/// feet (see [`UNDOCKING`]). Which way it faces is the server's.
fn wake_up(
    time: Res<Time>,
    player: Query<(&Traversal, &Heading), LocalPlayer>,
    camera: Option<Single<&mut PlayerCamera>>,
    mut effects: ResMut<ScreenEffects>,
    mut seen: Local<(Option<f32>, Traversal)>,
    // How far aside it looked, last frame.
    mut aside: Local<f32>,
    mut commands: Commands,
) {
    let Ok((&traversal, heading)) = player.single() else {
        *seen = default();
        if effects.dark != 0.0 {
            effects.dark = 0.0;
        }
        return;
    };
    let (since, was) = *seen;
    let (since, creaks) = waking(since, was, traversal, time.delta_secs());
    *seen = (since, traversal);
    if creaks {
        commands.trigger(
            PlaySound::new(SoundEffect::ImpactMetal)
                .with_volume(0.7)
                .with_speed(0.45),
        );
    }
    // Joined awake: nothing to wake from.
    let since = since.unwrap_or(OUT_OF_THE_GREY);
    let view = match traversal {
        Traversal::Waking(_) => waking_pitch(since).map(|pitch| (pitch, 0.0)),
        Traversal::Undocking(_) => Some(undocking_view(since)),
        Traversal::Free | Traversal::Climb(_) | Traversal::Flying => None,
    };
    if let (Some(mut camera), Some((pitch, yaw))) = (camera, view) {
        if since == 0.0 {
            camera.yaw = heading.0;
            *aside = 0.0;
        }
        camera.pitch = pitch;
        camera.yaw += yaw - *aside;
        *aside = yaw;
    }
    let grey = (1.0 - since / OUT_OF_THE_GREY).max(0.0).powi(2);
    if grey > effects.death {
        effects.death = grey;
    }
    let dark = match traversal {
        Traversal::Undocking(_) => booting(since),
        _ => (1.0 - since / OUT_OF_THE_BLACK).max(0.0).powi(2),
    };
    if effects.dark != dark {
        effects.dark = dark;
    }
}

/// Where a player getting up looks, `since` seconds after it started: up at the roof for a
/// moment, then down to ahead as it stands; `None` once up, when the mouse has the view again.
fn waking_pitch(since: f32) -> Option<f32> {
    (since < WAKING).then(|| {
        let t = ((since - LYING) / (WAKING - LYING)).clamp(0.0, 1.0);
        WAKING_PITCH.lerp(AWAKE_PITCH, t * t * (3.0 - 2.0 * t))
    })
}

/// How dark it is for a robot in its charger, `since` seconds after it started waking: it sees nothing without its power,
/// whose jolt has its eyes flicker, then it comes out of the black.
fn booting(since: f32) -> f32 {
    match since - charger::TWITCHES {
        ..0.0 => 1.0,
        ..0.08 => 0.25,
        ..0.15 => 0.95,
        ..0.21 => 0.45,
        since => {
            0.8 * (1.0 - since / (OUT_OF_THE_BLACK - charger::TWITCHES))
                .max(0.0)
                .powi(2)
        }
    }
}

/// Where a robot leaving its charger looks, `since` seconds after it started: how far up, and how far to its left.
fn undocking_view(since: f32) -> (f32, f32) {
    let next = UNDOCKING.partition_point(|(at, ..)| *at <= since);
    let (Some(before), Some(after)) = (next.checked_sub(1), UNDOCKING.get(next)) else {
        let (_, pitch, yaw) = UNDOCKING[next.min(UNDOCKING.len() - 1)];
        return (pitch, yaw);
    };
    let (from, pitch, yaw) = UNDOCKING[before];
    let t = (since - from) / (after.0 - from);
    let t = t * t * (3.0 - 2.0 * t);
    (pitch.lerp(after.1, t), yaw.lerp(after.2, t))
}

/// How long since a player started waking, in seconds (`None`: it never slept), after `dt`
/// more seconds in which it went from `was` to `now`; and whether it just started: waking starts
/// the fade, whatever came before.
fn waking(since: Option<f32>, was: Traversal, now: Traversal, dt: f32) -> (Option<f32>, bool) {
    let starts = now.waking().is_some() && was.waking().is_none();
    match starts {
        true => (Some(0.0), true),
        false => (since.map(|since| since + dt), false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_player_wakes_looking_at_the_roof_then_ahead() {
        assert_eq!(waking_pitch(0.0), Some(WAKING_PITCH));
        assert_eq!(waking_pitch(LYING), Some(WAKING_PITCH));
        let rising = waking_pitch((LYING + WAKING) / 2.0).unwrap();
        assert!(AWAKE_PITCH < rising && rising < WAKING_PITCH);
        assert_eq!(waking_pitch(WAKING), None);
    }

    #[test]
    fn a_robot_wakes_in_its_charger_with_its_head_hanging_then_looks_ahead() {
        assert!(UNDOCKING.is_sorted_by_key(|(at, ..)| *at));
        assert_eq!(undocking_view(0.0), (-1.2, 0.0));
        let left = undocking_view(1.53).1;
        let right = undocking_view(1.76).1;
        assert!(right < 0.0 && 0.0 < left);
        // It looks at the harness as it takes hold of it, and up after it.
        assert!(undocking_view(charger::THROWS).0 < -1.0 && 0.2 < undocking_view(2.8).0);
        assert_eq!(undocking_view(UNDOCKED), (AWAKE_PITCH, 0.0));
        assert_eq!(undocking_view(9.0), (AWAKE_PITCH, 0.0));
        // It sees nothing until its power comes back, and all of it in the end.
        assert_eq!((booting(0.0), booting(OUT_OF_THE_BLACK)), (1.0, 0.0));
    }

    #[test]
    fn each_bogie_clacks_once_a_rail() {
        let clacks = |bogie| {
            (0..1000)
                .filter(|&step| {
                    over_a_joint(
                        CarKind::Metro,
                        step as f32 * 0.1,
                        (step + 1) as f32 * 0.1,
                        bogie,
                    )
                })
                .count()
        };
        // 100 m: eight joints, for each bogie.
        assert_eq!(clacks(0), 8);
        assert_eq!(clacks(1), 8);
        assert!(!over_a_joint(CarKind::Metro, 1.0, 1.0, 0));
    }

    #[test]
    fn getting_up_fades_in_however_it_comes_and_waking_awake_does_not() {
        let dt = 0.1;
        // Joined awake: no fade.
        assert_eq!(
            waking(None, Traversal::Free, Traversal::Free, dt),
            (None, false)
        );
        // Getting up starts the fade, with a creak, then it counts on.
        let started = waking(None, Traversal::Free, Traversal::Waking(1), dt);
        assert_eq!(started, (Some(0.0), true));
        let on = waking(started.0, Traversal::Waking(1), Traversal::Waking(7), dt);
        assert_eq!(on, (Some(dt), false));
        // Back after a death: it starts all the same.
        assert_eq!(
            waking(Some(50.0), Traversal::Free, Traversal::Waking(0), dt),
            (Some(0.0), true)
        );
    }
}
