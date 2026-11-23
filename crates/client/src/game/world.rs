//! The arena's visuals. Its rules (size, boundaries) live in [`sukid_shared::arena`].

use crate::AppState;
use crate::settings::Settings;
use bevy::prelude::*;
use core::f32::consts::FRAC_PI_2;
use sukid_shared::arena::HALF_EXTENT;

const FLOOR_COLOR: Color = Color::srgb(0.32, 0.36, 0.42);
const GRID_COLOR: Color = Color::srgba(1.0, 1.0, 1.0, 0.12);
const WALL_COLOR: Color = Color::srgb(0.85, 0.55, 0.25);
const WALL_HEIGHT: f32 = 0.6;
const WALL_THICKNESS: f32 = 0.4;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(OnEnter(AppState::InGame), spawn_arena);
    app.add_systems(
        Update,
        (draw_grid, apply_shadow_setting).run_if(in_state(AppState::InGame)),
    );
}

fn apply_shadow_setting(settings: Res<Settings>, mut lights: Query<&mut DirectionalLight>) {
    for mut light in &mut lights {
        if light.shadow_maps_enabled != settings.video.shadows {
            light.shadow_maps_enabled = settings.video.shadows;
        }
    }
}

fn spawn_arena(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let size = 2.0 * HALF_EXTENT;
    commands.spawn((
        Name::new("Floor"),
        DespawnOnExit(AppState::InGame),
        Mesh3d(meshes.add(Plane3d::default().mesh().size(size, size))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: FLOOR_COLOR,
            perceptual_roughness: 0.9,
            ..default()
        })),
    ));

    // Low walls show where the server stops players.
    let wall_material = materials.add(WALL_COLOR);
    let offset = HALF_EXTENT + WALL_THICKNESS / 2.0;
    let walls = [
        (
            Vec3::new(0.0, 0.0, -offset),
            Vec2::new(size + 2.0 * WALL_THICKNESS, WALL_THICKNESS),
        ),
        (
            Vec3::new(0.0, 0.0, offset),
            Vec2::new(size + 2.0 * WALL_THICKNESS, WALL_THICKNESS),
        ),
        (
            Vec3::new(-offset, 0.0, 0.0),
            Vec2::new(WALL_THICKNESS, size),
        ),
        (Vec3::new(offset, 0.0, 0.0), Vec2::new(WALL_THICKNESS, size)),
    ];
    for (center, footprint) in walls {
        commands.spawn((
            Name::new("Wall"),
            DespawnOnExit(AppState::InGame),
            Mesh3d(meshes.add(Cuboid::new(footprint.x, WALL_HEIGHT, footprint.y))),
            MeshMaterial3d(wall_material.clone()),
            Transform::from_translation(center + Vec3::Y * WALL_HEIGHT / 2.0),
        ));
    }

    commands.spawn((
        Name::new("Sun"),
        DespawnOnExit(AppState::InGame),
        DirectionalLight {
            illuminance: 8_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(10.0, 20.0, 8.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

/// A grid on the floor, so that movement is easy to perceive.
fn draw_grid(mut gizmos: Gizmos) {
    let cells = (2.0 * HALF_EXTENT) as u32;
    gizmos.grid(
        Isometry3d::new(Vec3::Y * 0.01, Quat::from_rotation_x(FRAC_PI_2)),
        UVec2::splat(cells),
        Vec2::ONE,
        GRID_COLOR,
    );
}
