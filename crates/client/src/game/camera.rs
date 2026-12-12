//! Third-person camera, over the shoulder of the local player. Blasts shake it.

use super::atmosphere::Atmosphere;

/// The camera the world is seen through: the game's, an editor's, a tool's. Lamps' coronas turn
/// towards it, the snow falls around it.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Viewer;
use super::item_wheel::ItemWheel;
use super::players::{BodyHeight, LocalPlayer};
use super::{GameState, PresentationSystems};
use crate::AppState;
use crate::gamepad;
use crate::screen::Pictures;
use crate::settings::{Action, InputButton, Settings};
use bevy::camera::RenderTarget;
use bevy::input::InputSystems;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::math::ops;
use bevy::prelude::*;
use bevy::render::view::NoIndirectDrawing;
use bevy::render::view::{DebandDither, Tonemapping};
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use sukid_shared::arena::Arena;
use sukid_shared::life::Life;
use sukid_shared::props::PropKind;
use sukid_shared::ragdoll::Corpse;

/// Radians per pixel of mouse motion, at a sensitivity setting of 1.
const BASE_MOUSE_SENSITIVITY: f32 = 0.003;
/// Radians per second of a fully tilted right stick, horizontally and vertically.
const STICK_LOOK_SPEED: Vec2 = Vec2::new(3.2, 2.0);
const PITCH_RANGE: (f32, f32) = (-1.3, 0.9);
/// How far behind the player the camera is, in meters.
const DISTANCE: f32 = 4.5;
/// The camera turns around a point next to the player's head: this far below its top (lower when
/// crouching), and on its right, so that the player isn't in front of the crosshair.
const FOCUS_BELOW_TOP: f32 = 0.2;
const SHOULDER_OFFSET: f32 = 0.75;
/// Keeps the camera above the ground when looking up.
const MIN_CAMERA_HEIGHT: f32 = 0.3;
/// How far the camera keeps from the walls behind it, in meters, so that its picture never shows
/// their inside.
const WALL_MARGIN: f32 = 0.3;
/// The closest a wall brings the camera to the player, in meters.
const MIN_DISTANCE: f32 = 0.6;
/// While aiming, the field of view narrows to this fraction of the setting's, and the mouse turns
/// the camera this much slower: aiming at a distant target stays as precise as close up.
const AIM_FIELD_OF_VIEW: f32 = 0.6;
const AIM_SENSITIVITY: f32 = 0.55;
/// How fast the zoom follows the aim button, per second.
const AIM_SPEED: f32 = 14.0;
/// How far the strongest shake moves the camera, in meters, how fast it trembles, in radians per
/// second, and how much of it is left after a second.
const SHAKE_DISTANCE: f32 = 0.18;
const SHAKE_SPEED: f32 = 55.0;
const SHAKE_DECAY: f32 = 0.08;

/// How much the camera shakes, from 0 (still) to 1, after a blast (see `effects`).
#[derive(Resource, Debug, Default)]
pub(super) struct CameraShake {
    trauma: f32,
    time: f32,
}

impl CameraShake {
    /// Shakes the camera, `amount` (0 to 1) on top of what's left.
    pub fn add(&mut self, amount: f32) {
        self.trauma = (self.trauma + amount).clamp(0.0, 1.0);
    }

    /// Calms down by `dt` seconds, and returns how far the camera is moved. The shake grows with
    /// the square of the trauma: a far blast barely nudges it.
    fn advance(&mut self, dt: f32) -> Vec3 {
        self.trauma *= SHAKE_DECAY.powf(dt);
        if self.trauma < 1e-3 {
            self.trauma = 0.0;
            return Vec3::ZERO;
        }
        self.time += dt;
        let t = self.time * SHAKE_SPEED;
        let wobble = Vec3::new(
            ops::sin(t) + 0.5 * ops::sin(t * 2.3 + 1.0),
            ops::sin(t * 1.3 + 2.0) + 0.5 * ops::sin(t * 2.9),
            ops::sin(t * 0.7 + 4.0),
        ) / 1.5;
        wobble * SHAKE_DISTANCE * self.trauma * self.trauma
    }
}

