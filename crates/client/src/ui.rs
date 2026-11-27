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

/// The interface of a PS2-era game: chunky raised boxes (a vertical gradient in a bevel, light on
/// top and dark below) with hard shadows, a cream frame around panels, bold warm colors. Sizes are
/// counted in lines of a 448-line picture (see `crate::screen`).
pub(crate) mod palette {
    use bevy::prelude::Color;

    pub const BACKGROUND: Color = Color::srgb(0.06, 0.05, 0.045);
    pub const OVERLAY: Color = Color::srgba(0.0, 0.0, 0.0, 0.5);
    /// A panel's gradient, top to bottom.
    pub const PANEL_TOP: Color = Color::srgba(0.20, 0.15, 0.11, 0.95);
    pub const PANEL_BOTTOM: Color = Color::srgba(0.05, 0.04, 0.03, 0.95);
    /// The frame of panels.
    pub const FRAME: Color = Color::srgb(0.93, 0.83, 0.60);
    pub const FIELD: Color = Color::srgb(0.07, 0.06, 0.05);
    pub const FIELD_HOVERED: Color = Color::srgb(0.16, 0.13, 0.10);
    pub const TEXT: Color = Color::srgb(0.98, 0.95, 0.88);
    pub const TEXT_MUTED: Color = Color::srgb(0.76, 0.70, 0.60);
    pub const TITLE: Color = Color::srgb(1.0, 0.80, 0.26);
    pub const ERROR: Color = Color::srgb(1.0, 0.36, 0.26);
    pub const HEALTH: Color = Color::srgb(0.40, 0.86, 0.26);
    pub const ACCENT: Color = Color::srgb(0.92, 0.50, 0.10);
    pub const ACCENT_HOVERED: Color = Color::srgb(1.0, 0.62, 0.18);
    pub const ACCENT_PRESSED: Color = Color::srgb(0.74, 0.36, 0.06);
    pub const SECONDARY: Color = Color::srgb(0.36, 0.27, 0.20);
    pub const SECONDARY_HOVERED: Color = Color::srgb(0.47, 0.36, 0.27);
    pub const SECONDARY_PRESSED: Color = Color::srgb(0.27, 0.20, 0.15);
    pub const SELECTION: Color = Color::srgb(0.60, 0.34, 0.10);
    pub const DISABLED: Color = Color::srgb(0.30, 0.28, 0.26);
    /// Bright enough to stand out against every other color of the palette.
    pub const FOCUS_RING: Color = Color::srgb(1.0, 0.92, 0.30);
}

/// `color`, lighter (towards white) or darker (towards black) by `amount`, keeping its opacity.
fn shade(color: Color, amount: f32) -> Color {
    let srgba = Srgba::from(color);
    let target = if amount >= 0.0 {
        Srgba::WHITE
    } else {
        Srgba::BLACK
    };
    let mixed = srgba.mix(&target, amount.abs());
    Color::Srgba(mixed.with_alpha(srgba.alpha))
}

/// A raised box of `color`: lighter on top, with a bevel lit from the top left.
pub(crate) fn raised(color: Color) -> (BackgroundGradient, BorderColor) {
    (
        LinearGradient::to_bottom(vec![
            ColorStop::auto(shade(color, 0.22)),
            ColorStop::auto(shade(color, -0.25)),
        ])
        .into(),
        BorderColor {
            top: shade(color, 0.5),
            left: shade(color, 0.3),
            bottom: shade(color, -0.6),
            right: shade(color, -0.45),
        },
    )
}

/// A sunken box of `color` (a field, a pressed button): its bevel is the other way around.
pub(crate) fn sunken(color: Color) -> (BackgroundGradient, BorderColor) {
    (
        LinearGradient::to_bottom(vec![
            ColorStop::auto(shade(color, -0.3)),
            ColorStop::auto(shade(color, 0.08)),
        ])
        .into(),
        BorderColor {
            top: shade(color, -0.6),
            left: shade(color, -0.45),
            bottom: shade(color, 0.45),
            right: shade(color, 0.3),
        },
    )
}

/// A hard shadow, without blur, `offset` pixels down and to the right.
pub(crate) fn hard_shadow(offset: f32) -> BoxShadow {
    BoxShadow::new(
        Color::srgba(0.0, 0.0, 0.0, 0.75),
        px(offset),
        px(offset),
        px(0),
        px(0),
    )
}

/// The font of titles and big figures: tall and bold. Every other text uses the default font,
/// which [`plugin`] replaces with a condensed one.
pub(crate) const DISPLAY_FONT: Handle<Font> =
    bevy::asset::uuid_handle!("70fbf424-0453-4c22-8fc5-6ebc9e4a4401");

