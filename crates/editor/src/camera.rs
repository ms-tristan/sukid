//! The editor's camera, with the controls of a 3D tool.
//!
//! | Input | Action |
//! | --- | --- |
//! | Right mouse button held | look around; `W` `A` `S` `D` fly, `Q` `E` down and up |
//! | `Space` + left button | look around, as with the right one (a pad has no right button) |
//! | Middle mouse button (or `Alt` + left) | orbit around the point under the mouse |
//! | `Shift` + middle mouse button (or `Alt` + `Shift` + left) | pan |
//! | `Shift` while flying | faster |
//! | Wheel | zoom towards the point under the mouse (the fly speed while looking) |
//! | Arrow keys | pan along the ground |
//! | `F` / `Home` / `T` | frame the selection / the whole map / look straight down |

use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;
use bevy::render::view::{DebandDither, Tonemapping};
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use bevy_egui::PrimaryEguiContext;
use core::f32::consts::FRAC_PI_2;
use sukid_client::scene::Viewer;

use crate::document::Document;
use crate::picking::ground_hit;
use crate::state::{Cursor, Modifiers, Selected, UiState};

/// How far the camera can look up or down, in radians: never quite straight, so that "up" stays
/// defined.
const PITCH_LIMIT: f32 = FRAC_PI_2 - 0.02;
/// Radians turned per pixel of mouse movement.
const LOOK_SPEED: f32 = 0.003;
/// How much of the distance to the target one notch of the wheel covers.
const ZOOM_STEP: f32 = 0.15;
/// The closest the camera gets to what it zooms towards, in meters.
const MIN_DISTANCE: f32 = 1.5;
/// How far ahead the camera orbits and zooms when the mouse points at the sky, in meters.
const SKY_DISTANCE: f32 = 60.0;
/// How fast the arrow keys pan, in view heights per second.
const ARROW_SPEED: f32 = 0.9;
/// How the camera looks down when it frames something, in radians.
const FRAMING_PITCH: f32 = -0.75;
/// The shape of the window before it exists: wider than tall.
const DEFAULT_ASPECT: f32 = 1.6;

/// The camera of the editor: where it is and where it looks.
#[derive(Component, Debug)]
pub struct EditorCamera {
    yaw: f32,
    pitch: f32,
    /// Fly speed, in meters per second.
    speed: f32,
    motion: Option<Drag>,
}

/// A drag of the mouse that moves the camera, and the button that holds it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Drag {
    button: MouseButton,
    kind: Kind,
}

/// What a drag does to the camera.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Look,
    Orbit { pivot: Vec3 },
    Pan { distance: f32 },
}

impl EditorCamera {
    fn rotation(&self) -> Quat {
        Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, 0.0)
    }

    /// Turns the camera, keeping it within what "up" allows.
    fn turn(&mut self, yaw: f32, pitch: f32) {
        self.yaw = yaw;
        self.pitch = pitch.clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }

    /// Whether the mouse is moving the camera: what is under it isn't clicked.
    pub fn is_moving(&self) -> bool {
        self.motion.is_some()
    }
}

/// A request to move the camera somewhere, from a menu or a key.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraRequest {
    /// Show all of the map.
    FrameMap,
    /// Come close to what is selected.
    FrameSelection,
    /// Look straight down at what is in the middle of the view.
    TopView,
}

pub(super) fn plugin(app: &mut App) {
    app.add_message::<CameraRequest>();
    app.add_systems(Startup, spawn_camera);
    app.add_systems(Update, frame_at_start);
    app.add_systems(
        Update,
        (answer_requests, navigate.after(crate::interaction::aim)).chain(),
    );
}

fn spawn_camera(document: Res<Document>, mut commands: Commands) {
    let camera = EditorCamera {
        yaw: 0.0,
        pitch: FRAMING_PITCH,
        speed: 30.0,
        motion: None,
    };
    let transform = framing(
        &camera,
        map_center(&document),
        map_radius(&document),
        DEFAULT_ASPECT,
    );
    commands.spawn((
        Name::new("Editor camera"),
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection {
            far: 5_000.0,
            ..default()
        }),
        // As in the game: the world's light is in its materials (see the client's `render`).
        Tonemapping::None,
        DebandDither::Disabled,
        Msaa::Off,
        // The interface is drawn by this camera, and no other: the thumbnail studio's is gone
        // after a few seconds.
        PrimaryEguiContext,
        Viewer,
        transform,
        camera,
    ));
}

