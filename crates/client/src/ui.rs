//! Shared look and widgets of the UI, built on Bevy's headless widgets.

use bevy::input_focus::InputFocus;
use bevy::input_focus::tab_navigation::{TabIndex, TabNavigationPlugin};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::text::{EditableText, TextCursorStyle};
use bevy::ui::{InteractionDisabled, Pressed};
use bevy::ui_widgets::{Button, TextInput};

pub(crate) mod palette {
    use bevy::color::palettes::tailwind::*;
    use bevy::prelude::Color;

    pub const BACKGROUND: Color = Color::Srgba(SLATE_950);
    pub const OVERLAY: Color = Color::srgba(0.008, 0.024, 0.09, 0.7);
    pub const PANEL: Color = Color::Srgba(SLATE_900);
    pub const FIELD: Color = Color::Srgba(SLATE_950);
    pub const BORDER: Color = Color::Srgba(SLATE_700);
    pub const TEXT: Color = Color::Srgba(SLATE_100);
    pub const TEXT_MUTED: Color = Color::Srgba(SLATE_400);
    pub const ERROR: Color = Color::Srgba(RED_400);
    pub const ACCENT: Color = Color::Srgba(SKY_600);
    pub const ACCENT_HOVERED: Color = Color::Srgba(SKY_500);
    pub const ACCENT_PRESSED: Color = Color::Srgba(SKY_700);
    pub const SELECTION: Color = Color::Srgba(SKY_800);
    pub const DISABLED: Color = Color::Srgba(SLATE_700);
}

pub(crate) fn plugin(app: &mut App) {
    app.add_plugins(TabNavigationPlugin);
    app.add_systems(Update, (style_buttons, style_focused_text_inputs));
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
    (
        Node {
            width: px(380),
            flex_direction: FlexDirection::Column,
            row_gap: px(8),
            padding: px(32).all(),
            border_radius: BorderRadius::all(px(12)),
            ..default()
        },
        BackgroundColor(palette::PANEL),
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
    )
}

/// A button; observe its `Activate` events to react to clicks (and Enter/Space when focused).
pub(crate) fn button(label: &str) -> impl Bundle {
    (
        Button,
        Hovered::default(),
        TabIndex(0),
        Node {
            margin: px(8).top(),
            padding: UiRect::axes(px(16), px(12)),
            justify_content: JustifyContent::Center,
            border_radius: BorderRadius::all(px(6)),
            ..default()
        },
        BackgroundColor(palette::ACCENT),
        children![(
            Text::new(label),
            TextFont::from_font_size(18.0),
            TextColor(palette::TEXT),
        )],
    )
}

fn style_buttons(
    mut buttons: Query<
        (&Hovered, Has<Pressed>, Has<InteractionDisabled>, &mut BackgroundColor),
        With<Button>,
    >,
) {
    for (hovered, pressed, disabled, mut background) in &mut buttons {
        let color = match (disabled, pressed, hovered.get()) {
            (true, _, _) => palette::DISABLED,
            (false, true, _) => palette::ACCENT_PRESSED,
            (false, false, true) => palette::ACCENT_HOVERED,
            (false, false, false) => palette::ACCENT,
        };
        background.set_if_neq(BackgroundColor(color));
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
