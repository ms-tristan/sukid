//! What drives a train, as it looks and sounds: an engine's lever leans the further ahead it stands and
//! clunks as it moves; its flywheel and the generator's pulley turn, and it hums, while it runs.
//!
//! A battery's gauge says what is left in it.
//!
//! At the driver's posts, the brake's levers come down with a clunk and a hiss of air, a red lamp lit over
//! them; its locked wheels squeal, throw sparks behind them, and the train jolts as it stops. The horn's
//! button goes in under the hand, and the horns sound: their bells shake, blowing their air ahead. An end
//! door that is tried rattles, its handles jerked.

use super::effects::{Effects, Glare};
use super::handles::DoorHandle;
use super::models::{self, ModelStyle, PartAssets, Piece, Shining};
use super::render::RetroMaterial;
use super::trains::{CarHandle, Jolt, effects_gain, train_volume};
use crate::audio::{PlaySound, SoundEffect, TRAIN_MOTOR, TRAIN_SQUEAL, WorldLoop, distance_volume};
use crate::settings::Settings;
use bevy::prelude::*;
use core::f32::consts::PI;
use sukid_shared::arena::Arena;
use sukid_shared::battery::Charge;
use sukid_shared::city::tunnel::GAUGE;
use sukid_shared::props::PropKind;
use sukid_shared::train::motion::FULL_SPEED;
use sukid_shared::train::{Blasts, CarControls, CarKind, CarPlace, Lever};
use sukid_shared::uses::SwitchedOff;

/// How far an engine's lever leans a notch, in radians: upright at stop, towards its front ahead.
const LEVER_LEAN: f32 = 0.35;
/// How quickly what a hand moves gets where it goes, per second.
const THROWN: f32 = 18.0;
/// How long an engine's hum takes to come and go as its lever moves, in seconds.
const MOTOR_EASING: f32 = 0.8;
/// How fast its flywheel turns at its first notch, in radians per second, and how much faster a notch
/// further: slowly enough for the eye to follow the mark on its rim.
const TURNING: f32 = 9.0;
const FASTER: f32 = 6.0;
/// Where the lever's pivot, the flywheel and the generator's pulley are on an engine, and the size of
/// the pulley's wheel, which turns faster by as much as its belt runs round it more often.
const LEVER_PIVOT: Vec3 = Vec3::new(0.25, 0.4, 0.0);
const FLYWHEEL: Vec3 = Vec3::new(-0.29, -0.2, -0.295);
const PULLEY: Vec3 = Vec3::new(0.335, -0.15, -0.285);
const PULLEY_SIZE: f32 = 0.45;
const PULLEY_RATIO: f32 = 2.0;

/// Where the light of a battery's gauge stands, on its front.
const DIAL: Vec3 = Vec3::new(0.21, -0.032, -0.273);

/// How far a brake's lever comes down, in radians, and how quickly, per second.
const BRAKED: f32 = 1.75;
const PULLED: f32 = 14.0;
/// Where its lamp is, from its pivot at the front end: towards the wall, up, and across.
const LAMP: Vec3 = Vec3::new(0.055, 0.28, 0.14);
/// How far a horn's button goes in, in meters, and how long it is held there, in seconds.
const PUSH: f32 = 0.02;
const HELD: f32 = 0.35;
/// How long a horn blows, in seconds, as its sound does, how far it is heard, in meters, and how often a
/// puff of air leaves its bells.
const BLOW: f32 = 1.8;
const HEARD: f32 = 260.0;
const PUFFS: f32 = 0.05;
/// Where its bells are on a horn, and their mouths, from there.
const BELLS: Vec3 = Vec3::new(-0.07, 0.0, 0.0);
const MOUTHS: [Vec3; 2] = [Vec3::new(0.24, 0.0, -0.1), Vec3::new(0.2, 0.0, 0.1)];
/// Slower than this, in meters per second, locked wheels neither squeal nor throw sparks.
const GRINDING: f32 = 0.25;
/// How often each wheel throws a spark, and how often they light the tunnel, in seconds; and how far away
/// that is worth showing, in meters.
const SPARKS: f32 = 0.03;
const FLASHES: f32 = 0.09;
const SHOWN: f32 = 90.0;
/// Where a bogie's axles are, either side of its pivot, in meters.
const AXLE: f32 = 1.03;