/// Where the camera orbits around the local player.
#[derive(Component, Debug)]
#[require(Viewer)]
pub(super) struct OrbitCamera {
    /// Rotation around the vertical axis, in radians (0 looks towards `-Z`).
    pub yaw: f32,
    /// Rotation around the horizontal axis, in radians (negative looks down).
    pitch: f32,
    /// How far the camera is zoomed in, from 0 (not aiming) to 1 (aiming).
    zoom: f32,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: -0.25,
            zoom: 0.0,
        }
    }
}

impl OrbitCamera {
    /// Where the camera is, and how it's turned, when looking over the shoulder of a player.
    ///
    /// `ground` is the height of the ground under the player; `walls` says how far a line goes
    /// before it meets the city (from where, which way, how far at most).
    fn transform(
        &self,
        feet: Vec3,
        height: f32,
        ground: f32,
        walls: impl Fn(Vec3, Vec3, f32) -> Option<f32>,
    ) -> Transform {
        let head = feet + Vec3::Y * (height - FOCUS_BELOW_TOP);
        // In a narrow place, over the shoulder is in the wall: closer to the head then.
        let side = Quat::from_rotation_y(self.yaw) * Vec3::X;
        let shoulder = walls(head, side, SHOULDER_OFFSET + WALL_MARGIN)
            .map_or(SHOULDER_OFFSET, |wall| (wall - WALL_MARGIN).max(0.0));
        let focus = head + side * shoulder;
        let rotation = Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, 0.0);
        let backwards = rotation * Vec3::Z;
        // The ground and the walls bring the camera closer instead of moving it aside: the
        // crosshair must stay where the player points it.
        let distance = if backwards.y < 0.0 {
            let until_ground = (focus.y - ground - MIN_CAMERA_HEIGHT).max(0.0) / -backwards.y;
            DISTANCE.min(until_ground)
        } else {
            DISTANCE
        };
        let distance = walls(focus, backwards, distance + WALL_MARGIN).map_or(distance, |wall| {
            (wall - WALL_MARGIN).clamp(MIN_DISTANCE.min(distance), distance)
        });
        Transform::from_translation(focus + backwards * distance).with_rotation(rotation)
    }
}

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<CameraShake>();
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
        follow_local_player
            .run_if(resource_exists::<Arena>)
            .in_set(PresentationSystems::Camera),
    );
    app.add_systems(
        Update,
        (aim, apply_video_settings, follow_picture)
            .chain()
            .run_if(in_state(AppState::InGame)),
    );
}

/// The picture is replaced when the window's size or the resolution setting change.
fn follow_picture(
    pictures: Res<Pictures>,
    mut target: Single<&mut RenderTarget, With<OrbitCamera>>,
) {
    if pictures.is_changed() && target.as_image() != Some(&pictures.world) {
        **target = pictures.world_target();
    }
}

fn spawn_camera(pictures: Res<Pictures>, atmosphere: Res<Atmosphere>, mut commands: Commands) {
    let fog = atmosphere.fog;
    let mut camera = commands.spawn((
        // Drawn in a small picture, put on screen by `crate::screen`.
        pictures.world_target(),
        Name::new("Camera"),
        DespawnOnExit(AppState::InGame),
        Camera3d::default(),
        Camera {
            // Behind the sky dome, only seen if it fails to load.
            clear_color: ClearColorConfig::Custom(fog),
            ..default()
        },
        // The materials compute final colors themselves (see `render`): no HDR, no tone mapping,
        // and no anti-aliasing, as on the consoles of the time.
        Tonemapping::None,
        DebandDither::Disabled,
        Msaa::Off,
        Projection::Perspective(PerspectiveProjection {
            far: 3000.0,
            ..default()
        }),
        OrbitCamera::default(),
        // Positioned sounds are heard from the camera.
        SpatialListener::new(0.3),
        Transform::default(),
    ));
    // Batched on the CPU rather than driven from the GPU: for a scene this small, Bevy's GPU
    // preprocessing (compute passes, bind groups made every frame, indirect draws) cost more than
    // it saved. On an Iris Xe it drew a quarter more frames. Only when spawning, as Bevy asks.
    camera.insert(NoIndirectDrawing);
}

