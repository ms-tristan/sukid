//! Wounds: whoever is hurt bleeds, and the blow is heard. Drops of blood (and, from a pigeon, a
//! puff of feathers) spurt from the body, away from the camera, and stain the ground for a while:
//! a hit can't go unnoticed.
//!
//! Like the knocks of props, it's seen from the replicated state: when a player's or a creature's
//! [`Health`] drops, it was hurt. The server sends nothing more.

use super::camera::OrbitCamera;
use super::render::{Lighting, RetroMaterial, RetroWorld};
use super::textures::{Texture, TextureLibrary};
use crate::AppState;
use crate::audio::{PlaySound, SoundEffect, distance_volume};
use bevy::math::ops;
use bevy::prelude::*;
use core::f32::consts::TAU;
use sukid_shared::arena;
use sukid_shared::city::rng::Rng;
use sukid_shared::npc::{Npc, NpcKind};
use sukid_shared::player::{self, GRAVITY};
use sukid_shared::protocol::{Health, PlayerId, Stance};

/// How many drops a wound sheds per health point lost, and at least and at most.
const DROPS_PER_POINT: f32 = 0.4;
const DROPS: (usize, usize) = (5, 16);
/// How many feathers fly off a hurt pigeon.
const FEATHERS: usize = 8;
/// How fast drops spurt, in meters per second.
const SPURT_SPEED: (f32, f32) = (1.5, 3.5);
/// Feathers flutter down: they lose their speed this fast, per second, and fall this slowly.
const FEATHER_DRAG: f32 = 3.0;
const FEATHER_FALL: f32 = 0.5;
const FEATHER_LIFETIME: f32 = 3.0;
/// How many drops of a wound leave a stain where they land.
const STAINING_DROPS: usize = 2;
/// How big a stain is, in meters, how long it stays, in seconds, and how long it takes to go.
const STAIN_SIZE: (f32, f32) = (0.2, 0.45);
const STAIN_LIFETIME: f32 = 25.0;
const STAIN_FADE: f32 = 3.0;
/// At most this many stains: the oldest go first.
const MAX_STAINS: usize = 48;
/// Stains are drawn this far above the ground, below blob shadows, against z-fighting.
const STAIN_LIFT: f32 = 0.02;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<WoundAssets>();
    app.add_systems(
        Update,
        (bleed, fly, dry).chain().run_if(in_state(AppState::InGame)),
    );
}

#[derive(Resource)]
struct WoundAssets {
    drop: Handle<Mesh>,
    feather: Handle<Mesh>,
    stain: Handle<Mesh>,
    blood: Handle<RetroMaterial>,
    plumage: Handle<RetroMaterial>,
    pool: Handle<RetroMaterial>,
}

impl FromWorld for WoundAssets {
    fn from_world(world: &mut World) -> Self {
        let textures = world.resource::<TextureLibrary>();
        let (feathers, splash) = (
            textures.get(Texture::Feathers),
            textures.get(Texture::Blood),
        );
        let retro = world.resource::<RetroWorld>();
        let blood = retro.material(Color::srgb(0.45, 0.02, 0.02), Lighting::Dynamic);
        let plumage = retro
            .material(Color::srgb(0.75, 0.75, 0.78), Lighting::Dynamic)
            .with_texture(Some(feathers));
        let pool = retro
            .material(Color::WHITE, Lighting::Dynamic)
            .with_texture(Some(splash))
            .with_alpha_mode(AlphaMode::Mask(0.5));
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        let drop = meshes.add(Cuboid::from_length(0.035));
        let feather = meshes.add(Cuboid::new(0.05, 0.004, 0.022));
        let stain = meshes.add(Plane3d::new(Vec3::Y, Vec2::splat(0.5)));
        let mut materials = world.resource_mut::<Assets<RetroMaterial>>();
        Self {
            drop,
            feather,
            stain,
            blood: materials.add(blood),
            plumage: materials.add(plumage),
            pool: materials.add(pool),
        }
    }
}

/// The health last seen of a player or a creature.
#[derive(Component)]
struct ShownHealth(f32);

/// A drop of blood or a feather, flying.
#[derive(Component, Debug)]
struct Droplet {
    velocity: Vec3,
    spin: Vec3,
    feather: bool,
    /// Whether it stains the ground where it lands.
    stains: bool,
    age: f32,
}

