//! The windows over the editor: new, open, save as, the question asked before unsaved work is
//! lost, and the list of controls.

use bevy::math::Vec2;
use bevy_egui::egui::{self, Align2, RichText};
use std::path::{Path, PathBuf};
use sukid_shared::terrain::DEFAULT_CELL;

use super::{Editor, Panels, inspector, theme, widgets};
use crate::camera::CameraRequest;
use crate::document::Document;
use crate::files;

/// The half size of a new map, in meters, until the user changes it.
const NEW_HALF_EXTENT: f32 = 200.0;

/// What is to happen once the unsaved changes are dealt with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Then {
    New,
    Open,
    Quit,
}

impl Then {
    /// The dialog that carries it on.
    pub fn dialog(self) -> Dialog {
        match self {
            Self::New => Dialog::New {
                half: Vec2::splat(NEW_HALF_EXTENT),
                terrain: true,
                cell: DEFAULT_CELL,
            },
            Self::Open => Dialog::Open {
                name: String::new(),
            },
            Self::Quit => Dialog::Quit,
        }
    }
}

/// A window, open.
#[derive(Debug)]
pub enum Dialog {
    New {
        half: Vec2,
        terrain: bool,
        cell: f32,
    },
    Open {
        name: String,
    },
    SaveAs {
        name: String,
        /// What to do once saved.
        then: Option<Then>,
        /// The file exists: saving needs a second click.
        overwrite: bool,
    },
    /// Bringing a model or a texture into the map: the folder shown, and the file picked.
    Import {
        folder: PathBuf,
        picked: Option<PathBuf>,
    },
    /// The map has unsaved changes: save them, drop them, or stay?
    Unsaved(Then),
    /// Not a window: the editor closes.
    Quit,
}

/// Shows the open dialog, and the controls window. Returns whether the editor should close.
pub fn show(ctx: &egui::Context, editor: &mut Editor<'_>, panels: &mut Panels) -> bool {
    if panels.help {
        help(ctx, &mut panels.help);
    }
    let Some(dialog) = panels.dialog.take() else {
        return false;
    };
    let directory = panels.directory.clone();
    // Each dialog says which one is open next: itself, a follow-up, or none.
    panels.dialog = match dialog {
        Dialog::Quit => return true,
        Dialog::New {
            half,
            terrain,
            cell,
        } => new_map(ctx, editor, half, terrain, cell),
        Dialog::Open { name } => open_map(ctx, editor, &directory, name),
        Dialog::SaveAs {
            name,
            then,
            overwrite,
        } => save_as(ctx, editor, &directory, name, then, overwrite),
        Dialog::Unsaved(then) => unsaved(ctx, editor, then),
        Dialog::Import { folder, picked } => {
            let next = import(ctx, editor, folder, picked);
            if let Some(Dialog::Import { folder, .. }) = &next {
                panels.assets_directory = folder.clone();
            }
            next
        }
    };
    false
}

fn new_map(
    ctx: &egui::Context,
    editor: &mut Editor<'_>,
    mut half: Vec2,
    mut terrain: bool,
    mut cell: f32,
) -> Option<Dialog> {
    let mut keep = true;
    window(ctx, "New map", |ui| {
        widgets::rows(ui, "new", |ui| {
            widgets::row(ui, "Half size", |ui| widgets::half_size(ui, &mut half));
            widgets::row(ui, "Terrain", |ui| {
                ui.checkbox(&mut terrain, "Shapeable relief").changed()
            });
            if terrain {
                widgets::row(ui, "Samples", |ui| {
                    ui.add(egui::Slider::new(&mut cell, 1.0..=16.0).suffix(" m apart"))
                        .changed()
                });
            }
        });
        match buttons(ui, "Create") {
            Choice::Yes => {
                create(editor, half, terrain.then_some(cell));
                keep = false;
            }
            Choice::Cancel => keep = false,
            Choice::Waiting => {}
        }
    });
    keep.then_some(Dialog::New {
        half,
        terrain,
        cell,
    })
}

fn open_map(
    ctx: &egui::Context,
    editor: &mut Editor<'_>,
    directory: &Path,
    mut name: String,
) -> Option<Dialog> {
    let mut keep = true;
    window(ctx, "Open a map", |ui| {
        widgets::hint(ui, &directory.display().to_string());
        list(ui, directory, &mut name, FileName::WithExtension);
        ui.text_edit_singleline(&mut name);
        match buttons(ui, "Open") {
            Choice::Yes => keep = !open(editor, &files::path_for(directory, &name)),
            Choice::Cancel => keep = false,
            Choice::Waiting => {}
        }
    });
    keep.then_some(Dialog::Open { name })
}

