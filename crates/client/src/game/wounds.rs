//! Wounds: whoever is hurt sheds what it is made of, and the blow is heard. Oil and sparks burst from a
//! robot (a player, a zombie, the Listener), a red mist and drops of blood from an animal (and, from a
//! pigeon, a puff of feathers), away from the camera; they stain the ground and the wall behind for a while
//! (see [`super::decals`] and [`super::marks`]), and a pool spreads under who dies: a hit can't go unnoticed.
//!
//! Like the knocks of props, it's seen from the replicated state: when a player's or a creature's
//! [`Health`] drops, it was hurt. The server sends nothing more.

use super::camera::PlayerCamera;
use super::decals::{Decal, DecalMesh};
use super::effects::Effects;
use super::marks::Marks;
use super::render::{Lighting, RetroMaterial, RetroWorld};
use super::textures::{Texture, TextureLibrary};
use crate::AppState;
use crate::audio::{PlaySound, SoundEffect, distance_volume};
use bevy::math::ops;
use bevy::prelude::*;
use core::f32::consts::TAU;
use sukid_shared::arena::Arena;
use sukid_shared::city::rng::Rng;
use sukid_shared::npc::{Npc, NpcKind};
use sukid_shared::player::{self, GRAVITY};
use sukid_shared::protocol::{Health, PlayerId, Stance};

/// How many drops a wound sheds per health point lost, and at least and at most.
const DROPS_PER_POINT: f32 = 0.4;
const DROPS: (usize, usize) = (9, 26);
/// How many feathers fly off a hurt pigeon.
const FEATHERS: usize = 8;
/// How fast drops spurt, in meters per second.
const SPURT_SPEED: (f32, f32) = (1.2, 5.0);
/// How thick a drop is, in meters, and how much longer it is for each meter per second it flies at.
const DROP_SIZE: (f32, f32) = (0.008, 0.022);
const DROP_STRETCH: f32 = 0.7;
/// Feathers flutter down: they lose their speed this fast, per second, and fall this slowly.
const FEATHER_DRAG: f32 = 3.0;
const FEATHER_FALL: f32 = 0.5;
const FEATHER_LIFETIME: f32 = 3.0;
/// How many drops of a wound leave a stain where they land.
const STAINING_DROPS: usize = 4;
/// How big a stain is, in meters, and how long it stays, in seconds.
const STAIN_SIZE: (f32, f32) = (0.12, 0.5);
const STAIN_LIFETIME: f32 = 40.0;
/// The same for the pool under who dies, compared to its height, and how long it takes to spread.
const POOL_SIZE: (f32, f32) = (0.6, 0.85);
const POOL_LIFETIME: f32 = 60.0;
const POOL_SPREADS: f32 = 7.0;

/// What the blood's textures are multiplied by, for it to stay red in a dark place's inks.
pub(super) const RED: Color = Color::linear_rgb(2.2, 1.0, 1.0);
/// The same for them to be a robot's oil.
pub(super) const OIL: Color = Color::linear_rgb(0.1, 0.4, 0.45);

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<WoundAssets>();
    app.add_systems(
        Update,
        (bleed, remember, fly)
            .chain()
            .run_if(in_state(AppState::InGame)),
    );
}

#[derive(Resource)]
struct WoundAssets {
    drop: Handle<Mesh>,
    feather: Handle<Mesh>,
    plumage: Handle<RetroMaterial>,
    /// Blood, and a robot's oil: their drops, and their stains.
    blood: (Handle<RetroMaterial>, Handle<RetroMaterial>),
    oil: (Handle<RetroMaterial>, Handle<RetroMaterial>),
}

impl FromWorld for WoundAssets {
    fn from_world(world: &mut World) -> Self {
        let textures = world.resource::<TextureLibrary>();
        let (feathers, splash) = (
            textures.get(Texture::Feathers),
            textures.get(Texture::Blood),
        );
        let retro = world.resource::<RetroWorld>();
        // Wet: they shine.
        let drops = |color| {
            retro
                .material(color, Lighting::Moving)
                .with_finish_of(Some(Texture::Marble))
        };
        let (blood, oil) = (
            drops(Color::linear_rgb(0.3, 0.006, 0.006)),
            drops(Color::linear_rgb(0.02, 0.018, 0.02)),
        );
        let plumage = retro
            .material(Color::srgb(0.75, 0.75, 0.78), Lighting::Moving)
            .with_texture(Some(feathers));
        let pool = |color| {
            retro
                .material(color, Lighting::Moving)
                .with_texture(Some(splash.clone()))
                .with_alpha_mode(AlphaMode::Mask(0.5))
        };
        let pools = (pool(RED), pool(OIL));
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        let drop = meshes.add(Sphere::new(0.5).mesh().uv(6, 4));
        let feather = meshes.add(Cuboid::new(0.05, 0.004, 0.022));
        let mut materials = world.resource_mut::<Assets<RetroMaterial>>();
        Self {
            drop,
            feather,
            plumage: materials.add(plumage),
            blood: (materials.add(blood), materials.add(pools.0)),
            oil: (materials.add(oil), materials.add(pools.1)),
        }
    }
}