/// A stain of blood on the ground.
#[derive(Component, Debug)]
struct Stain {
    age: f32,
    size: f32,
}

/// Starts a spurt of blood from each body whose health dropped.
fn bleed(
    camera: Option<Single<&Transform, With<OrbitCamera>>>,
    mut bodies: Query<
        (
            Entity,
            &Health,
            &Transform,
            Option<&Npc>,
            Option<&Stance>,
            Option<&mut ShownHealth>,
        ),
        (Changed<Health>, Or<(With<PlayerId>, With<Npc>)>),
    >,
    assets: Res<WoundAssets>,
    mut rng: Local<Option<Rng>>,
    mut commands: Commands,
) {
    let rng = rng.get_or_insert_with(|| Rng::new(0x5eed));
    for (entity, health, transform, npc, stance, shown) in &mut bodies {
        let Some(mut shown) = shown else {
            // What happened before we could see it isn't shown.
            commands
                .entity(entity)
                .insert(ShownHealth(health.current()));
            continue;
        };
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
        commands.trigger(
            PlaySound::new(SoundEffect::Hit)
                .with_volume(volume)
                .with_speed(rng.range(0.9, 1.1))
                .at(wound),
        );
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
                (assets.drop.clone(), assets.blood.clone())
            };
            commands.spawn((
                Name::new("Droplet"),
                Droplet {
                    velocity,
                    spin,
                    feather,
                    stains: !feather && index < STAINING_DROPS,
                    age: 0.0,
                },
                Mesh3d(mesh),
                MeshMaterial3d(material),
                Transform::from_translation(wound).with_rotation(turn),
                DespawnOnExit(AppState::InGame),
            ));
        }
    }
}

/// Moves the drops and feathers; drops stain the ground where they land.
fn fly(
    time: Res<Time>,
    mut droplets: Query<(Entity, &mut Droplet, &mut Transform)>,
    assets: Res<WoundAssets>,
    mut rng: Local<Option<Rng>>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    let rng = rng.get_or_insert_with(|| Rng::new(0x57a1));
    for (entity, mut droplet, mut transform) in &mut droplets {
        droplet.age += dt;
        let ground = arena::ground(transform.translation + Vec3::Y * 0.05);
        if let Some(landed) = step(&mut droplet, &mut transform, ground, dt) {
            commands.entity(entity).despawn();
            if landed && droplet.stains {
                let size = rng.range(STAIN_SIZE.0, STAIN_SIZE.1);
                let at = transform.translation.with_y(ground + STAIN_LIFT);
                commands.spawn((
                    Name::new("Blood stain"),
                    Stain { age: 0.0, size },
                    Mesh3d(assets.stain.clone()),
                    MeshMaterial3d(assets.pool.clone()),
                    Transform::from_translation(at)
                        .with_rotation(Quat::from_rotation_y(rng.range(0.0, TAU)))
                        .with_scale(Vec3::splat(size)),
                    DespawnOnExit(AppState::InGame),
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
    } else {
        droplet.velocity.y -= GRAVITY * dt;
        transform.translation += droplet.velocity * dt;
    }
    let spin = droplet.spin * dt;
    transform.rotate(Quat::from_euler(EulerRot::XYZ, spin.x, spin.y, spin.z));
    if transform.translation.y <= ground {
        transform.translation.y = ground;
        return Some(true);
    }
    (droplet.feather && droplet.age > FEATHER_LIFETIME).then_some(false)
}

/// Stains dry up after a while, shrinking away, and the oldest go when there are too many.
fn dry(
    time: Res<Time>,
    mut stains: Query<(Entity, &mut Stain, &mut Transform)>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    let mut by_age: Vec<(Entity, f32)> = Vec::new();
    for (entity, mut stain, mut transform) in &mut stains {
        stain.age += dt;
        let left = STAIN_LIFETIME - stain.age;
        if left <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        let size = stain.size * (left / STAIN_FADE).min(1.0);
        transform.scale = Vec3::splat(size);
        by_age.push((entity, stain.age));
    }
    if by_age.len() > MAX_STAINS {
        by_age.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (entity, _) in &by_age[..by_age.len() - MAX_STAINS] {
            commands.entity(*entity).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn droplet(feather: bool) -> Droplet {
        Droplet {
            velocity: Vec3::new(2.0, 2.0, 0.0),
            spin: Vec3::ZERO,
            feather,
            stains: true,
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
