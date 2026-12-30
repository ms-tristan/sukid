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

/// UDP port a server answers LAN discovery probes on (see [`crate::discovery`]).
///
/// It is separate from the game port because the game's UDP socket belongs to netcode, which
/// would treat a probe as a stray connection attempt.
pub const DISCOVERY_PORT: u16 = DEFAULT_PORT + 1;

/// Revision of the network protocol. Bump it whenever the wire format or the replicated components
/// change incompatibly (2: run, jump and crouch; 3: health, props, items and inventories; 4: aiming,
/// damage, deaths and bodies; 5: names, chat, emotes and voice; 6: slides, climbs and jump timing;
/// 7: pigeons, cats and zombies, their bodies, and petting; 8: rounds, reloads, rifles, supplies,
/// explosions and latencies; 9: the map sent with the connect token; 10: terrain and creatures in
/// the map, the plaza apart from the ground, hit confirmations; 11: monuments and stalls turn; 12:
/// painted terrain, the map as a compressed pack sent after the token; 13: scaled props; 14: the
/// time of day and the weather; 15: fixtures, doors, clips and ambient sounds; 16: fixtures broken
/// apart into parts, and their groups, flowing water and drowning, glass that breaks, vehicles; 17:
/// heads follow the gaze; 18: tunnel modules, their shells, rails and portals, failing lamps; 19:
/// trains' cars, their places and doors, trains standing in a map; 20: trains that move, players'
/// positions in their frames; 21: cars' end doors onto their gangways; 22: engines and their
/// levers, decorations, where a prop is grabbed, cars' speeds, players' momentum, impacts, players'
/// size, sleeping and getting up; 23: openings in the ground, stations with stairs to the surface; 27:
/// downed players; 28: stations dressed from the map's seed; 29: junctions' switches set by hand; 30: the horde;
/// 34: props switched off; 35: the stations' halls, signals; 36: zombies pounding on trains, steel stairs; 37:
/// mirrors, the introduction dressed again, trains' brakes and horns, doors' handles; 38: zombies climbing,
/// trains' batteries and the players' own, which they give each other; 39: rockfalls, the map of the lines, side
/// branches and their camps; 40: what a train's lamps have left; 42: the fog round the towns; 43: cars of several
/// kinds; 44: trains left on the rails, bolted pieces, headlamps; 45: the crew's charger, its batteries clipped on
/// it, players waking in it; 46: the handcar standing ready, the hoist's hooks, players flying; 47: no horde, robots' parts, the merchant;
/// 49: zombies slumped in the stations, longer tunnels; 51: the zombies' kin, what throws players; 52: robots'
/// upgrades).
/// The map travels with it, so changing [`crate::map::Map`] or what it lists (elements, props)
/// changes the wire format too.
const PROTOCOL_REVISION: u32 = 52;

/// Identifies this version of the network protocol.
///
/// It is derived from the crate version, [`PROTOCOL_REVISION`], the tunnel modules' files and the
/// layouts of the trains' cars (see [`crate::train::CarLayout`]): clients and servers built from
/// different releases or revisions refuse each other during the connect-token handshake instead of
/// misinterpreting each other's packets, and so do builds with different modules or cars (a map
/// names them, both sides build them from their own copies). Lightyear
/// additionally checks, once connected, that both sides registered the same protocol.
///
/// A static, not a constant, which every crate naming it would compute again.
#[allow(
    long_running_const_eval,
    reason = "half a megabyte of modules is hashed: long, not endless"
)]
pub static PROTOCOL_ID: u64 = fnv1a_files(
    fnv1a_files(
        fnv1a_64(
            fnv1a_64(
                FNV_OFFSET_BASIS,
                concat!("sukid@", env!("CARGO_PKG_VERSION")).as_bytes(),
            ),
            &PROTOCOL_REVISION.to_le_bytes(),
        ),
        crate::city::tunnel::ModuleKind::FILES,
    ),
    crate::train::LAYOUT_FILES,
);

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;

/// 64-bit FNV-1a hash of `bytes`, usable in constants. Start from [`FNV_OFFSET_BASIS`], or from a
/// previous hash to append more bytes to it.
const fn fnv1a_64(mut hash: u64, bytes: &[u8]) -> u64 {
    let mut i = 0;
    while i < bytes.len() {
        hash ^= bytes[i] as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        i += 1;
    }
    hash
}

/// [`fnv1a_64`] of every file of `files` in turn, from `hash`.
const fn fnv1a_files(mut hash: u64, files: &[&str]) -> u64 {
    let mut i = 0;
    while i < files.len() {
        hash = fnv1a_64(hash, files[i].as_bytes());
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
        assert_eq!(fnv1a_64(FNV_OFFSET_BASIS, b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a_64(FNV_OFFSET_BASIS, b"a"), 0xaf63_dc4c_8601_ec8c);
        // Hashing in several parts is the same as hashing everything at once.
        assert_eq!(
            fnv1a_64(fnv1a_64(FNV_OFFSET_BASIS, b"ab"), b"c"),
            fnv1a_64(FNV_OFFSET_BASIS, b"abc")
        );
    }
}
