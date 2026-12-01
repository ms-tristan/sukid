//! The tools: what a click, a drag or a key does.

use bevy::input::keyboard::Key;
use bevy::input::mouse::MouseButton;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::brush::{Brush, Mode as BrushMode};
use crate::camera::{CameraRequest, EditorCamera};
use crate::catalog::{Entry, Gesture};
use crate::document::{Clipboard, Document, Selection};
use crate::document::{MIN_BLOCK, MIN_ROW};
use crate::gizmo::{Gizmo, Mode};
use crate::picking::{ground_hit, inside_box, pick};
use crate::state::{
    BrushSettings, Cursor, Grid, Modifiers, Selected, Status, StreetSide, Tool, Turn, UiState,
};
use sukid_shared::city::{Element, Rooftops, Row};

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Interaction>();
    app.add_systems(
        Update,
        (
            aim,
            (interact, shortcuts).chain().after(crate::gizmo::handles),
        )
            .chain(),
    );
}

/// What a gesture in progress holds.
#[derive(Resource, Default)]
pub struct Interaction {
    drag: Option<Drag>,
    /// The first click of something placed with two.
    pub corner: Option<Vec2>,
    /// A box being drawn on the screen, to select what is inside it.
    pub marquee: Option<Marquee>,
    stroking: bool,
    /// The press of the mouse button that is going on, for the undo history.
    press: u64,
}

/// A thing, or a group, being dragged by one of them.
struct Drag {
    /// The one that was taken: the group follows it.
    grabbed: Selection,
    /// From where the mouse points to where it is.
    offset: Vec2,
}

/// A box drawn on the screen, in pixels of the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marquee {
    pub start: Vec2,
    pub current: Vec2,
    /// The box adds to what is selected (Shift or Ctrl held), instead of replacing it.
    additive: bool,
}

impl Marquee {
    /// The corners of the box, whichever way it was drawn.
    pub fn corners(&self) -> (Vec2, Vec2) {
        (self.start.min(self.current), self.start.max(self.current))
    }
}

/// How small a box is a mere click, in pixels.
const CLICK_SLOP: f32 = 4.0;

/// Works out where the mouse points, and what is there.
pub(crate) fn aim(
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<EditorCamera>>,
    document: Res<Document>,
    ui: Res<UiState>,
    grid: Res<Grid>,
    tool: Res<Tool>,
    mut cursor: ResMut<Cursor>,
) {
    let (camera, transform) = *camera;
    cursor.ray = window
        .cursor_position()
        .filter(|_| !ui.over_ui)
        .and_then(|at| camera.viewport_to_world(transform, at).ok());
    cursor.ground = cursor
        .ray
        .and_then(|ray| ground_hit(document.map.terrain.as_ref(), ray));
    cursor.snapped = cursor.ground.map(|ground| {
        let at = grid.snapped(ground.xz());
        Vec3::new(at.x, document.ground(at), at.y)
    });
    cursor.hover = match (*tool, cursor.ray) {
        (Tool::Select, Some(ray)) => pick(&document, ray, cursor.ground),
        _ => None,
    };
}

/// Aims a row of houses: along the axis the mouse is furthest along from its start, facing the
/// map's middle (or away from it, flipped).
pub(crate) fn row_between(start: Vec2, to: Vec2, side: StreetSide) -> (Vec2, Vec2, Vec2) {
    let along_x = (to.x - start.x).abs() >= (to.y - start.y).abs();
    let end = if along_x {
        Vec2::new(to.x, start.y)
    } else {
        Vec2::new(start.x, to.y)
    };
    let middle = (start + end) / 2.0;
    let across = if along_x { Vec2::Y } else { Vec2::X };
    let towards_centre = if across.dot(-middle) >= 0.0 {
        across
    } else {
        -across
    };
    let facing = match side {
        StreetSide::Inwards => towards_centre,
        StreetSide::Outwards => -towards_centre,
    };
    (start, end, facing)
}

/// What the left mouse button is doing, in a frame.
#[derive(Clone, Copy, Debug)]
struct Button {
    /// It went down on the scene on this frame: a click for the tool in hand.
    pressed: bool,
    /// Numbers the press it belongs to, for the undo history.
    gesture: u64,
}