/// The health last seen of a player or a creature.
#[derive(Component)]
struct ShownHealth(f32);

/// A drop of blood or oil, or a feather, flying.
#[derive(Component, Debug)]
struct Droplet {
    velocity: Vec3,
    spin: Vec3,
    feather: bool,
    /// What it stains the ground with where it lands, if it does.
    stain: Option<Handle<RetroMaterial>>,
    /// How thick it is, in meters.
    size: f32,
    age: f32,
}

/// Remembers the health of whoever has just come into view: what happened before isn't shown.
fn remember(
    bodies: Query<(Entity, &Health), (Without<ShownHealth>, Or<(With<PlayerId>, With<Npc>)>)>,
    mut commands: Commands,
) {
    for (entity, health) in &bodies {
        commands
            .entity(entity)
            .insert(ShownHealth(health.current()));
    }
}

/// Starts a spurt of blood or oil from each body whose health dropped.
fn bleed(
    camera: Option<Single<&Transform, With<PlayerCamera>>>,
    mut bodies: Query<
        (
            &Health,
            &Transform,
            Option<&Npc>,
            Option<&Stance>,
            &mut ShownHealth,
        ),
        Changed<Health>,
    >,
    assets: Res<WoundAssets>,
    (decals, arena): (Res<DecalMesh>, Res<Arena>),
    mut effects: Effects,
    mut marks: Marks,
    mut rng: Local<Option<Rng>>,
    mut commands: Commands,
) {
    let rng = rng.get_or_insert_with(|| Rng::new(0x5eed));
    for (health, transform, npc, stance, mut shown) in &mut bodies {
        let lost = shown.0 - health.current();
        shown.0 = health.current();
        if lost <= 0.0 {
            continue;
        }
        let height = match (npc, stance) {
            (Some(npc), _) => npc.kind.definition().body.height,
            (None, Some(stance)) => player::body_height(*stance),
            (None, None) => player::HEIGHT,
        };
        let wound = transform.translation + Vec3::Y * height * 0.65;
        // Away from the camera: most blows come from the one looking.
        let away = camera.as_ref().map_or(Vec3::X, |camera| {
            (wound - camera.translation)
                .with_y(0.0)
                .normalize_or(Vec3::X)
        });
        let volume = camera
            .as_ref()
            .map_or(1.0, |camera| distance_volume(camera.translation, wound));
        let animal = npc.is_some_and(|npc| matches!(npc.kind, NpcKind::Pigeon | NpcKind::Cat));
        let sound = if animal {
            SoundEffect::Hit
        } else {
            SoundEffect::HitRobot
        };
        commands.trigger(
            PlaySound::new(sound)
                .with_volume(volume)
                .with_speed(rng.range(0.9, 1.1))
                .at(wound),
        );
        let (drop, stain) = if animal {
            effects.blood(wound, away);
            &assets.blood
        } else {
            effects.sparks(wound, 6);
            &assets.oil
        };
        if npc.is_some() {
            let thrown = away + Vec3::Y * rng.range(-0.35, 0.1);
            marks.splash(wound, thrown, !animal, &mut commands);
        }
        if health.current() <= 0.0 {
            let at = transform.translation + away * 0.35;
            let size = height * rng.range(POOL_SIZE.0, POOL_SIZE.1);
            let pool = Decal::new(size, POOL_LIFETIME).spreading(POOL_SPREADS);
            commands.spawn(decals.decal(&arena, stain.clone(), at, rng.range(0.0, TAU), pool));
        }
        let drops = ((lost * DROPS_PER_POINT) as usize).clamp(DROPS.0, DROPS.1);
        let feathers = if npc.is_some_and(|npc| npc.kind == NpcKind::Pigeon) {
            FEATHERS
        } else {
            0
        };
        for index in 0..drops + feathers {
            let feather = index >= drops;
            let spread = Vec3::new(
                rng.range(-0.6, 0.6),
                rng.range(0.2, 1.0),
                rng.range(-0.6, 0.6),
            );
            let speed = rng.range(SPURT_SPEED.0, SPURT_SPEED.1);
            let velocity = (away + spread).normalize_or(Vec3::Y) * speed;
            let spin = Vec3::new(
                rng.range(-9.0, 9.0),
                rng.range(-9.0, 9.0),
                rng.range(-9.0, 9.0),
            );
            let turn = Quat::from_rotation_y(rng.range(0.0, TAU));
            let (mesh, material) = if feather {
                (assets.feather.clone(), assets.plumage.clone())
            } else {
                (assets.drop.clone(), drop.clone())
            };
            commands.spawn((
                Name::new("Droplet"),
                Droplet {
                    velocity,
                    spin,
                    feather,
                    stain: (!feather && index < STAINING_DROPS).then(|| stain.clone()),
                    size: rng.range(DROP_SIZE.0, DROP_SIZE.1),
                    age: 0.0,
                },
                Mesh3d(mesh),
                MeshMaterial3d(material),
                Transform::from_translation(wound)
                    .with_rotation(turn)
                    .with_scale(Vec3::splat(if feather { 1.0 } else { 0.0 })),
                DespawnOnExit(AppState::InGame),
            ));
        }
    }
}