fn save_as(
    ctx: &egui::Context,
    editor: &mut Editor<'_>,
    directory: &Path,
    mut name: String,
    then: Option<Then>,
    mut overwrite: bool,
) -> Option<Dialog> {
    let mut next = None;
    let mut keep = true;
    window(ctx, "Save the map as", |ui| {
        widgets::hint(ui, &directory.display().to_string());
        list(ui, directory, &mut name, FileName::WithoutExtension);
        if ui.text_edit_singleline(&mut name).changed() {
            overwrite = false;
        }
        let path = files::path_for(directory, &name);
        let replaces = path.exists() && editor.document.path.as_ref() != Some(&path);
        if replaces && overwrite {
            ui.colored_label(
                theme::WARNING,
                "That file exists: click Overwrite to replace it.",
            );
        }
        let label = if replaces && overwrite {
            "Overwrite"
        } else {
            "Save"
        };
        match buttons(ui, label) {
            Choice::Yes if name.trim().is_empty() => {}
            Choice::Yes if replaces && !overwrite => overwrite = true,
            Choice::Yes => match editor.document.save(&path) {
                Ok(()) => {
                    inspector::check_map(editor);
                    editor.status.say(format!("Saved {}", path.display()));
                    next = then.map(Then::dialog);
                    keep = false;
                }
                Err(error) => editor.status.complain(format!("Not saved: {error}")),
            },
            Choice::Cancel => keep = false,
            Choice::Waiting => {}
        }
    });
    if keep {
        return Some(Dialog::SaveAs {
            name,
            then,
            overwrite,
        });
    }
    next
}

/// What a dialog's buttons said.
enum Choice {
    Yes,
    Cancel,
    Waiting,
}

/// The row of buttons at the bottom of a dialog.
fn buttons(ui: &mut egui::Ui, yes: &str) -> Choice {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if ui.button(yes).clicked() {
            Choice::Yes
        } else if ui.button("Cancel").clicked() {
            Choice::Cancel
        } else {
            Choice::Waiting
        }
    })
    .inner
}

/// A window in the middle of the screen, with no way to collapse or resize it.
fn window(ctx: &egui::Context, title: &str, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::Window::new(title)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .show(ctx, add_contents);
}

/// How the files of a folder are named in a list.
#[derive(Clone, Copy)]
enum FileName {
    WithExtension,
    WithoutExtension,
}

/// The maps of a folder, to pick from.
fn list(ui: &mut egui::Ui, directory: &Path, name: &mut String, style: FileName) {
    egui::ScrollArea::vertical()
        .max_height(200.0)
        .show(ui, |ui| {
            for path in files::maps_in(directory) {
                let shown = match style {
                    FileName::WithExtension => path.file_name(),
                    FileName::WithoutExtension => path.file_stem(),
                };
                let label = shown.map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                if ui.selectable_label(*name == label, &label).clicked() {
                    *name = label;
                }
            }
        });
}

/// Replaces the document with a new map.
fn create(editor: &mut Editor<'_>, half: Vec2, cell: Option<f32>) {
    let mut fresh = Document::blank(half, false);
    if let Some(cell) = cell
        && let Err(error) = fresh.add_terrain(cell)
    {
        editor.status.complain(error.to_string());
    }
    fresh.checkpoint_now();
    editor.document.replace(fresh);
    after_replacing(editor);
}

/// Opens a map. Returns whether it worked.
fn open(editor: &mut Editor<'_>, path: &Path) -> bool {
    match Document::open(path) {
        Ok(opened) => {
            editor.document.replace(opened);
            after_replacing(editor);
            editor.status.say(format!("Opened {}", path.display()));
            true
        }
        Err(error) => {
            editor
                .status
                .complain(format!("{}: {error}", path.display()));
            false
        }
    }
}

/// What a new document needs: nothing selected, a look at all of it, a check.
fn after_replacing(editor: &mut Editor<'_>) {
    editor.selected.clear();
    editor.camera.push(CameraRequest::FrameMap);
    inspector::check_map(editor);
}

/// The dialog that brings a model (`.glb`) or a texture (`.png`) into the map: a list of folders
/// and files to walk through.
fn import(
    ctx: &egui::Context,
    editor: &mut Editor<'_>,
    mut folder: PathBuf,
    mut picked: Option<PathBuf>,
) -> Option<Dialog> {
    let mut keep = true;
    window(ctx, "Import an asset", |ui| {
        widgets::hint(ui, &folder.display().to_string());
        egui::ScrollArea::vertical()
            .max_height(260.0)
            .show(ui, |ui| {
                if let Some(parent) = folder.parent().map(Path::to_owned)
                    && ui.selectable_label(false, "..").clicked()
                {
                    folder = parent;
                    picked = None;
                }
                for path in files::folders_in(&folder.clone()) {
                    let name = path
                        .file_name()
                        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                    if ui.selectable_label(false, format!("{name}/")).clicked() {
                        folder = path;
                        picked = None;
                    }
                }
                for path in files::assets_in(&folder) {
                    let name = path
                        .file_name()
                        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                    let on = picked.as_ref() == Some(&path);
                    if ui.selectable_label(on, name).clicked() {
                        picked = Some(path);
                    }
                }
            });
        widgets::hint(
            ui,
            &format!(
                ".glb models and .png textures (at most {0} x {0} pixels)",
                crate::document::MAX_TEXTURE_SIDE
            ),
        );
        let enabled = picked.is_some();
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(enabled, egui::Button::new("Import"))
                .clicked()
                && let Some(path) = &picked
            {
                match editor.document.import_asset(path) {
                    Ok(name) => {
                        editor.status.say(format!("Imported {name}"));
                        keep = false;
                    }
                    Err(error) => editor.status.complain(error),
                }
            }
            if ui.button("Cancel").clicked() {
                keep = false;
            }
        });
    });
    keep.then_some(Dialog::Import { folder, picked })
}

