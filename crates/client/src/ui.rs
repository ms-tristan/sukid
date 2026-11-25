//! Shared look, widgets and keyboard behavior of the UI, built on Bevy's headless widgets.
//!
//! Every menu is usable with the keyboard alone (and still with the mouse):
//! - Tab / Shift+Tab and the Up / Down arrows move the focus, shown with a ring;
//! - Enter or Space activates the focused button, toggle or tab;
//! - Left / Right adjust sliders, toggles and choices, and switch between tabs;
//! - Escape goes back (each screen decides what that means).

use crate::audio::{PlaySound, SoundEffect};
use crate::settings::Settings;
use bevy::input::keyboard::KeyboardInput;
use bevy::input_focus::tab_navigation::{
    NavAction, TabIndex, TabNavigation, TabNavigationError, TabNavigationPlugin,
};
use bevy::input_focus::{FocusCause, FocusGained, FocusedInput, InputFocus, InputFocusVisible};
use bevy::picking::Pickable;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::text::{EditableText, TextCursorStyle};
use bevy::ui::{Checked, InteractionDisabled, Pressed, Selected};
use bevy::ui_widgets::{
    Activate, Button, Checkbox, ControlOrientation, ScrollArea, ScrollIntoView, Slider,
    SliderRange, SliderStep, SliderValue, Tab, TabActivation, TabList, TextInput, TrackClick,
    ValueChange,
};
use bevy::window::PrimaryWindow;
use core::ops::RangeInclusive;

pub(crate) mod palette {
    use bevy::color::palettes::tailwind::*;
    use bevy::prelude::Color;

    pub const BACKGROUND: Color = Color::Srgba(SLATE_950);
    pub const OVERLAY: Color = Color::srgba(0.008, 0.024, 0.09, 0.7);
    pub const PANEL: Color = Color::Srgba(SLATE_900);
    pub const FIELD: Color = Color::Srgba(SLATE_950);
    pub const FIELD_HOVERED: Color = Color::Srgba(SLATE_800);
    pub const BORDER: Color = Color::Srgba(SLATE_700);
    pub const TEXT: Color = Color::Srgba(SLATE_100);
    pub const TEXT_MUTED: Color = Color::Srgba(SLATE_400);
    pub const ERROR: Color = Color::Srgba(RED_400);
    pub const HEALTH: Color = Color::Srgba(GREEN_500);
    pub const ACCENT: Color = Color::Srgba(SKY_600);
    pub const ACCENT_HOVERED: Color = Color::Srgba(SKY_500);
    pub const ACCENT_PRESSED: Color = Color::Srgba(SKY_700);
    pub const SECONDARY: Color = Color::Srgba(SLATE_800);
    pub const SECONDARY_HOVERED: Color = Color::Srgba(SLATE_700);
    pub const SECONDARY_PRESSED: Color = Color::Srgba(SLATE_600);
    pub const SELECTION: Color = Color::Srgba(SKY_800);
    pub const DISABLED: Color = Color::Srgba(SLATE_700);
    /// Bright enough to stand out against every other color of the palette.
    pub const FOCUS_RING: Color = Color::Srgba(AMBER_300);
}

pub(crate) fn plugin(app: &mut App) {
    app.add_plugins(TabNavigationPlugin);
    app.add_systems(Startup, observe_window_navigation);
    app.add_systems(
        Update,
        (
            style_buttons,
            style_tabs,
            style_toggles,
            style_sliders,
            style_focused_text_inputs,
            show_focus_ring,
            apply_interface_scale.run_if(resource_changed::<Settings>),
        ),
    );
    app.add_observer(toggle_with_arrows)
        .add_observer(step_with_keys)
        .add_observer(step_on_activate)
        .add_observer(on_focus_gained)
        .add_observer(play_activation_sound)
        .add_observer(play_slider_sound)
        .add_observer(play_toggle_sound)
        .add_observer(play_step_sound);
}

/// A full-screen node centering its content.
pub(crate) fn screen() -> Node {
    Node {
        width: percent(100),
        height: percent(100),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    }
}

/// A column of widgets, on a rounded background.
pub(crate) fn panel() -> impl Bundle {
    panel_of_width(px(380))
}

/// A wider [`panel`] that never gets taller than the screen: put a [`scroll_area`] in it.
pub(crate) fn wide_panel() -> impl Bundle {
    let (mut node, background) = panel_of_width(px(640));
    // Not a percentage: a screen grows with its content, so that wouldn't limit anything.
    node.max_height = vh(92);
    (node, background)
}