/// Moves the drops and feathers; drops stain the ground where they land.
fn fly(
    time: Res<Time>,
    mut droplets: Query<(Entity, &mut Droplet, &mut Transform)>,
    decals: Res<DecalMesh>,
    arena: Res<Arena>,
    mut rng: Local<Option<Rng>>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    let rng = rng.get_or_insert_with(|| Rng::new(0x57a1));
    for (entity, mut droplet, mut transform) in &mut droplets {
        droplet.age += dt;
        let ground = arena.ground(transform.translation + Vec3::Y * 0.05);
        if let Some(landed) = step(&mut droplet, &mut transform, ground, dt) {
            commands.entity(entity).despawn();
            if let Some(stain) = droplet.stain.take().filter(|_| landed) {
                let size = rng.range(STAIN_SIZE.0, STAIN_SIZE.1);
                let yaw = rng.range(0.0, TAU);
                commands.spawn(decals.decal(
                    &arena,
                    stain,
                    transform.translation,
                    yaw,
                    Decal::new(size, STAIN_LIFETIME),
                ));
            }
        }
    }
}

/// A frame of a drop's or a feather's flight, over ground at `ground`. Returns whether it's over:
/// `Some(true)` if it landed, `Some(false)` if it vanished in the air.
fn step(droplet: &mut Droplet, transform: &mut Transform, ground: f32, dt: f32) -> Option<bool> {
    if droplet.feather {
        // A feather loses its speed at once, then sways down.
        droplet.velocity *= ops::exp(-FEATHER_DRAG * dt);
        let sway = Vec3::new(
            ops::sin(droplet.age * 5.0),
            0.0,
            ops::cos(droplet.age * 4.0),
        ) * 0.3;
        transform.translation += (droplet.velocity + sway + Vec3::NEG_Y * FEATHER_FALL) * dt;
        let spin = droplet.spin * dt;
        transform.rotate(Quat::from_euler(EulerRot::XYZ, spin.x, spin.y, spin.z));
    } else {
        droplet.velocity.y -= GRAVITY * dt;
        transform.translation += droplet.velocity * dt;
        // Drawn out along its flight.
        let speed = droplet.velocity.length();
        let along = droplet.velocity.normalize_or(Vec3::Y);
        transform.rotation = Quat::from_rotation_arc(Vec3::Y, along);
        transform.scale = Vec3::new(1.0, 1.0 + speed * DROP_STRETCH, 1.0) * droplet.size;
    }
    if transform.translation.y <= ground {
        transform.translation.y = ground;
        return Some(true);
    }
    (droplet.feather && droplet.age > FEATHER_LIFETIME).then_some(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn droplet(feather: bool) -> Droplet {
        Droplet {
            velocity: Vec3::new(2.0, 2.0, 0.0),
            spin: Vec3::ZERO,
            feather,
            stain: None,
            size: 0.01,
            age: 0.0,
        }
    }

    /// Frames of a flight until it's over: where it ended, and how.
    fn flight(mut droplet: Droplet) -> (Vec3, bool, f32) {
        let mut transform = Transform::from_xyz(0.0, 1.2, 0.0);
        for frame in 0..600 {
            let dt = 1.0 / 60.0;
            droplet.age += dt;
            if let Some(landed) = step(&mut droplet, &mut transform, 0.0, dt) {
                return (transform.translation, landed, frame as f32 * dt);
            }
        }
        panic!("still flying: {droplet:?}");
    }

    #[test]
    fn drops_fall_fast_and_feathers_flutter() {
        let (at, landed, time) = flight(droplet(false));
        assert!(landed && at.y == 0.0 && at.x > 0.5, "{at}");
        assert!(time < 1.0, "{time} s");
        let (_, _, feather_time) = flight(droplet(true));
        assert!(feather_time > 1.5, "{feather_time} s");
    }
}
