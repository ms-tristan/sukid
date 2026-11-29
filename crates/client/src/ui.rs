//! Shared look, widgets and keyboard behavior of the UI, built on Bevy's headless widgets.
//!
//! Every menu is usable with the keyboard alone (and still with the mouse):
//! - Tab / Shift+Tab and the Up / Down arrows move the focus, shown with a ring;
//! - Enter or Space activates the focused button, toggle or tab;
//! - Left / Right adjust sliders, toggles and choices, and switch between tabs;
//! - Escape goes back (each screen decides what that means).
//!
//! This module is the plugin and what the screens use; the look is in `style`, gamepad symbols in
//! text in `glyphs`, the constructors in `widgets`, the keyboard in `navigation`, and how widgets
//! answer the player in `feedback`.

mod feedback;
mod glyphs;
mod navigation;
mod style;
mod widgets;

pub(crate) use glyphs::GlyphText;
pub(crate) use style::{DISPLAY_FONT, hard_shadow, palette, raised, sunken, text_shadow};
pub(crate) use widgets::{
    BackButton, ButtonStyle, CONTROL_WIDTH, StepChoice, ValueText, button, caption, field_button,
    focus_ring, label, panel, row, screen, scroll_area, secondary_button, slider, stepper, tab,
    tab_list, text_input, title, toggle, wide_panel,
};

use bevy::prelude::*;

pub(crate) fn plugin(app: &mut App) {
    style::plugin(app);
    glyphs::plugin(app);
    navigation::plugin(app);
    feedback::plugin(app);
}
