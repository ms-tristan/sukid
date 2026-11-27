//! LAN server discovery: a client broadcasts a [`Probe`] over UDP, and every server that hears it
//! answers the sender with an [`Announce`].
//!
//! The format is hand-written and tiny instead of [`postcard`]: it is parsed from unauthenticated
//! packets that anyone on the network can forge, so decoding must be trivially safe. An announce
//! is never bigger than a probe ([`PROBE_LEN`]), so a spoofed probe cannot make a server amplify
//! traffic towards a victim.

use crate::config::PROTOCOL_ID;

/// Starts every discovery packet.
const MAGIC: &[u8; 8] = b"SUKIDLAN";

/// Version of this wire format, written after the magic. Bump it if the layout changes.
const VERSION: u8 = 1;

/// Size of the header shared by both packets: magic and version.
const HEADER_LEN: usize = MAGIC.len() + 1;

/// Exact size of a probe: padded so that no announce is bigger than the packet it answers.
pub const PROBE_LEN: usize = 64;

/// Longest server name, in UTF-8 bytes. Longer names are truncated on a character boundary.
pub const MAX_SERVER_NAME_BYTES: usize = 32;

/// Header, protocol id, three `u16`s and the name length, before the name itself.
const ANNOUNCE_FIXED_LEN: usize = HEADER_LEN + 8 + 2 + 2 + 2 + 1;

const _: () = assert!(ANNOUNCE_FIXED_LEN + MAX_SERVER_NAME_BYTES <= PROBE_LEN);
const _: () = assert!(MAX_SERVER_NAME_BYTES <= u8::MAX as usize);

/// Broadcast by a client looking for servers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Probe;

impl Probe {
    pub fn encode(self) -> [u8; PROBE_LEN] {
        let mut bytes = [0; PROBE_LEN];
        bytes[..MAGIC.len()].copy_from_slice(MAGIC);
        bytes[MAGIC.len()] = VERSION;
        bytes
    }

    /// Accepts exactly the packets [`encode`](Self::encode) produces.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        (bytes.len() == PROBE_LEN && has_header(bytes)).then_some(Self)
    }
}

/// A server's answer to a [`Probe`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Announce {
    /// The server's [`PROTOCOL_ID`]: compare it with [`PROTOCOL_ID`] to tell compatible servers.
    pub protocol_id: u64,
    /// UDP/TCP port of the game. The server's IP is the packet's source address.
    pub game_port: u16,
    pub players: u16,
    pub max_players: u16,
    /// At most [`MAX_SERVER_NAME_BYTES`] bytes.
    pub name: String,
}

impl Announce {
    /// Whether a client of this build can join the server.
    pub fn is_compatible(&self) -> bool {
        self.protocol_id == PROTOCOL_ID
    }

    /// Encodes the announce, truncating the name to [`MAX_SERVER_NAME_BYTES`] bytes. The result
    /// never exceeds [`PROBE_LEN`] bytes.
    pub fn encode(&self) -> Vec<u8> {
        let name = truncate_name(&self.name);
        let mut bytes = Vec::with_capacity(ANNOUNCE_FIXED_LEN + name.len());
        bytes.extend_from_slice(MAGIC);
        bytes.push(VERSION);
        bytes.extend_from_slice(&self.protocol_id.to_be_bytes());
        bytes.extend_from_slice(&self.game_port.to_be_bytes());
        bytes.extend_from_slice(&self.players.to_be_bytes());
        bytes.extend_from_slice(&self.max_players.to_be_bytes());
        // Fits: the name is capped at `MAX_SERVER_NAME_BYTES`, which is checked above to be a `u8`.
        bytes.push(name.len() as u8);
        bytes.extend_from_slice(name.as_bytes());
        bytes
    }