pub(super) fn orbit(
    motion: Res<AccumulatedMouseMotion>,
    gamepads: Query<&Gamepad>,
    time: Res<Time>,
    wheel: Res<ItemWheel>,
    settings: Res<Settings>,
    mut camera: Single<&mut OrbitCamera>,
) {
    let gameplay = &settings.gameplay;
    // Mouse motion is already a distance: it must not be scaled by the frame time.
    let aim_slowdown = 1.0 + (AIM_SENSITIVITY - 1.0) * camera.zoom;
    let mouse = motion.delta * BASE_MOUSE_SENSITIVITY * gameplay.mouse_sensitivity;
    // A stick is a speed, unlike the mouse. Squared: precise when barely tilted, fast at full tilt.
    // Its Y axis points up, the mouse's down.
    let stick = if wheel.owns_stick() {
        Vec2::ZERO
    } else {
        gamepad::stick(
            gamepads.iter(),
            Gamepad::right_stick,
            gameplay.stick_dead_zone,
        )
    };
    let stick = stick * stick.length() * Vec2::new(1.0, -1.0);
    let stick_speed = STICK_LOOK_SPEED * gameplay.stick_sensitivity;
    let mut rotation = (mouse + stick * stick_speed * time.delta_secs()) * aim_slowdown;
    if gameplay.invert_vertical_look {
        rotation.y = -rotation.y;
    }
    camera.yaw = (camera.yaw - rotation.x) % core::f32::consts::TAU;
    camera.pitch = (camera.pitch - rotation.y).clamp(PITCH_RANGE.0, PITCH_RANGE.1);
}

/// How high above the ground the camera looks at a body, as if it were the height of a player.
const BODY_FOCUS_HEIGHT: f32 = 1.2;

fn follow_local_player(
    time: Res<Time>,
    arena: Res<Arena>,
    mut shake: ResMut<CameraShake>,
    camera: Single<(&OrbitCamera, &mut Transform)>,
    player: Query<(&Transform, &BodyHeight, &Life), (LocalPlayer, Without<OrbitCamera>)>,
    bodies: Query<(&Corpse, &PropKind, &Transform), Without<OrbitCamera>>,
) {
    let (orbit, mut transform) = camera.into_inner();
    // Until our player spawns, orbit around the arena's center; while it's dead, around its body.
    let (feet, height) = match player.single() {
        Ok((_, _, Life::Dead(death)))
            if let Some((.., pelvis)) = bodies.iter().find(|(corpse, kind, _)| {
                corpse.id == death.corpse && **kind == PropKind::Body(corpse.of.skeleton().root())
            }) =>
        {
            let at = pelvis.translation;
            (at.with_y(arena.ground(at)), BODY_FOCUS_HEIGHT)
        }
        Ok((player, height, _)) => (player.translation, height.0),
        Err(_) => (Vec3::ZERO, sukid_shared::player::HEIGHT),
    };
    let walls = |from, towards, range| arena.raycast(from, towards, range);
    *transform = orbit.transform(feet, height, arena.ground(feet), walls);
    transform.translation += shake.advance(time.delta_secs());
}

/// Zooms in while the aim button is held (and only while playing: not in the pause menu).
fn aim(
    time: Res<Time>,
    buttons: Res<ButtonInput<InputButton>>,
    settings: Res<Settings>,
    state: Res<State<GameState>>,
    mut camera: Single<&mut OrbitCamera>,
) {
    let aiming =
        *state.get() == GameState::Playing && settings.bindings.pressed(Action::Aim, &buttons);
    let target = if aiming { 1.0 } else { 0.0 };
    let zoom = approach(camera.zoom, target, time.delta_secs());
    if camera.zoom != zoom {
        camera.zoom = zoom;
    }
}

