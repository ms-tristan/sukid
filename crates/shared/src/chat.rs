//! The text chat: what clients ask to say, and the lines the server sends everyone.
//!
//! Clients send raw text ([`SendChat`]). The server cleans it, limits how often each player
//! speaks, and sends every client the resulting [`ChatLine`], with the speaker's name as the
//! server knows it: a client can't speak in someone else's name.

use crate::names::{PlayerName, is_printable};
use lightyear::prelude::PeerId;
use serde::{Deserialize, Serialize};

/// The longest message, in characters: a line and a half of the chat box.
pub const MAX_MESSAGE_CHARS: usize = 120;

/// Chat lines, emote requests and announcements: reliable and in order.
pub struct ChatChannel;

/// Client → server: something the player wants to say.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SendChat(pub String);

/// Server → clients: a line of the chat.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum ChatLine {
    /// A player said `text` (already cleaned by [`clean_message`]).
    Said {
        speaker: PeerId,
        name: PlayerName,
        text: String,
    },
    Joined {
        player: PeerId,
        name: PlayerName,
    },
    Left {
        player: PeerId,
        name: PlayerName,
    },
}

/// A message as it can be shown: only printable characters, spaces in a row merged, at most
/// [`MAX_MESSAGE_CHARS`] characters. `None` if nothing is left to say.
pub fn clean_message(text: &str) -> Option<String> {
    let mut cleaned = String::with_capacity(text.len().min(4 * MAX_MESSAGE_CHARS));
    let words = text
        .split(|c: char| c.is_whitespace() || !is_printable(c))
        .filter(|word| !word.is_empty());
    for word in words {
        if !cleaned.is_empty() {
            cleaned.push(' ');
        }
        cleaned.push_str(word);
        if cleaned.chars().count() >= MAX_MESSAGE_CHARS {
            break;
        }
    }
    let cleaned: String = cleaned.chars().take(MAX_MESSAGE_CHARS).collect();
    let cleaned = cleaned.trim_end();
    (!cleaned.is_empty()).then(|| cleaned.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_cleaned() {
        assert_eq!(
            clean_message("  hello\n\t  world  ").as_deref(),
            Some("hello world")
        );
        assert_eq!(
            clean_message("ça va ? — oui…").as_deref(),
            Some("ça va ? — oui…")
        );
        // Hidden and reversing characters are dropped, like characters the font can't draw.
        assert_eq!(
            clean_message("a\u{202e}b\u{200b}c 😀 d").as_deref(),
            Some("a b c d")
        );
        assert_eq!(clean_message(" \n\u{7}  "), None);
        let long = "word ".repeat(100);
        let cleaned = clean_message(&long).unwrap();
        assert!(cleaned.chars().count() <= MAX_MESSAGE_CHARS);
        assert!(!cleaned.ends_with(' '));
    }
}
