//! Rain and snow: streaks and flakes falling in a box around the camera, as many as it rains or snows
//! hard, and the dust that hangs in the air underground. The lamps light them (`Lighting::Airborne`):
//! snow is seen falling through the light of a street lamp, and barely in the dark.
//! Each falls where it is in the world: what leaves the box as the camera moves comes back in on
//! the other side, so walking through the snow doesn't carry it along.
//! No snow nor rain falls under a roof: a room, a tunnel or a shelter stays dry, while the snow still shows
//! through its windows and doors.
//!
//! Each weather is a single mesh whose quads, one per streak or flake, are written again every
//! frame, turned towards the camera. As one entity each, the thousand streaks cost a thousand
//! transforms to propagate, check and sort every frame, and as many draws.

use super::atmosphere::SkyClock;
use super::camera::PlayerCamera;
use super::render::{Lighting, RetroMaterial, RetroWorld};
use super::textures::{Texture, TextureLibrary};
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
/// How many flakes there are when it snows hardest, how fast the biggest fall (the small ones hang
/// back), and how strong the gusts that carry them are, compared to the wind.
const FLAKES: usize = 1600;
const FLAKE_FALL: Vec3 = Vec3::new(0.8, -1.7, 0.45);
const GUST: f32 = 0.9;
/// The dust underground: how many motes, and how they drift.
const MOTES: usize = 260;
const MOTE_FALL: Vec3 = Vec3::new(0.05, -0.03, 0.03);
/// Nothing is drawn this near to the camera, in meters: it would be a blot on the picture.
const TOO_NEAR: f32 = 0.6;
/// How fast the rain falls and how much the wind pushes it sideways, in meters per second.
const FALL: Vec3 = Vec3::new(2.0, -22.0, 0.8);

pub(super) fn plugin(app: &mut App) {
    app.add_systems(OnEnter(AppState::InGame), spawn_weather);
    app.add_systems(
        Update,
        (fall, drift::<Snow>, drift::<Dust>).run_if(in_state(AppState::InGame)),
    );
}

/// The streaks of rain, where each is in the world.
#[derive(Component)]
struct Rain(Vec<Vec3>);

/// What drifts down: where each is in the world, and a random number of its own (its size, its beat).
#[derive(Component)]
struct Flakes(Vec<(Vec3, f32)>);

/// What the flakes of a kind are like.
trait Drifting: Component + Default {
    /// Between these sizes, in meters.
    const SIZE: (f32, f32);
    const FALL: Vec3;
    /// How far each sways, in meters.
    const SWAY: f32;
    /// The box around the camera they are kept in: half its width, and its height, in meters.
    const BOX: (f32, f32);
    /// How much of it there is, of all its flakes.
    fn amount(clock: &SkyClock) -> f32;
    /// Whether it drifts there.
    fn is_at(arena: &Arena, position: Vec3) -> bool;
}

#[derive(Component, Default)]
struct Snow;

impl Drifting for Snow {
    const SIZE: (f32, f32) = (0.018, 0.055);
    const FALL: Vec3 = FLAKE_FALL;
    const SWAY: f32 = 0.35;
    const BOX: (f32, f32) = (BOX, HEIGHT);

    fn amount(clock: &SkyClock) -> f32 {
        clock.snow
    }

    fn is_at(arena: &Arena, position: Vec3) -> bool {
        arena.is_open_sky(position)
    }
}

#[derive(Component, Default)]
struct Dust;

impl Drifting for Dust {
    const SIZE: (f32, f32) = (0.008, 0.018);
    const FALL: Vec3 = MOTE_FALL;
    const SWAY: f32 = 0.25;
    const BOX: (f32, f32) = (4.0, 4.0);

    fn amount(_: &SkyClock) -> f32 {
        1.0
    }

    fn is_at(arena: &Arena, position: Vec3) -> bool {
        arena.is_underground(position)
    }
}