/// What moves of an engine: its lever, or a wheel, so many times faster than its flywheel.
#[derive(Component, Clone, Copy)]
enum Moving {
    Lever,
    Wheel(f32),
}

/// The light of a battery's gauge, as high as what is left.
#[derive(Component)]
struct Gauge;

/// Marks the engines whose lever and wheels are drawn, the horns whose bells are and the batteries whose
/// gauge is.
#[derive(Component)]
struct Fitted;

/// The bells of a horn, and how long ago it last sounded, in seconds.
#[derive(Component)]
struct Bells(f32);

/// What moves at a driver's post of the car it names, each around its pivot.
#[derive(Component, Clone, Copy)]
enum Worked {
    Brake(Entity),
    /// The button at an end, and how long ago it was pressed, in seconds.
    Button(Entity, usize, f32),
    Lamp(Entity),
}

/// What of it is drawn from the car's own models.
#[derive(Clone, Copy)]
pub(super) enum Post {
    Brake,
    Button,
}

/// A car's controls as they were last shown, and how fast it went then.
#[derive(Component)]
struct Shown {
    controls: CarControls,
    speed: f32,
}

/// The squeal of a car's locked wheels.
#[derive(Component)]
struct Squeal;

/// The models of what moves on engines, horns and batteries, and of a brake's lamp.
#[derive(Resource)]
pub(super) struct Pieces {
    lever: Vec<PartAssets>,
    wheel: Vec<PartAssets>,
    bells: Vec<PartAssets>,
    gauge: Vec<PartAssets>,
    lamp: Vec<PartAssets>,
}

impl FromWorld for Pieces {
    fn from_world(world: &mut World) -> Self {
        Self {
            lever: Piece::EngineLever.load(world),
            wheel: Piece::EngineWheel.load(world),
            bells: Piece::HornBells.load(world),
            gauge: models::prepare(models::gauge(), world),
            lamp: models::prepare(models::warning_lamp(), world),
        }
    }
}

/// How hard an engine runs now, out of 1: its hum comes and goes as its lever moves.
#[derive(Component, Default)]
struct Motor(f32);

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Pieces>();
    app.add_systems(
        Update,
        (
            fit_props,
            fit_lamps,
            // Only the game plays loops: an editor's scene has no sound settings.
            (hum_engines, squeal)
                .run_if(resource_exists::<Arena>.and_then(resource_exists::<Settings>)),
            (throw_levers, move_engines, fill_gauges),
            // Effects need the map.
            (show_controls, move_controls, grind, blow).run_if(resource_exists::<Arena>),
        )
            .chain(),
    );
}

/// A driver's post at each end of `car`, of a `kind`, whose models `draw` draws.
pub(super) fn fit_post(
    on: &mut ChildSpawnerCommands,
    (car, kind): (Entity, CarKind),
    draw: impl Fn(&mut ChildSpawnerCommands, Post),
) {
    let layout = kind.layout();
    let place = |at: Vec3| {
        let turn = if at.x < 0.0 { PI } else { 0.0 };
        Transform::from_translation(at).with_rotation(Quat::from_rotation_y(turn))
    };
    for &brake in &layout.brakes {
        on.spawn((Worked::Brake(car), place(brake), Visibility::default()))
            .with_children(|on| draw(on, Post::Brake));
    }
    // A handcar has a brake, and no post.
    for (end, (&brake, &button)) in layout.brakes.iter().zip(&layout.buttons).enumerate() {
        // Not turned with it: across, a post is the same at both ends.
        let lamp = brake + LAMP * Vec3::new(brake.x.signum(), 1.0, 1.0);
        on.spawn((
            Worked::Button(car, end, HELD),
            place(button),
            Visibility::default(),
        ))
        .with_children(|on| draw(on, Post::Button));
        on.spawn((Worked::Lamp(car), place(lamp), Visibility::default()));
    }
}

