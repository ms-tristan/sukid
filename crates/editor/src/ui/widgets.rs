//! Small pieces the panels share, so that they line up and read alike.

use bevy::math::Vec2;
use bevy_egui::egui::{self, RichText};

use super::theme;

/// A titled group of a panel. Open unless the user closed it.
pub fn section<R>(
    ui: &mut egui::Ui,
    title: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    egui::CollapsingHeader::new(RichText::new(title).strong())
        .default_open(true)
        .show(ui, add_contents)
        .body_returned
}

/// Rows of "label, then its fields", with the fields lined up.
pub fn rows(ui: &mut egui::Ui, id: &str, add_rows: impl FnOnce(&mut egui::Ui)) {
    egui::Grid::new(id)
        .num_columns(2)
        .spacing([10.0, 6.0])
        .show(ui, add_rows);
}

/// A row: its label, then what `add_fields` puts on one line.
pub fn row(ui: &mut egui::Ui, label: &str, add_fields: impl FnOnce(&mut egui::Ui) -> bool) -> bool {
    ui.label(label);
    let changed = ui.horizontal(add_fields).inner;
    ui.end_row();
    changed
}

/// A distance, in meters.
pub fn meters(ui: &mut egui::Ui, value: &mut f32, speed: f32) -> bool {
    ui.add(
        egui::DragValue::new(value)
            .speed(speed)
            .fixed_decimals(1)
            .suffix(" m"),
    )
    .changed()
}

/// A point on the ground plane: `x` and `z`.
pub fn ground_point(ui: &mut egui::Ui, at: &mut Vec2) -> bool {
    let mut changed = false;
    ui.label("x");
    changed |= meters(ui, &mut at.x, 0.5);
    ui.label("z");
    changed |= meters(ui, &mut at.y, 0.5);
    changed
}

/// The half size of a map, in meters: its width and its depth, each way from the middle.
pub fn half_size(ui: &mut egui::Ui, half: &mut Vec2) -> bool {
    let mut changed = false;
    for (i, value) in [&mut half.x, &mut half.y].into_iter().enumerate() {
        if i > 0 {
            ui.label("x");
        }
        changed |= ui
            .add(
                egui::DragValue::new(value)
                    .speed(1.0)
                    .range(MIN_HALF_SIZE..=MAX_HALF_SIZE)
                    .suffix(" m"),
            )
            .changed();
    }
    changed
}

/// The smallest and the biggest half size a map can be given, in meters.
const MIN_HALF_SIZE: f32 = 8.0;
const MAX_HALF_SIZE: f32 = 1_000.0;

/// An angle around the vertical axis, in radians, shown in degrees.
pub fn angle(ui: &mut egui::Ui, radians: &mut f32) -> bool {
    let mut degrees = radians.to_degrees().rem_euclid(360.0);
    let changed = ui
        .add(
            egui::DragValue::new(&mut degrees)
                .speed(1.0)
                .range(0.0..=360.0)
                .fixed_decimals(0)
                .suffix(" deg"),
        )
        .changed();
    if changed {
        *radians = degrees.to_radians();
    }
    changed
}

/// A line of small, faint text.
pub fn hint(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).small().color(theme::FAINT));
}

/// A button of the toolbar: all the same width.
pub fn tool_button(ui: &mut egui::Ui, selected: bool, label: &str) -> egui::Response {
    ui.add_sized(
        [theme::TOOL_WIDTH, theme::ROW_HEIGHT],
        egui::Button::selectable(selected, label),
    )
}
