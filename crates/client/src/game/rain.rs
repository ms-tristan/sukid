//! Rain and snow: streaks and flakes falling in a box around the camera, as many as it rains or snows hard. They're light
//! sources (`Lighting::Fullbright`), faint and see-through, so they glow a little in the dark too.
//! None falls under a roof: a room, a tunnel or a shelter stays dry, while the snow still shows
//! through its windows and doors.

use super::atmosphere::SkyClock;
use super::camera::OrbitCamera;
use super::render::{Lighting, RetroWorld};
use crate::AppState;
use bevy::math::ops;
use bevy::prelude::*;
use sukid_shared::arena::Arena;

/// How many streaks there are when it rains hardest.
const DROPS: usize = 1000;
/// Half the width of the box of rain around the camera, and its height, in meters.
const BOX: f32 = 12.0;
const HEIGHT: f32 = 14.0;
/// How many flakes there are when it snows hardest, and how fast they fall and sway.
const FLAKES: usize = 700;
const FLAKE_FALL: Vec3 = Vec3::new(0.5, -2.0, 0.3);
const SWAY: f32 = 0.5;
/// How fast the rain falls and how much the wind pushes it sideways, in meters per second.
const FALL: Vec3 = Vec3::new(2.0, -22.0, 0.8);

pub(super) fn plugin(app: &mut App) {
    app.add_systems(OnEnter(AppState::InGame), spawn_rain);
    app.add_systems(Update, (fall, drift).run_if(in_state(AppState::InGame)));
}

/// A streak, where it is compared to the camera.
#[derive(Component)]
struct Drop(Vec3);

/// A snowflake: where it is compared to the camera, and where it is in its sway.
#[derive(Component)]
struct Flake(Vec3, f32);

fn spawn_rain(
    world: Res<RetroWorld>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<super::render::RetroMaterial>>,
    mut commands: Commands,
) {
    let mesh = meshes.add(Cuboid::new(0.008, 0.5, 0.008));
    let material = materials.add(
        world
            .material(Color::srgba(0.72, 0.78, 0.95, 0.3), Lighting::Fullbright)
            .with_alpha_mode(AlphaMode::Blend),
    );
    // Scattered by a hash, not by chance: the same streaks every time.
    let scatter = |i: usize, salt: f32| (((i as f32 + salt) * 12.9898).sin() * 43_758.547).fract();
    let tilt = Quat::from_rotation_arc(Vec3::Y, -FALL.normalize());
    for i in 0..DROPS {
        let offset = Vec3::new(
            (scatter(i, 1.0).abs() * 2.0 - 1.0) * BOX,
            scatter(i, 2.0).abs() * HEIGHT,
            (scatter(i, 3.0).abs() * 2.0 - 1.0) * BOX,
        );
        commands.spawn((
            Name::new("Raindrop"),
            Drop(offset),
            DespawnOnExit(AppState::InGame),
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_rotation(tilt),
            Visibility::Hidden,
        ));
    }
    let flake = meshes.add(Cuboid::new(0.06, 0.06, 0.06));
    let snow = materials.add(
        world
            .material(Color::srgba(0.95, 0.97, 1.0, 0.85), Lighting::Fullbright)
            .with_alpha_mode(AlphaMode::Blend),
    );
    for i in 0..FLAKES {
        let offset = Vec3::new(
            (scatter(i, 5.0).abs() * 2.0 - 1.0) * BOX,
            scatter(i, 6.0).abs() * HEIGHT,
            (scatter(i, 7.0).abs() * 2.0 - 1.0) * BOX,
        );
        commands.spawn((
            Name::new("Snowflake"),
            Flake(offset, scatter(i, 8.0).abs() * std::f32::consts::TAU),
            DespawnOnExit(AppState::InGame),
            Mesh3d(flake.clone()),
            MeshMaterial3d(snow.clone()),
            Transform::default(),
            Visibility::Hidden,
        ));
    }
}

fn fall(
    time: Res<Time>,
    clock: Res<SkyClock>,
    camera: Single<&Transform, (With<OrbitCamera>, Without<Drop>)>,
    arena: Option<Res<Arena>>,
    mut drops: Query<(&mut Drop, &mut Transform, &mut Visibility)>,
) {
    let falling = (DROPS as f32 * clock.rain).ceil() as usize;
    for (i, (mut drop, mut transform, mut visibility)) in drops.iter_mut().enumerate() {
        if i >= falling {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        drop.0 += FALL * time.delta_secs();
        drop.0.x = (drop.0.x + BOX).rem_euclid(2.0 * BOX) - BOX;
        drop.0.z = (drop.0.z + BOX).rem_euclid(2.0 * BOX) - BOX;
        drop.0.y = drop.0.y.rem_euclid(HEIGHT);
        // The box is centered on the camera, and its bottom is under the ground.
        transform.translation = camera.translation + drop.0 - Vec3::Y * 3.0;
        visibility.set_if_neq(shown_at(arena.as_deref(), transform.translation));
    }
}

fn drift(
    time: Res<Time>,
    clock: Res<SkyClock>,
    camera: Single<&Transform, (With<OrbitCamera>, Without<Flake>)>,
    arena: Option<Res<Arena>>,
    mut flakes: Query<(&mut Flake, &mut Transform, &mut Visibility)>,
) {
    let falling = (FLAKES as f32 * clock.snow).ceil() as usize;
    for (i, (mut flake, mut transform, mut visibility)) in flakes.iter_mut().enumerate() {
        if i >= falling {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        flake.0 += FLAKE_FALL * time.delta_secs();
        flake.0.x = (flake.0.x + BOX).rem_euclid(2.0 * BOX) - BOX;
        flake.0.z = (flake.0.z + BOX).rem_euclid(2.0 * BOX) - BOX;
        flake.0.y = flake.0.y.rem_euclid(HEIGHT);
        // They sway, each on its own beat, instead of falling in straight lines.
        let sway = Vec3::new(
            ops::sin(time.elapsed_secs() * 1.3 + flake.1),
            0.0,
            ops::cos(time.elapsed_secs() * 1.1 + flake.1),
        ) * SWAY;
        transform.translation = camera.translation + flake.0 + sway - Vec3::Y * 3.0;
        visibility.set_if_neq(shown_at(arena.as_deref(), transform.translation));
    }
}

/// Shown where it falls from the open sky, hidden under a roof.
fn shown_at(arena: Option<&Arena>, position: Vec3) -> Visibility {
    if arena.is_none_or(|arena| arena.is_open_sky(position)) {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    }
}
