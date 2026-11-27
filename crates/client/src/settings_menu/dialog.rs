//! The dialogs asking before bindings are lost or moved.

use super::{Section, SettingsMenu, reset_label};
use crate::settings::Settings;
use crate::ui::{self, BackButton, GlyphText, palette};
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::input_focus::{AutoFocus, FocusCause, InputFocus};
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, observe};

/// Asks before changing bindings other than the one the player is on.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct ConfirmDialog {
    /// The button that gets the focus back once the dialog closes.
    return_to: Entity,
}

/// What the reset dialog warns of: what will be lost, and what won't.
fn reset_warning(gamepad: bool) -> &'static str {
    if gamepad {
        "Your gamepad buttons will be lost. Keys and mouse buttons are kept."
    } else {
        "Your keys and mouse buttons will be lost. Gamepad buttons are kept."
    }
}

/// A dialog with only its safe answer, first and focused: pressing twice by mistake changes
/// nothing. Returns its panel, for the button that goes ahead.
pub(super) fn spawn_dialog(
    commands: &mut Commands,
    return_to: Entity,
    question: String,
    warning: String,
) -> Entity {
    let screen = commands
        .spawn((
            Name::new("Confirmation"),
            DespawnOnExit(SettingsMenu::Open),
            ConfirmDialog { return_to },
            ui::screen(),
            GlobalZIndex(1),
            BackgroundColor(palette::OVERLAY),
            // The focus stays within the dialog.
            TabGroup::modal(),
        ))
        .id();
    let panel = commands
        .spawn((
            ChildOf(screen),
            ui::panel(),
            children![
                (ui::label(""), GlyphText(question)),
                (ui::caption(""), GlyphText(warning)),
            ],
        ))
        .id();
    commands.spawn((
        ChildOf(panel),
        ui::button("Cancel"),
        BackButton,
        AutoFocus,
        observe(
            |_: On<Activate>,
             dialogs: Query<(Entity, &ConfirmDialog)>,
             mut focus: ResMut<InputFocus>,
             mut commands: Commands| {
                close_dialog(&dialogs, &mut focus, &mut commands);
            },
        ),
    ));
    panel
}

/// What it resets is settled when it opens: picking up the mouse to answer doesn't change it.
pub(super) fn spawn_reset_dialog(commands: &mut Commands, gamepad: bool, return_to: Entity) {
    let question = format!("{}?", reset_label(Section::Bindings, gamepad));
    let warning = reset_warning(gamepad).to_owned();
    let panel = spawn_dialog(commands, return_to, question, warning);
    commands.spawn((
        ChildOf(panel),
        ui::secondary_button("Reset"),
        observe(
            move |_: On<Activate>,
                  dialogs: Query<(Entity, &ConfirmDialog)>,
                  mut focus: ResMut<InputFocus>,
                  mut settings: ResMut<Settings>,
                  mut commands: Commands| {
                Section::Bindings.reset(&mut settings, gamepad);
                close_dialog(&dialogs, &mut focus, &mut commands);
            },
        ),
    ));
}

/// Closes the dialog, and gives the focus back to the button that opened it.
pub(super) fn close_dialog(
    dialogs: &Query<(Entity, &ConfirmDialog)>,
    focus: &mut InputFocus,
    commands: &mut Commands,
) {
    for (entity, dialog) in dialogs {
        commands.entity(entity).despawn();
        focus.set(dialog.return_to, FocusCause::Navigated);
    }
}
