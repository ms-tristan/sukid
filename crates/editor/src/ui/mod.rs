//! The interface: menus, tools, the content drawer, the inspector, dialogs and the status bar.
//!
//! One system, [`draw`], builds the panels every frame (egui is immediate-mode) from an
//! [`Editor`]: the editor's resources, borrowed together. Each submodule is one part of the
//! screen; none of them knows about Bevy systems.

mod dialogs;
mod drawer;
mod icons;
mod inspector;
mod part_fields;
mod status;
mod theme;
mod toolbar;
mod transform;
mod widgets;

use bevy::ecs::system::SystemParam;
use bevy::input::keyboard::Key;
use bevy::prelude::*;
use bevy::window::{PrimaryWindow, WindowCloseRequested};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, EguiTextureHandle, egui};
use std::path::PathBuf;
use sukid_client::scene::{Air, Thumbnails};

use crate::camera::CameraRequest;
use crate::catalog::Category;
use crate::document::{Clipboard, Document};
use crate::files;
use crate::gizmo::Gizmo;
use crate::interaction::{Interaction, letter};
use crate::state::{BrushSettings, Cursor, Grid, Problems, Selected, Status, Tool, Turn, UiState};
use dialogs::{Dialog, Then};
use drawer::Pictures;
use toolbar::Save;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Panels>();
    app.add_systems(EguiPrimaryContextPass, draw);
    app.add_systems(Update, fade_status);
}

/// What the panels remember between frames: what the drawer shows, and the open dialogs.
#[derive(Resource)]
struct Panels {
    category: Option<Category>,
    search: String,
    dialog: Option<Dialog>,
    /// The folder the Open and Save dialogs list.
    directory: PathBuf,
    /// The folder the import dialog is in.
    assets_directory: PathBuf,
    /// The controls window is open.
    help: bool,
}

impl Default for Panels {
    fn default() -> Self {
        Self {
            category: None,
            search: String::new(),
            dialog: None,
            directory: files::maps_directory(),
            assets_directory: files::home_directory(),
            help: false,
        }
    }
}

impl Panels {
    /// Starts something that would lose the document's unsaved changes: after asking, if there are
    /// any.
    fn begin(&mut self, then: Then, document: &Document) {
        self.dialog = Some(if document.is_dirty() {
            Dialog::Unsaved(then)
        } else {
            then.dialog()
        });
    }
}

/// What the tools are doing: the resources the panels read and change.
#[derive(SystemParam)]
struct Resources<'w> {
    selected: ResMut<'w, Selected>,
    clipboard: ResMut<'w, Clipboard>,
    tool: ResMut<'w, Tool>,
    grid: ResMut<'w, Grid>,
    brush: ResMut<'w, BrushSettings>,
    status: ResMut<'w, Status>,
    turn: ResMut<'w, Turn>,
    gizmo: ResMut<'w, Gizmo>,
    problems: ResMut<'w, Problems>,
    air: ResMut<'w, Air>,
    interaction: Res<'w, Interaction>,
}

/// The editor as the panels see it: the document and everything the tools hold, borrowed together.
struct Editor<'a> {
    document: &'a mut Document,
    selected: &'a mut Selected,
    clipboard: &'a mut Clipboard,
    tool: &'a mut Tool,
    grid: &'a mut Grid,
    brush: &'a mut BrushSettings,
    status: &'a mut Status,
    turn: &'a mut Turn,
    gizmo: &'a mut Gizmo,
    problems: &'a mut Problems,
    /// Where the camera is asked to go, once the panels are drawn.
    camera: Vec<CameraRequest>,
    /// Seconds since the app started.
    now: f64,
}