/// What a click, a drag, or the mouse button being held does, for the tool in hand.
fn interact(
    mut document: ResMut<Document>,
    mut selected: ResMut<Selected>,
    tool: Res<Tool>,
    mut state: ResMut<Interaction>,
    mut status: ResMut<Status>,
    mut brush_settings: ResMut<BrushSettings>,
    cursor: Res<Cursor>,
    gizmo: Res<Gizmo>,
    grid: Res<Grid>,
    ui: Res<UiState>,
    turn: Res<Turn>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform, &EditorCamera)>,
) {
    let (camera, camera_transform, orbit) = *camera;
    // A click that moves the camera (right button, or Alt with the left) isn't for the tools.
    let modifiers = Modifiers::read(&keys);
    // The keys that make the left button move the camera too.
    let space = keys.pressed(KeyCode::Space) && !ui.typing;
    let moving_camera =
        orbit.is_moving() || mouse.pressed(MouseButton::Right) || modifiers.alt || space;
    let pressed = mouse.just_pressed(MouseButton::Left) && !ui.over_ui && !moving_camera;
    let held = mouse.pressed(MouseButton::Left);
    if !held {
        state.drag = None;
        state.stroking = false;
        if let Some(marquee) = state.marquee.take() {
            finish_marquee(marquee, &document, &mut selected, camera, camera_transform);
        }
    }
    if pressed {
        state.press = document.next_press();
    }
    let button = Button {
        pressed,
        gesture: state.press,
    };

    match *tool {
        Tool::Select => {
            if button.pressed && !gizmo.busy() {
                click(
                    &mut state,
                    &mut selected,
                    &document,
                    &cursor,
                    &window,
                    modifiers.adds(),
                    gizmo.mode,
                );
            }
            drag_selection(
                &mut state,
                &mut document,
                &selected,
                &cursor,
                &grid,
                button.gesture,
            );
            if let Some(marquee) = &mut state.marquee
                && let Some(at) = window.cursor_position()
            {
                marquee.current = at;
            }
        }
        Tool::Place(entry) => {
            if let (true, Some(at)) = (button.pressed, cursor.snapped) {
                place(
                    entry,
                    at.xz(),
                    &turn,
                    &mut document,
                    &mut selected,
                    &mut state,
                    &mut status,
                );
            }
        }
        Tool::Terrain => {
            paint_terrain(
                &mut state,
                &mut document,
                &mut status,
                &mut brush_settings.0,
                &cursor,
                button,
                modifiers.ctrl,
                time.delta_secs(),
            );
        }
    }
}

/// The terrain tool: a stroke while the button is held, or with Ctrl a height picked for the
/// flattening brush.
fn paint_terrain(
    state: &mut Interaction,
    document: &mut Document,
    status: &mut Status,
    brush: &mut Brush,
    cursor: &Cursor,
    button: Button,
    picking_height: bool,
    seconds: f32,
) {
    let Some(ground) = cursor.ground else {
        return;
    };
    if button.pressed {
        if picking_height && brush.mode == BrushMode::Paint {
            if let Some(terrain) = &document.map.terrain {
                brush.surface = terrain.surface_at(ground.xz());
                status.say(format!("Painting {}", brush.surface.label()));
            }
        } else if picking_height {
            brush.height = ground.y;
            status.say(format!("Flatten height: {:.2} m", ground.y));
        } else {
            state.stroking = true;
            document.checkpoint_press(button.gesture);
        }
    }
    if state.stroking
        && let Some(terrain) = document.map.terrain.as_mut()
        && crate::brush::paint(terrain, brush, ground.xz(), seconds)
    {
        document.touch_city();
        // Painting leaves the relief alone: the props stay where they are.
        if brush.mode != BrushMode::Paint {
            document.touch_objects();
        }
    }
}

/// A click with the select tool: on a thing, it selects it (Shift or Ctrl toggles it in and out of
/// what is selected) and, in move mode, takes it to drag; on nothing, it starts a box.
fn click(
    state: &mut Interaction,
    selected: &mut Selected,
    document: &Document,
    cursor: &Cursor,
    window: &Window,
    additive: bool,
    mode: Mode,
) {
    let Some(hit) = cursor.hover else {
        state.marquee = window.cursor_position().map(|at| Marquee {
            start: at,
            current: at,
            additive,
        });
        return;
    };
    if additive {
        selected.toggle(hit);
    } else if !selected.contains(hit) {
        // Taking one of a group keeps the group: it all moves together.
        selected.select(hit);
    }
    // Only the move mode moves things: the select mode is for looking round without a risk.
    state.drag = cursor
        .ground
        .filter(|_| selected.contains(hit) && mode == Mode::Move)
        .and_then(|ground| {
            let at = document.position(hit)?;
            Some(Drag {
                grabbed: hit,
                offset: at.xz() - ground.xz(),
            })
        });
}