/// Both fonts are built in, like Bevy's own default font: text must show from the first frame.
const BODY_FONT_DATA: &[u8] = include_bytes!("../assets/fonts/BarlowCondensed-SemiBold.ttf");
const DISPLAY_FONT_DATA: &[u8] = include_bytes!("../assets/fonts/Anton-Regular.ttf");

/// The symbols of gamepad buttons, which the other fonts don't all have: drawn by
/// `tools/generate_button_font.py`.
const BUTTON_FONT: Handle<Font> = bevy::asset::uuid_handle!("0b6a4f0e-8d0c-4f57-9a43-9c1f6e2b7d15");
const BUTTON_FONT_DATA: &[u8] = include_bytes!("../assets/fonts/SukidButtons.ttf");

/// The text of an entity with a [`Text`] that may name gamepad buttons: set it here instead, and
/// their symbols are drawn, each in its color.
#[derive(Component, Default, Debug)]
pub(crate) struct GlyphText(pub String);

/// Symbols are drawn this much bigger than the text around them: their details must read at the
/// size of a caption.
const SYMBOL_SCALE: f32 = 1.35;

/// A character of the button font.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Symbol {
    /// In the color it's printed in on the pad.
    Colored(Color),
    /// In the color of the text around it.
    Plain,
}

fn symbol(character: char) -> Option<Symbol> {
    use Symbol::{Colored, Plain};
    Some(match character {
        '✕' => Colored(Color::srgb(0.55, 0.70, 1.0)),
        '○' => Colored(Color::srgb(1.0, 0.45, 0.42)),
        '□' => Colored(Color::srgb(0.95, 0.60, 0.88)),
        '△' => Colored(Color::srgb(0.40, 0.90, 0.68)),
        // D-pad, left stick, Start, Select (PlayStation's, then Xbox's View), Nintendo's + and −.
        '✚' | '◉' | '☰' | '▭' | '⧉' | '⊕' | '⊖' => Plain,
        _ => return None,
    })
}

/// Splits a text into runs of one font: each symbol on its own.
fn runs(text: &str) -> Vec<(String, Option<Symbol>)> {
    let mut runs: Vec<(String, Option<Symbol>)> = Vec::new();
    for character in text.chars() {
        let symbol = symbol(character);
        match runs.last_mut() {
            Some((run, None)) if symbol.is_none() => run.push(character),
            _ => runs.push((character.to_string(), symbol)),
        }
    }
    runs
}

/// Writes every [`GlyphText`] as spans, in the style of its entity.
fn draw_glyph_texts(
    texts: Query<
        (Entity, &GlyphText, &TextFont, &TextColor),
        Or<(Changed<GlyphText>, Changed<TextFont>, Changed<TextColor>)>,
    >,
    mut commands: Commands,
) {
    for (entity, GlyphText(text), font, color) in &texts {
        let mut root = commands.entity(entity);
        root.insert(Text::default()).despawn_children();
        for (run, symbol) in runs(text) {
            let mut font = font.clone();
            if symbol.is_some() {
                font.font = BUTTON_FONT.into();
                if let FontSize::Px(size) = font.font_size {
                    font.font_size = FontSize::Px(size * SYMBOL_SCALE);
                }
            }
            let color = match symbol {
                Some(Symbol::Colored(own)) => own,
                Some(Symbol::Plain) | None => color.0,
            };
            root.with_child((TextSpan::new(run), font, TextColor(color)));
        }
    }
}

/// Every text casts a hard black shadow, to stay readable over anything.
pub(crate) fn text_shadow(offset: f32) -> TextShadow {
    TextShadow {
        offset: Vec2::splat(offset),
        color: Color::BLACK,
    }
}

