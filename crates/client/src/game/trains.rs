//! The trains' looks (see [`sukid_shared::train`]): each car where the server puts it
//! (interpolated, like a door), its Blender model (`models/fixtures/train_car.glb`) lit per vertex
//! as it moves, its doors' leaves (`train_door.glb`) sliding as far open as the server says, and
//! its lamps, which light it and what is around it wherever it goes.
//!
//! A passenger is drawn where it stands in its car, wherever this client sees the car this frame
//! (see `players::sync_transforms`), and the local player's view turns with the car it rides. A
//! player who joins wakes in its own: once it stands still, its train arrived, the player gets up
//! from the floor as the world comes slowly out of the black, then out of the grey, and the car
//! creaks.
//!
//! A car rolls louder and higher the faster it goes, its wheels clacking over each joint of the
//! rails; an engine driving one hums as its lever stands. A train arriving squeals and throws
//! sparks under its wheels as it brakes; two cars coupling clank, throw sparks and shake whoever
//! stands near, as a car's end doors open onto its gangway (their leaves are only drawn shut).
//!
//! A car's glass is drawn from its layout, a pane at a time: hidden once the server says it is broken,
//! and shown shattering. A train hitting something ([`Crash`]) booms, throws sparks and dust, and
//! shakes whoever is near.
//!
//! An engine's lever leans the further ahead it stands, and clunks as it moves.

use super::camera::{CameraShake, PlayerCamera};
use super::coronas::Corona;
use super::doors::with_projected_uvs;
use super::draw_distance::DrawDistance;
use super::effects::Effects;
use super::materials::material_look;
use super::models::{self, LEVER_PIVOT, ModelStyle, PartAssets};
use super::players::LocalPlayer;
use super::render::{CarriedLamps, Lamp, Lighting, RetroMaterial, RetroWorld, hash};
use super::rumble::Rumble;
use super::textures::TextureLibrary;
use crate::audio::{
    PlaySound, SPATIAL_SCALE, SoundEffect, TRAIN_MOTOR, TRAIN_ROLLING, distance_volume, play_loop,
};
use crate::screen::ScreenEffects;
use crate::settings::{AudioSettings, Settings};
use bevy::audio::{SpatialScale, Volume};
use bevy::ecs::system::SystemParam;
use bevy::gltf::{Gltf, GltfMaterial, GltfMesh};
use bevy::math::Vec3Swizzles;
use bevy::prelude::*;
use bevy::transform::TransformSystems;
use lightyear::prelude::{Client, MessageReceiver};
use std::collections::HashMap;
use sukid_shared::arena::Arena;
use sukid_shared::city::tunnel::car;
use sukid_shared::config::TICK_DURATION;
use sukid_shared::player::{DAZED_TICKS, GET_UP_TICKS};
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{FramePosition, Position, Traversal};
use sukid_shared::train::motion::{ARRIVAL_SPEED, COUPLING_SPEED, FULL_SPEED, PUSH_SPEED};
use sukid_shared::train::{self, Block, Car, CarDoors, CarPlace, Crash, Lever, SHUT, Side, layout};

/// How long a player takes to get up, in seconds: then the mouse has the view again...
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
/// A train braking or coupling is heard this far, in meters, louder than the rest...
const TRAIN_HEARING: f32 = 120.0;
/// ...and two cars coupling shake whoever stands this near them, in meters.
const COUPLING_FELT: f32 = 25.0;
/// How long a car's measured speed takes to follow its moves, in seconds: what this client sees of
/// it is interpolated, frame after frame unevenly.
const SPEED_SMOOTHING: f32 = 0.15;
/// How often a braking train squeals again, and throws sparks, in seconds.
const SQUEAL_EVERY: f32 = 3.4;
const SPARKS_EVERY: f32 = 0.05;
/// How far an engine's lever leans a notch, in radians: upright at stop, towards its front ahead.
const LEVER_LEAN: f32 = 0.35;
/// How long a rail is, in meters: a car's wheels clack over a joint each time it goes this far.
const RAIL_LENGTH: f32 = 12.5;
/// Below this speed, in meters per second, a car's wheels roll too slowly to clack.
const CLACKING_SPEED: f32 = 0.5;
/// How long an engine's hum takes to come and go as its lever moves, in seconds.
const MOTOR_EASING: f32 = 0.8;
/// How loud a car's wheels roll at full speed, over the rest of the world's sounds.
const ROLLING: f32 = 1.2;