/// The question asked before unsaved changes would be lost.
fn unsaved(ctx: &egui::Context, editor: &mut Editor<'_>, then: Then) -> Option<Dialog> {
    let name = editor
        .document
        .path
        .as_ref()
        .and_then(|path| path.file_name())
        .map_or_else(
            || "This map".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
    let mut next = Some(Dialog::Unsaved(then));
    window(ctx, "Unsaved changes", |ui| {
        ui.label(format!("{name} has changes that aren't saved."));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button("Save").clicked() {
                next = Some(match editor.document.path.clone() {
                    Some(path) => match editor.document.save(&path) {
                        Ok(()) => then.dialog(),
                        Err(error) => {
                            editor.status.complain(format!("Not saved: {error}"));
                            Dialog::Unsaved(then)
                        }
                    },
                    None => Dialog::SaveAs {
                        name: String::new(),
                        then: Some(then),
                        overwrite: false,
                    },
                });
            }
            if ui.button("Don't save").clicked() {
                next = Some(then.dialog());
            }
            if ui.button("Cancel").clicked() {
                next = None;
            }
        });
    });
    next
}

/// Every control of the editor.
fn help(ctx: &egui::Context, open: &mut bool) {
    egui::Window::new("Controls")
        .open(open)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            for (title, rows) in CONTROLS {
                ui.label(RichText::new(*title).strong().color(theme::ACCENT));
                widgets::rows(ui, title, |ui| {
                    for (keys, action) in *rows {
                        ui.label(RichText::new(*keys).monospace());
                        ui.label(*action);
                        ui.end_row();
                    }
                });
                ui.add_space(6.0);
            }
        });
}

type Controls = &'static [(&'static str, &'static [(&'static str, &'static str)])];

const CONTROLS: Controls = &[
    (
        "Moving around",
        &[
            (
                "Middle button drag",
                "Orbit around the point under the mouse",
            ),
            ("Shift + middle button drag", "Pan"),
            (
                "Alt + left button drag",
                "Orbit (no middle button); with Shift, pan",
            ),
            (
                "Space + left button drag",
                "Look around, as the right button does (WASD fly)",
            ),
            ("Wheel", "Zoom towards the mouse"),
            (
                "Right button held + W A S D",
                "Fly (Q down, E up, Shift faster, wheel: speed)",
            ),
            ("Arrow keys", "Pan along the ground"),
            (
                "F  /  Home  /  T",
                "Frame the selection  /  the whole map  /  look straight down",
            ),
        ],
    ),
    (
        "Editing",
        &[
            ("Click", "Select (the list on the right works too)"),
            (
                "Shift + click  /  drag a box",
                "Add or remove one  /  select everything inside a box",
            ),
            ("Ctrl+A  /  Esc", "Select everything  /  select nothing"),
            (
                "Q  /  W  /  E  /  R",
                "Select (the default: nothing moves)  /  Move  /  Rotate  /  Scale handles",
            ),
            (
                "Click a card of the drawer",
                "Place it: click on the map, Q/E turn, Esc stops",
            ),
            ("2", "Sculpt the terrain; [ and ] resize the brush"),
            (
                "File > Import asset",
                "Bring a .glb model or a .png texture into the map (see the Imported tab of the drawer)",
            ),
            (
                "Ctrl+C  /  Ctrl+V",
                "Copy  /  paste the selection, a little aside each time",
            ),
            (
                "Delete  /  Ctrl+D",
                "Delete  /  duplicate the selection (a group moves and turns together)",
            ),
            ("Ctrl+Z  /  Ctrl+Y", "Undo  /  redo (Ctrl+Shift+Z too)"),
        ],
    ),
    (
        "Files",
        &[
            ("Ctrl+N  /  Ctrl+O", "New map  /  open a map"),
            ("Ctrl+S  /  Ctrl+Shift+S", "Save  /  save as"),
        ],
    ),
];
