//! Rain and snow: streaks and flakes falling in a box around the camera, as many as it rains or snows hard. They're light
//! sources (`Lighting::Fullbright`), faint and see-through, so they glow a little in the dark too.
//! Each falls where it is in the world: what leaves the box as the camera moves comes back in on
//! the other side, so walking through the snow doesn't carry it along.
//! None falls under a roof: a room, a tunnel or a shelter stays dry, while the snow still shows
//! through its windows and doors.
//!
//! Each weather is a single mesh whose quads, one per streak or flake, are written again every
//! frame, turned towards the camera. As one entity each, the thousand streaks cost a thousand
//! transforms to propagate, check and sort every frame, and as many draws.

use super::atmosphere::SkyClock;
use super::camera::PlayerCamera;
use super::render::{Lighting, RetroMaterial, RetroWorld};
use crate::AppState;
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::math::ops;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use sukid_shared::arena::Arena;

/// How many streaks there are when it rains hardest.
const DROPS: usize = 1000;
/// How wide and long a streak is, in meters.
const DROP_SIZE: Vec2 = Vec2::new(0.008, 0.5);
/// Half the width of the box of rain around the camera, and its height, in meters.
const BOX: f32 = 12.0;
const HEIGHT: f32 = 14.0;
/// How many flakes there are when it snows hardest, how big they are (in meters), and how fast
/// they fall and sway.
const FLAKES: usize = 700;
const FLAKE_SIZE: f32 = 0.06;
const FLAKE_FALL: Vec3 = Vec3::new(0.5, -2.0, 0.3);
const SWAY: f32 = 0.5;
/// How fast the rain falls and how much the wind pushes it sideways, in meters per second.
const FALL: Vec3 = Vec3::new(2.0, -22.0, 0.8);

pub(super) fn plugin(app: &mut App) {
    app.add_systems(OnEnter(AppState::InGame), spawn_weather);
    app.add_systems(Update, (fall, drift).run_if(in_state(AppState::InGame)));
}

/// The streaks of rain, where each is in the world.
#[derive(Component)]
struct Rain(Vec<Vec3>);

/// The snowflakes: where each is in the world, and where it is in its sway.
#[derive(Component)]
struct Snow(Vec<(Vec3, f32)>);

fn spawn_weather(
    world: Res<RetroWorld>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<RetroMaterial>>,
    mut commands: Commands,
) {
    // Scattered by a hash, not by chance: the same streaks every time.
    let scatter = |i: usize, salt: f32| (((i as f32 + salt) * 12.9898).sin() * 43_758.547).fract();
    let scattered = |i: usize, salt: f32| {
        Vec3::new(
            (scatter(i, salt).abs() * 2.0 - 1.0) * BOX,
            scatter(i, salt + 1.0).abs() * HEIGHT,
            (scatter(i, salt + 2.0).abs() * 2.0 - 1.0) * BOX,
        )
    };
    let rain = world
        .material(Color::srgba(0.72, 0.78, 0.95, 0.3), Lighting::Fullbright)
        .with_alpha_mode(AlphaMode::Blend);
    commands.spawn((
        Name::new("Rain"),
        Rain((0..DROPS).map(|i| scattered(i, 1.0)).collect()),
        Mesh3d(meshes.add(quads(DROPS))),
        MeshMaterial3d(materials.add(rain)),
        weather_bundle(),
    ));
    let snow = world
        .material(Color::srgba(0.95, 0.97, 1.0, 0.85), Lighting::Fullbright)
        .with_alpha_mode(AlphaMode::Blend);
    let flakes = (0..FLAKES)
        .map(|i| {
            let sway = scatter(i, 8.0).abs() * core::f32::consts::TAU;
            (scattered(i, 5.0), sway)
        })
        .collect();
    commands.spawn((
        Name::new("Snow"),
        Snow(flakes),
        Mesh3d(meshes.add(quads(FLAKES))),
        MeshMaterial3d(materials.add(snow)),
        weather_bundle(),
    ));
}

/// What both weathers' entities have: in the world as their mesh says, always around the camera
/// (its bounds aren't kept up to date), hidden until something falls.
fn weather_bundle() -> impl Bundle {
    (
        DespawnOnExit(AppState::InGame),
        Transform::default(),
        Visibility::Hidden,
        NoFrustumCulling,
    )
}

/// A mesh of `count` quads, all collapsed until [`write_quads`] places them.
fn quads(count: usize) -> Mesh {
    let indices = (0..count as u32)
        .flat_map(|quad| [0, 1, 2, 0, 2, 3].map(|corner| quad * 4 + corner))
        .collect();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; count * 4])
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 1.0, 0.0]; count * 4])
    .with_inserted_indices(Indices::U32(indices))
}

/// The corners of a quad around `center`, `right` and `up` from it (half its sides), counter-clockwise
/// seen from where `right` points right and `up` up.
fn corners(center: Vec3, right: Vec3, up: Vec3) -> [[f32; 3]; 4] {
    [
        center - right - up,
        center + right - up,
        center + right + up,
        center - right + up,
    ]
    .map(|corner| corner.to_array())
}

