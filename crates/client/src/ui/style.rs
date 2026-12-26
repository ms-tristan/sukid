//! The look every widget is built from: the palette, flat boxes and fonts.
//!
//! The fonts are built in and text shadows applied here, so that any text spawned anywhere gets the
//! interface's style without asking for it. The interface scale of the settings applies here too.

use crate::settings::Settings;
use bevy::prelude::*;

/// The interface is printed as the world is: plates of ink, text the colour of its paper, thin lines,
/// and the amber of a lamp for the one thing that matters on a screen. Red only warns. Sizes are
/// counted in lines of a 448-line picture (see `crate::screen`). Colours blend as light does: a little
/// paper over ink goes a long way.
pub(crate) mod palette {
    use bevy::prelude::Color;

    const fn ink(opacity: f32) -> Color {
        Color::srgba(0.045, 0.04, 0.05, opacity)
    }

    const fn paper(opacity: f32) -> Color {
        Color::srgba(0.98, 0.95, 0.88, opacity)
    }

    pub const INK: Color = ink(1.0);
    /// Over the world, behind a menu.
    pub const OVERLAY: Color = ink(0.8);
    pub const PANEL: Color = ink(0.97);
    /// What the HUD is written on: the world shows through, and the text reads over snow as in a
    /// tunnel.
    pub const PLATE: Color = ink(0.84);
    /// A plate that stands out from the others.
    pub const CHOSEN: Color = Color::srgba(0.30, 0.27, 0.26, 0.92);
    pub const LINE: Color = paper(0.05);
    pub const FIELD: Color = paper(0.012);
    pub const FIELD_HOVERED: Color = paper(0.05);
    pub const TEXT: Color = paper(1.0);
    pub const TEXT_MUTED: Color = Color::srgb(0.76, 0.70, 0.60);
    pub const ERROR: Color = Color::srgb(0.96, 0.33, 0.23);
    pub const GOOD: Color = Color::srgb(0.62, 0.80, 0.50);
    pub const ACCENT: Color = Color::srgb(0.94, 0.65, 0.25);
    pub const ACCENT_HOVERED: Color = Color::srgb(1.0, 0.77, 0.42);
    pub const ACCENT_PRESSED: Color = Color::srgb(0.76, 0.50, 0.17);
    pub const SECONDARY: Color = paper(0.018);
    pub const SECONDARY_HOVERED: Color = paper(0.09);
    pub const SECONDARY_PRESSED: Color = paper(0.008);
    pub const SELECTION: Color = Color::srgb(0.55, 0.36, 0.12);
    pub const DISABLED: Color = paper(0.004);
    /// Bright enough to stand out against every other color of the palette.
    pub const FOCUS_RING: Color = Color::srgb(1.0, 0.98, 0.93);
}

/// A box of one colour, with a line around it (where its node has a border).
pub(crate) fn flat(fill: Color, line: Color) -> (BackgroundColor, BorderColor) {
    (BackgroundColor(fill), BorderColor::all(line))
}

/// The font of titles and big figures: tall and bold. Every other text uses the default font,
/// which [`plugin`] replaces with a condensed one.
pub(crate) const DISPLAY_FONT: Handle<Font> =
    bevy::asset::uuid_handle!("70fbf424-0453-4c22-8fc5-6ebc9e4a4401");

/// Both fonts are built in, like Bevy's own default font: text must show from the first frame.
const BODY_FONT_DATA: &[u8] = include_bytes!("../../assets/fonts/BarlowCondensed-SemiBold.ttf");
const DISPLAY_FONT_DATA: &[u8] = include_bytes!("../../assets/fonts/Anton-Regular.ttf");

/// The symbols of gamepad buttons, which the other fonts don't all have: drawn by
/// `tools/generate_button_font.py`.
pub(super) const BUTTON_FONT: Handle<Font> =
    bevy::asset::uuid_handle!("0b6a4f0e-8d0c-4f57-9a43-9c1f6e2b7d15");
const BUTTON_FONT_DATA: &[u8] = include_bytes!("../../assets/fonts/SukidButtons.ttf");

/// Every text casts a hard black shadow, to stay readable over anything.
pub(crate) fn text_shadow(offset: f32) -> TextShadow {
    TextShadow {
        offset: Vec2::splat(offset),
        color: Color::BLACK,
    }
}

pub(super) fn plugin(app: &mut App) {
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
    app.add_systems(
        Update,
        apply_interface_scale.run_if(resource_changed::<Settings>),
    );
}

/// For text on a bright box, which needs no shadow.
pub(crate) const NO_SHADOW: TextShadow = TextShadow {
    offset: Vec2::ZERO,
    color: Color::NONE,
};

fn shadow_texts(texts: Query<Entity, (Added<Text>, Without<TextShadow>)>, mut commands: Commands) {
    for text in &texts {
        commands.entity(text).insert(text_shadow(1.0));
    }
}

fn apply_interface_scale(settings: Res<Settings>, mut scale: ResMut<UiScale>) {
    if scale.0 != settings.hud.interface_scale {
        scale.0 = settings.hud.interface_scale;
    }
}