/// Moves what is selected with the mouse, while a thing of it is held.
fn drag_selection(
    state: &mut Interaction,
    document: &mut Document,
    selected: &Selected,
    cursor: &Cursor,
    grid: &Grid,
    gesture: u64,
) {
    let (Some(drag), Some(ground)) = (&state.drag, cursor.ground) else {
        return;
    };
    let Some(here) = document.position(drag.grabbed) else {
        return;
    };
    // Whatever it is, the thing held follows the grid by its middle.
    let by = grid.snapped(ground.xz() + drag.offset) - here.xz();
    if by != Vec2::ZERO {
        document.checkpoint_press(gesture);
        document.translate_many(selected.items(), by);
    }
}

/// Selects what the box holds. A box that is only a click selects nothing.
fn finish_marquee(
    marquee: Marquee,
    document: &Document,
    selected: &mut Selected,
    camera: &Camera,
    transform: &GlobalTransform,
) {
    let (min, max) = marquee.corners();
    if (max - min).max_element() < CLICK_SLOP {
        if !marquee.additive {
            selected.clear();
        }
        return;
    }
    let project = |point: Vec3| camera.world_to_viewport(transform, point).ok();
    let inside = inside_box(document, &project, min, max);
    if marquee.additive {
        for item in inside {
            selected.add(item);
        }
    } else {
        selected.replace(inside);
    }
}

/// Puts something on the map at `at`.
fn place(
    entry: Entry,
    at: Vec2,
    turn: &Turn,
    document: &mut Document,
    selected: &mut Selected,
    state: &mut Interaction,
    status: &mut Status,
) {
    match entry.gesture() {
        Gesture::Point => {
            document.checkpoint_now();
            let selection = match entry {
                Entry::Prop(kind) => document.add_prop(kind, at, turn.yaw),
                Entry::Creature(kind) => document.add_creature(kind, at, turn.yaw),
                Entry::PlayerSpawn => document.add_spawn(at),
                Entry::Model(n) => match document.add_imported(usize::from(n), at, turn.yaw) {
                    Some(selection) => selection,
                    None => {
                        status.complain("That model can't be read: import it again");
                        return;
                    }
                },
                _ => match entry.element(at, turn.yaw) {
                    // A part stands where it says: on the ground where it is put.
                    Some(Element::Part(mut part)) => {
                        part.at.y += document.ground(at);
                        document.add_element(Element::Part(part))
                    }
                    Some(element) => document.add_element(element),
                    None => return,
                },
            };
            selected.select(selection);
        }
        Gesture::Line => match state.corner.take() {
            None => state.corner = Some(at),
            Some(start) => {
                let (start, end, facing) = row_between(start, at, turn.street);
                if start.distance(end) < MIN_ROW {
                    status.complain(format!(
                        "A row needs at least {MIN_ROW} m: click further from its start"
                    ));
                    return;
                }
                document.checkpoint_now();
                let row = document.add_element(Element::Row(Row {
                    start,
                    end,
                    facing,
                    height: 0.0,
                }));
                selected.select(row);
            }
        },
        Gesture::Rectangle => match state.corner.take() {
            None => state.corner = Some(at),
            Some(corner) => {
                let (min, max) = (corner.min(at), corner.max(at));
                if (max - min).min_element() < MIN_BLOCK {
                    status.complain(format!("Rooftops need at least {MIN_BLOCK} m on each side"));
                    return;
                }
                document.checkpoint_now();
                let block = document.add_element(Element::Rooftops(Rooftops {
                    x0: min.x,
                    x1: max.x,
                    z0: min.y,
                    z1: max.y,
                    height: 0.0,
                }));
                selected.select(block);
            }
        },
        Gesture::Landmark => {}
    }
}

/// Whether the key printed with this letter was just pressed, whatever the keyboard layout: on
/// an AZERTY keyboard, Z is where a QWERTY one has W.
pub(crate) fn letter(keys: &ButtonInput<Key>, letter: char) -> bool {
    keys.get_just_pressed().any(|key| {
        matches!(key, Key::Character(typed)
            if typed.chars().all(|c| c.eq_ignore_ascii_case(&letter)) && !typed.is_empty())
    })
}