fn fit_lamps(
    posts: Query<(Entity, &Worked), Added<Worked>>,
    pieces: Res<Pieces>,
    mut commands: Commands,
) {
    for (post, worked) in &posts {
        if let Worked::Lamp(_) = worked {
            models::attach(&mut commands, post, &pieces.lamp, &ModelStyle::default());
        }
    }
}

/// Gives every engine shown its lever and its wheels, every horn its bells, every battery its gauge.
fn fit_props(
    props: Query<(Entity, &PropKind), (With<Visibility>, Without<Fitted>)>,
    pieces: Res<Pieces>,
    mut commands: Commands,
) {
    for (prop, kind) in &props {
        let style = ModelStyle::default();
        match kind {
            PropKind::Engine => {
                let wheel = &pieces.wheel;
                for (moving, model, at, size) in [
                    (Moving::Lever, &pieces.lever, LEVER_PIVOT, 1.0),
                    (Moving::Wheel(1.0), wheel, FLYWHEEL, 1.0),
                    (Moving::Wheel(PULLEY_RATIO), wheel, PULLEY, PULLEY_SIZE),
                ] {
                    let place = Transform::from_translation(at).with_scale(Vec3::splat(size));
                    let piece = (ChildOf(prop), moving, place, Visibility::default());
                    let piece = commands.spawn(piece).id();
                    models::attach(&mut commands, piece, model, &style);
                }
            }
            PropKind::Horn => {
                let place = Transform::from_translation(BELLS);
                let bells = (ChildOf(prop), Bells(BLOW), place, Visibility::default());
                let bells = commands.spawn(bells).id();
                models::attach(&mut commands, bells, &pieces.bells, &style);
            }
            PropKind::Battery => fit_gauge(&mut commands, prop, &pieces),
            _ => continue,
        }
        commands.entity(prop).insert(Fitted);
    }
}

/// Gives a battery its gauge, drawn by itself or on a charger.
pub(super) fn fit_gauge(commands: &mut Commands, battery: Entity, pieces: &Pieces) {
    let place = Transform::from_translation(DIAL);
    let gauge = (ChildOf(battery), Gauge, place, Visibility::default());
    let gauge = commands.spawn(gauge).id();
    models::attach(commands, gauge, &pieces.gauge, &ModelStyle::default());
}

/// Raises the light of every battery's gauge to what is left in it.
fn fill_gauges(
    batteries: Query<&Charge>,
    mut gauges: Query<(&ChildOf, &mut Transform), With<Gauge>>,
) {
    for (parent, mut gauge) in &mut gauges {
        // Never flat: its normals would be lost.
        let left = batteries
            .get(parent.parent())
            .map_or(1.0, |charge| charge.0);
        let scale = Vec3::ONE.with_y(left.max(0.004));
        if gauge.scale != scale {
            gauge.scale = scale;
        }
    }
}

/// The clunk of an engine's lever as it moves, not as it is first seen.
fn throw_levers(
    levers: Query<(Ref<Fitted>, &GlobalTransform), Changed<Lever>>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut commands: Commands,
) {
    let Some(listener) = listener else {
        return;
    };
    for (fitted, engine) in &levers {
        let at = engine.translation();
        let volume = distance_volume(listener.translation(), at);
        if volume > 0.0 && !fitted.is_added() {
            commands.trigger(
                PlaySound::new(SoundEffect::ImpactMetal)
                    .at(at)
                    .with_volume(volume * 0.5)
                    .with_speed(1.4),
            );
        }
    }
}

