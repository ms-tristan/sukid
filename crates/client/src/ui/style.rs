//! The look every widget is built from: the palette, bevelled boxes, hard shadows and fonts.
//!
//! The fonts are built in and text shadows applied here, so that any text spawned anywhere gets the
//! interface's style without asking for it. The interface scale of the settings applies here too.

use crate::settings::Settings;
use bevy::prelude::*;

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