/// The parts of a model: each mesh with its material.
type Parts = Vec<(Handle<Mesh>, Handle<RetroMaterial>)>;

/// The car's and the leaf's models: their files, then, once loaded, their parts.
#[derive(Resource)]
struct TrainModels {
    car: Handle<Gltf>,
    leaf: Handle<Gltf>,
    parts: Option<TrainParts>,
}

struct TrainParts {
    car: Parts,
    leaf: Parts,
    /// The panes of its windows, in the layout's order, and a leaf's.
    windows: Vec<Handle<Mesh>>,
    leaf_pane: Handle<Mesh>,
    glass: Handle<RetroMaterial>,
}

/// A pane of a car, by its bit in [`CarDoors::broken`].
#[derive(Component)]
struct CarPane {
    car: Entity,
    index: usize,
}

/// Marks the cars whose model is on: how far their doors were open when last heard, where the car
/// was last frame and how fast it goes, and, while it brakes from an arrival's speed, how long
/// until it squeals again.
#[derive(Component)]
struct Dressed {
    heard: CarDoors,
    was: CarPlace,
    speed: f32,
    /// How far it went since it was dressed, in meters: where its wheels are on the rails' joints.
    travelled: f32,
    fast: bool,
    braking: Option<f32>,
}

/// The loop of a car's wheels rolling, on an entity of its own under the car.
#[derive(Component)]
struct Rolling;

/// An engine's hum, and how loud it is now, out of 1.
#[derive(Component, Default)]
struct Motor(f32);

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

/// The pivot of an engine's lever, which leans as the lever stands.
#[derive(Component)]
struct LeverPivot;

/// Marks the engines whose lever is drawn.
#[derive(Component)]
struct LeverDrawn;

/// The meshes and materials of an engine's lever.
#[derive(Resource)]
struct LeverModel(Vec<PartAssets>);

impl FromWorld for LeverModel {
    fn from_world(world: &mut World) -> Self {
        Self(models::prepare(models::lever(), world))
    }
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
            (start_rolling, roll, hum_engines)
                .run_if(resource_exists::<Arena>.and_then(resource_exists::<Settings>)),
            carry_lamps,
            carry_coronas,
            turn_with_car,
            // Only the game wakes: an editor's scene has no screen to fade.
            wake_up.run_if(resource_exists::<ScreenEffects>),
        )
            .chain(),
    );
    app.add_systems(PostUpdate, place_cars.before(TransformSystems::Propagate));
    app.init_resource::<LeverModel>();
    app.add_systems(Update, (draw_levers, lean_levers).chain());
}

/// Gives every engine shown its lever.
fn draw_levers(
    engines: Query<(Entity, &PropKind), (With<Visibility>, Without<LeverDrawn>)>,
    model: Res<LeverModel>,
    mut commands: Commands,
) {
    for (engine, kind) in &engines {
        if *kind != PropKind::Engine {
            continue;
        }
        let pivot = commands
            .spawn((
                ChildOf(engine),
                LeverPivot,
                Transform::from_translation(LEVER_PIVOT),
                Visibility::default(),
            ))
            .id();
        models::attach(&mut commands, pivot, &model.0, &ModelStyle::default());
        commands.entity(engine).insert(LeverDrawn);
    }
}