/// What the keys act on.
struct Keys<'a> {
    physical: &'a ButtonInput<KeyCode>,
    letters: &'a ButtonInput<Key>,
    modifiers: Modifiers,
}

impl Keys<'_> {
    fn letter(&self, wanted: char) -> bool {
        letter(self.letters, wanted)
    }
}

/// The keys.
fn shortcuts(
    mut document: ResMut<Document>,
    mut selected: ResMut<Selected>,
    mut tool: ResMut<Tool>,
    mut state: ResMut<Interaction>,
    mut turn: ResMut<Turn>,
    mut gizmo: ResMut<Gizmo>,
    mut status: ResMut<Status>,
    mut clipboard: ResMut<Clipboard>,
    mut brush_settings: ResMut<BrushSettings>,
    mut requests: MessageWriter<CameraRequest>,
    keys: Res<ButtonInput<KeyCode>>,
    letters: Res<ButtonInput<Key>>,
    mouse: Res<ButtonInput<MouseButton>>,
    ui: Res<UiState>,
) {
    if ui.typing || mouse.pressed(MouseButton::Right) {
        return;
    }
    let keys = Keys {
        physical: &keys,
        letters: &letters,
        modifiers: Modifiers::read(&keys),
    };
    // Whatever is gone from the document can't stay selected.
    selected.retain_valid(&document);
    if keys.modifiers.ctrl {
        control_keys(
            &keys,
            &mut document,
            &mut selected,
            &mut clipboard,
            &mut status,
        );
        return;
    }

    tool_keys(
        &keys,
        &mut tool,
        &mut gizmo,
        &mut turn,
        &mut state,
        &mut selected,
    );
    edit_keys(&keys, &mut document, &mut selected, &mut status);
    camera_keys(&keys, *tool, &mut turn, &mut requests);
    if *tool == Tool::Terrain {
        let brush = &mut brush_settings.0;
        if keys.physical.just_pressed(KeyCode::BracketLeft) {
            brush.radius = (brush.radius / 1.25).max(2.0);
        }
        if keys.physical.just_pressed(KeyCode::BracketRight) {
            brush.radius = (brush.radius * 1.25).min(120.0);
        }
    }
}

/// Undo, redo, duplicate, copy, paste and select all.
fn control_keys(
    keys: &Keys<'_>,
    document: &mut Document,
    selected: &mut Selected,
    clipboard: &mut Clipboard,
    status: &mut Status,
) {
    let shift = keys.modifiers.shift;
    if keys.letter('z') && !shift {
        undo_selection(document, selected, status);
    } else if keys.letter('y') || (shift && keys.letter('z')) {
        redo_selection(document, selected, status);
    } else if keys.letter('a') {
        selected.replace(document.everything());
    } else if keys.letter('d') && !selected.is_empty() {
        duplicate_selection(document, selected, status);
    } else if keys.letter('c') && !selected.is_empty() {
        copy_selection(document, selected, clipboard, status);
    } else if keys.letter('v') {
        paste_selection(document, selected, clipboard, status);
    }
}

/// Goes back one change. What was selected stays selected, if it is still on the map.
pub(crate) fn undo_selection(
    document: &mut Document,
    selected: &mut Selected,
    status: &mut Status,
) {
    let done = document.undo();
    selected.retain_valid(document);
    status.say(if done { "Undone" } else { "Nothing to undo" });
}

/// Does again the change that was undone (see [`undo_selection`]).
pub(crate) fn redo_selection(
    document: &mut Document,
    selected: &mut Selected,
    status: &mut Status,
) {
    let done = document.redo();
    selected.retain_valid(document);
    status.say(if done { "Redone" } else { "Nothing to redo" });
}

/// Copies what is selected, and selects the copies.
pub(crate) fn duplicate_selection(
    document: &mut Document,
    selected: &mut Selected,
    status: &mut Status,
) {
    document.checkpoint_now();
    let copied = document.copy_many(selected.items());
    if copied.is_empty() {
        status.complain("There is only one of it: it can't be copied");
    } else {
        selected.replace(document.paste_many(&copied, Vec2::splat(Clipboard::STEP)));
    }
}

