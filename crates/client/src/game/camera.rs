//! Third-person camera orbiting the local player.

use super::players::LocalPlayer;
use super::{GameState, PresentationSystems};
use crate::AppState;
use bevy::input::InputSystems;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

const SKY_COLOR: Color = Color::srgb(0.53, 0.68, 0.84);
/// Radians per pixel of mouse motion.
const MOUSE_SENSITIVITY: f32 = 0.003;
const PITCH_RANGE: (f32, f32) = (-1.3, 0.25);
const DISTANCE_RANGE: (f32, f32) = (3.0, 20.0);
/// The camera looks at this point above the player's feet.
const FOCUS_HEIGHT: f32 = 1.5;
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
        orbit.after(InputSystems).run_if(in_state(GameState::Playing)),
    );
    app.add_systems(PostUpdate, follow_local_player.in_set(PresentationSystems::Camera));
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
        AmbientLight {
            brightness: 400.0,
            ..default()
        },
        OrbitCamera::default(),
        Transform::from_xyz(0.0, 6.0, 12.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

fn orbit(
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    mut camera: Single<&mut OrbitCamera>,
) {
    // Mouse motion is already a distance: it must not be scaled by the frame time.
    let rotation = motion.delta * MOUSE_SENSITIVITY;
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
    player: Query<&Transform, (LocalPlayer, Without<OrbitCamera>)>,
) {
    let (orbit, mut transform) = camera.into_inner();
    // Until our player spawns, orbit around the arena's center.
    let feet = player.single().map_or(Vec3::ZERO, |player| player.translation);
    let focus = feet + Vec3::Y * FOCUS_HEIGHT;
    let rotation = Quat::from_euler(EulerRot::YXZ, orbit.yaw, orbit.pitch, 0.0);
    let mut eye = focus + rotation * Vec3::Z * orbit.distance;
    eye.y = eye.y.max(MIN_CAMERA_HEIGHT);
    *transform = Transform::from_translation(eye).looking_at(focus, Vec3::Y);
}

fn grab_cursor(mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>) {
    cursor.grab_mode = CursorGrabMode::Locked;
    cursor.visible = false;
}

fn release_cursor(mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>) {
    cursor.grab_mode = CursorGrabMode::None;
    cursor.visible = true;
}