/// Draws everything, and tells the rest of the editor what the interface wants.
fn draw(
    mut contexts: EguiContexts,
    mut document: ResMut<Document>,
    resources: Resources,
    mut ui_state: ResMut<UiState>,
    mut panels: ResMut<Panels>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
    mut closing: MessageReader<WindowCloseRequested>,
    mut camera_requests: MessageWriter<CameraRequest>,
    mut exit: MessageWriter<AppExit>,
    keys: Res<ButtonInput<KeyCode>>,
    letters: Res<ButtonInput<Key>>,
    time: Res<Time>,
    cursor: Res<Cursor>,
    thumbnails: Option<Res<Thumbnails>>,
    mut thumbnail_texture: Local<Option<egui::TextureId>>,
    mut themed: Local<bool>,
) -> Result {
    // The pictures of the props and creatures, made by the game's studio.
    if thumbnail_texture.is_none()
        && let Some(thumbnails) = &thumbnails
    {
        *thumbnail_texture =
            Some(contexts.add_image(EguiTextureHandle::Strong(thumbnails.image())));
    }
    let pictures = thumbnails
        .as_deref()
        .zip(*thumbnail_texture)
        .map(|(thumbnails, texture)| Pictures {
            thumbnails,
            texture,
        });
    let ctx = contexts.ctx_mut()?.clone();
    if !*themed {
        theme::apply(&ctx);
        *themed = true;
    }
    // The panels share the window: each takes its share of what is left.
    let mut root = egui::Ui::new(
        ctx.clone(),
        "editor".into(),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.viewport_rect()),
    );

    let Resources {
        mut selected,
        mut clipboard,
        mut tool,
        mut grid,
        mut brush,
        mut status,
        mut turn,
        mut gizmo,
        mut problems,
        mut air,
        interaction,
    } = resources;
    let mut editor = Editor {
        document: &mut document,
        selected: &mut selected,
        clipboard: &mut clipboard,
        tool: &mut tool,
        grid: &mut grid,
        brush: &mut brush,
        status: &mut status,
        turn: &mut turn,
        gizmo: &mut gizmo,
        problems: &mut problems,
        camera: Vec::new(),
        now: time.elapsed_secs_f64(),
    };

    set_title(&mut window, editor.document);
    // The window's close button asks first, if there is something to lose.
    if closing.read().count() > 0 {
        panels.begin(Then::Quit, editor.document);
    }
    shortcuts(&keys, &letters, &ui_state, &mut panels, &mut editor);

    toolbar::menu(&mut root, &mut editor, &mut panels, &mut air);
    toolbar::tools(&mut root, &mut editor);
    status::show(&mut root, &editor, &cursor);
    drawer::show(&mut root, &mut panels, &mut editor, pictures);
    inspector::show(&mut root, &mut editor);
    if dialogs::show(&ctx, &mut editor, &mut panels) {
        exit.write(AppExit::Success);
    }
    if let Some(marquee) = interaction.marquee {
        paint_marquee(&ctx, marquee.corners());
    }
    for request in editor.camera.drain(..) {
        camera_requests.write(request);
    }

    // The panels live on the background layer, which egui doesn't count as "over egui": what is
    // left of the window after them is the scene. Windows and menus are layers of their own.
    let scene = root.available_rect_before_wrap();
    let pointer = ctx.input(|input| input.pointer.latest_pos());
    ui_state.over_ui = ctx.egui_wants_pointer_input()
        || pointer.is_some_and(|at| {
            !scene.contains(at)
                || ctx
                    .layer_id_at(at)
                    .is_some_and(|layer| layer != egui::LayerId::background())
        });
    ui_state.typing = ctx.egui_wants_keyboard_input();
    Ok(())
}

/// The box being dragged to select, over everything.
fn paint_marquee(ctx: &egui::Context, (min, max): (Vec2, Vec2)) {
    let rect = egui::Rect::from_min_max(egui::pos2(min.x, min.y), egui::pos2(max.x, max.y));
    let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::new("marquee"));
    let painter = ctx.layer_painter(layer);
    painter.rect_filled(rect, 0.0, theme::ACCENT.gamma_multiply(0.12));
    painter.rect_stroke(
        rect,
        0.0,
        egui::Stroke::new(1.0, theme::ACCENT),
        egui::StrokeKind::Inside,
    );
}

/// The window's title: the map's file, and a star when it has unsaved changes.
fn set_title(window: &mut Window, document: &Document) {
    let name = document
        .path
        .as_ref()
        .and_then(|path| path.file_name())
        .map_or_else(
            || "untitled".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
    let star = if document.is_dirty() { " *" } else { "" };
    let title = format!("{name}{star} - Sukid map editor");
    if window.title != title {
        window.title = title;
    }
}

/// The keys of the file menu and the help.
fn shortcuts(
    keys: &ButtonInput<KeyCode>,
    letters: &ButtonInput<Key>,
    ui_state: &UiState,
    panels: &mut Panels,
    editor: &mut Editor<'_>,
) {
    if ui_state.typing {
        return;
    }
    if keys.just_pressed(KeyCode::F1) {
        panels.help = !panels.help;
    }
    let control = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    if !control {
        return;
    }
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    if letter(letters, 's') {
        let how = if shift { Save::Choose } else { Save::InPlace };
        toolbar::save(editor, panels, how);
    }
    if letter(letters, 'o') {
        panels.begin(Then::Open, editor.document);
    }
    if letter(letters, 'n') {
        panels.begin(Then::New, editor.document);
    }
}

/// Lets the status bar's message fade.
fn fade_status(mut status: ResMut<Status>, time: Res<Time<Real>>) {
    if !status.text.is_empty() {
        status.tick(time.delta_secs());
    }
}
