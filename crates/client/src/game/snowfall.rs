//! Falling snow, as the consoles of the time drew weather: a few cylinders of flakes around the
//! camera, seen from inside, their texture sliding down at different speeds. The farther ones are
//! bigger, slower and fainter in the haze; walls hide them, so snow shows through windows but not
//! indoors. The nearer ones, which could be inside a room or a tunnel, are put away under a roof.

use super::PresentationSystems;
use super::atmosphere::Atmosphere;
use super::camera::Viewer;
use super::render::Air;
use super::render::{Lighting, RetroMaterial, RetroWorld};
use super::textures::{Texture, TextureLibrary};
use crate::AppState;
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use core::f32::consts::TAU;
use sukid_shared::arena::Arena;
use sukid_shared::map::Map;

/// Each layer: its radius and height (meters), how many times the flakes go round it, how fast
/// they fall and drift (texture lengths per second), and how bright they are.
const LAYERS: [(f32, f32, f32, Vec2, f32); 3] = [
    (5.0, 9.0, 26.0, Vec2::new(0.05, -0.8), 0.46),
    (12.0, 18.0, 30.0, Vec2::new(-0.03, -0.42), 0.34),
    (28.0, 36.0, 36.0, Vec2::new(0.02, -0.2), 0.24),
];
/// The layers' cylinders stand this far below the camera.
const BELOW: f32 = 0.35;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        // Every frame, not when the map changes: a client loads the map while it connects,
        // before the game starts, and would miss that change.
        spawn_snow
            .run_if(resource_exists::<Map>)
            .run_if(in_state(AppState::InGame)),
    );
    app.add_systems(PostUpdate, follow_camera.after(PresentationSystems::Camera));
}

/// A layer of falling snow, and which one.
#[derive(Component)]
struct Snow(usize);

fn spawn_snow(
    map: Res<Map>,
    air: Res<Air>,
    layers: Query<Entity, With<Snow>>,
    world: Res<RetroWorld>,
    textures: Res<TextureLibrary>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<RetroMaterial>>,
    mut commands: Commands,
) {
    // Not in clear air: an editor's.
    let falls = Atmosphere::of(map.climate).snow && *air == Air::Hazy;
    if falls == !layers.is_empty() {
        return;
    }
    for layer in &layers {
        commands.entity(layer).despawn();
    }
    if !falls {
        return;
    }
    let flakes = textures.get(Texture::Snowflakes);
    for (index, &(radius, height, repeat, fall, brightness)) in LAYERS.iter().enumerate() {
        let material = world
            .material(
                Color::linear_rgb(brightness, brightness, brightness * 1.08),
                Lighting::Fullbright,
            )
            .with_texture(Some(flakes.clone()))
            .with_alpha_mode(AlphaMode::Blend)
            .with_scroll(fall);
        commands.spawn((
            Name::new("Snow"),
            Snow(index),
            DespawnOnExit(AppState::InGame),
            Mesh3d(meshes.add(inner_cylinder(radius, height, repeat))),
            MeshMaterial3d(materials.add(material)),
            Transform::default(),
            Visibility::default(),
        ));
    }
}

/// A cylinder seen from inside, with texture coordinates: `repeat` times round, and as many
/// lengths of the texture up its height as its circumference gives.
fn inner_cylinder(radius: f32, height: f32, repeat: f32) -> Mesh {
    const SIDES: u32 = 24;
    let up = height / (TAU * radius / repeat);
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uvs = Vec::new();
    for i in 0..=SIDES {
        let angle = i as f32 / SIDES as f32 * TAU;
        let (sin, cos) = angle.sin_cos();
        for (y, v) in [(0.0, up), (height, 0.0)] {
            positions.push([cos * radius, y, sin * radius]);
            normals.push([-cos, 0.0, -sin]);
            uvs.push([i as f32 / SIDES as f32 * repeat, v]);
        }
    }
    let mut indices = Vec::new();
    for i in 0..SIDES {
        let (a, b, c, d) = (2 * i, 2 * i + 1, 2 * i + 2, 2 * i + 3);
        // Wound to face the axis: seen from inside.
        indices.extend([a, c, b, c, d, b]);
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
}

/// The snow goes where the camera goes; the nearest layer stays outdoors.
fn follow_camera(
    camera: Option<Single<&Transform, (With<Viewer>, Without<Snow>)>>,
    arena: Option<Res<Arena>>,
    mut layers: Query<(&Snow, &mut Transform, &mut Visibility)>,
) {
    let (Some(camera), Some(arena)) = (camera, arena) else {
        return;
    };
    let eye = camera.translation;
    let outdoors = arena.is_open_sky(eye);
    for (snow, mut transform, mut visibility) in &mut layers {
        let (_, height, ..) = LAYERS[snow.0];
        transform.translation = eye - Vec3::Y * (BELOW + height * 0.25);
        // Under a roof, only the farthest layer, which walls hide but where they open.
        let shown = if snow.0 < 2 && !outdoors {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        visibility.set_if_neq(shown);
    }
}