fn panel_of_width(width: Val) -> (Node, BackgroundColor) {
    (
        Node {
            width,
            max_width: percent(96),
            flex_direction: FlexDirection::Column,
            row_gap: px(8),
            padding: px(32).all(),
            border_radius: BorderRadius::all(px(12)),
            ..default()
        },
        BackgroundColor(palette::PANEL),
    )
}

/// A column that scrolls when its content doesn't fit; keyboard focus scrolls into view.
pub(crate) fn scroll_area() -> impl Bundle {
    (
        ScrollArea,
        Node {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            // Lets the area shrink below its content's height, so that it scrolls instead.
            min_height: px(0),
            overflow: Overflow::scroll_y(),
            row_gap: px(4),
            padding: UiRect::axes(px(4), px(6)),
            ..default()
        },
    )
}

pub(crate) fn title(text: &str) -> impl Bundle {
    (
        Text::new(text),
        TextFont::from_font_size(40.0),
        TextColor(palette::TEXT),
        Node {
            margin: px(8).bottom(),
            align_self: AlignSelf::Center,
            ..default()
        },
    )
}

/// Small explanatory text.
pub(crate) fn caption(text: &str) -> impl Bundle {
    (
        Text::new(text),
        TextFont::from_font_size(14.0),
        TextColor(palette::TEXT_MUTED),
    )
}

/// The label of a setting, on the left of its control.
pub(crate) fn label(text: &str) -> impl Bundle {
    (
        Text::new(text),
        TextFont::from_font_size(17.0),
        TextColor(palette::TEXT),
        Node {
            flex_grow: 1.0,
            ..default()
        },
    )
}

/// A line of a form: put a [`label`] and a control in it.
pub(crate) fn row() -> Node {
    Node {
        align_items: AlignItems::Center,
        column_gap: px(12),
        min_height: px(44),
        ..default()
    }
}

/// The ring drawn around the focused widget; invisible until it gets the focus.
fn focus_ring() -> Outline {
    Outline::new(px(2), px(2), Color::NONE)
}

/// A single-line text field.
pub(crate) fn text_input(initial_value: &str, max_characters: usize) -> impl Bundle {
    (
        TextInput,
        EditableText {
            max_characters: Some(max_characters),
            ..EditableText::new(initial_value)
        },
        TextFont::from_font_size(18.0),
        TextColor(palette::TEXT),
        TextLayout::no_wrap(),
        TextCursorStyle {
            color: palette::TEXT,
            selection_color: palette::SELECTION,
            unfocused_selection_color: Color::NONE,
            ..default()
        },
        Node {
            padding: UiRect::axes(px(12), px(10)),
            border: px(1).all(),
            border_radius: BorderRadius::all(px(6)),
            ..default()
        },
        BackgroundColor(palette::FIELD),
        BorderColor::all(palette::BORDER),
        TabIndex(0),
        focus_ring(),
    )
}

/// How a button looks.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ButtonStyle {
    /// The main action of a screen.
    #[default]
    Primary,
    Secondary,
    /// A button holding a value, like a key binding or a choice.
    Field,
}

impl ButtonStyle {
    /// Background colors: normal, hovered, pressed.
    fn colors(self) -> [Color; 3] {
        match self {
            Self::Primary => [
                palette::ACCENT,
                palette::ACCENT_HOVERED,
                palette::ACCENT_PRESSED,
            ],
            Self::Secondary => [
                palette::SECONDARY,
                palette::SECONDARY_HOVERED,
                palette::SECONDARY_PRESSED,
            ],
            Self::Field => [palette::FIELD, palette::FIELD_HOVERED, palette::SECONDARY],
        }
    }
}

/// Marks buttons that close or cancel something: they make the "back" sound.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(crate) struct BackButton;

/// A button; observe its `Activate` events to react to clicks (and Enter/Space when focused).
pub(crate) fn button(label: &str) -> impl Bundle {
    styled_button(label, ButtonStyle::Primary)
}

/// A less prominent [`button`].
pub(crate) fn secondary_button(label: &str) -> impl Bundle {
    styled_button(label, ButtonStyle::Secondary)
}