    /// Returns `None` for anything that [`encode`](Self::encode) could not have produced, and
    /// never panics.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < ANNOUNCE_FIXED_LEN || bytes.len() > PROBE_LEN || !has_header(bytes) {
            return None;
        }
        let rest = &bytes[HEADER_LEN..];
        let protocol_id = u64::from_be_bytes(rest[..8].try_into().ok()?);
        let game_port = u16::from_be_bytes(rest[8..10].try_into().ok()?);
        let players = u16::from_be_bytes(rest[10..12].try_into().ok()?);
        let max_players = u16::from_be_bytes(rest[12..14].try_into().ok()?);
        let name_len = usize::from(rest[14]);
        let name = rest.get(15..)?;
        if name_len > MAX_SERVER_NAME_BYTES || name.len() != name_len {
            return None;
        }
        Some(Self {
            protocol_id,
            game_port,
            players,
            max_players,
            name: str::from_utf8(name).ok()?.to_owned(),
        })
    }
}

fn has_header(bytes: &[u8]) -> bool {
    bytes.starts_with(MAGIC) && bytes.get(MAGIC.len()) == Some(&VERSION)
}

/// The longest prefix of `name` that fits [`MAX_SERVER_NAME_BYTES`] without splitting a character.
fn truncate_name(name: &str) -> &str {
    let mut end = name.len().min(MAX_SERVER_NAME_BYTES);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    &name[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn announce(name: &str) -> Announce {
        Announce {
            protocol_id: PROTOCOL_ID,
            game_port: 7777,
            players: 3,
            max_players: 32,
            name: name.into(),
        }
    }

    #[test]
    fn probe_round_trips() {
        let bytes = Probe.encode();
        assert_eq!(bytes.len(), PROBE_LEN);
        assert_eq!(Probe::decode(&bytes), Some(Probe));
    }

    #[test]
    fn probe_rejects_wrong_size_magic_and_version() {
        let good = Probe.encode();
        assert_eq!(Probe::decode(&good[..PROBE_LEN - 1]), None);
        assert_eq!(Probe::decode(&[&good[..], &[0]].concat()), None);
        assert_eq!(Probe::decode(&[]), None);
        let mut bad = good;
        bad[0] ^= 1;
        assert_eq!(Probe::decode(&bad), None);
        let mut bad = good;
        bad[MAGIC.len()] += 1;
        assert_eq!(Probe::decode(&bad), None);
    }

    #[test]
    fn announce_round_trips() {
        let a = announce("Sukid server");
        assert_eq!(Announce::decode(&a.encode()), Some(a));
        assert_eq!(Announce::decode(&announce("").encode()), Some(announce("")));
    }

    #[test]
    fn long_names_are_truncated_on_a_char_boundary() {
        let long = Announce::decode(&announce(&"a".repeat(100)).encode()).unwrap();
        assert_eq!(long.name.len(), MAX_SERVER_NAME_BYTES);
        // 3-byte characters: 32 bytes would cut the 11th one in two.
        let wide = Announce::decode(&announce(&"€".repeat(20)).encode()).unwrap();
        assert_eq!(wide.name, "€".repeat(10));
    }

    #[test]
    fn announce_never_outgrows_a_probe() {
        for name in ["", "x", &"a".repeat(500), &"😀".repeat(100)] {
            assert!(announce(name).encode().len() <= PROBE_LEN);
        }
    }

    #[test]
    fn announce_rejects_malformed_packets() {
        let good = announce("hello").encode();
        for len in 0..good.len() {
            assert_eq!(Announce::decode(&good[..len]), None, "length {len}");
        }
        assert_eq!(Announce::decode(&[&good[..], &[0]].concat()), None);
        let mut bad = good.clone();
        bad[0] ^= 1;
        assert_eq!(Announce::decode(&bad), None);
        let mut bad = good.clone();
        bad[MAGIC.len()] += 1;
        assert_eq!(Announce::decode(&bad), None);
        let mut bad = good.clone();
        *bad.last_mut().unwrap() = 0xff; // invalid UTF-8
        assert_eq!(Announce::decode(&bad), None);
        assert_eq!(Announce::decode(&Probe.encode()), None);
    }

    #[test]
    fn decoding_arbitrary_bytes_does_not_panic() {
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        for len in 0..=PROBE_LEN + 8 {
            let bytes: Vec<u8> = (0..len)
                .map(|_| {
                    seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                    (seed >> 56) as u8
                })
                .collect();
            let _ = Probe::decode(&bytes);
            let _ = Announce::decode(&bytes);
        }
    }
}
