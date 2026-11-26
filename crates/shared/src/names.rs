//! What players call themselves, and which characters the interface can show.
//!
//! A name is chosen in the menu and sent with the connect-token request. The server checks it and
//! writes it in the token's user data, which netcode hands back when the client connects: the name
//! is sealed in the session like the client id, so a client can't change it or take another's once
//! in game. A backend issuing tokens for accounts would write the account's name there instead.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

/// The longest name, in characters: it must fit above a head and in front of a chat line.
pub const MAX_NAME_CHARS: usize = 16;

/// Whether the interface's font can draw `c`, and it is safe to show: no control or formatting
/// characters (which could reverse or hide text), and only the Latin alphabets the font covers,
/// with the usual punctuation. Names and chat messages keep these characters only.
pub fn is_printable(c: char) -> bool {
    !c.is_control()
        && matches!(c as u32,
            0x20..=0x7e
            | 0xa1..=0x24f
            // Dashes, quotes, ellipsis and bullets, but not the bidirectional controls among them.
            | 0x2010..=0x2027
            | 0x2030..=0x205e
            | 0x20ac
        )
}

/// A player's name: 1 to [`MAX_NAME_CHARS`] letters, digits, spaces and `_-.'`, without spaces at
/// either end or two in a row.
///
/// Decoding checks it too, so a name received from the network is always valid.
#[derive(
    Component, Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Reflect,
)]
#[serde(try_from = "String", into = "String")]
pub struct PlayerName(String);

/// Why a name was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NameError {
    #[error("Choose a name.")]
    Empty,
    #[error("A name has at most {MAX_NAME_CHARS} characters.")]
    TooLong,
    #[error("A name can't contain \"{0}\": use letters, digits, spaces and _-.'")]
    InvalidCharacter(char),
    /// Received with spaces at an end or in a row: whoever sent it didn't check it.
    #[error("A name can't start or end with a space, nor have two in a row.")]
    Untidy,
}

impl PlayerName {
    /// Checks a name typed by a player. Spaces at either end are removed, and spaces in a row
    /// merged.
    pub fn new(name: &str) -> Result<Self, NameError> {
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() {
            return Err(NameError::Empty);
        }
        if let Some(c) = name.chars().find(|&c| !Self::allows(c)) {
            return Err(NameError::InvalidCharacter(c));
        }
        if name.chars().count() > MAX_NAME_CHARS {
            return Err(NameError::TooLong);
        }
        Ok(Self(name))
    }

    /// Whether a name may contain `c`.
    pub fn allows(c: char) -> bool {
        is_printable(c) && (c.is_alphanumeric() || matches!(c, ' ' | '_' | '-' | '.' | '\''))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The same name with a number after it, to tell apart players who chose the same one. The
    /// name is cut if it would get too long.
    pub fn numbered(&self, number: u32) -> Self {
        let suffix = format!(" {number}");
        let kept = MAX_NAME_CHARS.saturating_sub(suffix.len());
        let base: String = self.0.chars().take(kept).collect();
        Self(format!("{}{suffix}", base.trim_end()))
    }

    /// The name as written in a connect token's user data: its length, then its UTF-8 bytes. A
    /// valid name always fits (at most 16 characters of 4 bytes).
    pub fn to_user_data<const N: usize>(&self) -> [u8; N] {
        let mut data = [0; N];
        let bytes = self.0.as_bytes();
        let len = bytes
            .len()
            .min(N.saturating_sub(1))
            .min(usize::from(u8::MAX));
        if let Some((first, rest)) = data.split_first_mut() {
            *first = len as u8;
            rest[..len].copy_from_slice(&bytes[..len]);
        }
        data
    }

    /// Reads a name written by [`Self::to_user_data`]; `None` if there isn't a valid one.
    pub fn from_user_data(data: &[u8]) -> Option<Self> {
        let (&len, rest) = data.split_first()?;
        let bytes = rest.get(..usize::from(len))?;
        let name = core::str::from_utf8(bytes).ok()?;
        Self::new(name).ok().filter(|valid| valid.0 == name)
    }
}

/// What players are called when they didn't choose a name.
impl Default for PlayerName {
    fn default() -> Self {
        Self("Player".to_owned())
    }
}

impl core::fmt::Display for PlayerName {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for PlayerName {
    type Error = NameError;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        let valid = Self::new(&name)?;
        // Only names already in their clean form travel on the network.
        if valid.0 == name {
            Ok(valid)
        } else {
            Err(NameError::Untidy)
        }
    }
}

impl From<PlayerName> for String {
    fn from(name: PlayerName) -> Self {
        name.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_trimmed_and_checked() {
        assert_eq!(PlayerName::new("  Carl   J  ").unwrap().as_str(), "Carl J");
        assert_eq!(
            PlayerName::new("Zoé_l'Été-2.0").unwrap().as_str(),
            "Zoé_l'Été-2.0"
        );
        assert_eq!(PlayerName::new("   "), Err(NameError::Empty));
        assert_eq!(
            PlayerName::new("seventeen letters"),
            Err(NameError::TooLong)
        );
        assert_eq!(
            PlayerName::new("a<b"),
            Err(NameError::InvalidCharacter('<'))
        );
        // Right-to-left override, zero-width space, an emoji and CJK: none can be shown safely.
        for name in ["ab\u{202e}cd", "ab\u{200b}", "ab😀", "名前"] {
            assert!(PlayerName::new(name).is_err(), "{name:?}");
        }
    }

    #[test]
    fn names_round_trip_through_user_data() {
        let name = PlayerName::new("Ünïcödé Ñame").unwrap();
        let data: [u8; 256] = name.to_user_data();
        assert_eq!(PlayerName::from_user_data(&data), Some(name));
        assert_eq!(PlayerName::from_user_data(&[0; 256]), None);
        assert_eq!(PlayerName::from_user_data(&[3, b'a', 0xff, b'c']), None);
        assert_eq!(PlayerName::from_user_data(&[9, b'a']), None);
        // Not in its clean form: whoever wrote it didn't check it.
        assert_eq!(PlayerName::from_user_data(&[3, b' ', b'a', b' ']), None);
    }

    #[test]
    fn only_clean_names_decode() {
        let encode = |name: &str| postcard::to_stdvec(&name.to_owned()).unwrap();
        assert!(postcard::from_bytes::<PlayerName>(&encode("Carl")).is_ok());
        assert!(postcard::from_bytes::<PlayerName>(&encode(" Carl")).is_err());
        assert!(postcard::from_bytes::<PlayerName>(&encode("C\u{202e}arl")).is_err());
    }

    #[test]
    fn the_default_name_is_valid() {
        let name = PlayerName::default();
        assert_eq!(PlayerName::new(name.as_str()), Ok(name));
    }

    #[test]
    fn numbered_names_stay_short() {
        let name = PlayerName::new("Sixteen letters!".replace('!', "s").as_str()).unwrap();
        let numbered = name.numbered(12);
        assert_eq!(numbered.as_str(), "Sixteen lette 12");
        assert!(PlayerName::new(numbered.as_str()).is_ok());
        assert_eq!(
            PlayerName::new("Carl").unwrap().numbered(2).as_str(),
            "Carl 2"
        );
    }
}
