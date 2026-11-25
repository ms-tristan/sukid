//! Third-person camera, over the shoulder of the local player.

use super::players::{BodyHeight, LocalPlayer};
use super::{GameState, PresentationSystems};
use crate::AppState;
use crate::settings::Settings;
use bevy::input::InputSystems;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

const SKY_COLOR: Color = Color::srgb(0.53, 0.68, 0.84);
/// Radians per pixel of mouse motion, at a sensitivity setting of 1.
const BASE_MOUSE_SENSITIVITY: f32 = 0.003;
const PITCH_RANGE: (f32, f32) = (-1.3, 0.9);
/// How far behind the player the camera is, in meters.
const DISTANCE: f32 = 4.5;
/// The camera turns around a point next to the player's head: this far below its top (lower when
/// crouching), and on its right, so that the player isn't in front of the crosshair.
const FOCUS_BELOW_TOP: f32 = 0.2;
const SHOULDER_OFFSET: f32 = 0.75;
/// Keeps the camera above the floor when looking up.
const MIN_CAMERA_HEIGHT: f32 = 0.3;

/// Where the camera orbits around the local player.
#[derive(Component, Debug)]
pub(super) struct OrbitCamera {
    /// Rotation around the vertical axis, in radians (0 looks towards `-Z`).
    pub yaw: f32,
    /// Rotation around the horizontal axis, in radians (negative looks down).
    pitch: f32,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: -0.25,
        }
    }
}

impl OrbitCamera {
    /// Where the camera is, and how it's turned, when looking over the shoulder of a player.
    fn transform(&self, feet: Vec3, height: f32) -> Transform {
        let shoulder = Quat::from_rotation_y(self.yaw) * Vec3::X * SHOULDER_OFFSET;
        let focus = feet + Vec3::Y * (height - FOCUS_BELOW_TOP) + shoulder;
        let rotation = Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, 0.0);
        let backwards = rotation * Vec3::Z;
        // The floor brings the camera closer instead of lifting it: the crosshair must stay where
        // the player points it.
        let distance = if backwards.y < 0.0 {
            let until_floor = (focus.y - MIN_CAMERA_HEIGHT).max(0.0) / -backwards.y;
            DISTANCE.min(until_floor)
        } else {
            DISTANCE
        };
        Transform::from_translation(focus + backwards * distance).with_rotation(rotation)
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
        AmbientLight {
            brightness: 400.0,
            ..default()
        },
        OrbitCamera::default(),
        Transform::default(),
    ));
}

fn orbit(
    motion: Res<AccumulatedMouseMotion>,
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
    *transform = orbit.transform(feet, height);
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

#[cfg(test)]
mod tests {
    use super::*;
    use sukid_shared::player::{CROUCH_HEIGHT, HEIGHT, RADIUS};

    #[test]
    fn the_player_is_on_the_left_of_the_crosshair() {
        for yaw in [0.0, 1.0, -2.5] {
            let camera = OrbitCamera { yaw, pitch: -0.2 }.transform(Vec3::ZERO, HEIGHT);
            // In the space of the camera, the line of the crosshair is the -Z axis.
            let head = camera
                .to_matrix()
                .inverse()
                .transform_point3(Vec3::Y * HEIGHT);
            assert!(head.x < -RADIUS, "{head}");
            assert!(head.z < 0.0, "{head}");
        }
    }

    #[test]
    fn looking_up_keeps_the_direction_and_stays_above_the_floor() {
        for height in [HEIGHT, CROUCH_HEIGHT] {
            for pitch in [PITCH_RANGE.0, -0.3, 0.0, 0.4, PITCH_RANGE.1] {
                let camera = OrbitCamera { yaw: 0.7, pitch };
                let transform = camera.transform(Vec3::ZERO, height);
                assert!(transform.translation.y >= MIN_CAMERA_HEIGHT - 1e-4);
                let expected = Quat::from_euler(EulerRot::YXZ, 0.7, pitch, 0.0) * Vec3::NEG_Z;
                assert!(transform.forward().distance(expected) < 1e-5);
            }
        }
    }
}