/// Writes the quads of a weather's mesh: those `placed` gives (the first `falling` particles)
/// where it says, the others collapsed. Shows the weather's entity only while something falls.
fn write_quads(
    mesh: &Mesh3d,
    mut visibility: Mut<Visibility>,
    meshes: &mut Assets<Mesh>,
    count: usize,
    falling: usize,
    mut placed: impl FnMut(usize) -> Option<[[f32; 3]; 4]>,
) {
    if falling == 0 {
        visibility.set_if_neq(Visibility::Hidden);
        return;
    }
    visibility.set_if_neq(Visibility::Inherited);
    let positions: Vec<[f32; 3]> = (0..count)
        .flat_map(|i| {
            (i < falling)
                .then(|| placed(i))
                .flatten()
                .unwrap_or([[0.0; 3]; 4])
        })
        .collect();
    if let Some(mut mesh) = meshes.get_mut(&mesh.0) {
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    }
}

fn fall(
    time: Res<Time>,
    clock: Res<SkyClock>,
    camera: Single<&Transform, With<PlayerCamera>>,
    arena: Option<Res<Arena>>,
    rain: Single<(&mut Rain, &Mesh3d, &mut Visibility)>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let (mut rain, mesh, visibility) = rain.into_inner();
    let falling = (DROPS as f32 * clock.rain).ceil() as usize;
    let along = -FALL.normalize() * DROP_SIZE.y / 2.0;
    write_quads(mesh, visibility, &mut meshes, DROPS, falling, |i| {
        let at = &mut rain.0[i];
        *at = in_the_box(*at + FALL * time.delta_secs(), camera.translation);
        let at = *at;
        falls_at(arena.as_deref(), at).then(|| {
            // A streak along its fall, turned about it to face the camera.
            let side = along.cross(camera.translation - at).normalize_or_zero();
            corners(at, side * DROP_SIZE.x / 2.0, along)
        })
    });
}

fn drift(
    time: Res<Time>,
    clock: Res<SkyClock>,
    camera: Single<&Transform, With<PlayerCamera>>,
    arena: Option<Res<Arena>>,
    snow: Single<(&mut Snow, &Mesh3d, &mut Visibility)>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let (mut snow, mesh, visibility) = snow.into_inner();
    let falling = (FLAKES as f32 * clock.snow).ceil() as usize;
    let half = FLAKE_SIZE / 2.0;
    let (right, up) = (camera.right() * half, camera.up() * half);
    let now = time.elapsed_secs();
    write_quads(mesh, visibility, &mut meshes, FLAKES, falling, |i| {
        let (flake, beat) = &mut snow.0[i];
        *flake = in_the_box(*flake + FLAKE_FALL * time.delta_secs(), camera.translation);
        // They sway, each on its own beat, instead of falling in straight lines.
        let sway = Vec3::new(
            ops::sin(now * 1.3 + *beat),
            0.0,
            ops::cos(now * 1.1 + *beat),
        ) * SWAY;
        let at = *flake + sway;
        falls_at(arena.as_deref(), at).then(|| corners(at, right, up))
    });
}

/// Where a particle at `position` in the world is, kept in the box around a camera at `camera`:
/// left where it is inside the box; what falls out of the bottom comes in from the top, and what
/// the wind or the camera's moves take out of a side comes in from the other. The box's bottom is
/// under the ground.
fn in_the_box(position: Vec3, camera: Vec3) -> Vec3 {
    let corner = camera - Vec3::new(BOX, 3.0, BOX);
    let offset = position - corner;
    corner
        + Vec3::new(
            offset.x.rem_euclid(2.0 * BOX),
            offset.y.rem_euclid(HEIGHT),
            offset.z.rem_euclid(2.0 * BOX),
        )
}

/// Whether rain and snow fall at `position`: from the open sky, not under a roof.
fn falls_at(arena: Option<&Arena>, position: Vec3) -> bool {
    arena.is_none_or(|arena| arena.is_open_sky(position))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn particles_stay_put_as_the_camera_moves_until_they_leave_its_box() {
        let camera = Vec3::new(100.0, 5.0, -40.0);
        let flake = camera + Vec3::new(3.0, 2.0, -4.0);
        // A step aside: the flake doesn't follow.
        let moved = camera + Vec3::X * 0.5;
        assert!(in_the_box(flake, moved).distance(flake) < 1e-4);
        // Far out of a side, and under the bottom: back in from the other side, and the top.
        let out = camera + Vec3::new(BOX + 1.0, -4.0, -BOX - 2.0);
        let back = in_the_box(out, camera) - camera;
        assert!((back.x - (-BOX + 1.0)).abs() < 1e-3, "{back}");
        assert!((back.y - (HEIGHT - 4.0)).abs() < 1e-3, "{back}");
        assert!((back.z - (BOX - 2.0)).abs() < 1e-3, "{back}");
    }

    #[test]
    fn quads_face_the_camera() {
        // Seen from +Z (right +X, up +Y), counter-clockwise: the front face, not culled.
        let [a, b, c, _] = corners(Vec3::ZERO, Vec3::X, Vec3::Y).map(Vec3::from);
        assert!((b - a).cross(c - a).z > 0.0);
        let mesh = quads(3);
        assert_eq!(mesh.count_vertices(), 12);
        assert_eq!(mesh.indices().map(Indices::len), Some(18));
    }
}