fn styled_button(label: &str, style: ButtonStyle) -> impl Bundle {
    (
        Button,
        style,
        Hovered::default(),
        TabIndex(0),
        focus_ring(),
        Node {
            margin: px(8).top(),
            padding: UiRect::axes(px(16), px(12)),
            justify_content: JustifyContent::Center,
            border_radius: BorderRadius::all(px(6)),
            ..default()
        },
        BackgroundColor(style.colors()[0]),
        children![(
            Text::new(label),
            TextFont::from_font_size(18.0),
            TextColor(palette::TEXT),
        )],
    )
}

/// A button showing a value, such as a key binding. Its text is its first child.
pub(crate) fn field_button(text: &str, width: Val) -> impl Bundle {
    (
        Button,
        ButtonStyle::Field,
        Hovered::default(),
        TabIndex(0),
        focus_ring(),
        Node {
            width,
            height: px(36),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: px(1).all(),
            border_radius: BorderRadius::all(px(6)),
            ..default()
        },
        BackgroundColor(palette::FIELD),
        BorderColor::all(palette::BORDER),
        children![(
            Text::new(text),
            TextFont::from_font_size(16.0),
            TextColor(palette::TEXT),
        )],
    )
}

/// Width of the controls of a settings row, so that they line up.
pub(crate) const CONTROL_WIDTH: Val = Val::Px(220.0);

/// A choice among a few values: Left / Right (or Enter, or a click) cycle through them, which
/// triggers [`StepChoice`]. Write the current value in its [`ValueText`] child.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(crate) struct Stepper;

/// Requests the next (`delta` = 1) or previous (`delta` = -1) value of a [`Stepper`].
#[derive(EntityEvent, Clone, Copy, Debug)]
pub(crate) struct StepChoice {
    pub entity: Entity,
    pub delta: i32,
}

/// The text displaying the value of a control.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(crate) struct ValueText;

pub(crate) fn stepper() -> impl Bundle {
    (
        Stepper,
        Button,
        ButtonStyle::Field,
        Hovered::default(),
        TabIndex(0),
        focus_ring(),
        Node {
            width: CONTROL_WIDTH,
            height: px(36),
            padding: UiRect::horizontal(px(12)),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            border: px(1).all(),
            border_radius: BorderRadius::all(px(6)),
            ..default()
        },
        BackgroundColor(palette::FIELD),
        BorderColor::all(palette::BORDER),
        children![
            arrow_glyph("<"),
            (
                Text::default(),
                TextFont::from_font_size(16.0),
                TextColor(palette::TEXT),
                ValueText,
            ),
            arrow_glyph(">"),
        ],
    )
}

fn arrow_glyph(glyph: &str) -> impl Bundle {
    (
        Text::new(glyph),
        TextFont::from_font_size(16.0),
        TextColor(palette::TEXT_MUTED),
    )
}

#[derive(Component, Clone, Copy, Debug, Default)]
struct ToggleTrack;

/// An on/off switch, off until `Checked` is inserted. It emits `ValueChange<bool>` (Enter,
/// Space, a click, or Left = off and Right = on); insert or remove `Checked` to change what it
/// shows.
pub(crate) fn toggle() -> impl Bundle {
    (
        Checkbox,
        Hovered::default(),
        TabIndex(0),
        focus_ring(),
        Node {
            width: CONTROL_WIDTH,
            height: px(36),
            column_gap: px(12),
            align_items: AlignItems::Center,
            border_radius: BorderRadius::all(px(6)),
            ..default()
        },
        children![
            (
                ToggleTrack,
                Node {
                    width: px(44),
                    height: px(24),
                    padding: px(3).all(),
                    border_radius: BorderRadius::all(px(12)),
                    ..default()
                },
                BackgroundColor(palette::SECONDARY),
                children![(
                    Node {
                        width: px(18),
                        height: px(18),
                        border_radius: BorderRadius::all(px(9)),
                        ..default()
                    },
                    BackgroundColor(palette::TEXT),
                )],
            ),
            (
                Text::default(),
                TextFont::from_font_size(16.0),
                TextColor(palette::TEXT),
                ValueText,
            ),
        ],
    )
}

#[derive(Component, Clone, Copy, Debug, Default)]
struct SliderFill;

