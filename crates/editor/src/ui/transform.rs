//! The transform of the selected thing, as numbers to read and to set: where it stands, which
//! way it faces, how big it is.
//!
//! Every kind of thing shows the same three rows, so that one never has to look for them. What the
//! game's code decides (the facing of a tree, the size of a barrel) is shown as such, with the
//! reason when the mouse rests on it, instead of being left out.

use bevy::math::Vec2;
use bevy_egui::egui::{self, RichText};
use sukid_shared::city::SCALES;

use super::{Editor, theme, widgets};
use crate::document::{Selection, Size, Turns};
use crate::gizmo::{Mode, limitation};

/// How far a quarter-turn thing is turned by its buttons, in radians.
const QUARTER: f32 = core::f32::consts::FRAC_PI_2;

/// The transform rows of `selection`. Each edit is one step of the undo history, however long the
/// field is dragged for.
pub fn show(ui: &mut egui::Ui, editor: &mut Editor<'_>, selection: Selection, gesture: u64) {
    widgets::rows(ui, "transform", |ui| {
        position(ui, editor, selection, gesture);
        rotation(ui, editor, selection, gesture);
        size(ui, editor, selection, gesture);
    });
}

/// A row for what can't be set, saying why when the mouse rests on it.
fn fixed(ui: &mut egui::Ui, label: &str, what: &str, reason: Option<String>) {
    ui.label(label);
    let response = ui.label(RichText::new(what).color(theme::FAINT));
    if let Some(reason) = reason {
        response.on_hover_text(reason);
    }
    ui.end_row();
}

fn position(ui: &mut egui::Ui, editor: &mut Editor<'_>, selection: Selection, gesture: u64) {
    let Some(at) = editor.document.position(selection) else {
        let reason = limitation(editor.document, &[selection], Mode::Move);
        fixed(ui, "Position", "the whole map", reason);
        return;
    };
    // A prop is a body in space: its three coordinates are free. What stands on the ground has
    // two, and the ground gives the third.
    if editor.document.freedom(selection).height {
        let mut position = at;
        let changed = widgets::row(ui, "Position", |ui| {
            let mut changed = false;
            for (label, value) in [
                ("x", &mut position.x),
                ("y", &mut position.y),
                ("z", &mut position.z),
            ] {
                ui.label(label);
                changed |= widgets::meters(ui, value, 0.1);
            }
            changed
        });
        if changed {
            editor.document.checkpoint(gesture, editor.now);
            editor.document.set_position(selection, position);
        }
        return;
    }
    let mut ground = Vec2::new(at.x, at.z);
    let label = if editor.document.footprint(selection).is_some() {
        "Center"
    } else {
        "Position"
    };
    if widgets::row(ui, label, |ui| widgets::ground_point(ui, &mut ground)) {
        editor.document.checkpoint(gesture, editor.now);
        editor.document.move_to(selection, ground);
    }
}

fn rotation(ui: &mut egui::Ui, editor: &mut Editor<'_>, selection: Selection, gesture: u64) {
    // A prop turns about all three axes.
    if let (Some((mut pitch, mut roll)), Some(mut yaw)) = (
        editor.document.tilt(selection),
        editor.document.yaw(selection),
    ) {
        let before = (yaw, pitch, roll);
        widgets::row(ui, "Rotation", |ui| {
            let mut changed = false;
            for (label, angle) in [
                ("yaw", &mut yaw),
                ("pitch", &mut pitch),
                ("roll", &mut roll),
            ] {
                ui.label(label);
                changed |= widgets::angle(ui, angle);
            }
            changed
        });
        if (yaw, pitch, roll) != before {
            editor.document.checkpoint(gesture, editor.now);
            editor.document.set_yaw(selection, yaw);
            editor.document.set_tilt(selection, pitch, roll);
        }
        return;
    }
    let (Some(turns), Some(mut yaw)) = (
        editor.document.turns(selection),
        editor.document.yaw(selection),
    ) else {
        let reason = limitation(editor.document, &[selection], Mode::Rotate);
        fixed(ui, "Rotation", "fixed by the game", reason);
        return;
    };
    let before = yaw;
    match turns {
        Turns::Free => {
            widgets::row(ui, "Rotation", |ui| widgets::angle(ui, &mut yaw));
        }
        Turns::Quarters => {
            // A quarter at a time: what is laid out along the axes has no angle in between.
            ui.label("Rotation");
            ui.horizontal(|ui| {
                let degrees = yaw.to_degrees().rem_euclid(360.0).round();
                ui.label(format!("{degrees:.0} deg"));
                if ui.small_button("-90").clicked() {
                    yaw += QUARTER;
                }
                if ui.small_button("+90").clicked() {
                    yaw -= QUARTER;
                }
            });
            ui.end_row();
        }
    }
    if yaw != before {
        editor.document.checkpoint(gesture, editor.now);
        editor.document.set_yaw(selection, yaw);
    }
}

fn size(ui: &mut egui::Ui, editor: &mut Editor<'_>, selection: Selection, gesture: u64) {
    let current = editor.document.size(selection);
    let new = match current {
        Size::Fixed => {
            let reason = limitation(editor.document, &[selection], Mode::Scale);
            fixed(ui, "Size", "fixed by the game", reason);
            return;
        }
        Size::Length(mut length) => {
            widgets::row(ui, "Length", |ui| widgets::meters(ui, &mut length, 0.5));
            Size::Length(length)
        }
        Size::Uniform(mut scale) => {
            widgets::row(ui, "Scale", |ui| {
                ui.add(
                    egui::DragValue::new(&mut scale)
                        .speed(0.02)
                        .range(SCALES)
                        .fixed_decimals(2)
                        .prefix("x "),
                )
                .changed()
            });
            Size::Uniform(scale)
        }
        Size::Area(mut area) => {
            widgets::row(ui, "Width x depth", |ui| {
                let width = widgets::meters(ui, &mut area.x, 0.5);
                width | widgets::meters(ui, &mut area.y, 0.5)
            });
            Size::Area(area)
        }
    };
    if new != current {
        editor.document.checkpoint(gesture, editor.now);
        editor.document.set_size(selection, new);
    }
}
