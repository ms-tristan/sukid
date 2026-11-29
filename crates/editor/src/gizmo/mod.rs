//! The handles on the selected thing, to move, turn and resize it with the mouse.
//!
//! Three modes, as in most 3D tools: *Move* (arrows along the ground axes, a square for both at
//! once, an arrow up for props), *Rotate* (a ring with a handle) and *Scale* (the ends of a row
//! of houses, the edges and corners of a block of rooftops). What can't move, turn or scale says
//! so: see [`limitation`].
//!
//! - [`layout`]: which handles a selection has, and where.
//! - [`drag`]: what dragging one does, as plain functions of the document.
//! - this module: grabbing handles with the mouse, and drawing them.

mod drag;
mod layout;
mod paint;

pub use layout::{Handle, limitation};

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::camera::{EditorCamera, meters_per_pixel};
use crate::document::Document;
use crate::state::{Cursor, Grid, Selected, Status, Tool, UiState};
use drag::Grab;

/// How far a handle is from the middle of its thing, on screen, in pixels.
const REACH_PIXELS: f32 = 96.0;
/// How close the mouse must be to a handle to take it, in pixels.
const GRAB_PIXELS: f32 = 14.0;

/// The gizmo group of the handles, drawn over everything: a handle inside a big building must
/// still be seen, and so grabbed.
#[derive(Default, Reflect, GizmoConfigGroup)]
pub struct HandleGizmos;

/// How wide the handles' lines are, in pixels.
const HANDLE_LINE_WIDTH: f32 = 3.0;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Gizmo>();
    app.init_gizmo_group::<HandleGizmos>();
    app.add_systems(Startup, draw_handles_on_top);
    app.add_systems(
        Update,
        (handles, paint::draw)
            .chain()
            .after(crate::interaction::aim),
    );
}

/// Makes the handles' lines wide, and visible through whatever is in front of them.
fn draw_handles_on_top(mut store: ResMut<GizmoConfigStore>) {
    let (config, _) = store.config_mut::<HandleGizmos>();
    // The least depth bias there is: in front of everything.
    config.depth_bias = -1.0;
    config.line.width = HANDLE_LINE_WIDTH;
}

/// What the handles do. `Select` has none: it is for looking round and picking things, without
/// any risk of moving one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Select,
    Move,
    Rotate,
    Scale,
}

impl Mode {
    pub const ALL: [Self; 4] = [Self::Select, Self::Move, Self::Rotate, Self::Scale];

    pub fn label(self) -> &'static str {
        match self {
            Self::Select => "Select",
            Self::Move => "Move",
            Self::Rotate => "Rotate",
            Self::Scale => "Scale",
        }
    }

    /// The letter of the key that picks it.
    pub fn key(self) -> char {
        match self {
            Self::Select => 'Q',
            Self::Move => 'W',
            Self::Rotate => 'E',
            Self::Scale => 'R',
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Select => {
                "Click to select, Shift+click to add, drag a box round several. Nothing moves."
            }
            Self::Move => {
                "Drag the arrows to move along an axis, the square to move freely; props also \
                 have an arrow up."
            }
            Self::Rotate => {
                "Drag the green handle round the ring to turn it (hold Alt for any angle)."
            }
            Self::Scale => {
                "Drag the white handles to resize a row of houses or a block of rooftops."
            }
        }
    }
}

/// The gizmo's state: its mode, the handle under the mouse, and the one being dragged.
#[derive(Resource, Debug, Default)]
pub struct Gizmo {
    pub mode: Mode,
    hovered: Option<Handle>,
    active: Option<Grab>,
    /// Tells one drag from the next, for the undo history.
    presses: u64,
}

impl Gizmo {
    /// A handle is under the mouse or being dragged: the click is its.
    pub fn busy(&self) -> bool {
        self.hovered.is_some() || self.active.is_some()
    }

    /// The handle under the mouse, or being dragged.
    pub fn handle(&self) -> Option<Handle> {
        self.active
            .as_ref()
            .map(|grab| grab.handle)
            .or(self.hovered)
    }
}

/// How big the handles' arms are in the world, so that they keep their size on screen.
fn arm(camera: &Camera, transform: &GlobalTransform, projection: &Projection, at: Vec3) -> f32 {
    let fov = match projection {
        Projection::Perspective(perspective) => perspective.fov,
        _ => PerspectiveProjection::default().fov,
    };
    let height = camera.logical_viewport_size().map_or(1.0, |size| size.y);
    let distance = transform.translation().distance(at).max(1.0);
    meters_per_pixel(distance, fov, height) * REACH_PIXELS
}

/// Grabs, drags and drops handles (of one thing, or of a group).
pub(crate) fn handles(
    mut gizmo: ResMut<Gizmo>,
    mut document: ResMut<Document>,
    mut status: ResMut<Status>,
    selected: Res<Selected>,
    tool: Res<Tool>,
    cursor: Res<Cursor>,
    grid: Res<Grid>,
    ui: Res<UiState>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform, &Projection, &EditorCamera)>,
) {
    let (camera, transform, projection, editor_camera) = *camera;
    let gizmo = &mut *gizmo;
    if !mouse.pressed(MouseButton::Left) {
        gizmo.active = None;
    }
    let items = selected.items();
    let at = document.centroid(items).filter(|_| *tool == Tool::Select);
    let Some(at) = at else {
        gizmo.hovered = None;
        gizmo.active = None;
        return;
    };
    let arm = arm(camera, transform, projection, at);
    let specs = layout::specs(&document, items, gizmo.mode, arm);
    let project = |point: Vec3| camera.world_to_viewport(transform, point).ok();

    // Which handle is under the mouse.
    let pointing = !ui.over_ui && !editor_camera.is_moving();
    gizmo.hovered = None;
    if gizmo.active.is_none()
        && pointing
        && let Some(mouse_at) = window.cursor_position()
    {
        gizmo.hovered = layout::hovered(&specs, &project, mouse_at, GRAB_PIXELS);
    }

    // Picking one up.
    if mouse.just_pressed(MouseButton::Left)
        && let Some(handle) = gizmo.hovered
        && let Some(ray) = cursor.ray
    {
        gizmo.presses += 1;
        gizmo.active = layout::grab(
            &document,
            handle,
            items,
            &specs,
            ray,
            transform.translation(),
            arm,
        )
        .map(|mut grab| {
            grab.press = gizmo.presses;
            grab
        });
    }

    // Dragging it.
    let Some(grab) = &mut gizmo.active else {
        return;
    };
    let Some(ray) = cursor
        .ray
        .filter(|_| grab.items.iter().all(|&item| document.contains(item)))
    else {
        return;
    };
    let Some(hit) = grab.point_under(&document, ray, transform.translation()) else {
        return;
    };
    let free_angle = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
    if let Some(edit) = drag::plan(grab, &document, hit, &grid, free_angle) {
        document.checkpoint_press(grab.press);
        if let drag::Edit::Turn { to, .. } = edit {
            grab.turned_to = to;
        }
        status.say(edit.apply(&mut document, &grab.items));
    }
}