/// A horizontal slider (Left / Right, Home / End, or the mouse). It emits `ValueChange<f32>`;
/// insert a new `SliderValue` to change what it shows. Write the value in its [`ValueText`] child,
/// which is drawn on its right.
pub(crate) fn slider(value: f32, range: RangeInclusive<f32>, step: f32) -> impl Bundle {
    (
        Slider {
            track_click: TrackClick::Snap,
            ..default()
        },
        SliderValue(value),
        SliderRange::from_range(range),
        SliderStep(step),
        Hovered::default(),
        TabIndex(0),
        focus_ring(),
        Node {
            // With the room left for the value on the right, as wide as the other controls.
            width: px(150),
            height: px(14),
            margin: px(70).right(),
            border_radius: BorderRadius::all(px(7)),
            ..default()
        },
        BackgroundColor(palette::SECONDARY),
        children![
            (
                SliderFill,
                Node {
                    height: percent(100),
                    border_radius: BorderRadius::all(px(7)),
                    ..default()
                },
                BackgroundColor(palette::ACCENT),
            ),
            (
                Text::default(),
                TextFont::from_font_size(16.0),
                TextColor(palette::TEXT),
                ValueText,
                Pickable::IGNORE,
                Node {
                    position_type: PositionType::Absolute,
                    left: percent(100),
                    top: px(-4),
                    margin: px(14).left(),
                    ..default()
                },
            ),
        ],
    )
}

/// A horizontal strip of [`tab`]s; arrows switch tabs right away.
pub(crate) fn tab_list() -> impl Bundle {
    (
        TabList {
            orientation: ControlOrientation::Horizontal,
            activation: TabActivation::Automatic,
        },
        Node {
            column_gap: px(4),
            padding: px(4).bottom(),
            margin: px(8).bottom(),
            border: px(1).bottom(),
            ..default()
        },
        BorderColor::all(palette::BORDER),
    )
}

pub(crate) fn tab(label: &str) -> impl Bundle {
    (
        Tab,
        Hovered::default(),
        focus_ring(),
        Node {
            flex_grow: 1.0,
            padding: UiRect::axes(px(8), px(10)),
            justify_content: JustifyContent::Center,
            border_radius: BorderRadius::all(px(6)),
            ..default()
        },
        BackgroundColor(Color::NONE),
        children![(
            Text::new(label),
            TextFont::from_font_size(16.0),
            TextColor(palette::TEXT),
        )],
    )
}

fn style_buttons(
    mut buttons: Query<
        (
            &ButtonStyle,
            &Hovered,
            Has<Pressed>,
            Has<InteractionDisabled>,
            &mut BackgroundColor,
        ),
        With<Button>,
    >,
) {
    for (style, hovered, pressed, disabled, mut background) in &mut buttons {
        let [normal, hover, press] = style.colors();
        let color = match (disabled, pressed, hovered.get()) {
            (true, _, _) => palette::DISABLED,
            (false, true, _) => press,
            (false, false, true) => hover,
            (false, false, false) => normal,
        };
        background.set_if_neq(BackgroundColor(color));
    }
}

fn style_tabs(mut tabs: Query<(&Hovered, Has<Selected>, &mut BackgroundColor), With<Tab>>) {
    for (hovered, selected, mut background) in &mut tabs {
        let color = match (selected, hovered.get()) {
            (true, _) => palette::ACCENT,
            (false, true) => palette::SECONDARY_HOVERED,
            (false, false) => palette::SECONDARY,
        };
        background.set_if_neq(BackgroundColor(color));
    }
}

fn style_toggles(
    toggles: Query<(&Children, Has<Checked>), With<Checkbox>>,
    mut tracks: Query<(&mut Node, &mut BackgroundColor), With<ToggleTrack>>,
    mut texts: Query<&mut Text, With<ValueText>>,
) {
    for (children, checked) in &toggles {
        for child in children.iter() {
            if let Ok((mut node, mut background)) = tracks.get_mut(child) {
                // The knob moves to the right when on.
                let justify = if checked {
                    JustifyContent::FlexEnd
                } else {
                    JustifyContent::FlexStart
                };
                if node.justify_content != justify {
                    node.justify_content = justify;
                }
                let color = if checked {
                    palette::ACCENT
                } else {
                    palette::SECONDARY
                };
                background.set_if_neq(BackgroundColor(color));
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
        let color = if focus.get() == Some(input) {
            palette::ACCENT
        } else {
            palette::BORDER
        };
        border.set_if_neq(BorderColor::all(color));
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

fn apply_interface_scale(settings: Res<Settings>, mut scale: ResMut<UiScale>) {
    if scale.0 != settings.hud.interface_scale {
        scale.0 = settings.hud.interface_scale;
    }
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
