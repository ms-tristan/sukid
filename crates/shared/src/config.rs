//! Constants the client and the server must agree on.

use core::time::Duration;

/// Frequency of the fixed simulation step (`FixedUpdate`), identical on the client and the server.
pub const TICK_RATE_HZ: u64 = 64;

/// Duration of one simulation tick.
pub const TICK_DURATION: Duration = Duration::from_nanos(1_000_000_000 / TICK_RATE_HZ);

/// Default port of a game server.
///
/// The game runs over UDP on this port, and the server issues connect tokens over TCP on the same
/// port number (see [`crate::auth`]), so a server is reachable with a single address.
pub const DEFAULT_PORT: u16 = 7777;

/// Identifies this version of the network protocol.
///
/// It is derived from the crate version: clients and servers built from different releases refuse
/// each other during the connect-token handshake instead of misinterpreting each other's packets.
/// Lightyear additionally checks, once connected, that both sides registered the same protocol.
pub const PROTOCOL_ID: u64 = fnv1a_64(concat!("sukid@", env!("CARGO_PKG_VERSION")).as_bytes());

/// 64-bit FNV-1a hash, usable in constants.
const fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mut i = 0;
    while i < bytes.len() {
        hash ^= bytes[i] as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        i += 1;
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tick_duration_matches_tick_rate() {
        assert_eq!(TICK_DURATION, Duration::from_micros(15_625));
    }

    #[test]
    fn fnv1a_matches_reference_vectors() {
        assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a_64(b"a"), 0xaf63_dc4c_8601_ec8c);
    }
}