fn map_center(document: &Document) -> Vec3 {
    Vec3::new(0.0, document.ground(Vec2::ZERO), 0.0)
}

fn map_radius(document: &Document) -> f32 {
    document.map.half_extent.length()
}

/// Where the camera stands to see a sphere of `radius` around `center` in a window of this
/// `aspect` (width over height), looking along the camera's yaw and the framing pitch.
fn framing(camera: &EditorCamera, center: Vec3, radius: f32, aspect: f32) -> Transform {
    let rotation = Quat::from_euler(EulerRot::YXZ, camera.yaw, FRAMING_PITCH, 0.0);
    // The view is narrower than it is tall when the window is: the narrower one decides.
    let half_height = PerspectiveProjection::default().fov / 2.0;
    let half_view = (half_height.tan() * aspect.min(1.0)).atan();
    let distance = (radius / half_view.sin()).max(MIN_DISTANCE * 4.0);
    Transform::from_translation(center - rotation * Vec3::NEG_Z * distance).with_rotation(rotation)
}

/// How many meters one pixel covers at `distance`, for a view `fov` radians tall that is
/// `height` pixels tall.
pub fn meters_per_pixel(distance: f32, fov: f32, height: f32) -> f32 {
    2.0 * distance * (fov / 2.0).tan() / height.max(1.0)
}

/// The camera after orbiting around `pivot` by the given angles.
fn orbit(position: Vec3, pivot: Vec3, yaw: f32, pitch: f32) -> (f32, f32, Vec3) {
    let distance = position.distance(pivot);
    let pitch = pitch.clamp(-PITCH_LIMIT, PITCH_LIMIT);
    let rotation = Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0);
    (yaw, pitch, pivot - rotation * Vec3::NEG_Z * distance)
}

/// How far the camera moves to pan by `pixels` at `distance`.
fn pan(rotation: Quat, pixels: Vec2, meters_per_pixel: f32) -> Vec3 {
    (rotation * Vec3::NEG_X * pixels.x + rotation * Vec3::Y * pixels.y) * meters_per_pixel
}

/// The camera after moving towards `target` by `notches` of the wheel (positive: closer), never
/// closer than [`MIN_DISTANCE`] and never past it.
fn zoom(position: Vec3, target: Vec3, notches: f32) -> Vec3 {
    let to_target = target - position;
    let distance = to_target.length();
    if distance < 1e-3 {
        return position;
    }
    let step = (notches * ZOOM_STEP).clamp(-0.9, 0.5);
    let travel = distance * step;
    let travel = if travel > 0.0 {
        travel.min((distance - MIN_DISTANCE).max(0.0))
    } else {
        travel
    };
    position + to_target / distance * travel
}

/// How many frames after the start the map is framed again: by then the window has the size the
/// desktop gave it, which the first frame doesn't know.
const FRAME_AFTER: u32 = 10;

fn frame_at_start(mut frames: Local<u32>, mut requests: MessageWriter<CameraRequest>) {
    *frames += 1;
    if *frames == FRAME_AFTER {
        requests.write(CameraRequest::FrameMap);
    }
}

/// Moves the camera where a menu or a key asks.
fn answer_requests(
    mut requests: MessageReader<CameraRequest>,
    document: Res<Document>,
    selected: Res<Selected>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut camera: Single<(&mut EditorCamera, &mut Transform)>,
) {
    let aspect = window.width() / window.height().max(1.0);
    let (state, transform) = &mut *camera;
    for request in requests.read() {
        match request {
            CameraRequest::FrameMap => {
                **transform = framing(state, map_center(&document), map_radius(&document), aspect);
                state.pitch = FRAMING_PITCH;
            }
            CameraRequest::FrameSelection => {
                // Nothing selected: show everything.
                let (center, radius) = document.bounds(selected.items()).map_or_else(
                    || (map_center(&document), map_radius(&document)),
                    |(center, reach)| (center, reach.max(4.0) * 1.2),
                );
                **transform = framing(state, center, radius, aspect);
                state.pitch = FRAMING_PITCH;
            }
            CameraRequest::TopView => {
                let pivot = pivot_ahead(&document, transform);
                let (yaw, pitch, position) =
                    orbit(transform.translation, pivot, state.yaw, -PITCH_LIMIT);
                state.turn(yaw, pitch);
                transform.translation = position;
                transform.rotation = state.rotation();
            }
        }
    }
}

