//! Rain: streaks falling in a box around the camera, as many as it rains hard. They're light
//! sources (`Lighting::Fullbright`), faint and see-through, so they glow a little in the dark too.

use super::atmosphere::SkyClock;
use super::camera::OrbitCamera;
use super::render::{Lighting, RetroWorld};
use crate::AppState;
use bevy::prelude::*;

/// How many streaks there are when it rains hardest.
const DROPS: usize = 1000;
/// Half the width of the box of rain around the camera, and its height, in meters.
const BOX: f32 = 12.0;
const HEIGHT: f32 = 14.0;
/// How fast the rain falls and how much the wind pushes it sideways, in meters per second.
const FALL: Vec3 = Vec3::new(2.0, -22.0, 0.8);

pub(super) fn plugin(app: &mut App) {
    app.add_systems(OnEnter(AppState::InGame), spawn_rain);
    app.add_systems(Update, fall.run_if(in_state(AppState::InGame)));
}

/// A streak, where it is compared to the camera.
#[derive(Component)]
struct Drop(Vec3);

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
}

fn fall(
    time: Res<Time>,
    clock: Res<SkyClock>,
    camera: Single<&Transform, (With<OrbitCamera>, Without<Drop>)>,
    mut drops: Query<(&mut Drop, &mut Transform, &mut Visibility)>,
) {
    let falling = (DROPS as f32 * clock.rain).ceil() as usize;
    for (i, (mut drop, mut transform, mut visibility)) in drops.iter_mut().enumerate() {
        let shown = if i < falling {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        visibility.set_if_neq(shown);
        if i >= falling {
            continue;
        }
        drop.0 += FALL * time.delta_secs();
        drop.0.x = (drop.0.x + BOX).rem_euclid(2.0 * BOX) - BOX;
        drop.0.z = (drop.0.z + BOX).rem_euclid(2.0 * BOX) - BOX;
        drop.0.y = drop.0.y.rem_euclid(HEIGHT);
        // The box is centered on the camera, and its bottom is under the ground.
        transform.translation = camera.translation + drop.0 - Vec3::Y * 3.0;
    }
}
