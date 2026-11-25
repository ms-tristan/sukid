//! Third-person camera orbiting the local player.

use super::players::{BodyHeight, LocalPlayer};
use super::render::EV100;
use super::{GameState, PresentationSystems};
use crate::AppState;
use crate::settings::Settings;
use bevy::camera::{Exposure, Hdr};
use bevy::input::InputSystems;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::light::ShadowFilteringMethod;
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::view::Tonemapping;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

/// Behind the sky dome, only seen if it fails to load.
const SKY_COLOR: Color = Color::srgb(0.16, 0.13, 0.20);
/// Radians per pixel of mouse motion, at a sensitivity setting of 1.
const BASE_MOUSE_SENSITIVITY: f32 = 0.003;
const PITCH_RANGE: (f32, f32) = (-1.3, 0.25);
const DISTANCE_RANGE: (f32, f32) = (3.0, 20.0);
/// The camera looks at this point below the top of the player's head (lower when crouching).
const FOCUS_BELOW_TOP: f32 = 0.3;
/// Keeps the camera above the floor when looking up.
const MIN_CAMERA_HEIGHT: f32 = 0.3;

/// Where the camera orbits around the local player.
#[derive(Component, Debug)]
pub(super) struct OrbitCamera {
    /// Rotation around the vertical axis, in radians (0 looks towards `-Z`).
    pub yaw: f32,
    /// Rotation around the horizontal axis, in radians (negative looks down).
    pitch: f32,
    distance: f32,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: -0.4,
            distance: 8.0,
        }
    }
}

pub(super) fn plugin(app: &mut App) {
    app.add_systems(OnEnter(AppState::InGame), spawn_camera);
    app.add_systems(OnEnter(GameState::Playing), grab_cursor);
    app.add_systems(OnExit(GameState::Playing), release_cursor);
    // In PreUpdate, so that inputs sent this frame use the camera's latest orientation.
    app.add_systems(
        PreUpdate,
        orbit
            .after(InputSystems)
            .run_if(in_state(GameState::Playing)),
    );
    app.add_systems(
        PostUpdate,
        follow_local_player.in_set(PresentationSystems::Camera),
    );
    app.add_systems(
        Update,
        apply_video_settings.run_if(in_state(AppState::InGame)),
    );
}

fn spawn_camera(mut commands: Commands) {
    commands.spawn((
        Name::new("Camera"),
        DespawnOnExit(AppState::InGame),
        Camera3d::default(),
        Camera {
            clear_color: ClearColorConfig::Custom(SKY_COLOR),
            ..default()
        },
        // The toon shader is tuned for this exposure (see `render`).
        Hdr,
        Tonemapping::TonyMcMapface,
        Exposure { ev100: EV100 },
        Bloom {
            intensity: 0.02,
            ..Bloom::NATURAL
        },
        // A soft shadow filter, cut sharp again by the cel shader: a hard but smooth edge.
        ShadowFilteringMethod::Gaussian,
        Projection::Perspective(PerspectiveProjection {
            far: 3000.0,
            ..default()
        }),
        // Evening haze: the distance melts into the sky.
        DistanceFog {
            color: Color::srgb(0.17, 0.14, 0.20),
            falloff: FogFalloff::from_visibility_colors(
                1500.0,
                Color::srgb(0.15, 0.13, 0.20),
                Color::srgb(0.45, 0.27, 0.20),
            ),
            ..default()
        },
        AmbientLight {
            color: Color::srgb(0.55, 0.58, 0.85),
            brightness: 250.0,
            ..default()
        },
        OrbitCamera::default(),
        Transform::from_xyz(0.0, 6.0, 12.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

fn orbit(
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    settings: Res<Settings>,
    mut camera: Single<&mut OrbitCamera>,
) {
    let gameplay = &settings.gameplay;
    // Mouse motion is already a distance: it must not be scaled by the frame time.
    let mut rotation = motion.delta * BASE_MOUSE_SENSITIVITY * gameplay.mouse_sensitivity;
    if gameplay.invert_vertical_look {
        rotation.y = -rotation.y;
    }
    camera.yaw = (camera.yaw - rotation.x) % core::f32::consts::TAU;
    camera.pitch = (camera.pitch - rotation.y).clamp(PITCH_RANGE.0, PITCH_RANGE.1);

    let zoom = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / 40.0,
    };
    camera.distance = (camera.distance - zoom).clamp(DISTANCE_RANGE.0, DISTANCE_RANGE.1);
}

fn follow_local_player(
    camera: Single<(&OrbitCamera, &mut Transform)>,
    player: Query<(&Transform, &BodyHeight), (LocalPlayer, Without<OrbitCamera>)>,
) {
    let (orbit, mut transform) = camera.into_inner();
    // Until our player spawns, orbit around the arena's center.
    let (feet, height) = player.single().map_or(
        (Vec3::ZERO, sukid_shared::player::HEIGHT),
        |(player, height)| (player.translation, height.0),
    );
    let focus = feet + Vec3::Y * (height - FOCUS_BELOW_TOP);
    let rotation = Quat::from_euler(EulerRot::YXZ, orbit.yaw, orbit.pitch, 0.0);
    let mut eye = focus + rotation * Vec3::Z * orbit.distance;
    eye.y = eye.y.max(MIN_CAMERA_HEIGHT);
    *transform = Transform::from_translation(eye).looking_at(focus, Vec3::Y);
}

fn apply_video_settings(
    settings: Res<Settings>,
    camera: Single<(&mut Projection, &mut Msaa), With<OrbitCamera>>,
) {
    let video = &settings.video;
    let (mut projection, mut msaa) = camera.into_inner();
    let fov = video.field_of_view.to_radians();
    if let Projection::Perspective(perspective) = projection.as_ref()
        && perspective.fov != fov
        && let Projection::Perspective(perspective) = projection.as_mut()
    {
        perspective.fov = fov;
    }
    let samples = if video.anti_aliasing {
        Msaa::Sample4
    } else {
        Msaa::Off
    };
    msaa.set_if_neq(samples);
}

fn grab_cursor(mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>) {
    cursor.grab_mode = CursorGrabMode::Locked;
    cursor.visible = false;
}

fn release_cursor(mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>) {
    cursor.grab_mode = CursorGrabMode::None;
    cursor.visible = true;
}