/// The point the camera looks at: where the middle of the view meets the ground, or somewhere
/// ahead when it looks at the sky.
fn pivot_ahead(document: &Document, transform: &Transform) -> Vec3 {
    let ray = Ray3d::new(transform.translation, transform.forward());
    ground_hit(document.map.terrain.as_ref(), ray)
        .unwrap_or_else(|| transform.translation + *transform.forward() * SKY_DISTANCE)
}

/// What the camera reads of the keyboard and the mouse in a frame.
struct Input<'a> {
    mouse: &'a ButtonInput<MouseButton>,
    keys: &'a ButtonInput<KeyCode>,
    /// How far the mouse moved, in pixels, and how many notches the wheel turned.
    delta: Vec2,
    scroll: f32,
    over_ui: bool,
    typing: bool,
    modifiers: Modifiers,
    /// The duration of the frame, in seconds.
    dt: f32,
}

impl Input<'_> {
    fn pressed_just(&self, button: MouseButton) -> bool {
        !self.over_ui && self.mouse.just_pressed(button)
    }
}

/// How the view is projected: what a pixel covers.
struct Lens {
    fov: f32,
    height: f32,
}

fn navigate(
    mut camera: Single<(&mut EditorCamera, &mut Transform, &Projection)>,
    mut cursor_options: Single<&mut CursorOptions, With<PrimaryWindow>>,
    window: Single<&Window, With<PrimaryWindow>>,
    document: Res<Document>,
    cursor: Res<Cursor>,
    ui: Res<UiState>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    time: Res<Time<Real>>,
) {
    let (state, transform, projection) = &mut *camera;
    let input = Input {
        mouse: &mouse,
        keys: &keys,
        delta: motion.delta,
        scroll: scroll.delta.y,
        over_ui: ui.over_ui,
        typing: ui.typing,
        modifiers: Modifiers::read(&keys),
        dt: time.delta_secs().min(0.1),
    };
    let lens = Lens {
        fov: match projection {
            Projection::Perspective(perspective) => perspective.fov,
            _ => PerspectiveProjection::default().fov,
        },
        height: window.height(),
    };
    // Where a drag would turn or zoom: under the mouse, else ahead.
    let target = pivot_under_mouse(&document, transform, &cursor);

    start_drag(
        state,
        &input,
        transform.translation.distance(target),
        target,
    );
    if state
        .motion
        .is_some_and(|drag| !input.mouse.pressed(drag.button))
    {
        state.motion = None;
    }
    capture_cursor(&mut cursor_options, state.motion.is_some());

    match state.motion.map(|drag| drag.kind) {
        Some(Kind::Look) => look(state, transform, &input),
        Some(Kind::Orbit { pivot }) => turn_around(state, transform, pivot, &input),
        Some(Kind::Pan { distance }) => {
            let rotation = transform.rotation;
            let scale = meters_per_pixel(distance, lens.fov, lens.height);
            transform.translation += pan(rotation, input.delta, scale);
        }
        None => {
            if !input.over_ui && input.scroll != 0.0 {
                transform.translation = zoom(transform.translation, target, input.scroll);
            }
            let distance = pivot_ahead(&document, transform).distance(transform.translation);
            glide(state, transform, &input, distance);
        }
    }
}

/// Starts the drag a button press asks for, if it asks for one: right to look, middle to orbit
/// (with Shift, to pan), left with Alt to orbit.
fn start_drag(state: &mut EditorCamera, input: &Input<'_>, distance: f32, target: Vec3) {
    let orbit = Kind::Orbit { pivot: target };
    state.motion = if input.pressed_just(MouseButton::Right) {
        Some(Drag {
            button: MouseButton::Right,
            kind: Kind::Look,
        })
    } else if input.pressed_just(MouseButton::Middle) {
        let kind = if input.modifiers.shift {
            Kind::Pan { distance }
        } else {
            orbit
        };
        Some(Drag {
            button: MouseButton::Middle,
            kind,
        })
    } else if input.modifiers.alt && input.pressed_just(MouseButton::Left) {
        // The same as the middle button, for a pad that has only one.
        let kind = if input.modifiers.shift {
            Kind::Pan { distance }
        } else {
            orbit
        };
        Some(Drag {
            button: MouseButton::Left,
            kind,
        })
    } else if looks_with_left(input) && input.pressed_just(MouseButton::Left) {
        Some(Drag {
            button: MouseButton::Left,
            kind: Kind::Look,
        })
    } else {
        state.motion
    };
}

