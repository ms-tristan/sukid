//! Gamepad button symbols in text, drawn in the button font and in their colors on the pad.
//!
//! Prompts write symbols such as `✕` in their text: a [`GlyphText`] splits it into spans, so that
//! each symbol gets the font that has it.

use super::style::{BUTTON_FONT, palette};
use bevy::prelude::*;

/// The text of an entity with a [`Text`] that may name gamepad buttons: set it here instead, and
/// their symbols are drawn, each in its color.
#[derive(Component, Default, Debug)]
pub(crate) struct GlyphText(pub String);

/// Has the keys and buttons its [`GlyphText`] names in brackets stand out, in the accent's colour.
#[derive(Component, Default, Debug)]
pub(crate) struct KeyHints;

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

/// A piece of a text in one font and one colour.
#[derive(Debug, PartialEq)]
struct Run {
    text: String,
    symbol: Option<Symbol>,
    /// Whether it is in brackets, them included: a key.
    is_key: bool,
}

/// Splits a text into runs: each symbol on its own, and what is in brackets apart.
fn runs(text: &str) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    let mut in_key = false;
    for character in text.chars() {
        in_key |= character == '[';
        let symbol = symbol(character);
        match runs.last_mut() {
            Some(run) if run.symbol.is_none() && symbol.is_none() && run.is_key == in_key => {
                run.text.push(character);
            }
            _ => runs.push(Run {
                text: character.to_string(),
                symbol,
                is_key: in_key,
            }),
        }
        in_key &= character != ']';
    }
    runs
}

pub(super) fn plugin(app: &mut App) {
    // After the systems that write them, before the layout.
    app.add_systems(
        PostUpdate,
        draw_glyph_texts.before(bevy::ui::UiSystems::Content),
    );
}

/// Writes every [`GlyphText`] as spans, in the style of its entity.
fn draw_glyph_texts(
    texts: Query<
        (Entity, &GlyphText, &TextFont, &TextColor, Has<KeyHints>),
        Or<(Changed<GlyphText>, Changed<TextFont>, Changed<TextColor>)>,
    >,
    mut commands: Commands,
) {
    for (entity, GlyphText(text), font, color, shows_keys) in &texts {
        let mut root = commands.entity(entity);
        root.insert(Text::default()).despawn_children();
        for run in runs(text) {
            let mut font = font.clone();
            if run.symbol.is_some() {
                font.font = BUTTON_FONT.into();
                if let FontSize::Px(size) = font.font_size {
                    font.font_size = FontSize::Px(size * SYMBOL_SCALE);
                }
            }
            let color = match run.symbol {
                Some(Symbol::Colored(own)) => own,
                _ if shows_keys && run.is_key => palette::ACCENT,
                Some(Symbol::Plain) | None => color.0,
            };
            root.with_child((TextSpan::new(run.text), font, TextColor(color)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_symbols_and_keys_get_their_own_run() {
        let runs_of = |text| -> Vec<_> {
            runs(text)
                .into_iter()
                .map(|run| (run.text, run.is_key))
                .collect()
        };
        let symbols = runs_of("[□] Pick up ✕○").into_iter();
        let texts: Vec<_> = symbols.map(|(text, _)| text).collect();
        assert_eq!(texts, ["[", "□", "]", " Pick up ", "✕", "○"]);
        let keys = runs_of("Ada\n[Left click] Drag");
        let expected = [("Ada\n", false), ("[Left click]", true), (" Drag", false)];
        assert_eq!(keys, expected.map(|(text, key)| (text.to_owned(), key)));
        assert!(runs("").is_empty());
    }
}
