//! The menu bar, and the row of tools under it.

use bevy_egui::egui::{self, RichText};
use std::path::Path;
use sukid_client::scene::Air;

use super::dialogs::{Dialog, Then};
use super::{Editor, Panels, inspector, theme, widgets};
use crate::camera::CameraRequest;
use crate::gizmo::{Mode, limitation};
use crate::interaction::{
    copy_selection, delete_selection, duplicate_selection, paste_selection, redo_selection,
    undo_selection,
};
use crate::state::Tool;
use crate::validate::Severity;

/// The steps snapping can be set to, in meters. 0 is off.
const SNAPS: [f32; 6] = [0.0, 0.5, 1.0, 2.0, 4.0, 8.0];

/// How saving asks for a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Save {
    /// Into the map's own file, if it has one.
    InPlace,
    /// Into a file the user names.
    Choose,
}

/// Saves the map as `how` says. Checks it afterwards, and says what it found.
pub fn save(editor: &mut Editor<'_>, panels: &mut Panels, how: Save) {
    if let (Some(path), Save::InPlace) = (editor.document.path.clone(), how) {
        save_in_place(editor, &path);
    } else {
        let name = editor
            .document
            .path
            .as_ref()
            .and_then(|path| path.file_stem())
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        panels.dialog = Some(Dialog::SaveAs {
            name,
            then: None,
            overwrite: false,
        });
    }
}

fn save_in_place(editor: &mut Editor<'_>, path: &Path) {
    match editor.document.save(path) {
        Ok(()) => {
            inspector::check_map(editor);
            editor.status.say(match editor.problems.list.len() {
                0 => format!("Saved {}", path.display()),
                n => format!("Saved {} ({n} to look at: see Problems)", path.display()),
            });
        }
        Err(error) => editor.status.complain(format!("Not saved: {error}")),
    }
}

/// A menu entry, with its shortcut written on the right.
fn item(ui: &mut egui::Ui, label: &str, shortcut: &str, enabled: bool) -> bool {
    let clicked = ui
        .add_enabled(
            enabled,
            egui::Button::new(label)
                .shortcut_text(shortcut)
                .min_size(egui::vec2(190.0, 0.0)),
        )
        .clicked();
    if clicked {
        ui.close();
    }
    clicked
}

pub fn menu(root: &mut egui::Ui, editor: &mut Editor<'_>, panels: &mut Panels, air: &mut Air) {
    egui::Panel::top("menu").show(root, |ui| {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| file_menu(ui, editor, panels));
            ui.menu_button("Edit", |ui| edit_menu(ui, editor));
            ui.menu_button("View", |ui| view_menu(ui, editor, air));
            ui.menu_button("Help", |ui| {
                if item(ui, "Controls", "F1", true) {
                    panels.help = true;
                }
            });
        });
    });
}

fn file_menu(ui: &mut egui::Ui, editor: &mut Editor<'_>, panels: &mut Panels) {
    if item(ui, "New...", "Ctrl+N", true) {
        panels.begin(Then::New, editor.document);
    }
    if item(ui, "Open...", "Ctrl+O", true) {
        panels.begin(Then::Open, editor.document);
    }
    ui.separator();
    if item(ui, "Save", "Ctrl+S", true) {
        save(editor, panels, Save::InPlace);
    }
    if item(ui, "Save as...", "Ctrl+Shift+S", true) {
        save(editor, panels, Save::Choose);
    }
    ui.separator();
    if item(ui, "Import asset...", "", true) {
        panels.dialog = Some(Dialog::Import {
            folder: panels.assets_directory.clone(),
            picked: None,
        });
    }
    if item(ui, "Check the map", "", true) {
        inspector::check_map(editor);
    }
    ui.separator();
    if item(ui, "Quit", "", true) {
        panels.begin(Then::Quit, editor.document);
    }
}

fn edit_menu(ui: &mut egui::Ui, editor: &mut Editor<'_>) {
    if item(ui, "Undo", "Ctrl+Z", editor.document.can_undo()) {
        undo_selection(editor.document, editor.selected, editor.status);
    }
    if item(ui, "Redo", "Ctrl+Y", editor.document.can_redo()) {
        redo_selection(editor.document, editor.selected, editor.status);
    }
    ui.separator();
    let some = !editor.selected.is_empty();
    if item(ui, "Select all", "Ctrl+A", true) {
        editor.selected.replace(editor.document.everything());
    }
    if item(ui, "Copy", "Ctrl+C", some) {
        copy_selection(
            editor.document,
            editor.selected,
            editor.clipboard,
            editor.status,
        );
    }
    if item(ui, "Paste", "Ctrl+V", !editor.clipboard.is_empty()) {
        paste_selection(
            editor.document,
            editor.selected,
            editor.clipboard,
            editor.status,
        );
    }
    if item(ui, "Duplicate", "Ctrl+D", some) {
        duplicate_selection(editor.document, editor.selected, editor.status);
    }
    if item(ui, "Delete", "Del", some) {
        delete_selection(editor.document, editor.selected, editor.status);
    }
    if item(ui, "Deselect", "Esc", some) {
        editor.selected.clear();
    }
}

