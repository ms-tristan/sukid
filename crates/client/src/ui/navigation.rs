//! Keyboard and gamepad navigation: the arrows move the focus and adjust the focused control.
//!
//! Bevy's tab navigation only knows Tab and Shift+Tab; menus also answer the arrows, which the
//! gamepad's stick and D-pad are typed as.

use super::widgets::{StepChoice, Stepper};
use crate::audio::{PlaySound, SoundEffect};
use bevy::input::keyboard::KeyboardInput;
use bevy::input_focus::tab_navigation::{
    NavAction, TabNavigation, TabNavigationError, TabNavigationPlugin,
};
use bevy::input_focus::{FocusCause, FocusGained, FocusedInput, InputFocus, InputFocusVisible};
use bevy::prelude::*;
use bevy::ui::{Checked, InteractionDisabled};
use bevy::ui_widgets::{Activate, Checkbox, ScrollIntoView, ValueChange};
use bevy::window::PrimaryWindow;

pub(super) fn plugin(app: &mut App) {
    app.add_plugins(TabNavigationPlugin);
    app.add_systems(Startup, observe_window_navigation);
    app.add_observer(toggle_with_arrows)
        .add_observer(step_with_keys)
        .add_observer(step_on_activate)
        .add_observer(on_focus_gained);
}

fn observe_window_navigation(windows: Query<Entity, With<PrimaryWindow>>, mut commands: Commands) {
    for window in &windows {
        commands.entity(window).observe(navigate_with_arrows);
    }
}

/// Up / Down move the focus like Shift+Tab / Tab. Widgets that use them consume them first, and
/// outside of menus (no tab group) they're left alone: they're movement keys in game.
fn navigate_with_arrows(
    mut input: On<FocusedInput<KeyboardInput>>,
    navigation: TabNavigation,
    mut focus: ResMut<InputFocus>,
    mut visible: ResMut<InputFocusVisible>,
) {
    let key = &input.input;
    if !key.state.is_pressed() {
        return;
    }
    let action = match key.key_code {
        KeyCode::ArrowUp => NavAction::Previous,
        KeyCode::ArrowDown => NavAction::Next,
        _ => return,
    };
    match navigation.navigate(&focus, action) {
        Ok(next)
        | Err(TabNavigationError::NoTabGroupForCurrentFocus {
            new_focus: next, ..
        }) => {
            input.propagate(false);
            focus.set(next, FocusCause::Navigated);
            visible.0 = true;
        }
        Err(_) => {}
    }
}

/// Left switches a toggle off, Right switches it on.
fn toggle_with_arrows(
    mut input: On<FocusedInput<KeyboardInput>>,
    toggles: Query<(Has<Checked>, Has<InteractionDisabled>), With<Checkbox>>,
    mut commands: Commands,
) {
    let Ok((checked, disabled)) = toggles.get(input.focused_entity) else {
        return;
    };
    let key = &input.input;
    if disabled || !key.state.is_pressed() {
        return;
    }
    let value = match key.key_code {
        KeyCode::ArrowLeft => false,
        KeyCode::ArrowRight => true,
        _ => return,
    };
    input.propagate(false);
    if value != checked {
        commands.trigger(ValueChange {
            source: input.focused_entity,
            value,
            is_final: true,
        });
    }
}

fn step_with_keys(
    mut input: On<FocusedInput<KeyboardInput>>,
    steppers: Query<Has<InteractionDisabled>, With<Stepper>>,
    mut commands: Commands,
) {
    let Ok(disabled) = steppers.get(input.focused_entity) else {
        return;
    };
    let key = &input.input;
    if disabled || !key.state.is_pressed() {
        return;
    }
    let delta = match key.key_code {
        KeyCode::ArrowLeft => -1,
        KeyCode::ArrowRight => 1,
        _ => return,
    };
    input.propagate(false);
    commands.trigger(StepChoice {
        entity: input.focused_entity,
        delta,
    });
}

fn step_on_activate(
    activate: On<Activate>,
    steppers: Query<(), With<Stepper>>,
    mut commands: Commands,
) {
    if steppers.contains(activate.entity) {
        commands.trigger(StepChoice {
            entity: activate.entity,
            delta: 1,
        });
    }
}

/// Keyboard navigation ticks, and scrolls the newly focused widget into view.
fn on_focus_gained(gained: On<FocusGained>, mut commands: Commands) {
    // The event bubbles up to the ancestors: only react once, for the widget itself.
    if gained.entity != gained.original_event_target() || gained.cause != FocusCause::Navigated {
        return;
    }
    commands.trigger(ScrollIntoView {
        entity: gained.entity,
    });
    commands.trigger(PlaySound::new(SoundEffect::Focus));
}