/// Leans every engine's lever as it stands, and turns the wheels of those that run, the way they drive.
fn move_engines(
    time: Res<Time>,
    engines: Query<(&Lever, Option<&Motor>)>,
    mut pieces: Query<(&ChildOf, &Moving, &mut Transform)>,
) {
    let dt = time.delta_secs();
    for (parent, moving, mut transform) in &mut pieces {
        let Ok((lever, motor)) = engines.get(parent.parent()) else {
            continue;
        };
        let notch = f32::from(lever.0);
        match *moving {
            Moving::Lever => {
                let leant = Quat::from_rotation_z(-notch * LEVER_LEAN);
                if transform.rotation.angle_between(leant) > 1e-3 {
                    let eased = 1.0 - (-THROWN * dt).exp();
                    transform.rotation = transform.rotation.slerp(leant, eased);
                }
            }
            Moving::Wheel(ratio) => {
                let running = motor.map_or(0.0, |motor| motor.0);
                if running > 0.0 {
                    let speed = TURNING + FASTER * (notch.abs() - 1.0).max(0.0);
                    let way = if notch < 0.0 { 1.0 } else { -1.0 };
                    transform.rotate_local_z(way * ratio * running * speed * dt);
                }
            }
        }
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
    mut engines: Query<(&Lever, &GlobalTransform, &mut Motor, &mut WorldLoop)>,
    mut commands: Commands,
) {
    for engine in &new {
        commands
            .entity(engine)
            .insert((Motor::default(), WorldLoop::new(assets.load(TRAIN_MOTOR))));
    }
    let Some(listener) = listener else {
        return;
    };
    let gain = effects_gain(&settings, &global);
    let ease = 1.0 - (-time.delta_secs() / MOTOR_EASING).exp();
    for (lever, at, mut motor, mut world_loop) in &mut engines {
        let on = f32::from(u8::from(lever.0 != 0));
        motor.0 += (on - motor.0) * ease;
        if (on - motor.0).abs() < 0.01 {
            motor.0 = on;
        }
        let volume = gain * motor.0 * train_volume(listener.translation(), at.translation()) * 1.3;
        let notch = f32::from(lever.0.unsigned_abs());
        world_loop.set(volume, 0.8 + 0.15 * notch + 0.1 * motor.0);
    }
}

/// Shows what was worked in a car since it was last seen: its brake clunks and lets its air out, its button
/// goes in with a click, its end door rattles.
fn show_controls(
    mut cars: Query<(Entity, &CarPlace, &CarControls, Option<&mut Shown>), Changed<CarControls>>,
    mut posts: Query<&mut Worked>,
    mut handles: Query<(&CarHandle, &mut DoorHandle)>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut commands: Commands,
) {
    for (car, place, controls, shown) in &mut cars {
        let Some(mut shown) = shown else {
            // As it is when this client first sees it.
            commands.entity(car).insert(Shown {
                controls: *controls,
                speed: 0.0,
            });
            continue;
        };
        let was = core::mem::replace(&mut shown.controls, *controls);
        let mut play = |effect, local: Vec3, volume: f32, speed| {
            let Some(listener) = &listener else {
                return;
            };
            let at = place.to_world(local);
            let volume = volume * distance_volume(listener.translation(), at);
            if volume > 0.0 {
                let sound = PlaySound::new(effect).at(at).with_volume(volume);
                commands.trigger(sound.with_speed(speed));
            }
        };
        if was.brake != controls.brake {
            for &brake in &place.kind.layout().brakes {
                play(SoundEffect::Lever, brake, 0.6, 1.35);
            }
            // On, all its air at once; off, a breath.
            let (volume, speed) = if controls.brake {
                (1.6, 1.0)
            } else {
                (0.9, 1.35)
            };
            play(SoundEffect::TrainAir, Vec3::Y * 0.6, volume, speed);
        }
        for end in 0..2 {
            if was.pressed[end] != controls.pressed[end] {
                for mut post in &mut posts {
                    if let Worked::Button(on, at, since) = &mut *post
                        && (*on, *at) == (car, end)
                    {
                        *since = 0.0;
                    }
                }
                // A handcar's horn is worked itself.
                if let Some(&button) = place.kind.layout().buttons.get(end) {
                    play(SoundEffect::Empty, button, 0.8, 0.8);
                }
            }
            if was.tried[end] != controls.tried[end] {
                for (_, mut handle) in
                    (handles.iter_mut()).filter(|(which, _)| **which == CarHandle::End(car, end))
                {
                    handle.jerk();
                }
                if let Some(passage) = place.kind.layout().passage(end) {
                    play(SoundEffect::DoorRattle, passage.center, 1.0, 0.9);
                }
            }
        }
    }
}

/// Moves the levers and the buttons of the driver's posts, and lights their lamps.
fn move_controls(
    time: Res<Time>,
    cars: Query<(&CarPlace, &CarControls)>,
    flat: Query<(), With<SwitchedOff>>,
    mut posts: Query<(&mut Worked, &mut Transform, &Children)>,
    mut lamps: Query<(&Shining, &mut MeshMaterial3d<RetroMaterial>)>,
) {
    let dt = time.delta_secs();
    for (mut post, mut transform, children) in &mut posts {
        match *post {
            Worked::Brake(car) => {
                let Ok((_, controls)) = cars.get(car) else {
                    continue;
                };
                // Released, it stands along the post, turned as its end is.
                let stands = Quat::from_rotation_y(transform_end(&transform));
                let angle = if controls.brake { BRAKED } else { 0.0 };
                let wanted = stands * Quat::from_rotation_z(angle);
                if transform.rotation.angle_between(wanted) > 1e-3 {
                    let eased = 1.0 - (-PULLED * dt).exp();
                    transform.rotation = transform.rotation.slerp(wanted, eased);
                }
            }
            Worked::Button(car, end, since) => {
                if since >= HELD + 0.2 {
                    continue;
                }
                let Ok((place, _)) = cars.get(car) else {
                    continue;
                };
                *post = Worked::Button(car, end, since + dt);
                let depth = (since / 0.05).min(1.0) * (1.0 - (since - HELD) / 0.1).clamp(0.0, 1.0);
                let Some(&rest) = place.kind.layout().buttons.get(end) else {
                    continue;
                };
                transform.translation = rest + Vec3::X * rest.x.signum() * PUSH * depth;
            }
            Worked::Lamp(car) => {
                let is_on =
                    cars.get(car).is_ok_and(|(_, controls)| controls.brake) && !flat.contains(car);
                for &child in children {
                    if let Ok((shining, mut material)) = lamps.get_mut(child) {
                        let look = if is_on { &shining.on } else { &shining.off };
                        if material.0 != *look {
                            material.0 = look.clone();
                        }
                    }
                }
            }
        }
    }
}

/// Which way what is at a driver's post faces: as it is at the front, or turned round at the rear.
fn transform_end(place: &Transform) -> f32 {
    if place.translation.x < 0.0 { PI } else { 0.0 }
}

/// How fast a car's wheels grind on the rails, its brake on, in meters per second: not at all as good as
/// stopped.
fn grinding(controls: &CarControls, place: &CarPlace) -> Option<f32> {
    Some(place.speed.abs()).filter(|&speed| controls.brake && speed > GRINDING)
}

/// The wheels of a train braking throw sparks behind them, away from where it goes, which light the tunnel;
/// it jolts whoever is near as it stops.
fn grind(
    time: Res<Time>,
    mut cars: Query<(&CarPlace, &CarControls, &mut Shown)>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut jolt: Jolt,
    mut effects: Effects,
    mut clocks: Local<[f32; 2]>,
) {
    let mut due = [false; 2];
    for (index, every) in [SPARKS, FLASHES].into_iter().enumerate() {
        clocks[index] -= time.delta_secs();
        due[index] = clocks[index] <= 0.0;
        if due[index] {
            clocks[index] = every;
        }
    }
    let [sparks, flashes] = due;
    for (place, controls, mut shown) in &mut cars {
        let was = core::mem::replace(&mut shown.speed, place.speed);
        let Some(speed) = grinding(controls, place) else {
            if controls.brake && was.abs() > GRINDING {
                jolt.feel(place.position, 0.3);
            }
            continue;
        };
        let is_near = |listener: &Single<&GlobalTransform, With<SpatialListener>>| {
            listener.translation().distance(place.position) < SHOWN
        };
        if !listener.as_ref().is_some_and(is_near) {
            continue;
        }
        let back = Vec3::X * -place.speed.signum();
        let way = place.rotation() * back;
        let half = place.kind.bogies() / 2.0;
        for pivot in [-half, half] {
            for axle in [-AXLE, AXLE] {
                for rail in [-GAUGE / 2.0, GAUGE / 2.0] {
                    // Where the wheel leaves the rail, just behind it.
                    let at = Vec3::new(pivot + axle, 0.04, rail) + back * 0.12;
                    if sparks {
                        let count = 2 + (2.0 * speed / FULL_SPEED).round() as usize;
                        effects.grind(place.to_world(at), way, speed, count);
                    }
                }
            }
            if flashes {
                let at = place.to_world(Vec3::new(pivot, 0.25, 0.0) + back * 1.6);
                // Never twice as bright: it flickers.
                let flicker = 0.6 + 0.4 * (time.elapsed_secs() * 71.0 + pivot).sin();
                let glare = Glare {
                    brightness: (0.4 + 0.7 * (speed / FULL_SPEED).min(1.0)) * flicker,
                    range: 8.0,
                    burns: 0.02,
                    dies: 0.08,
                    white: false,
                };
                effects.light(at, glare, None);
            }
        }
    }
}

/// The squeal of locked wheels, steel on steel: lower and fainter as the train comes to a stop.
fn squeal(
    assets: Res<AssetServer>,
    settings: Res<Settings>,
    global: Res<GlobalVolume>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    new: Query<Entity, (With<Shown>, Without<Squeal>)>,
    cars: Query<(&CarPlace, &CarControls)>,
    mut loops: Query<(&ChildOf, &mut WorldLoop), With<Squeal>>,
    mut commands: Commands,
) {
    for car in &new {
        commands.entity(car).insert(Squeal).with_child((
            Name::new("Squeal"),
            Squeal,
            Transform::default(),
            WorldLoop::new(assets.load(TRAIN_SQUEAL)),
        ));
    }
    let Some(listener) = listener else {
        return;
    };
    let gain = effects_gain(&settings, &global);
    for (parent, mut world_loop) in &mut loops {
        let Ok((place, controls)) = cars.get(parent.parent()) else {
            continue;
        };
        let ratio = grinding(controls, place).map_or(0.0, |speed| (speed / FULL_SPEED).min(1.0));
        let loudness = 1.5 * (ratio * 6.0).min(1.0) * (0.55 + 0.45 * ratio);
        let volume = gain * loudness * train_volume(listener.translation(), place.position);
        world_loop.set(volume, 0.72 + 0.4 * ratio);
    }
}

/// A horn that sounds: its bells shake and swell, and blow their air out ahead of them.
fn blow(
    time: Res<Time>,
    horns: Query<(&GlobalTransform, Ref<Blasts>, Ref<Fitted>)>,
    mut bells: Query<(&ChildOf, &mut Bells, &mut Transform)>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut effects: Effects,
    mut commands: Commands,
    mut puff_in: Local<f32>,
) {
    let dt = time.delta_secs();
    *puff_in -= dt;
    let puffs = *puff_in <= 0.0;
    if puffs {
        *puff_in = PUFFS;
    }
    for (parent, mut bells, mut transform) in &mut bells {
        let Ok((horn, blasts, fitted)) = horns.get(parent.parent()) else {
            continue;
        };
        if blasts.is_changed() && !blasts.is_added() && !fitted.is_added() {
            bells.0 = 0.0;
            if let Some(listener) = &listener {
                let at = horn.translation();
                let near = 1.0 - listener.translation().distance(at) / HEARD;
                commands.trigger(
                    PlaySound::new(SoundEffect::TrainHorn)
                        .at(at)
                        .with_volume(1.7 * near.max(0.0)),
                );
            }
        }
        if bells.0 >= BLOW {
            continue;
        }
        bells.0 += dt;
        let since = bells.0;
        // Its swell: at once, then as long as its breath lasts.
        let swell = (since / 0.06).min(1.0) * ((BLOW - since) / 0.35).clamp(0.0, 1.0);
        let shake = (since * 190.0).sin() * swell;
        transform.scale =
            Vec3::new(1.0 + 0.05 * swell, 1.0, 1.0) * (1.0 + 0.045 * swell + 0.02 * shake);
        transform.translation = BELLS + Vec3::new(0.0, 0.003, 0.002) * shake;
        if puffs && swell > 0.5 {
            for mouth in MOUTHS {
                let ahead = horn.rotation() * Vec3::X;
                effects.breath(horn.transform_point(BELLS + mouth), ahead);
            }
        }
    }
}
