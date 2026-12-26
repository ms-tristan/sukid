//! The constructors of the interface's widgets: screens, panels, texts, buttons and controls.
//!
//! Each returns a bundle to spawn; how widgets then react to the mouse, the keyboard and the pad is
//! in the sibling modules, so that a screen only describes its layout.

use super::style::{DISPLAY_FONT, NO_SHADOW, flat, palette, text_shadow};
use bevy::input_focus::tab_navigation::TabIndex;
use bevy::picking::Pickable;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::text::{EditableText, TextCursorStyle};
use bevy::ui_widgets::{
    Button, Checkbox, ControlOrientation, ScrollArea, Slider, SliderRange, SliderStep, SliderValue,
    Tab, TabActivation, TabList, TextInput, TrackClick,
};
use core::ops::RangeInclusive;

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

/// A column of widgets on a panel of ink, under an amber rule.
pub(crate) fn panel() -> impl Bundle {
    panel_of_width(px(300))
}

/// A wider [`panel`] that never gets taller than the screen: put a [`scroll_area`] in it.
pub(crate) fn wide_panel() -> impl Bundle {
    let (mut node, rest) = panel_of_width(px(600));
    // Not a percentage: a screen grows with its content, so that wouldn't limit anything.
    node.max_height = vh(94);
    (node, rest)
}

fn panel_of_width(width: Val) -> (Node, impl Bundle) {
    (
        Node {
            width,
            max_width: percent(96),
            flex_direction: FlexDirection::Column,
            row_gap: px(6),
            padding: UiRect::axes(px(18), px(12)),
            border: px(2).top(),
            ..default()
        },
        flat(palette::PANEL, palette::ACCENT),
    )
}

/// The column of a menu that is a screen of its own, on the left: the ink fades into what is
/// behind, which the rest of the picture shows.
pub(crate) fn sheet() -> impl Bundle {
    const LEFT: f32 = 40.0;
    const COLUMN: f32 = 236.0;
    const WIDTH: f32 = 480.0;
    let ink = |opacity| palette::INK.with_alpha(opacity);
    (
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            width: px(WIDTH),
            height: percent(100),
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::Center,
            row_gap: px(6),
            padding: UiRect::new(px(LEFT), px(WIDTH - LEFT - COLUMN), px(10), px(10)),
            ..default()
        },
        BackgroundGradient::from(LinearGradient::to_right(vec![
            ColorStop::new(ink(0.96), percent(0)),
            ColorStop::new(ink(0.9), percent(55)),
            ColorStop::new(ink(0.0), percent(100)),
        ])),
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
        Text::new(text.to_uppercase()),
        TextFont::from_font_size(30.0).with_font(DISPLAY_FONT),
        TextColor(palette::TEXT),
    )
}

/// Small explanatory text.
pub(crate) fn caption(text: &str) -> impl Bundle {
    (
        Text::new(text),
        TextFont::from_font_size(12.0),
        TextColor(palette::TEXT_MUTED),
    )
}

/// The label of a setting, on the left of its control.
pub(crate) fn label(text: &str) -> impl Bundle {
    (
        Text::new(text),
        TextFont::from_font_size(15.0),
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
        column_gap: px(8),
        min_height: px(30),
        ..default()
    }
}

/// The ring drawn around the focused widget; invisible until it gets the focus.
pub(crate) fn focus_ring() -> Outline {
    Outline::new(px(2), px(1), Color::NONE)
}

/// A single-line text field.
pub(crate) fn text_input(initial_value: &str, max_characters: usize) -> impl Bundle {
    (
        TextInput,
        EditableText {
            max_characters: Some(max_characters),
            ..EditableText::new(initial_value)
        },
        TextFont::from_font_size(15.0),
        TextColor(palette::TEXT),
        TextLayout::no_wrap(),
        TextCursorStyle {
            color: palette::TEXT,
            selection_color: palette::SELECTION,
            unfocused_selection_color: Color::NONE,
            ..default()
        },
        Node {
            padding: UiRect::axes(px(8), px(4)),
            border: px(1).all(),
            ..default()
        },
        flat(palette::FIELD, palette::LINE),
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
    /// Colors: normal, hovered, pressed.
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
            Self::Field => [palette::FIELD, palette::FIELD_HOVERED, palette::FIELD],
        }
    }

    /// How it looks in a state.
    pub(super) fn look(
        self,
        hovered: bool,
        pressed: bool,
        disabled: bool,
    ) -> (BackgroundColor, BorderColor) {
        let [normal, hover, press] = self.colors();
        let color = match (disabled, pressed, hovered) {
            (true, _, _) => palette::DISABLED,
            (false, true, _) => press,
            (false, false, true) => hover,
            (false, false, false) => normal,
        };
        flat(
            color,
            match self {
                Self::Primary => color,
                Self::Secondary | Self::Field => palette::LINE,
            },
        )
    }

    /// The colour of its text and its shadow: ink on amber.
    fn text(self) -> (TextColor, TextShadow) {
        match self {
            Self::Primary => (TextColor(palette::INK), NO_SHADOW),
            Self::Secondary | Self::Field => (TextColor(palette::TEXT), text_shadow(1.0)),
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
            padding: UiRect::axes(px(10), px(3)),
            border: px(1).all(),
            ..default()
        },
        style.look(false, false, false),
        children![(
            Text::new(label),
            TextFont::from_font_size(17.0),
            style.text(),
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
            height: px(24),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: px(1).all(),
            ..default()
        },
        ButtonStyle::Field.look(false, false, false),
        children![(
            Text::new(text),
            TextFont::from_font_size(14.0),
            TextColor(palette::TEXT),
        )],
    )
}

