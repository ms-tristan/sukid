//! Gamepad button symbols in text, drawn in the button font and in their colors on the pad.
//!
//! Prompts write symbols such as `✕` in their text: a [`GlyphText`] splits it into spans, so that
//! each symbol gets the font that has it.

use super::style::BUTTON_FONT;
use bevy::prelude::*;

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
