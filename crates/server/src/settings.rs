use crate::npcs::Population;
use bevy::prelude::*;
use core::net::SocketAddr;
use lightyear::netcode::{Key, PRIVATE_KEY_BYTES, generate_key};
use std::path::PathBuf;
use sukid_shared::map::Map;
use sukid_shared::pack::Asset;
#[cfg(test)]
use sukid_shared::sky::DEFAULT_DAY_SECONDS;

/// Environment variable holding the netcode private key, as 64 hexadecimal characters.
pub const PRIVATE_KEY_ENV: &str = "SUKID_PRIVATE_KEY";

/// Configuration of a game server.
#[derive(Resource, Clone)]
pub struct ServerSettings {
    /// Address to listen on: UDP for the game, TCP (same port) for connect tokens.
    /// Port `0` lets the OS pick a free port, see [`ServerListenAddr`](crate::ServerListenAddr).
    pub bind: SocketAddr,
    /// Maximum number of players connected at the same time.
    pub max_players: usize,
    /// Name shown in the LAN server list.
    pub name: String,
    /// UDP address answering LAN discovery probes, `None` to stay invisible on the LAN. Port `0`
    /// lets the OS pick, see [`DiscoveryAddr`](crate::DiscoveryAddr).
    pub discovery: Option<SocketAddr>,
    /// Key signing and encrypting connect tokens. Whoever knows it can let anyone in: keep it secret.
    pub private_key: Key,
    /// How many creatures of each kind live in the city.
    pub npcs: Population,
    /// The map the server runs, and sends to every client.
    pub map: Map,
    /// What the map brings along (models, textures): sent to every client with it.
    pub assets: Vec<Asset>,
    /// How long a day lasts, from one noon to the next, in seconds.
    pub day_seconds: f32,
    /// The folder players' trains are saved in, `None` to forget them when they leave.
    pub saves: Option<PathBuf>,
}

impl ServerSettings {
    /// Reads the private key from [`PRIVATE_KEY_ENV`], or generates a random one.
    ///
    /// Since this server issues its own connect tokens, a random key per process is the safest
    /// default: there is no secret to store or leak. Set the variable when tokens are issued by an
    /// external backend (e.g. a matchmaker shared by several servers), which must use the same key.
    pub fn private_key_from_env() -> Result<Key, SettingsError> {
        match std::env::var(PRIVATE_KEY_ENV) {
            Ok(hex) => parse_private_key(&hex),
            Err(std::env::VarError::NotPresent) => Ok(generate_key()),
            Err(std::env::VarError::NotUnicode(_)) => Err(SettingsError::InvalidPrivateKey),
        }
    }
}

// Never print the private key, even in debug logs.
impl core::fmt::Debug for ServerSettings {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ServerSettings")
            .field("bind", &self.bind)
            .field("max_players", &self.max_players)
            .field("npcs", &self.npcs)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SettingsError {
    #[error("{PRIVATE_KEY_ENV} must contain exactly {} hexadecimal characters", 2 * PRIVATE_KEY_BYTES)]
    InvalidPrivateKey,
}

/// Parses a private key written as hexadecimal characters.
pub fn parse_private_key(hex: &str) -> Result<Key, SettingsError> {
    let hex = hex.trim().as_bytes();
    if hex.len() != 2 * PRIVATE_KEY_BYTES {
        return Err(SettingsError::InvalidPrivateKey);
    }
    let mut key = [0; PRIVATE_KEY_BYTES];
    for (byte, pair) in key.iter_mut().zip(hex.as_chunks::<2>().0) {
        let pair = core::str::from_utf8(pair).map_err(|_| SettingsError::InvalidPrivateKey)?;
        *byte = u8::from_str_radix(pair, 16).map_err(|_| SettingsError::InvalidPrivateKey)?;
    }
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_keys() {
        let hex = "00ff10".repeat(10) + "abcd";
        let key = parse_private_key(&hex).unwrap();
        assert_eq!(&key[..3], &[0x00, 0xff, 0x10]);
        assert_eq!(&key[30..], &[0xab, 0xcd]);
    }

    #[test]
    fn rejects_invalid_keys() {
        assert!(parse_private_key("abcd").is_err());
        assert!(parse_private_key(&"zz".repeat(32)).is_err());
        assert!(parse_private_key(&"é".repeat(32)).is_err());
    }

    #[test]
    fn debug_output_hides_the_key() {
        let settings = ServerSettings {
            bind: "0.0.0.0:7777".parse().unwrap(),
            max_players: 8,
            name: "Test".into(),
            discovery: None,
            private_key: [0xab; PRIVATE_KEY_BYTES],
            npcs: Population::none(),
            map: Map::empty(Vec2::splat(10.0)),
            assets: Vec::new(),
            day_seconds: DEFAULT_DAY_SECONDS,
            saves: None,
        };
        assert!(!format!("{settings:?}").contains("171"));
    }
}
