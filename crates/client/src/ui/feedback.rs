//! How widgets answer the player: their look in each state (hovered, pressed, on, focused) and
//! the sounds they make.
//!
//! The constructors only set the first look; these systems keep it in step with the state that
//! Bevy's headless widgets write.

use super::style::{flat, palette};
use super::widgets::{
    BackButton, ButtonStyle, SliderFill, StepChoice, Stepper, ToggleTrack, ValueText,
};
use crate::audio::{PlaySound, SoundEffect};
use bevy::input_focus::tab_navigation::TabIndex;
use bevy::input_focus::{InputFocus, InputFocusVisible};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::{Checked, InteractionDisabled, Pressed, Selected};
use bevy::ui_widgets::{
    Activate, Button, Checkbox, SliderRange, SliderValue, Tab, TextInput, ValueChange,
};

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (
            style_buttons,
            style_tabs,
            style_toggles,
            style_sliders,
            style_focused_text_inputs,
            show_focus_ring,
        ),
    );
    app.add_observer(play_activation_sound)
        .add_observer(play_slider_sound)
        .add_observer(play_toggle_sound)
        .add_observer(play_step_sound);
}

fn style_buttons(
    mut buttons: Query<
        (
            &ButtonStyle,
            &Hovered,
            Has<Pressed>,
            Has<InteractionDisabled>,
            &mut BackgroundColor,
            &mut BorderColor,
        ),
        With<Button>,
    >,
) {
    for (style, hovered, pressed, disabled, mut background, mut border) in &mut buttons {
        let (new_background, new_border) = style.look(hovered.get(), pressed, disabled);
        background.set_if_neq(new_background);
        border.set_if_neq(new_border);
    }
}

fn style_tabs(
    mut tabs: Query<
        (
            &Hovered,
            Has<Selected>,
            &mut BackgroundColor,
            &mut BorderColor,
        ),
        With<Tab>,
    >,
) {
    for (hovered, selected, mut background, mut border) in &mut tabs {
        let (new_background, new_border) = match (selected, hovered.get()) {
            (true, _) => flat(palette::SECONDARY, palette::ACCENT),
            (false, true) => flat(palette::SECONDARY, Color::NONE),
            (false, false) => flat(Color::NONE, Color::NONE),
        };
        background.set_if_neq(new_background);
        border.set_if_neq(new_border);
    }
}

fn style_toggles(
    toggles: Query<(&Children, Has<Checked>), With<Checkbox>>,
    mut tracks: Query<(&mut Node, &mut BackgroundColor, &mut BorderColor), With<ToggleTrack>>,
    mut texts: Query<&mut Text, With<ValueText>>,
) {
    for (children, checked) in &toggles {
        for child in children.iter() {
            if let Ok((mut node, mut background, mut border)) = tracks.get_mut(child) {
                // The knob moves to the right when on.
                let justify = if checked {
                    JustifyContent::FlexEnd
                } else {
                    JustifyContent::FlexStart
                };
                if node.justify_content != justify {
                    node.justify_content = justify;
                }
                let (new_background, new_border) = if checked {
                    flat(palette::ACCENT, palette::ACCENT)
                } else {
                    flat(palette::FIELD, palette::LINE)
                };
                background.set_if_neq(new_background);
                border.set_if_neq(new_border);
            }
            if let Ok(mut text) = texts.get_mut(child) {
                let label = if checked { "On" } else { "Off" };
                if text.0 != label {
                    text.0 = label.to_owned();
                }
            }
        }
    }
}

fn style_sliders(
    sliders: Query<(&SliderValue, &SliderRange, &Children), Changed<SliderValue>>,
    mut fills: Query<&mut Node, With<SliderFill>>,
) {
    for (value, range, children) in &sliders {
        let fraction = if range.span() > 0.0 {
            (value.0 - range.start()) / range.span()
        } else {
            0.0
        };
        for child in children.iter() {
            if let Ok(mut node) = fills.get_mut(child) {
                node.width = percent(100.0 * fraction.clamp(0.0, 1.0));
            }
        }
    }
}

fn style_focused_text_inputs(
    focus: Res<InputFocus>,
    mut inputs: Query<(Entity, &mut BorderColor), With<TextInput>>,
) {
    for (input, mut border) in &mut inputs {
        let new_border = if focus.get() == Some(input) {
            BorderColor::all(palette::ACCENT)
        } else {
            BorderColor::all(palette::LINE)
        };
        border.set_if_neq(new_border);
    }
}

/// Rings the focused widget, unless the focus came from the mouse (where it's obvious already).
fn show_focus_ring(
    focus: Res<InputFocus>,
    visible: Res<InputFocusVisible>,
    mut outlines: Query<(Entity, &mut Outline), With<TabIndex>>,
) {
    for (entity, mut outline) in &mut outlines {
        let color = if visible.0 && focus.get() == Some(entity) {
            palette::FOCUS_RING
        } else {
            Color::NONE
        };
        if outline.color != color {
            outline.color = color;
        }
    }
}

fn play_activation_sound(
    activate: On<Activate>,
    buttons: Query<(Has<BackButton>, Has<Stepper>)>,
    mut commands: Commands,
) {
    let effect = match buttons.get(activate.entity) {
        Ok((true, _)) => SoundEffect::Back,
        // Steppers tick like any other adjustment (see `play_step_sound`).
        Ok((_, true)) => return,
        _ => SoundEffect::Confirm,
    };
    commands.trigger(PlaySound::new(effect));
}

fn play_slider_sound(change: On<ValueChange<f32>>, mut commands: Commands) {
    // Dragging sends a stream of changes: only tick when the value settles.
    if change.is_final {
        commands.trigger(PlaySound::new(SoundEffect::Focus));
    }
}

fn play_toggle_sound(_: On<ValueChange<bool>>, mut commands: Commands) {
    commands.trigger(PlaySound::new(SoundEffect::Confirm));
}

fn play_step_sound(_: On<StepChoice>, mut commands: Commands) {
    commands.trigger(PlaySound::new(SoundEffect::Focus));
}