/// Remembers what is selected, for [`paste_selection`]. The landmarks are left out: there is only
/// one of each.
pub(crate) fn copy_selection(
    document: &Document,
    selected: &Selected,
    clipboard: &mut Clipboard,
    status: &mut Status,
) {
    let copied = document.copy_many(selected.items());
    if copied.is_empty() {
        status.complain("There is only one of it: it can't be copied");
        return;
    }
    status.say(format!("{} copied", things(copied.len())));
    clipboard.set(copied);
}

/// Puts what was copied on the map, a little aside (a bit further each time, so that copies don't
/// pile up), and selects it.
pub(crate) fn paste_selection(
    document: &mut Document,
    selected: &mut Selected,
    clipboard: &mut Clipboard,
    status: &mut Status,
) {
    if clipboard.is_empty() {
        status.complain("Nothing copied yet: select something and press Ctrl+C");
        return;
    }
    document.checkpoint_now();
    let (copied, aside) = clipboard.next_paste();
    let pasted = document.paste_many(copied, aside);
    status.say(format!("{} pasted", things(pasted.len())));
    selected.replace(pasted);
}

/// "1 thing", "3 things".
fn things(count: usize) -> String {
    if count == 1 {
        "1 thing".to_owned()
    } else {
        format!("{count} things")
    }
}

/// Takes what is selected off the map.
pub(crate) fn delete_selection(
    document: &mut Document,
    selected: &mut Selected,
    status: &mut Status,
) {
    if selected.is_empty() {
        return;
    }
    document.checkpoint_now();
    if document.remove_many(selected.items()) == 0 {
        status.complain("The map needs at least one place to appear");
    } else {
        selected.clear();
    }
}

/// Which tool and which handles are in hand, and turning what is being placed.
fn tool_keys(
    keys: &Keys<'_>,
    tool: &mut Tool,
    gizmo: &mut Gizmo,
    turn: &mut Turn,
    state: &mut Interaction,
    selected: &mut Selected,
) {
    if keys.physical.just_pressed(KeyCode::Escape) {
        if state.corner.take().is_some() {
            return;
        }
        if matches!(*tool, Tool::Place(_)) {
            *tool = Tool::Select;
        } else {
            selected.clear();
        }
    }
    if keys.physical.just_pressed(KeyCode::Digit2) {
        *tool = Tool::Terrain;
        state.corner = None;
    }
    if matches!(*tool, Tool::Place(_)) {
        // While placing, Q and E turn what is placed.
        if keys.letter('q') {
            turn.rotate(-1);
        }
        if keys.letter('e') {
            turn.rotate(1);
        }
        return;
    }
    for mode in Mode::ALL {
        if keys.letter(mode.key()) {
            gizmo.mode = mode;
            *tool = Tool::Select;
            state.corner = None;
        }
    }
}

/// Delete.
fn edit_keys(
    keys: &Keys<'_>,
    document: &mut Document,
    selected: &mut Selected,
    status: &mut Status,
) {
    let pressed = keys.physical.just_pressed(KeyCode::Delete)
        || keys.physical.just_pressed(KeyCode::Backspace);
    if pressed {
        delete_selection(document, selected, status);
    }
    if keys.letter('g') {
        select_group(document, selected, status);
    }
}

/// Selects the group of the selected parts, or the group above it if it is all selected (G):
/// a window, then the wall it is in, then the whole building.
pub(crate) fn select_group(document: &Document, selected: &mut Selected, status: &mut Status) {
    match document.widened(selected.items()) {
        Some((path, members)) => {
            status.say(format!("{path}: {} parts", members.len()));
            selected.select_all(members);
        }
        None if selected.is_empty() => status.say("Select a part first"),
        None => status.say("No wider group: parts of a fixture broken apart are in groups"),
    }
}

/// F frames the selection, Home the whole map, T looks straight down; while placing a row, F
/// flips the street side instead.
fn camera_keys(
    keys: &Keys<'_>,
    tool: Tool,
    turn: &mut Turn,
    requests: &mut MessageWriter<CameraRequest>,
) {
    if keys.letter('f') {
        if tool == Tool::Place(Entry::HouseRow) {
            turn.street = turn.street.flipped();
        } else {
            requests.write(CameraRequest::FrameSelection);
        }
    }
    if keys.physical.just_pressed(KeyCode::Home) {
        requests.write(CameraRequest::FrameMap);
    }
    if keys.letter('t') {
        requests.write(CameraRequest::TopView);
    }
}