/// `current` moved towards `target` for `dt` seconds, smoothly, snapping when it's close.
fn approach(current: f32, target: f32, dt: f32) -> f32 {
    let next = current + (target - current) * (1.0 - (-AIM_SPEED * dt).exp());
    if (target - next).abs() < 1e-3 {
        target
    } else {
        next
    }
}

/// The field of view, in radians, `zoom` of the way to aiming.
fn field_of_view(setting_degrees: f32, zoom: f32) -> f32 {
    setting_degrees.to_radians() * (1.0 + (AIM_FIELD_OF_VIEW - 1.0) * zoom)
}

fn apply_video_settings(settings: Res<Settings>, camera: Single<(&OrbitCamera, &mut Projection)>) {
    let (orbit, mut projection) = camera.into_inner();
    let fov = field_of_view(settings.video.field_of_view, orbit.zoom);
    if let Projection::Perspective(perspective) = projection.as_ref()
        && perspective.fov != fov
        && let Projection::Perspective(perspective) = projection.as_mut()
    {
        perspective.fov = fov;
    }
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
    fn aiming_narrows_the_view_smoothly() {
        assert_eq!(field_of_view(45.0, 0.0), 45f32.to_radians());
        assert!((field_of_view(45.0, 1.0) - 27f32.to_radians()).abs() < 1e-5);
        // A frame at 60 Hz goes part of the way; a quarter of a second gets there.
        let first = approach(0.0, 1.0, 1.0 / 60.0);
        assert!(first > 0.1 && first < 0.5, "{first}");
        let mut zoom = 0.0;
        for _ in 0..15 {
            zoom = approach(zoom, 1.0, 1.0 / 60.0);
        }
        assert!(zoom > 0.9);
        let mut zoom = 0.9;
        for _ in 0..60 {
            zoom = approach(zoom, 0.0, 1.0 / 60.0);
        }
        assert_eq!(zoom, 0.0);
    }

    #[test]
    fn the_player_is_on_the_left_of_the_crosshair() {
        for yaw in [0.0, 1.0, -2.5] {
            let camera = OrbitCamera {
                yaw,
                pitch: -0.2,
                ..default()
            }
            .transform(Vec3::ZERO, HEIGHT, 0.0, |_, _, _| None);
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
    fn a_wall_behind_brings_the_camera_closer_without_turning_it() {
        let camera = OrbitCamera {
            yaw: 0.0,
            pitch: 0.0,
            ..default()
        };
        let open = camera.transform(Vec3::ZERO, HEIGHT, 0.0, |_, _, _| None);
        // A wall 2 m behind the player's back (the camera looks along -Z).
        let wall = |from: Vec3, towards: Vec3, range: f32| {
            let distance = (2.0 - from.z) / towards.z;
            (towards.z > 0.0 && distance <= range).then_some(distance)
        };
        let closed = camera.transform(Vec3::ZERO, HEIGHT, 0.0, wall);
        assert!(
            closed.translation.z <= 2.0 - WALL_MARGIN + 1e-4,
            "{closed:?}"
        );
        assert!(closed.translation.z < open.translation.z);
        assert_eq!(closed.rotation, open.rotation);
        assert_eq!(closed.translation.x, open.translation.x);
    }

    #[test]
    fn looking_up_keeps_the_direction_and_stays_above_the_floor() {
        for height in [HEIGHT, CROUCH_HEIGHT] {
            for pitch in [PITCH_RANGE.0, -0.3, 0.0, 0.4, PITCH_RANGE.1] {
                let camera = OrbitCamera {
                    yaw: 0.7,
                    pitch,
                    ..default()
                };
                // As on the floor of a building.
                let transform = camera.transform(Vec3::Y * 61.0, height, 61.0, |_, _, _| None);
                assert!(transform.translation.y >= 61.0 + MIN_CAMERA_HEIGHT - 1e-3);
                let expected = Quat::from_euler(EulerRot::YXZ, 0.7, pitch, 0.0) * Vec3::NEG_Z;
                assert!(transform.forward().distance(expected) < 1e-5);
            }
        }
    }
}
