//! The world around the city: the sky, a gradient dome with a slow layer of clouds. The sun is a
//! corona (see [`super::coronas`]); its light is in the materials (see [`super::render`]). The city
//! itself is drawn by [`super::city`].

use super::atmosphere::Atmosphere;
use super::textures::{Texture, TextureLibrary};
use crate::AppState;
use bevy::math::Affine2;
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use bevy::render::render_resource::Face;
use sukid_shared::map::{Climate, Map};

/// Radius of the sky dome, in meters: beyond the far scenery.
const SKY_RADIUS: f32 = 2500.0;
/// The clouds are a little inside the sky.
const CLOUD_RADIUS: f32 = 2400.0;
/// How many times the cloud texture goes around the sky, and from the top down to the horizon.
const CLOUD_REPEAT: Vec2 = Vec2::new(6.0, 3.0);
/// How fast the clouds drift, in turns of the texture per second.
const CLOUD_DRIFT: f32 = 0.0015;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (
            // Every frame: the map came while connecting, before the game started.
            spawn_sky.run_if(resource_exists::<Map>),
            drift_clouds,
        )
            .chain()
            .run_if(in_state(AppState::InGame)),
    );
}

/// The cloud layer.
#[derive(Component)]
struct Clouds;

/// The sky's dome and its clouds, for the climate they show.
#[derive(Component)]
struct Sky(Climate);

/// The color of the sky at height `h` on a unit sphere (0 at the horizon, 1 at the zenith).
fn sky_color(atmosphere: &Atmosphere, h: f32) -> LinearRgba {
    let zenith = LinearRgba::from(atmosphere.sky_zenith);
    let middle = LinearRgba::from(atmosphere.sky_middle);
    let horizon = LinearRgba::from(atmosphere.sky_horizon);
    let h = h.max(0.0);
    if h < 0.15 {
        horizon.mix(&middle, h / 0.15)
    } else {
        middle.mix(&zenith, ((h - 0.15) / 0.55).min(1.0))
    }
}

/// A sphere seen from inside, with a color per vertex computed from its height.
fn dome(radius: f32, color: impl Fn(f32) -> [f32; 4]) -> Mesh {
    // Few faces: the gradient is interpolated between vertices, as it was.
    let mut mesh = Sphere::new(radius).mesh().uv(24, 16);
    if let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    {
        let colours: Vec<[f32; 4]> = positions.iter().map(|p| color(p[1] / radius)).collect();
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colours);
    }
    mesh
}

/// Spawns the sky of the map's climate, again when it changes.
fn spawn_sky(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    textures: Res<TextureLibrary>,
    map: Res<Map>,
    skies: Query<(Entity, &Sky)>,
) {
    if skies.iter().any(|(_, sky)| sky.0 == map.climate) {
        return;
    }
    for (sky, _) in &skies {
        commands.entity(sky).despawn();
    }
    let atmosphere = Atmosphere::of(map.climate);
    commands.spawn((
        Name::new("Sky"),
        Sky(map.climate),
        DespawnOnExit(AppState::InGame),
        Mesh3d(meshes.add(dome(SKY_RADIUS, |h| {
            sky_color(atmosphere, h).to_f32_array()
        }))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::WHITE,
            unlit: true,
            cull_mode: Some(Face::Front),
            fog_enabled: false,
            ..default()
        })),
    ));
    // Thickest a little above the horizon; gone at the zenith and below the horizon.
    let cover = atmosphere.clouds;
    let cloud_cover = |h: f32| {
        let rise = (h / 0.08).clamp(0.0, 1.0);
        let fade = 1.0 - ((h - 0.25) / 0.5).clamp(0.0, 1.0);
        [1.0, 1.0, 1.0, rise * fade * cover]
    };
    commands.spawn((
        Name::new("Clouds"),
        Clouds,
        Sky(map.climate),
        DespawnOnExit(AppState::InGame),
        Mesh3d(meshes.add(dome(CLOUD_RADIUS, cloud_cover))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: atmosphere.cloud_color,
            base_color_texture: Some(textures.get(Texture::Clouds)),
            uv_transform: Affine2::from_scale(CLOUD_REPEAT),
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            cull_mode: Some(Face::Front),
            fog_enabled: false,
            ..default()
        })),
    ));
}

fn drift_clouds(
    time: Res<Time>,
    clouds: Query<&MeshMaterial3d<StandardMaterial>, With<Clouds>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for material in &clouds {
        if let Some(mut material) = materials.get_mut(material) {
            let offset = Vec2::new(time.elapsed_secs() * CLOUD_DRIFT, 0.0);
            material.uv_transform =
                Affine2::from_scale_angle_translation(CLOUD_REPEAT, 0.0, offset * CLOUD_REPEAT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sky_goes_from_the_horizon_to_the_zenith() {
        let a = Atmosphere::of(Climate::Afternoon);
        assert_eq!(sky_color(a, 0.0), LinearRgba::from(a.sky_horizon));
        assert_eq!(sky_color(a, -0.5), LinearRgba::from(a.sky_horizon));
        assert_eq!(sky_color(a, 1.0), LinearRgba::from(a.sky_zenith));
    }
}
