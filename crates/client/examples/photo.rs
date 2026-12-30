//! Takes pictures of a map as players see it, from places a file lists, then quits: to look at a
//! map without playing it (a level designer's contact sheet).
//!
//! ```sh
//! cargo run -p sukid_client --example photo -- crates/shared/maps/kedrovy.sukmap shots.ron out/
//! ```
//!
//! `shots.ron` lists the pictures: `[(name: "square", eye: (0.0, 2.0, 20.0), at: (0.0, 1.5, 0.0))]`.
//! The world is drawn by the game's own scenery, in its haze and under the sky the map starts with,
//! at the console's 448 lines, with the props where the map puts them when the server starts.

use bevy::app::ScheduleRunnerPlugin;
use bevy::camera::{ImageRenderTarget, RenderTarget};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::render::view::{DebandDither, Tonemapping};
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;
use core::time::Duration;
use serde::Deserialize;
use std::path::PathBuf;
use sukid_client::assets;
use sukid_client::scene::{
    Air, CityBuilt, Depth, HallLight, Looks, ScenePlugin, ShowMarks, SkyPreview, Viewer, Zone,
    press,
};
use sukid_shared::arena::Arena;
use sukid_shared::city::tunnel::dressing;
use sukid_shared::map::{LoadMap, Map, MapPlugin};
use sukid_shared::npc::Npc;
use sukid_shared::pack::{MapAssets, MapPack};

/// A picture to take: from `eye`, looking at `at`.
#[derive(Deserialize, Clone, Debug)]
struct Shot {
    name: String,
    eye: Vec3,
    at: Vec3,
    /// The vertical field of view, in degrees.
    #[serde(default = "field_of_view")]
    fov: f32,
    /// Before a great room's breaker is thrown.
    #[serde(default)]
    dark: bool,
}

fn field_of_view() -> f32 {
    60.0
}

#[derive(Resource)]
struct Tour {
    shots: Vec<Shot>,
    out: PathBuf,
    /// The shot being taken, and how many frames it has waited.
    next: usize,
    frames: u32,
}

/// Frames a shot waits after the camera moved, for the snow and the coronas to follow.
const SETTLE: u32 = 4;
/// The size of the pictures: the console's 448 lines, in 16:9.
const SIZE: UVec2 = UVec2::new(796, 448);

/// The picture the camera draws in, off screen: no window is opened.
#[derive(Resource)]
struct Film(Handle<Image>);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [map, shots, out] = args.as_slice() else {
        eprintln!("usage: photo <map.sukmap|map.ron> <shots.ron> <output folder>");
        std::process::exit(2);
    };
    let pack = if map.ends_with(".ron") {
        Map::load(std::path::Path::new(map))
            .map(MapPack::of)
            .map_err(|e| e.to_string())
    } else {
        MapPack::load(std::path::Path::new(map)).map_err(|e| e.to_string())
    };
    let pack = pack.unwrap_or_else(|error| {
        eprintln!("{map}: {error}");
        std::process::exit(1);
    });
    let shots: Vec<Shot> = ron::from_str(&std::fs::read_to_string(shots).expect("a shots file"))
        .expect("shots in RON");
    std::fs::create_dir_all(out).expect("an output folder");
    let assets_folder = assets::directory().expect("the game's assets");
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            // Without a window: it draws in an image alone.
            .disable::<WinitPlugin>()
            .set(AssetPlugin {
                file_path: assets_folder.to_string_lossy().into_owned(),
                ..default()
            }),
    )
    .add_plugins(ScheduleRunnerPlugin::run_loop(Duration::from_millis(16)))
    .add_plugins(ScenePlugin { air: Air::Hazy })
    .add_plugins(MapPlugin)
    .insert_resource(ShowMarks(false))
    // The sky the map starts with, as an editor shows it.
    .insert_resource(SkyPreview(pack.map.sky))
    .insert_resource(MapAssets(std::sync::Arc::new(pack.assets.clone())))
    .insert_resource(Tour {
        shots,
        out: PathBuf::from(out),
        next: 0,
        frames: 0,
    })
    .add_systems(Startup, spawn_camera)
    .add_systems(Update, place_props)
    .add_systems(Update, take_pictures.run_if(resource_exists::<CityBuilt>));
    LoadMap(pack.map).apply(app.world_mut());
    app.run();
}

