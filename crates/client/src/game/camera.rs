//! First-person camera: the local player sees through the eyes of its character, the same body
//! the others see. Blasts shake it.
//!
//! The camera isn't the child of the head's bone: it follows where the animated head is, but turns
//! only with the mouse (the clips nod the head), and the head is hidden in its own view (see
//! [`super::first_person`]), so its scale must not reach the camera. It moves on a small sphere
//! around the head instead of turning in place: looking down brings it forward, over the chest, so
//! the view never enters the neck, the shoulders or the chest, and the player sees its own body
//! down to its feet.

use super::atmosphere::Atmosphere;
use super::held_items::ArmPoseSystems;
use super::item_wheel::ItemWheel;
use super::players::{BodyHeight, GestureBones, LocalPlayer};
use super::print::press;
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
use sukid_shared::player;
use sukid_shared::props::PropKind;
use sukid_shared::ragdoll::Corpse;

/// The camera the world is seen through: the game's, an editor's, a tool's. Lamps' coronas turn
/// towards it, the snow falls around it.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Viewer;

/// Radians per pixel of mouse motion, at a sensitivity setting of 1.
const BASE_MOUSE_SENSITIVITY: f32 = 0.003;
/// Radians per second of a fully tilted right stick, horizontally and vertically.
const STICK_LOOK_SPEED: Vec2 = Vec2::new(3.2, 2.0);
/// How far the player looks down and up, in radians: almost straight, at its feet and the sky.
const PITCH_RANGE: (f32, f32) = (-1.5, 1.45);
/// The center of the sphere the camera moves on, from the head's bone (where the head turns on the
/// neck), in the space of the player (which faces `-Z`): up and forward, about the eyes' height.
const SPHERE_CENTER: Vec3 = Vec3::new(0.0, 0.08 * player::SIZE, -0.03 * player::SIZE);
/// The radius of that sphere, in meters: the camera is in front of the face, as the head is
/// hidden. Smaller, looking down would show the inside of the neck; larger, the view would feel
/// like a helmet's.
const SPHERE_RADIUS: f32 = 0.17 * player::SIZE;
/// How far up and down the camera goes on the sphere, for each radian the player looks up or
/// down: little, so that looking down keeps it forward, over the chest, rather than under the
/// chin.
const SPHERE_FOLLOWS_PITCH_UP: f32 = 0.45;
const SPHERE_FOLLOWS_PITCH_DOWN: f32 = 0.15;
/// The closest a surface can be to the camera before it's cut, in meters: the player's own
/// shoulders, arms and what it holds are just in front of it.
const NEAR_PLANE: f32 = 0.04;
/// How much of the head's sway the head bob setting can remove, in meters: the clips' bob is a
/// few centimeters, while crouching, sliding or climbing move the head much more, and the camera
/// must follow those at once to stay out of the body.
const MAX_STEADYING: f32 = 0.06;
/// How fast the steady head follows the animated one, per second: slower than a step.
const STEADY_SPEED: f32 = 6.0;
/// While aiming, the field of view narrows to this fraction of the setting's (a little: seen
/// through the eyes, a stronger zoom felt like a scope), and the mouse turns the camera this much
/// slower: aiming at a distant target stays as precise as close up.
const AIM_FIELD_OF_VIEW: f32 = 0.8;
const AIM_SENSITIVITY: f32 = 0.75;
/// How fast the zoom follows the aim button, per second.
const AIM_SPEED: f32 = 14.0;
/// How far the strongest shake moves the camera, in meters, how fast it trembles, in radians per
/// second, and how much of it is left after a second.
const SHAKE_DISTANCE: f32 = 0.18;
const SHAKE_SPEED: f32 = 55.0;
const SHAKE_DECAY: f32 = 0.08;
/// Where a dead player looks from: above the head of its body, on the ground.
const ABOVE_DEAD_HEAD: f32 = 0.25;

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