fn spawn_weather(
    world: Res<RetroWorld>,
    textures: Res<TextureLibrary>,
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
        .material(Color::linear_rgba(2.2, 2.4, 2.8, 0.32), Lighting::Airborne)
        .with_alpha_mode(AlphaMode::Blend);
    commands.spawn((
        Name::new("Rain"),
        Rain((0..DROPS).map(|i| scattered(i, 1.0)).collect()),
        Mesh3d(meshes.add(quads(DROPS))),
        MeshMaterial3d(materials.add(rain)),
        weather_bundle(),
    ));
    let mut drifting = |count: usize, salt: f32, tint: Color| {
        let material = world
            .material(tint, Lighting::Airborne)
            .with_texture(Some(textures.get(Texture::Flake)))
            .with_alpha_mode(AlphaMode::Blend);
        (
            Flakes(
                (0..count)
                    .map(|i| (scattered(i, salt), scatter(i, salt + 3.0).abs()))
                    .collect(),
            ),
            Mesh3d(meshes.add(quads(count))),
            MeshMaterial3d(materials.add(material)),
            weather_bundle(),
        )
    };
    let snow = drifting(FLAKES, 5.0, Color::linear_rgba(2.4, 2.5, 2.7, 0.95));
    commands.spawn((Name::new("Snow"), Snow, snow));
    let dust = drifting(MOTES, 11.0, Color::linear_rgba(1.5, 1.4, 1.2, 0.55));
    commands.spawn((Name::new("Dust in the air"), Dust, dust));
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
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_UV_0,
        [[0.0f32, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]].repeat(count),
    )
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
        *at = in_the_box(
            *at + FALL * time.delta_secs(),
            camera.translation,
            (BOX, HEIGHT),
        );
        let at = *at;
        falls_at(arena.as_deref(), at).then(|| {
            // A streak along its fall, turned about it to face the camera.
            let side = along.cross(camera.translation - at).normalize_or_zero();
            corners(at, side * DROP_SIZE.x / 2.0, along)
        })
    });
}

fn drift<Kind: Drifting>(
    time: Res<Time>,
    clock: Res<SkyClock>,
    camera: Single<&Transform, With<PlayerCamera>>,
    arena: Option<Res<Arena>>,
    flakes: Single<(&mut Flakes, &Mesh3d, &mut Visibility), With<Kind>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let (mut flakes, mesh, visibility) = flakes.into_inner();
    let count = flakes.0.len();
    let falling = (count as f32 * Kind::amount(&clock)).ceil() as usize;
    let now = time.elapsed_secs();
    // The wind comes and goes.
    let gust = 1.0 + GUST * ops::sin(now * 0.37) * ops::sin(now * 0.83 + 1.0);
    let step = Kind::FALL * Vec3::new(gust, 1.0, gust) * time.delta_secs();
    write_quads(mesh, visibility, &mut meshes, count, falling, |i| {
        let (flake, luck) = &mut flakes.0[i];
        let (luck, beat) = (*luck, *luck * core::f32::consts::TAU * 7.0);
        // The bigger, the rarer, and the faster it falls.
        let big = luck * luck;
        *flake = in_the_box(
            *flake + step * (0.55 + 0.45 * big),
            camera.translation,
            Kind::BOX,
        );
        // They sway, each on its own beat, instead of falling in straight lines.
        let sway = Vec3::new(ops::sin(now * 1.3 + beat), 0.0, ops::cos(now * 1.1 + beat));
        let at = *flake + sway * Kind::SWAY;
        let near = at.distance_squared(camera.translation) < TOO_NEAR * TOO_NEAR;
        if near || !arena.as_deref().is_none_or(|arena| Kind::is_at(arena, at)) {
            return None;
        }
        let half = (Kind::SIZE.0 + (Kind::SIZE.1 - Kind::SIZE.0) * big) / 2.0;
        let turn = camera.rotation * Quat::from_rotation_z(beat + now * (luck - 0.5) * 3.0);
        Some(corners(at, turn * Vec3::X * half, turn * Vec3::Y * half))
    });
}

/// Where a particle at `position` in the world is, kept in the box around a camera at `camera`:
/// left where it is inside the box; what falls out of the bottom comes in from the top, and what
/// the wind or the camera's moves take out of a side comes in from the other. The box's bottom is
/// under the ground.
fn in_the_box(position: Vec3, camera: Vec3, (half, height): (f32, f32)) -> Vec3 {
    let corner = camera - Vec3::new(half, height * 0.22, half);
    let offset = position - corner;
    corner
        + Vec3::new(
            offset.x.rem_euclid(2.0 * half),
            offset.y.rem_euclid(height),
            offset.z.rem_euclid(2.0 * half),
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
        assert!(in_the_box(flake, moved, (BOX, HEIGHT)).distance(flake) < 1e-4);
        // Far out of a side, and under the bottom: back in from the other side, and the top.
        let out = camera + Vec3::new(BOX + 1.0, -4.0, -BOX - 2.0);
        let back = in_the_box(out, camera, (BOX, HEIGHT)) - camera;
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
