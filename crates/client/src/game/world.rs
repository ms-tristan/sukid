//! The world around the city: the sky, a gradient dome with a slow layer of clouds. The sun is a
//! corona (see [`super::coronas`]); its light is in the materials (see [`super::render`]). The city
//! itself is drawn by [`super::city`].

use super::atmosphere::Atmosphere;
use super::textures::{Texture, TextureLibrary};
use crate::AppState;
use bevy::light::NotShadowCaster;
use bevy::math::Affine2;
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use bevy::render::render_resource::Face;

/// Radius of the sky dome, in meters: beyond the far scenery.
const SKY_RADIUS: f32 = 2500.0;
/// The clouds are a little inside the sky.
const CLOUD_RADIUS: f32 = 2400.0;
/// How many times the cloud texture goes around the sky, and from the top down to the horizon.
const CLOUD_REPEAT: Vec2 = Vec2::new(6.0, 3.0);
/// How fast the clouds drift, in turns of the texture per second.
const CLOUD_DRIFT: f32 = 0.0015;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(OnEnter(AppState::InGame), spawn_sky);
    app.add_systems(
        Update,
        (
            drift_clouds,
            paint_sky.run_if(resource_changed::<Atmosphere>),
        )
            .run_if(in_state(AppState::InGame)),
    );
}

/// The cloud layer.
#[derive(Component)]
struct Clouds;

/// The gradient of the sky.
#[derive(Component)]
struct SkyDome;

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
    paint(&mut mesh, radius, color);
    mesh
}

/// Gives every vertex of a dome of `radius` the color of its height.
fn paint(mesh: &mut Mesh, radius: f32, color: impl Fn(f32) -> [f32; 4]) {
    if let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    {
        let colours: Vec<[f32; 4]> = positions.iter().map(|p| color(p[1] / radius)).collect();
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colours);
    }
}

/// How opaque the clouds are at height `h`: thickest a little above the horizon and gone at the
/// zenith and below the horizon, unless `cover` fills the whole sky.
fn cloud_cover(cover: f32, h: f32) -> [f32; 4] {
    let rise = (h / 0.08).clamp(0.0, 1.0);
    let fade = 1.0 - (1.0 - cover) * ((h - 0.25) / 0.5).clamp(0.0, 1.0);
    [1.0, 1.0, 1.0, rise * fade * (0.85 + 0.1 * cover)]
}

/// Colors the sky and the clouds for the atmosphere of the moment.
fn paint_sky(
    atmosphere: Res<Atmosphere>,
    sky: Query<&Mesh3d, With<SkyDome>>,
    clouds: Query<(&Mesh3d, &MeshMaterial3d<StandardMaterial>), With<Clouds>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for mesh in &sky {
        if let Some(mut mesh) = meshes.get_mut(&mesh.0) {
            paint(&mut mesh, SKY_RADIUS, |h| {
                sky_color(&atmosphere, h).to_f32_array()
            });
        }
    }
    for (mesh, material) in &clouds {
        if let Some(mut mesh) = meshes.get_mut(&mesh.0) {
            paint(&mut mesh, CLOUD_RADIUS, |h| {
                cloud_cover(atmosphere.cloud_cover, h)
            });
        }
        if let Some(mut material) = materials.get_mut(&material.0) {
            material.base_color = atmosphere.cloud_tint;
        }
    }
}

fn spawn_sky(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    textures: Res<TextureLibrary>,
    atmosphere: Res<Atmosphere>,
) {
    commands.spawn((
        Name::new("Sky"),
        SkyDome,
        NotShadowCaster,
        DespawnOnExit(AppState::InGame),
        Mesh3d(meshes.add(dome(SKY_RADIUS, |h| {
            sky_color(&atmosphere, h).to_f32_array()
        }))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::WHITE,
            unlit: true,
            cull_mode: Some(Face::Front),
            fog_enabled: false,
            ..default()
        })),
    ));
    commands.spawn((
        Name::new("Clouds"),
        Clouds,
        NotShadowCaster,
        DespawnOnExit(AppState::InGame),
        Mesh3d(meshes.add(dome(CLOUD_RADIUS, |h| {
            cloud_cover(atmosphere.cloud_cover, h)
        }))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: atmosphere.cloud_tint,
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
        let now = Atmosphere::default();
        assert_eq!(sky_color(&now, 0.0), LinearRgba::from(now.sky_horizon));
        assert_eq!(sky_color(&now, -0.5), LinearRgba::from(now.sky_horizon));
        assert_eq!(sky_color(&now, 1.0), LinearRgba::from(now.sky_zenith));
    }
}
