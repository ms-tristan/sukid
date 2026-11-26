//! The world around the city: the painted sky and the late-afternoon sun.
//! The city itself is drawn by [`super::city`].

use super::render::SUN_ILLUMINANCE;
use crate::AppState;
use crate::settings::Settings;
use bevy::light::{CascadeShadowConfigBuilder, NotShadowCaster, NotShadowReceiver};
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use bevy::render::render_resource::Face;

/// Radius of the sky dome, in meters: beyond the far scenery.
const SKY_RADIUS: f32 = 2500.0;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(OnEnter(AppState::InGame), (spawn_sky, spawn_sun));
    app.add_systems(
        Update,
        apply_shadow_setting.run_if(in_state(AppState::InGame)),
    );
}

/// The light of the world.
#[derive(Component)]
struct Sun;

fn apply_shadow_setting(
    settings: Res<Settings>,
    mut suns: Query<&mut DirectionalLight, With<Sun>>,
) {
    for mut light in &mut suns {
        if light.shadow_maps_enabled != settings.video.shadows {
            light.shadow_maps_enabled = settings.video.shadows;
        }
    }
}

/// The late-afternoon sun, low in the west: one facade out of two in the light, long shadows.
fn spawn_sun(mut commands: Commands) {
    commands.spawn((
        Name::new("Sun"),
        Sun,
        DespawnOnExit(AppState::InGame),
        DirectionalLight {
            color: Color::srgb(1.0, 0.78, 0.58),
            illuminance: SUN_ILLUMINANCE,
            shadow_maps_enabled: true,
            ..default()
        },
        // A single cascade, as far as the eye goes: `render::fix_sun_shadow` then pins it on the
        // city, not on the view.
        CascadeShadowConfigBuilder {
            num_cascades: 1,
            maximum_distance: 3000.0,
            ..default()
        }
        .build(),
        Transform::from_xyz(-1.0, 0.42, 0.3).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

/// The painted sky: a gradient dome, from night blue at the zenith to burnt amber at the horizon.
fn spawn_sky(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut mesh = Sphere::new(SKY_RADIUS).mesh().uv(64, 32);
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return;
    };
    let zenith = LinearRgba::from(Color::srgb(0.04, 0.045, 0.09));
    let middle = LinearRgba::from(Color::srgb(0.16, 0.13, 0.20));
    let horizon = LinearRgba::from(Color::srgb(0.55, 0.28, 0.18));
    let colours: Vec<[f32; 4]> = positions
        .iter()
        .map(|p| {
            let h = (p[1] / SKY_RADIUS).max(0.0);
            let c = if h < 0.12 {
                horizon.mix(&middle, h / 0.12)
            } else {
                middle.mix(&zenith, ((h - 0.12) / 0.5).min(1.0))
            };
            c.to_f32_array()
        })
        .collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colours);
    commands.spawn((
        Name::new("Sky"),
        DespawnOnExit(AppState::InGame),
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::WHITE,
            unlit: true,
            cull_mode: Some(Face::Front),
            fog_enabled: false,
            ..default()
        })),
        NotShadowCaster,
        NotShadowReceiver,
    ));
}
