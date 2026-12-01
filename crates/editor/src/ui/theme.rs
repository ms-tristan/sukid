//! How the interface looks: one place for sizes, spacing and colors.

use bevy_egui::egui::{self, Color32, FontFamily, FontId, TextStyle};

/// The accent color: selected things, armed cards, the current tool.
pub const ACCENT: Color32 = Color32::from_rgb(255, 196, 64);
/// A warning.
pub const WARNING: Color32 = Color32::from_rgb(255, 176, 64);
/// An error.
pub const ERROR: Color32 = Color32::from_rgb(255, 112, 104);
/// What is good.
pub const OK: Color32 = Color32::from_rgb(120, 220, 140);
/// Text that is there for those who look for it.
pub const FAINT: Color32 = Color32::from_rgb(150, 150, 158);

/// The width of a button of the toolbar, in points.
pub const TOOL_WIDTH: f32 = 78.0;
/// The height of the rows of the toolbar, in points.
pub const ROW_HEIGHT: f32 = 26.0;

/// Sets the look of the whole interface. Call it once.
pub fn apply(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.interact_size.y = ROW_HEIGHT;
        style.spacing.window_margin = egui::Margin::same(12);
        style.spacing.menu_margin = egui::Margin::same(8);
        style.spacing.indent = 14.0;

        let rounding = egui::CornerRadius::same(4);
        let widgets = &mut style.visuals.widgets;
        for widget in [
            &mut widgets.noninteractive,
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
        ] {
            widget.corner_radius = rounding;
        }
        style.visuals.window_corner_radius = egui::CornerRadius::same(6);
        style.visuals.selection.bg_fill = ACCENT.gamma_multiply(0.35);
        style.visuals.selection.stroke = egui::Stroke::new(1.0, ACCENT);
        style.visuals.panel_fill = Color32::from_rgb(28, 29, 33);
        style.visuals.window_fill = Color32::from_rgb(34, 35, 40);
        style.visuals.extreme_bg_color = Color32::from_rgb(20, 21, 24);

        let font = |size| FontId::new(size, FontFamily::Proportional);
        style.text_styles = [
            (TextStyle::Heading, font(17.0)),
            (TextStyle::Body, font(14.0)),
            (TextStyle::Button, font(14.0)),
            (TextStyle::Small, font(12.0)),
            (
                TextStyle::Monospace,
                FontId::new(13.0, FontFamily::Monospace),
            ),
        ]
        .into();
    });
}