/// Width of the controls of a settings row, so that they line up.
pub(crate) const CONTROL_WIDTH: Val = Val::Px(170.0);

/// A choice among a few values: Left / Right (or Enter, or a click) cycle through them, which
/// triggers [`StepChoice`]. Write the current value in its [`ValueText`] child.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct Stepper;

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
            height: px(24),
            padding: UiRect::horizontal(px(6)),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            border: px(1).all(),
            ..default()
        },
        ButtonStyle::Field.look(false, false, false),
        children![
            arrow_glyph("<"),
            (
                Text::default(),
                TextFont::from_font_size(14.0),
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
        TextFont::from_font_size(15.0).with_font(DISPLAY_FONT),
        TextColor(palette::ACCENT),
    )
}

#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct ToggleTrack;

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
            height: px(24),
            column_gap: px(8),
            align_items: AlignItems::Center,
            ..default()
        },
        children![
            (
                ToggleTrack,
                Node {
                    width: px(32),
                    height: px(16),
                    padding: px(2).all(),
                    border: px(1).all(),
                    ..default()
                },
                flat(palette::FIELD, palette::LINE),
                children![(
                    Node {
                        width: px(12),
                        height: percent(100),
                        ..default()
                    },
                    BackgroundColor(palette::TEXT),
                )],
            ),
            (
                Text::default(),
                TextFont::from_font_size(14.0),
                TextColor(palette::TEXT),
                ValueText,
            ),
        ],
    )
}

#[derive(Component, Clone, Copy, Debug, Default)]
pub(super) struct SliderFill;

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
            width: px(120),
            // Taller than its line: that is what the mouse can grab.
            height: px(14),
            padding: UiRect::vertical(px(5)),
            margin: px(50).right(),
            ..default()
        },
        children![
            (
                Node {
                    position_type: PositionType::Absolute,
                    top: px(5),
                    width: percent(100),
                    height: px(4),
                    ..default()
                },
                BackgroundColor(palette::FIELD_HOVERED),
                Pickable::IGNORE,
            ),
            (
                SliderFill,
                Node {
                    height: percent(100),
                    justify_content: JustifyContent::End,
                    ..default()
                },
                BackgroundColor(palette::ACCENT),
                children![(
                    // The knob, over the end of the fill.
                    Node {
                        width: px(4),
                        height: px(12),
                        margin: UiRect::new(px(0), px(-2), px(-4), px(0)),
                        flex_shrink: 0.0,
                        ..default()
                    },
                    BackgroundColor(palette::TEXT),
                )],
            ),
            (
                Text::default(),
                TextFont::from_font_size(14.0),
                TextColor(palette::TEXT),
                ValueText,
                Pickable::IGNORE,
                Node {
                    position_type: PositionType::Absolute,
                    left: percent(100),
                    top: px(-3),
                    margin: px(10).left(),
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
            margin: px(4).bottom(),
            border: px(1).bottom(),
            ..default()
        },
        BorderColor::all(palette::LINE),
    )
}

pub(crate) fn tab(label: &str) -> impl Bundle {
    (
        Tab,
        Hovered::default(),
        focus_ring(),
        Node {
            flex_grow: 1.0,
            padding: UiRect::axes(px(6), px(3)),
            justify_content: JustifyContent::Center,
            border: px(2).bottom(),
            ..default()
        },
        flat(Color::NONE, Color::NONE),
        children![(
            Text::new(label),
            TextFont::from_font_size(15.0),
            TextColor(palette::TEXT),
        )],
    )
}