/// Space held: the left button looks round, as the right one does (for a pad without one).
fn looks_with_left(input: &Input<'_>) -> bool {
    !input.typing && input.keys.pressed(KeyCode::Space)
}

/// The cursor is held still and hidden while the mouse moves the view.
fn capture_cursor(options: &mut CursorOptions, dragging: bool) {
    let (grab, visible) = if dragging {
        (CursorGrabMode::Locked, false)
    } else {
        (CursorGrabMode::None, true)
    };
    if options.grab_mode != grab {
        options.grab_mode = grab;
    }
    if options.visible != visible {
        options.visible = visible;
    }
}

/// Right button held: the mouse looks around, the keys fly, the wheel sets the speed.
fn look(state: &mut EditorCamera, transform: &mut Transform, input: &Input<'_>) {
    let yaw = state.yaw - input.delta.x * LOOK_SPEED;
    let pitch = state.pitch - input.delta.y * LOOK_SPEED;
    state.turn(yaw, pitch);
    transform.rotation = state.rotation();
    if input.scroll != 0.0 {
        state.speed = (state.speed * 1.2_f32.powf(input.scroll)).clamp(2.0, 600.0);
    }
    if !input.typing {
        let fast = if input.modifiers.shift { 4.0 } else { 1.0 };
        let direction = fly_direction(input.keys, transform.rotation);
        transform.translation += direction * state.speed * fast * input.dt;
    }
}

/// Orbiting: the mouse turns the view round `pivot`.
fn turn_around(
    state: &mut EditorCamera,
    transform: &mut Transform,
    pivot: Vec3,
    input: &Input<'_>,
) {
    let (yaw, pitch, position) = orbit(
        transform.translation,
        pivot,
        state.yaw - input.delta.x * LOOK_SPEED,
        state.pitch - input.delta.y * LOOK_SPEED,
    );
    state.turn(yaw, pitch);
    transform.translation = position;
    transform.rotation = state.rotation();
}

/// The arrow keys pan along the ground, whatever the view's pitch, at a speed that follows how
/// far the camera is from what it looks at.
fn glide(state: &EditorCamera, transform: &mut Transform, input: &Input<'_>, distance: f32) {
    if input.typing {
        return;
    }
    let flat = Quat::from_rotation_y(state.yaw);
    let mut direction = Vec3::ZERO;
    for (key, to) in [
        (KeyCode::ArrowUp, Vec3::NEG_Z),
        (KeyCode::ArrowDown, Vec3::Z),
        (KeyCode::ArrowLeft, Vec3::NEG_X),
        (KeyCode::ArrowRight, Vec3::X),
    ] {
        if input.keys.pressed(key) {
            direction += flat * to;
        }
    }
    let fast = if input.modifiers.shift { 3.0 } else { 1.0 };
    transform.translation +=
        direction.normalize_or_zero() * distance * ARROW_SPEED * fast * input.dt;
}

/// The direction the fly keys ask for, in the world.
fn fly_direction(keys: &ButtonInput<KeyCode>, rotation: Quat) -> Vec3 {
    let mut direction = Vec3::ZERO;
    for (key, to) in [
        (KeyCode::KeyW, Vec3::NEG_Z),
        (KeyCode::KeyS, Vec3::Z),
        (KeyCode::KeyA, Vec3::NEG_X),
        (KeyCode::KeyD, Vec3::X),
    ] {
        if keys.pressed(key) {
            direction += rotation * to;
        }
    }
    if keys.pressed(KeyCode::KeyE) {
        direction += Vec3::Y;
    }
    if keys.pressed(KeyCode::KeyQ) {
        direction -= Vec3::Y;
    }
    direction.normalize_or_zero()
}