/// Where the local player looks, and the camera it sees through.
#[derive(Component, Debug)]
#[require(Viewer)]
pub(super) struct PlayerCamera {
    /// Rotation around the vertical axis, in radians (0 looks towards `-Z`).
    pub yaw: f32,
    /// Rotation around the horizontal axis, in radians (negative looks down).
    pub pitch: f32,
    /// How far the camera is zoomed in, from 0 (not aiming) to 1 (aiming).
    zoom: f32,
    /// Where the head would be without the clips' bob, in the space of the player.
    steady_head: Option<Vec3>,
    /// Where the player's feet were drawn as it was last placed: a train has moved on since.
    pub feet: Vec3,
}

impl Default for PlayerCamera {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: -0.1,
            zoom: 0.0,
            steady_head: None,
            feet: Vec3::ZERO,
        }
    }
}

impl PlayerCamera {
    /// Which way the player looks.
    pub fn rotation(&self) -> Quat {
        Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, 0.0)
    }

    fn offset(&self) -> Vec3 {
        eye_offset(self.pitch)
    }

    /// Where the camera is, and how it's turned, for a player standing at `root`, its body turned
    /// by `facing`, whose head's bone is at `head` in its space. The body faces the view, unless
    /// it climbs or lies on the floor: the eyes stay in the head as the view turns.
    fn transform(&self, root: Vec3, facing: Quat, head: Vec3) -> Transform {
        let view = Quat::from_rotation_y(self.yaw);
        Transform::from_translation(root + facing * head + view * self.offset())
            .with_rotation(self.rotation())
    }

    /// The head's bone, in the space of the player, as the camera follows it: the animated head
    /// with its bob taken off, as much as `bob` (from 0 to 1) asks, after `dt` seconds.
    fn follow_head(&mut self, animated: Vec3, bob: f32, dt: f32) -> Vec3 {
        let steady = self.steady_head.map_or(animated, |steady| {
            let followed = steady.lerp(animated, 1.0 - ops::exp(-STEADY_SPEED * dt));
            animated + (followed - animated).clamp_length_max(MAX_STEADYING)
        });
        self.steady_head = Some(steady);
        steady.lerp(animated, bob.clamp(0.0, 1.0))
    }
}

/// Where the camera is, from the head's bone, in the space of a player looking `pitch` radians
/// up (negative: down): on the sphere around the head, forward, a little higher as the player
/// looks up and lower as it looks down. Guns are aimed from there too (see `held_items`), so that
/// they're seen where the others see them.
pub(super) fn eye_offset(pitch: f32) -> Vec3 {
    let follows = if pitch > 0.0 {
        SPHERE_FOLLOWS_PITCH_UP
    } else {
        SPHERE_FOLLOWS_PITCH_DOWN
    };
    let (sin, cos) = ops::sin_cos(pitch * follows);
    SPHERE_CENTER + Vec3::new(0.0, sin, -cos) * SPHERE_RADIUS
}

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<CameraShake>();
    app.add_systems(OnEnter(AppState::InGame), spawn_camera);
    app.add_systems(OnEnter(GameState::Playing), grab_cursor);
    app.add_systems(OnExit(GameState::Playing), release_cursor);
    // In PreUpdate, so that inputs sent this frame use the camera's latest orientation.
    app.add_systems(
        PreUpdate,
        look.after(InputSystems)
            .run_if(in_state(GameState::Playing)),
    );
    // Once the clips, the gestures and the arms have posed the head, before it's propagated.
    app.add_systems(
        PostUpdate,
        follow_local_player
            .run_if(resource_exists::<Arena>)
            .in_set(PresentationSystems::Camera)
            .after(ArmPoseSystems),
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
    mut target: Single<&mut RenderTarget, With<PlayerCamera>>,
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
            near: NEAR_PLANE,
            far: 3000.0,
            ..default()
        }),
        PlayerCamera::default(),
        // Positioned sounds are heard from the camera.
        SpatialListener::new(0.3),
        Transform::default(),
    ));
    // Batched on the CPU rather than driven from the GPU: for a scene this small, Bevy's GPU
    // preprocessing (compute passes, bind groups made every frame, indirect draws) cost more than
    // it saved. On an Iris Xe it drew a quarter more frames. Only when spawning, as Bevy asks.
    camera.insert((NoIndirectDrawing, press()));
}