fn view_menu(ui: &mut egui::Ui, editor: &mut Editor<'_>, air: &mut Air) {
    if item(ui, "Frame the map", "Home", true) {
        editor.camera.push(CameraRequest::FrameMap);
    }
    if item(ui, "Frame the selection", "F", !editor.selected.is_empty()) {
        editor.camera.push(CameraRequest::FrameSelection);
    }
    if item(ui, "Look straight down", "T", true) {
        editor.camera.push(CameraRequest::TopView);
    }
    ui.separator();
    ui.checkbox(&mut editor.grid.show, "Grid around the cursor");
    ui.checkbox(&mut editor.grid.show_bounds, "Limits of the map");
    let mut hazy = *air == Air::Hazy;
    if ui
        .checkbox(&mut hazy, "Haze of the game")
        .on_hover_text(
            "The game's late-afternoon haze hides what is far: off to see the whole map.",
        )
        .changed()
    {
        *air = if hazy { Air::Hazy } else { Air::Clear };
    }
}

/// The row of tools. It wraps onto a second row in a narrow window.
pub fn tools(root: &mut egui::Ui, editor: &mut Editor<'_>) {
    egui::Panel::top("tools").show(root, |ui| {
        ui.horizontal_wrapped(|ui| {
            transform_tools(ui, editor);
            ui.separator();
            if widgets::tool_button(ui, *editor.tool == Tool::Terrain, "Terrain (2)")
                .on_hover_text("Sculpt the ground with brushes.")
                .clicked()
            {
                *editor.tool = Tool::Terrain;
            }
            ui.separator();
            history_tools(ui, editor);
            ui.separator();
            snap_box(ui, editor);
            problems_badge(ui, editor);
        });
    });
}

/// Move, rotate and scale, and what to do with the selection.
fn transform_tools(ui: &mut egui::Ui, editor: &mut Editor<'_>) {
    let selecting = *editor.tool == Tool::Select;
    for mode in Mode::ALL {
        let on = selecting && editor.gizmo.mode == mode;
        let reason = limitation(editor.document, editor.selected.items(), mode);
        let mut hint = mode.hint().to_owned();
        if let Some(reason) = reason {
            hint = format!("{hint}\n\nNot for the selection: {reason}.");
        }
        let label = format!("{} ({})", mode.label(), mode.key());
        if widgets::tool_button(ui, on, &label)
            .on_hover_text(hint)
            .clicked()
        {
            *editor.tool = Tool::Select;
            editor.gizmo.mode = mode;
        }
    }
    ui.separator();
    let has = !editor.selected.is_empty();
    if ui
        .add_enabled(has, egui::Button::new("Duplicate"))
        .on_hover_text("Ctrl+D")
        .clicked()
    {
        duplicate_selection(editor.document, editor.selected, editor.status);
    }
    if ui
        .add_enabled(has, egui::Button::new("Delete"))
        .on_hover_text("Del")
        .clicked()
    {
        delete_selection(editor.document, editor.selected, editor.status);
    }
}

fn history_tools(ui: &mut egui::Ui, editor: &mut Editor<'_>) {
    if ui
        .add_enabled(editor.document.can_undo(), egui::Button::new("Undo"))
        .on_hover_text("Ctrl+Z")
        .clicked()
    {
        undo_selection(editor.document, editor.selected, editor.status);
    }
    if ui
        .add_enabled(editor.document.can_redo(), egui::Button::new("Redo"))
        .on_hover_text("Ctrl+Y, or Ctrl+Shift+Z")
        .clicked()
    {
        redo_selection(editor.document, editor.selected, editor.status);
    }
}

fn snap_box(ui: &mut egui::Ui, editor: &mut Editor<'_>) {
    let label = |step: f32| {
        if step == 0.0 {
            "off".to_owned()
        } else {
            format!("{step} m")
        }
    };
    egui::ComboBox::from_id_salt("snap")
        .width(70.0)
        .selected_text(format!("Snap {}", label(editor.grid.snap)))
        .show_ui(ui, |ui| {
            for step in SNAPS {
                ui.selectable_value(&mut editor.grid.snap, step, label(step));
            }
        })
        .response
        .on_hover_text("Positions snap to this step of the grid.");
}

/// How many problems the map has, as of the last check.
fn problems_badge(ui: &mut egui::Ui, editor: &mut Editor<'_>) {
    if !editor.problems.checked {
        return;
    }
    let errors = editor
        .problems
        .list
        .iter()
        .filter(|problem| problem.severity == Severity::Error)
        .count();
    let (text, color) = match (editor.problems.list.len(), errors) {
        (0, _) => ("Map is sound".to_owned(), theme::OK),
        (n, 0) => (format!("{n} to look at"), theme::WARNING),
        (n, _) => (format!("{n} problems"), theme::ERROR),
    };
    ui.label(RichText::new(text).color(color));
}