pub(crate) fn plugin(app: &mut App) {
    let mut fonts = app.world_mut().resource_mut::<Assets<Font>>();
    for (handle, data) in [
        (Handle::default(), BODY_FONT_DATA),
        (DISPLAY_FONT, DISPLAY_FONT_DATA),
        (BUTTON_FONT, BUTTON_FONT_DATA),
    ] {
        if let Err(error) = fonts.insert(&handle, Font::from_bytes(data.to_vec())) {
            warn!("Cannot use the interface's font: {error}");
        }
    }
    app.add_systems(PostUpdate, shadow_texts);
    // After the systems that write them, before the layout.
    app.add_systems(
        PostUpdate,
        draw_glyph_texts.before(bevy::ui::UiSystems::Content),
    );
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

fn shadow_texts(texts: Query<Entity, (Added<Text>, Without<TextShadow>)>, mut commands: Commands) {
    for text in &texts {
        commands.entity(text).insert(text_shadow(1.0));
    }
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

/// A column of widgets, in a framed box.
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
            row_gap: px(5),
            padding: UiRect::axes(px(16), px(12)),
            border: px(2).all(),
            ..default()
        },
        (
            BackgroundGradient::from(LinearGradient::to_bottom(vec![
                ColorStop::auto(palette::PANEL_TOP),
                ColorStop::auto(palette::PANEL_BOTTOM),
            ])),
            BorderColor::all(palette::FRAME),
            // A black line around the frame, and the panel's shadow.
            Outline::new(px(1), px(0), Color::BLACK),
            hard_shadow(5.0),
        ),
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
        TextFont::from_font_size(34.0).with_font(DISPLAY_FONT),
        TextColor(palette::TITLE),
        text_shadow(2.0),
        Node {
            margin: px(2).bottom(),
            align_self: AlignSelf::Center,
            ..default()
        },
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
            border: px(2).all(),
            ..default()
        },
        sunken(palette::FIELD),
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

    /// How it looks in a state: fields are always sunken, buttons sink when pressed.
    fn look(
        self,
        hovered: bool,
        pressed: bool,
        disabled: bool,
    ) -> (BackgroundGradient, BorderColor) {
        let [normal, hover, press] = self.colors();
        let color = match (disabled, pressed, hovered) {
            (true, _, _) => palette::DISABLED,
            (false, true, _) => press,
            (false, false, true) => hover,
            (false, false, false) => normal,
        };
        if pressed || self == Self::Field {
            sunken(color)
        } else {
            raised(color)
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
            margin: px(5).top(),
            padding: UiRect::axes(px(12), px(4)),
            justify_content: JustifyContent::Center,
            border: px(2).all(),
            ..default()
        },
        style.look(false, false, false),
        hard_shadow(3.0),
        children![(
            Text::new(label),
            TextFont::from_font_size(17.0),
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
            height: px(24),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: px(2).all(),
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
            height: px(24),
            padding: UiRect::horizontal(px(6)),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            border: px(2).all(),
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
        TextColor(palette::ACCENT_HOVERED),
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
            height: px(24),
            column_gap: px(8),
            align_items: AlignItems::Center,
            ..default()
        },
        children![
            (
                ToggleTrack,
                Node {
                    width: px(36),
                    height: px(18),
                    padding: px(1).all(),
                    border: px(2).all(),
                    ..default()
                },
                sunken(palette::FIELD),
                children![(
                    Node {
                        width: px(14),
                        height: px(12),
                        border: px(2).all(),
                        ..default()
                    },
                    raised(palette::TEXT_MUTED),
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
            width: px(120),
            height: px(12),
            margin: px(50).right(),
            border: px(2).all(),
            ..default()
        },
        sunken(palette::FIELD),
        children![
            (
                SliderFill,
                Node {
                    height: percent(100),
                    ..default()
                },
                raised(palette::ACCENT).0,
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
                    top: px(-6),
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
            column_gap: px(3),
            padding: px(4).bottom(),
            margin: px(4).bottom(),
            border: px(2).bottom(),
            ..default()
        },
        BorderColor::all(palette::FRAME),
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
            border: px(2).all(),
            ..default()
        },
        raised(palette::SECONDARY),
        children![(
            Text::new(label),
            TextFont::from_font_size(15.0),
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
            &mut BackgroundGradient,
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
            &mut BackgroundGradient,
            &mut BorderColor,
        ),
        With<Tab>,
    >,
) {
    for (hovered, selected, mut background, mut border) in &mut tabs {
        let (new_background, new_border) = match (selected, hovered.get()) {
            (true, _) => raised(palette::ACCENT),
            (false, true) => raised(palette::SECONDARY_HOVERED),
            (false, false) => raised(palette::SECONDARY),
        };
        background.set_if_neq(new_background);
        border.set_if_neq(new_border);
    }
}

fn style_toggles(
    toggles: Query<(&Children, Has<Checked>), With<Checkbox>>,
    mut tracks: Query<(&mut Node, &mut BackgroundGradient, &mut BorderColor), With<ToggleTrack>>,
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
                    sunken(palette::ACCENT)
                } else {
                    sunken(palette::FIELD)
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
            BorderColor::all(palette::ACCENT_HOVERED)
        } else {
            sunken(palette::FIELD).1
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_symbols_get_their_own_run() {
        let texts: Vec<_> = runs("[□] Pick up ✕○")
            .into_iter()
            .map(|(run, _)| run)
            .collect();
        assert_eq!(texts, ["[", "□", "] Pick up ", "✕", "○"]);
        assert!(runs("").is_empty());
    }
}