/// Leans every engine's lever as it stands, with a clunk when it moves.
fn lean_levers(
    levers: Query<(Ref<Lever>, &GlobalTransform)>,
    mut pivots: Query<(&ChildOf, &mut Transform, Ref<LeverPivot>)>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut commands: Commands,
) {
    for (parent, mut pivot, drawn) in &mut pivots {
        let Ok((lever, engine)) = levers.get(parent.parent()) else {
            continue;
        };
        if !lever.is_changed() && !drawn.is_added() {
            continue;
        }
        pivot.rotation = Quat::from_rotation_z(-f32::from(lever.0) * LEVER_LEAN);
        if drawn.is_added() {
            continue;
        }
        let at = engine.translation();
        let volume = listener
            .as_ref()
            .map_or(0.0, |listener| distance_volume(listener.translation(), at));
        if volume > 0.0 {
            commands.trigger(
                PlaySound::new(SoundEffect::ImpactMetal)
                    .at(at)
                    .with_volume(volume * 0.5)
                    .with_speed(1.4),
            );
        }
    }
}

fn load_models(assets: Res<AssetServer>, mut commands: Commands) {
    commands.insert_resource(TrainModels {
        car: assets.load("models/fixtures/train_car.glb"),
        leaf: assets.load("models/fixtures/train_door.glb"),
        parts: None,
    });
}

/// Once the files are loaded: each part with its texture projected by position and its material
/// lit per vertex; and the glass, see-through.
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
                    // What moves is lit as it goes: nothing of a car is baked.
                    let lighting = match lighting {
                        Lighting::Prelit => Lighting::Dynamic,
                        other => other,
                    };
                    let material = world.material(tint, lighting);
                    materials
                        .add(material.with_texture(texture.map(|texture| textures.get(texture))))
                })
                .clone();
            let metres = texture.map_or(1.0, |texture| texture.metres());
            parts.push((meshes.add(with_projected_uvs(mesh, metres)), material));
        }
        parts
    };
    let car = parts_of(&models.car);
    let leaf = parts_of(&models.leaf);
    let glass = world
        .material(Color::srgba(0.32, 0.4, 0.46, 0.45), Lighting::Dynamic)
        .with_alpha_mode(AlphaMode::Blend);
    let mut pane = |pane: &Block| meshes.add(Cuboid::from_size(pane.size));
    models.parts = Some(TrainParts {
        car,
        leaf,
        windows: layout().panes.iter().map(&mut pane).collect(),
        leaf_pane: pane(&layout().leaf_pane),
        glass: materials.add(glass),
    });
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

/// Where a leaf of an end door is in its car: in the opening of its end wall, its outer face out.
fn end_leaf_transform(leaf: EndLeaf) -> Transform {
    let sign = if leaf.end == 0 { -1.0 } else { 1.0 };
    Transform::from_translation(layout().end_leaves(leaf.end)[leaf.which])
        .with_rotation(Quat::from_rotation_y(sign * core::f32::consts::FRAC_PI_2))
}

/// Puts its model and its leaves on every car that has none, once the models are ready.
fn dress(
    models: Res<TrainModels>,
    cars: Query<(Entity, &Car, &CarPlace, &CarDoors), Without<Dressed>>,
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
                Dressed {
                    heard: *doors,
                    was: *place,
                    speed: 0.0,
                    travelled: 0.0,
                    fast: false,
                    braking: None,
                },
                place.transform(),
                Visibility::default(),
                DrawDistance::of_size(car::LENGTH),
            ))
            .with_children(|car| {
                for (mesh, material) in &parts.car {
                    car.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone())));
                }
                for (index, (mesh, pane)) in parts.windows.iter().zip(&layout().panes).enumerate() {
                    car.spawn(glass(entity, index, mesh, pane.center));
                }
                // The leaves' panes come after the windows', in the order they are spawned here.
                let mut index = parts.windows.len();
                let mut draw = |leaf: &mut ChildSpawnerCommands| {
                    for (mesh, material) in &parts.leaf {
                        leaf.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone())));
                    }
                    let at = layout().leaf_pane.center;
                    leaf.spawn(glass(entity, index, &parts.leaf_pane, at));
                    index += 1;
                };
                for door in 0..layout().doors.len() {
                    for which in 0..2 {
                        let at = Leaf { door, which };
                        car.spawn((at, leaf_transform(at, *doors), Visibility::default()))
                            .with_children(&mut draw);
                    }
                }
                for end in 0..2 {
                    for which in 0..2 {
                        let at = EndLeaf { end, which };
                        car.spawn((at, end_leaf_transform(at), Visibility::default()))
                            .with_children(&mut draw);
                    }
                }
            });
    }
}

