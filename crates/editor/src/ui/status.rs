//! The status bar: what just happened, or what the tool in hand needs, and where the mouse is.

use bevy_egui::egui::{self, RichText};

use super::{Editor, theme};
use crate::gizmo::limitation;
use crate::state::{Cursor, Tool};

/// The width the status bar needs for the counters on its right, in points: narrower than this
/// (plus room for a message), they are left out.
const COUNTERS_WIDTH: f32 = 470.0;
const WIDE: f32 = 1000.0;

pub fn show(root: &mut egui::Ui, editor: &Editor<'_>, cursor: &Cursor) {
    egui::Panel::bottom("status").show(root, |ui| {
        ui.horizontal(|ui| {
            let wide = ui.available_width() > WIDE;
            // The message gets what the counters leave, and is cut short rather than run over them.
            let room = if wide {
                ui.available_width() - COUNTERS_WIDTH
            } else {
                ui.available_width()
            };
            ui.scope(|ui| {
                ui.set_max_width(room);
                message(ui, editor);
            });
            if wide {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    position(ui, editor, cursor);
                });
            }
        });
    });
}

/// What to say on the left: the last message, or else a hint.
fn message(ui: &mut egui::Ui, editor: &Editor<'_>) {
    let status = &*editor.status;
    if !status.text.is_empty() {
        let color = if status.error {
            theme::ERROR
        } else {
            theme::OK
        };
        ui.add(egui::Label::new(RichText::new(&status.text).color(color)).truncate());
        return;
    }
    if let Some(reason) = limitation_now(editor) {
        ui.add(egui::Label::new(RichText::new(reason).color(theme::WARNING)).truncate());
        return;
    }
    ui.add(egui::Label::new(RichText::new(hint(editor)).color(theme::FAINT)).truncate());
}

/// Why the mode in hand does nothing to the selection, when it doesn't.
fn limitation_now(editor: &Editor<'_>) -> Option<String> {
    if *editor.tool != Tool::Select {
        return None;
    }
    limitation(editor.document, editor.selected.items(), editor.gizmo.mode)
}

fn hint(editor: &Editor<'_>) -> String {
    match *editor.tool {
        Tool::Select => match editor.selected.len() {
            0 => "Click something to select it, or drag a box round several. Middle button: \
                  orbit. F1: all the controls."
                .to_owned(),
            1 => editor.gizmo.mode.hint().to_owned(),
            n => format!(
                "{n} selected: they move and turn together. Shift+click adds or removes one."
            ),
        },
        Tool::Place(entry) => format!("{}  Q/E turn, Esc stops.", entry.hint()),
        Tool::Terrain => {
            "Hold the left mouse button to paint. [ and ] resize the brush.".to_owned()
        }
    }
}

/// Where the mouse points, and what is selected.
fn position(ui: &mut egui::Ui, editor: &Editor<'_>, cursor: &Cursor) {
    if let Some(ground) = cursor.ground {
        ui.monospace(format!(
            "x {:7.1}  z {:7.1}  height {:5.2} m",
            ground.x, ground.z, ground.y
        ));
        ui.separator();
    }
    let map = &editor.document.map;
    ui.label(format!(
        "{} elements, {} props, {} creatures, {} spawns",
        map.elements.len(),
        map.props.len(),
        map.creatures.len(),
        map.spawns.len()
    ));
}