/// The map's props, those of its stations and its creatures, where they're put, as an editor shows them.
fn place_props(map: Res<Map>, looks: Looks, mut done: Local<bool>, mut commands: Commands) {
    if *done {
        return;
    }
    *done = true;
    for prop in map.props.iter().chain(&dressing::finds(&map)) {
        let transform = Transform::from_translation(prop.pose.position)
            .with_rotation(prop.orientation())
            .with_scale(Vec3::splat(prop.pose.scale));
        let entity = commands.spawn((transform, Visibility::default())).id();
        looks.prop(&mut commands, entity, prop.kind);
    }
    for (variant, creature) in (0..).zip(&map.creatures) {
        let kind = creature.kind;
        let variant = variant % kind.definition().variants.max(1);
        let transform = Transform::from_translation(creature.pose.position)
            .with_rotation(Quat::from_rotation_y(creature.pose.yaw));
        let entity = commands.spawn((transform, Visibility::default())).id();
        looks.creature(&mut commands, entity, Npc { kind, variant });
    }
}

fn spawn_camera(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let film = images.add(Image::new_target_texture(
        SIZE.x,
        SIZE.y,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    commands.insert_resource(Film(film.clone()));
    commands.spawn((
        Camera3d::default(),
        RenderTarget::Image(ImageRenderTarget {
            handle: film,
            scale_factor: 1.0,
        }),
        Viewer,
        Projection::Perspective(PerspectiveProjection {
            far: 5_000.0,
            ..default()
        }),
        Tonemapping::None,
        DebandDither::Disabled,
        Msaa::Off,
        press(),
    ));
}

fn take_pictures(
    film: Res<Film>,
    mut tour: ResMut<Tour>,
    mut camera: Single<(&mut Transform, &mut Projection), With<Viewer>>,
    (map, arena): (Res<Map>, Res<Arena>),
    (mut depth, mut zone, mut light): (ResMut<Depth>, ResMut<Zone>, ResMut<HallLight>),
    mut commands: Commands,
    developing: Query<(), With<Screenshot>>,
    mut exit: MessageWriter<AppExit>,
) {
    let tour = &mut *tour;
    let Some(shot) = tour.shots.get(tour.next).cloned() else {
        // The last ones may still be on their way from the GPU.
        if tour.frames > SETTLE * 4 && developing.is_empty() {
            exit.write(AppExit::Success);
        }
        tour.frames += 1;
        return;
    };
    let (transform, projection) = &mut *camera;
    **transform = Transform::from_translation(shot.eye).looking_at(shot.at, Vec3::Y);
    // Down in a tunnel, the air is the tunnels' (as the game measures it, without the easing).
    depth.set_if_neq(Depth::at(&arena, shot.eye));
    let lit = HallLight::default().seen_from(&arena, shot.eye);
    light.set_if_neq(if shot.dark { lit.unlit() } else { lit });
    zone.set_if_neq(Zone::at(&map, &arena, shot.eye).powered(&light, shot.eye));
    if let Projection::Perspective(perspective) = projection.as_mut() {
        perspective.fov = shot.fov.to_radians();
    }
    tour.frames += 1;
    // The first shot waits for the textures to arrive.
    let wait = if tour.next == 0 { 60 } else { SETTLE };
    if tour.frames >= wait {
        let path = tour.out.join(format!("{}.png", shot.name));
        commands
            .spawn(Screenshot::image(film.0.clone()))
            .observe(save_to_disk(path));
        tour.next += 1;
        tour.frames = 0;
    }
}