/// Moves the cars where the server says (interpolated), slides their leaves, and shows the end
/// doors shut.
fn place_cars(
    mut cars: Query<(&CarPlace, &CarDoors, &mut Transform, &Children), With<Dressed>>,
    mut leaves: Query<(&Leaf, &mut Transform), Without<Dressed>>,
    mut end_leaves: Query<(&EndLeaf, &mut Visibility)>,
) {
    for (place, doors, mut transform, children) in &mut cars {
        transform.set_if_neq(place.transform());
        for &child in children {
            if let Ok((leaf, mut transform)) = leaves.get_mut(child) {
                transform.set_if_neq(leaf_transform(*leaf, *doors));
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
fn train_volume(listener: Vec3, at: Vec3) -> f32 {
    (1.0 - listener.distance(at) / TRAIN_HEARING).max(0.0)
}

/// A side's doors that start opening hiss open, those that start closing shut, heard from their
/// middle doorway. A car whose front end door opens has just coupled to the car ahead: they clank,
/// throw sparks and shake whoever stands near.
fn hear_doors(
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut cars: Query<(&CarPlace, &CarDoors, &mut Dressed)>,
    mut jolt: Jolt,
    mut effects: Effects,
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
        if doors.ends[1] && !heard.ends[1] {
            let at = place.to_world(layout().couplers[1]);
            effects.sparks(at, 40);
            commands.trigger(
                PlaySound::new(SoundEffect::Coupling)
                    .at(at)
                    .with_volume(train_volume(listener.translation(), at)),
            );
            jolt.feel(at, 0.7);
        }
        for (_, pane) in train::panes(*doors)
            .filter(|(index, _)| doors.broken & !heard.broken & (1 << index) != 0)
        {
            let at = place.to_world(pane.center);
            // Its shards spread along its length, whichever way that is.
            let (half, turn) = match pane.size.x < pane.size.z {
                true => (pane.size.zyx() / 2.0, core::f32::consts::FRAC_PI_2),
                false => (pane.size / 2.0, 0.0),
            };
            effects.shatter(at, half, place.yaw + turn);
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
struct Jolt<'w, 's> {
    player: Query<'w, 's, &'static Transform, LocalPlayer>,
    shake: Option<ResMut<'w, CameraShake>>,
    commands: Commands<'w, 's>,
}

impl Jolt<'_, '_> {
    /// The less, the further the player is from `at`: `strength` there, out of 1.
    fn feel(&mut self, at: Vec3, strength: f32) {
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

/// Hides the cars' broken panes.
fn break_glass(cars: Query<&CarDoors>, mut panes: Query<(&CarPane, &mut Visibility)>) {
    for (pane, mut visibility) in &mut panes {
        let broken = (cars.get(pane.car)).is_ok_and(|doors| doors.broken & (1 << pane.index) != 0);
        visibility.set_if_neq(if broken {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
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
            effects.impact(position + side * (0.4 + 1.1 * strength), -side);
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
fn over_a_joint(before: f32, after: f32, bogie: usize) -> bool {
    let behind = bogie as f32 * car::BOGIES;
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
            AudioPlayer::<AudioSource>(assets.load(TRAIN_ROLLING)),
            PlaybackSettings::LOOP
                .with_volume(Volume::Linear(0.0))
                .with_spatial(true)
                .with_spatial_scale(SpatialScale::new(SPATIAL_SCALE)),
        ));
    }
}

/// A car's wheels roll louder and higher the faster it goes, paused when it stands.
fn roll(
    settings: Res<Settings>,
    global: Res<GlobalVolume>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    cars: Query<(&Dressed, &CarPlace)>,
    mut sinks: Query<(&ChildOf, &mut AudioSink), With<Rolling>>,
) {
    let Some(listener) = listener else {
        return;
    };
    let gain = effects_gain(&settings, &global);
    for (parent, mut sink) in &mut sinks {
        let Ok((dressed, place)) = cars.get(parent.parent()) else {
            continue;
        };
        let ratio = (dressed.speed / FULL_SPEED).min(1.5);
        // Loud as soon as it rolls, even pulled by hand at a walk.
        let moving = (dressed.speed / CLACKING_SPEED).min(1.0);
        let loudness = ROLLING * moving * (0.45 + 0.55 * ratio.sqrt());
        let volume = gain * train_volume(listener.translation(), place.position) * loudness;
        play_loop(&mut sink, volume, 0.75 + 0.35 * ratio);
    }
}

/// An engine hums while its lever stands off the stop (it does only seated on a car), higher a
/// notch further; the hum comes and goes as the lever moves.
#[allow(clippy::type_complexity)]
fn hum_engines(
    time: Res<Time>,
    assets: Res<AssetServer>,
    settings: Res<Settings>,
    global: Res<GlobalVolume>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    new: Query<Entity, (With<Lever>, Without<Motor>)>,
    mut engines: Query<(&Lever, &GlobalTransform, &mut Motor, &mut AudioSink)>,
    mut commands: Commands,
) {
    for engine in &new {
        commands.entity(engine).insert((
            Motor::default(),
            AudioPlayer::<AudioSource>(assets.load(TRAIN_MOTOR)),
            PlaybackSettings::LOOP
                .with_volume(Volume::Linear(0.0))
                .with_spatial(true)
                .with_spatial_scale(SpatialScale::new(SPATIAL_SCALE)),
        ));
    }
    let Some(listener) = listener else {
        return;
    };
    let gain = effects_gain(&settings, &global);
    let ease = 1.0 - (-time.delta_secs() / MOTOR_EASING).exp();
    for (lever, at, mut motor, mut sink) in &mut engines {
        let on = f32::from(u8::from(lever.0 != 0));
        motor.0 += (on - motor.0) * ease;
        if (on - motor.0).abs() < 0.01 {
            motor.0 = on;
        }
        let volume = gain * motor.0 * train_volume(listener.translation(), at.translation()) * 1.3;
        let notch = f32::from(lever.0.unsigned_abs());
        play_loop(&mut sink, volume, 0.8 + 0.15 * notch + 0.1 * motor.0);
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
        let moved = dressed.was.position.distance(place.position);
        dressed.was = *place;
        dressed.speed += (moved / dt - dressed.speed) * (1.0 - (-dt / SPEED_SMOOTHING).exp());
        let speed = dressed.speed;
        let before = dressed.travelled;
        dressed.travelled += moved;
        if let Some(listener) = listener.as_ref().filter(|_| speed > CLACKING_SPEED) {
            let ratio = (speed / FULL_SPEED).min(1.5);
            for (bogie, x) in [-car::BOGIES / 2.0, car::BOGIES / 2.0]
                .into_iter()
                .enumerate()
            {
                if !over_a_joint(before, dressed.travelled, bogie) {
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
        if speed < COUPLING_SPEED.max(PUSH_SPEED / 2.0) {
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
            // At the wheels of both bogies, on either rail.
            for x in [-car::BOGIES / 2.0, car::BOGIES / 2.0] {
                for z in [-0.75, 0.75] {
                    effects.sparks(place.to_world(Vec3::new(x, 0.1, z)), 1);
                }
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

/// A player asleep in its train (see [`Traversal::Asleep`]) sees nothing; as it gets up, the world
/// comes slowly out of the black, then out of the grey (the death's fade, which the death screen
/// lets go of afterwards), as the old car creaks. Its eyes open on the roof, and its view comes
/// down as it stands.
fn wake_up(
    time: Res<Time>,
    arena: Option<Res<Arena>>,
    player: Query<(&Traversal, &Position), LocalPlayer>,
    camera: Option<Single<&mut PlayerCamera>>,
    mut effects: ResMut<ScreenEffects>,
    mut seen: Local<(Option<f32>, Traversal)>,
    mut commands: Commands,
) {
    let Ok((&traversal, feet)) = player.single() else {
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
    if let (Some(mut camera), Some(pitch)) = (camera, waking_pitch(since)) {
        camera.pitch = pitch;
        // On a cradle of the introduction, towards the room.
        let introduction = arena.and_then(|arena| arena.introduction());
        if since == 0.0
            && let Some(site) = introduction.filter(|site| site.contains(feet.0))
        {
            camera.yaw = site.yaw(core::f32::consts::FRAC_PI_2);
        }
    }
    let grey = (1.0 - since / OUT_OF_THE_GREY).max(0.0).powi(2);
    if grey > effects.death {
        effects.death = grey;
    }
    let dark = (1.0 - since / OUT_OF_THE_BLACK).max(0.0).powi(2);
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

/// How long since a player started getting up, in seconds (`None`: it never slept), after `dt`
/// more seconds in which it went from `was` to `now`; and whether it just started. Asleep, it's
/// held at the start. The server may wake a player before this client saw it asleep, and a respawn
/// gets up at once: getting up starts the fade, whatever came before.
fn waking(since: Option<f32>, was: Traversal, now: Traversal, dt: f32) -> (Option<f32>, bool) {
    match now {
        Traversal::Asleep => (Some(0.0), false),
        Traversal::Waking(_) if !matches!(was, Traversal::Waking(_)) => (Some(0.0), true),
        _ => (since.map(|since| since + dt), false),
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
    fn each_bogie_clacks_once_a_rail() {
        let clacks = |bogie| {
            (0..1000)
                .filter(|&step| over_a_joint(step as f32 * 0.1, (step + 1) as f32 * 0.1, bogie))
                .count()
        };
        // 100 m: eight joints, for each bogie.
        assert_eq!(clacks(0), 8);
        assert_eq!(clacks(1), 8);
        assert!(!over_a_joint(1.0, 1.0, 0));
    }

    #[test]
    fn getting_up_fades_in_however_it_comes_and_waking_awake_does_not() {
        let dt = 0.1;
        // Joined awake: no fade.
        assert_eq!(
            waking(None, Traversal::Free, Traversal::Free, dt),
            (None, false)
        );
        // Asleep, held black; getting up starts the fade, with a creak, then it counts on.
        let asleep = waking(None, Traversal::Free, Traversal::Asleep, dt);
        assert_eq!(asleep, (Some(0.0), false));
        let started = waking(asleep.0, Traversal::Asleep, Traversal::Waking(1), dt);
        assert_eq!(started, (Some(0.0), true));
        let on = waking(started.0, Traversal::Waking(1), Traversal::Waking(7), dt);
        assert_eq!(on, (Some(dt), false));
        // Woken before this client saw it asleep, or back after a death: it starts all the same.
        assert_eq!(
            waking(None, Traversal::Free, Traversal::Waking(3), dt),
            (Some(0.0), true)
        );
        assert_eq!(
            waking(Some(50.0), Traversal::Free, Traversal::Waking(0), dt),
            (Some(0.0), true)
        );
    }
}