pub(super) fn look(
    motion: Res<AccumulatedMouseMotion>,
    gamepads: Query<&Gamepad>,
    time: Res<Time>,
    wheel: Res<ItemWheel>,
    settings: Res<Settings>,
    mut camera: Single<&mut PlayerCamera>,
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

/// Where a bone is in the space of the player: `chain` goes from the character's model (a child
/// of the player) down to the bone.
pub(super) fn compose(
    transforms: &Query<&Transform, Without<PlayerCamera>>,
    chain: impl IntoIterator<Item = Entity>,
) -> Option<Transform> {
    chain
        .into_iter()
        .try_fold(Transform::IDENTITY, |space, entity| {
            Some(space.mul_transform(*transforms.get(entity).ok()?))
        })
}

fn follow_local_player(
    time: Res<Time>,
    arena: Res<Arena>,
    settings: Res<Settings>,
    mut shake: ResMut<CameraShake>,
    camera: Single<(&mut PlayerCamera, &mut Transform)>,
    player: Query<
        (&Transform, &BodyHeight, &Life, Option<&GestureBones>),
        (LocalPlayer, Without<PlayerCamera>),
    >,
    bodies: Query<(&Corpse, &PropKind, &Transform), Without<PlayerCamera>>,
    transforms: Query<&Transform, Without<PlayerCamera>>,
) {
    let (mut camera, mut transform) = camera.into_inner();
    let dt = time.delta_secs();
    *transform = match player.single() {
        // While dead or downed, the player looks from its body, on the ground.
        Ok((_, _, life, _)) if !life.is_alive() => {
            let head = bodies.iter().find(|(corpse, kind, _)| {
                Some(corpse.id) == life.corpse()
                    && **kind == PropKind::Body(corpse.of.skeleton().head())
            });
            let at = head.map_or(transform.translation, |(.., head)| {
                let at = head.translation + Vec3::Y * ABOVE_DEAD_HEAD;
                at.with_y(at.y.max(arena.ground(at) + ABOVE_DEAD_HEAD))
            });
            Transform::from_translation(at).with_rotation(camera.rotation())
        }
        Ok((player, height, _, bones)) => {
            // The head's bone as the clips and gestures posed it; until the model is loaded,
            // where the eyes are.
            let animated = bones
                .and_then(|bones| {
                    let chain = bones.neck.parents.iter().copied();
                    compose(&transforms, chain.chain([bones.neck.bone, bones.head]))
                })
                .map_or(Vec3::Y * (height.0 - 0.2) - SPHERE_CENTER, |head| {
                    head.translation
                });
            // The body turns with the camera (see `first_person`): its space is the camera's yaw.
            let head = camera.follow_head(animated, settings.gameplay.head_bob, dt);
            camera.feet = player.translation;
            camera.transform(player.translation, player.rotation, head)
        }
        // Until our player spawns, from the arena's center.
        Err(_) => {
            let eye = player::eye_position(Vec3::ZERO, default());
            Transform::from_translation(eye).with_rotation(camera.rotation())
        }
    };
    transform.translation += shake.advance(dt);
}

/// Zooms in while the aim button is held (and only while playing: not in the pause menu).
fn aim(
    time: Res<Time>,
    buttons: Res<ButtonInput<InputButton>>,
    settings: Res<Settings>,
    state: Res<State<GameState>>,
    mut camera: Single<&mut PlayerCamera>,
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

fn apply_video_settings(settings: Res<Settings>, camera: Single<(&PlayerCamera, &mut Projection)>) {
    let (camera, mut projection) = camera.into_inner();
    let fov = field_of_view(settings.video.field_of_view, camera.zoom);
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

    #[test]
    fn aiming_narrows_the_view_smoothly() {
        assert_eq!(field_of_view(45.0, 0.0), 45f32.to_radians());
        assert!((field_of_view(45.0, 1.0) - 36f32.to_radians()).abs() < 1e-5);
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

    /// Every way the player can look, up and down.
    fn pitches() -> impl Iterator<Item = f32> {
        (0..=40).map(|i| PITCH_RANGE.0 + (PITCH_RANGE.1 - PITCH_RANGE.0) * i as f32 / 40.0)
    }

    #[test]
    fn the_camera_looks_where_the_player_looks() {
        for yaw in [0.0, 1.0, -2.5] {
            for pitch in pitches() {
                let camera = PlayerCamera {
                    yaw,
                    pitch,
                    ..default()
                };
                let facing = Quat::from_rotation_y(yaw);
                let transform = camera.transform(Vec3::new(3.0, 61.0, -2.0), facing, Vec3::Y);
                let expected = Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0) * Vec3::NEG_Z;
                assert!(transform.forward().distance(expected) < 1e-5);
            }
        }
    }

    /// The distance from `point` to the segment from `a` to `b`.
    fn to_segment(point: Vec3, a: Vec3, b: Vec3) -> f32 {
        let t = ((point - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
        point.distance(a + (b - a) * t)
    }

    #[test]
    fn the_camera_stays_out_of_the_neck_the_shoulders_and_the_chest() {
        // The character's rest pose, in the space of the player (from its model, at the players'
        // size): the head's bone on top of the neck, the shoulders, and the chest, as capsules a
        // little thicker than the body.
        let size = player::SIZE;
        let head = Vec3::new(0.0, 1.69, 0.04) * size;
        let neck = (Vec3::new(0.0, 1.64, 0.05) * size, head);
        let shoulders = (
            Vec3::new(-0.2, 1.55, 0.06) * size,
            Vec3::new(0.2, 1.55, 0.06) * size,
        );
        let chest = (
            Vec3::new(0.0, 1.0, 0.02) * size,
            Vec3::new(0.0, 1.45, 0.04) * size,
        );
        for pitch in pitches() {
            let camera = PlayerCamera { pitch, ..default() };
            let eye = camera
                .transform(Vec3::ZERO, Quat::IDENTITY, head)
                .translation;
            assert!(
                to_segment(eye, neck.0, neck.1) > 0.1 * size,
                "{pitch}: {eye}"
            );
            assert!(
                to_segment(eye, shoulders.0, shoulders.1) > 0.12 * size,
                "{pitch}: {eye}"
            );
            assert!(
                to_segment(eye, chest.0, chest.1) > 0.2 * size,
                "{pitch}: {eye}"
            );
        }
    }

    #[test]
    fn looking_down_brings_the_camera_forward_over_the_chest() {
        let at = |pitch| {
            let camera = PlayerCamera { pitch, ..default() };
            camera.offset()
        };
        let (ahead, down) = (at(0.0), at(PITCH_RANGE.0));
        // Forward is -Z.
        assert!(down.z < -0.12 && down.y > ahead.y - 0.05, "{ahead} {down}");
        // Looking up, the camera rises over the forehead, and stays in front of it.
        let up = at(PITCH_RANGE.1);
        assert!(up.y > ahead.y && up.z < -0.05, "{up}");
    }

    #[test]
    fn the_head_bob_is_taken_off_as_much_as_asked_but_crouching_is_followed() {
        let mut camera = PlayerCamera::default();
        let rest = Vec3::Y * 1.69;
        camera.follow_head(rest, 0.0, 1.0 / 60.0);
        // A bob of 3 cm, once: steadied fully, the camera barely moves; at full bob, it follows.
        let bobbed = rest + Vec3::Y * 0.03;
        let steady = camera.follow_head(bobbed, 0.0, 1.0 / 60.0);
        assert!((steady.y - rest.y).abs() < 0.01, "{steady}");
        let mut full = PlayerCamera::default();
        full.follow_head(rest, 1.0, 1.0 / 60.0);
        assert_eq!(full.follow_head(bobbed, 1.0, 1.0 / 60.0), bobbed);
        // Crouching drops the head half a meter: the camera is never further than the steadying.
        let crouched = rest - Vec3::Y * 0.5;
        let followed = camera.follow_head(crouched, 0.0, 1.0 / 60.0);
        assert!(
            followed.distance(crouched) <= MAX_STEADYING + 1e-5,
            "{followed}"
        );
    }
}