/// The point the mouse points at on the ground, or a point ahead of the camera when it points at
/// the sky (or when the mouse is outside the window).
fn pivot_under_mouse(document: &Document, transform: &Transform, cursor: &Cursor) -> Vec3 {
    cursor
        .ground
        .unwrap_or_else(|| pivot_ahead(document, transform))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera() -> EditorCamera {
        EditorCamera {
            yaw: 0.0,
            pitch: -0.5,
            speed: 30.0,
            motion: None,
        }
    }

    #[test]
    fn orbiting_keeps_the_distance_and_looks_at_the_pivot() {
        let state = camera();
        let pivot = Vec3::new(10.0, 0.0, -5.0);
        let position = pivot - state.rotation() * Vec3::NEG_Z * 40.0;
        let (yaw, pitch, moved) = orbit(position, pivot, 1.2, -0.9);
        assert!((moved.distance(pivot) - 40.0).abs() < 1e-3);
        let rotation = Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0);
        let looking_at = moved + rotation * Vec3::NEG_Z * 40.0;
        assert!(looking_at.distance(pivot) < 1e-3, "{looking_at}");
    }

    #[test]
    fn the_view_never_flips_over() {
        let (_, pitch, _) = orbit(Vec3::new(0.0, 10.0, 10.0), Vec3::ZERO, 0.0, 9.0);
        assert!(pitch <= PITCH_LIMIT);
        let (_, pitch, _) = orbit(Vec3::new(0.0, 10.0, 10.0), Vec3::ZERO, 0.0, -9.0);
        assert!(pitch >= -PITCH_LIMIT);
        let mut turned = camera();
        turned.turn(0.0, -99.0);
        assert_eq!(turned.pitch, -PITCH_LIMIT);
    }

    #[test]
    fn panning_follows_the_mouse_across_the_view() {
        let rotation = Quat::IDENTITY;
        // Dragging right moves the world right: the camera goes left.
        let moved = pan(rotation, Vec2::new(10.0, 0.0), 0.5);
        assert_eq!(moved, Vec3::new(-5.0, 0.0, 0.0));
        // Dragging down moves the world down: the camera goes up.
        let moved = pan(rotation, Vec2::new(0.0, 10.0), 0.5);
        assert_eq!(moved, Vec3::new(0.0, 5.0, 0.0));
    }

    #[test]
    fn a_pixel_covers_more_ground_the_further_it_is() {
        let near = meters_per_pixel(10.0, 0.8, 1000.0);
        let far = meters_per_pixel(100.0, 0.8, 1000.0);
        assert!((far / near - 10.0).abs() < 1e-3);
    }

    #[test]
    fn zooming_goes_towards_the_target_and_stops_short_of_it() {
        let from = Vec3::new(0.0, 50.0, 50.0);
        let target = Vec3::ZERO;
        let closer = zoom(from, target, 1.0);
        assert!(closer.distance(target) < from.distance(target));
        // On the line to the target.
        assert!(closer.cross(from).length() < 1e-2);
        // Many notches never reach it.
        let mut at = from;
        for _ in 0..200 {
            at = zoom(at, target, 3.0);
        }
        assert!(at.distance(target) >= MIN_DISTANCE - 1e-3);
        // Zooming out goes away from it.
        assert!(zoom(from, target, -1.0).distance(target) > from.distance(target));
    }

    #[test]
    fn framing_a_narrow_window_stands_further_back() {
        let state = camera();
        let centre = Vec3::ZERO;
        let wide = framing(&state, centre, 100.0, 1.6)
            .translation
            .distance(centre);
        let narrow = framing(&state, centre, 100.0, 0.5)
            .translation
            .distance(centre);
        assert!(narrow > wide * 1.5, "{narrow} vs {wide}");
    }

    #[test]
    fn framing_shows_the_whole_sphere() {
        let state = camera();
        let transform = framing(&state, Vec3::new(5.0, 0.0, 5.0), 100.0, 1.6);
        let half_view = PerspectiveProjection::default().fov / 2.0;
        let distance = transform.translation.distance(Vec3::new(5.0, 0.0, 5.0));
        assert!(distance * half_view.sin() >= 100.0 - 1e-2);
        // And looks at it.
        let ahead = transform.translation + *transform.forward() * distance;
        assert!(ahead.distance(Vec3::new(5.0, 0.0, 5.0)) < 1e-2);
    }
}
