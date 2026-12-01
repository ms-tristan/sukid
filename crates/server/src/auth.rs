//! Issues netcode connect tokens to clients, over TCP (see [`sukid_shared::auth`]).
//!
//! This endpoint is the only way in: the UDP game server rejects every client that doesn't present
//! a token signed with the server's private key, and the token fixes the client's id.

use async_io::Timer;
use async_net::{TcpListener, TcpStream};
use bevy::prelude::*;
use bevy::tasks::IoTaskPool;
use core::net::{IpAddr, Ipv6Addr, SocketAddr};
use core::time::Duration;
use lightyear::netcode::{ConnectToken, Key, USER_DATA_BYTES};
use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use sukid_shared::auth::{
    self, DenyReason, HANDSHAKE_TIMEOUT, PACK_STALL, PACK_TIMEOUT, TokenRequest, TokenResponse,
};
use sukid_shared::config::PROTOCOL_ID;
use sukid_shared::names::PlayerName;

/// Seconds without receiving any packet after which a connection is dropped (written in tokens).
pub(crate) const CONNECTION_TIMEOUT_SECS: i32 = 5;
/// A token must be used within this delay: the player gets it before the map, which may take up to
/// [`PACK_TIMEOUT`] to arrive, and still has to connect afterwards.
const TOKEN_EXPIRY_SECS: i32 = PACK_TIMEOUT.as_secs() as i32 + 30;

/// How many of something one machine, and all of them, may hold at once.
#[derive(Clone, Copy)]
struct Limits {
    total: usize,
    per_source: usize,
}

/// Bounds the resources an attacker can tie up by opening connections without completing them.
/// Per source, enough for players behind the same router, as a handshake only takes a moment.
const HANDSHAKES: Limits = Limits {
    total: 64,
    per_source: 8,
};

/// The transfers of the map, which last longer and send much more: they have their own, smaller
/// share, so that they can't use up the handshakes, and no source can hold many.
const TRANSFERS: Limits = Limits {
    total: 16,
    per_source: 2,
};

/// Generates connect tokens for this server.
pub(crate) struct TokenIssuer {
    private_key: Key,
    /// The address the UDP game server is bound to. It is written in the encrypted part of every
    /// token, and the game server only accepts tokens carrying its own address.
    game_addr: SocketAddr,
    /// The map the server runs with its assets, as a pack: sent after every token, as it is.
    pack: Arc<[u8]>,
}

impl TokenIssuer {
    pub(crate) fn new(private_key: Key, game_addr: SocketAddr, pack: Vec<u8>) -> Self {
        Self {
            private_key,
            game_addr,
            pack: pack.into(),
        }
    }

    fn respond(&self, request: &TokenRequest) -> TokenResponse {
        if request.protocol_id != PROTOCOL_ID {
            return TokenResponse::Denied(DenyReason::IncompatibleVersion);
        }
        // The client checked it already: only a modified one sends an invalid name.
        let Ok(name) = PlayerName::new(&request.name) else {
            return TokenResponse::Denied(DenyReason::InvalidName);
        };
        // Client ids are random 64-bit values: unpredictable, and collisions are negligible (the
        // game server would refuse a duplicate anyway).
        let client_id = rand::random();
        match self.connect_token(client_id, request.server_addr, &name) {
            Ok(connect_token) => TokenResponse::Granted { connect_token },
            Err(error) => {
                error!("Failed to generate a connect token: {error}");
                TokenResponse::Denied(DenyReason::ServerError)
            }
        }
    }

    fn connect_token(
        &self,
        client_id: u64,
        public_addr: SocketAddr,
        name: &PlayerName,
    ) -> Result<Vec<u8>> {
        let token = ConnectToken::build(public_addr, PROTOCOL_ID, client_id, self.private_key)
            .internal_addresses(self.game_addr)?
            // Encrypted with the rest of the private part: netcode hands it back on connection.
            .user_data(name.to_user_data::<USER_DATA_BYTES>())
            .expire_seconds(TOKEN_EXPIRY_SECS)
            .timeout_seconds(CONNECTION_TIMEOUT_SECS)
            .generate()?;
        Ok(token.try_into_bytes()?.to_vec())
    }
}

/// Serves token requests until the returned future is dropped.
pub(crate) async fn serve(listener: TcpListener, issuer: TokenIssuer) {
    let issuer = Arc::new(issuer);
    let handshakes = Arc::new(Mutex::new(Vec::new()));
    let transfers = Arc::new(Mutex::new(Vec::new()));
    loop {
        let (stream, peer) = match listener.accept().await {
            Ok(connection) => connection,
            Err(error) => {
                // Typically the process ran out of file descriptors: back off instead of spinning.
                warn!("Failed to accept a token request: {error}");
                Timer::after(Duration::from_millis(100)).await;
                continue;
            }
        };
        let Some(slot) = Slot::acquire(&handshakes, peer.ip(), HANDSHAKES) else {
            debug!("Too many concurrent token requests, dropping {peer}");
            continue;
        };
        let issuer = issuer.clone();
        let transfers = transfers.clone();
        IoTaskPool::get()
            .spawn(async move {
                match handshake(stream, peer.ip(), slot, &issuer, &transfers).await {
                    Ok(()) => debug!("Answered the token request of {peer}"),
                    Err(error) => debug!("Token request from {peer} failed: {error}"),
                }
            })
            .detach();
    }
}

async fn handshake(
    mut stream: TcpStream,
    peer: IpAddr,
    slot: Slot,
    issuer: &TokenIssuer,
    transfers: &Arc<Slots>,
) -> io::Result<()> {
    let response = auth::with_timeout(HANDSHAKE_TIMEOUT, async {
        let request: TokenRequest = auth::receive(&mut stream, auth::MAX_REQUEST_LEN).await?;
        let response = issuer.respond(&request);
        auth::send(&mut stream, &response).await?;
        Ok(response)
    })
    .await?;
    // The exchange of messages is over: its slot goes back, and the map has a slot of its own.
    drop(slot);
    if matches!(response, TokenResponse::Granted { .. }) {
        let Some(_transfer) = Slot::acquire(transfers, peer, TRANSFERS) else {
            return Err(io::Error::other("too many maps being sent"));
        };
        // The map can be big: it has more time than the exchange of messages, as long as the
        // player keeps taking it.
        let sending = auth::send_blob_while_reading(&mut stream, &issuer.pack, PACK_STALL);
        auth::with_timeout(PACK_TIMEOUT, sending).await?;
    }
    Ok(())
}

/// Who a connection comes from, for the per-source limit. An IPv6 host usually has a whole /64 to
/// itself, so counting its addresses one by one would not limit it.
fn source_of(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(v6) => Ipv6Addr::from_bits(v6.to_bits() & (!0 << 64)).into(),
        v4 => v4,
    }
}

/// The sources of what is in flight, one entry each.
type Slots = Mutex<Vec<IpAddr>>;

/// Counts something in flight (a handshake, a transfer) for as long as it is alive.
struct Slot {
    slots: Arc<Slots>,
    source: IpAddr,
}

impl Slot {
    fn acquire(slots: &Arc<Slots>, peer: IpAddr, limits: Limits) -> Option<Self> {
        let source = source_of(peer);
        let mut held = lock(slots);
        let from_source = held.iter().filter(|&&other| other == source).count();
        if held.len() >= limits.total || from_source >= limits.per_source {
            return None;
        }
        held.push(source);
        Some(Self {
            slots: slots.clone(),
            source,
        })
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut held = lock(&self.slots);
        if let Some(index) = held.iter().position(|&other| other == self.source) {
            held.swap_remove(index);
        }
    }
}

/// The list stays consistent even if a thread panicked while holding it: each change is one call.
fn lock(slots: &Slots) -> MutexGuard<'_, Vec<IpAddr>> {
    slots.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lightyear::netcode::generate_key;
    use sukid_shared::map::Map;
    use sukid_shared::pack::MapPack;

    fn issuer() -> TokenIssuer {
        let pack = MapPack::of(Map::empty(Vec2::splat(10.0)));
        let bytes = pack.to_bytes().unwrap();
        TokenIssuer::new(generate_key(), "0.0.0.0:7777".parse().unwrap(), bytes)
    }

    fn request(protocol_id: u64) -> TokenRequest {
        TokenRequest {
            protocol_id,
            server_addr: "203.0.113.7:7777".parse().unwrap(),
            name: "Carl".into(),
        }
    }

    #[test]
    fn grants_compatible_clients_a_token_for_their_address() {
        let TokenResponse::Granted { connect_token } = issuer().respond(&request(PROTOCOL_ID))
        else {
            panic!("token denied");
        };
        assert!(ConnectToken::try_from_bytes(&connect_token).is_ok());
        let pack = MapPack::from_bytes(&issuer().pack).unwrap();
        assert_eq!(pack.map, Map::empty(Vec2::splat(10.0)));
    }

    #[test]
    fn denies_incompatible_clients() {
        assert_eq!(
            issuer().respond(&request(PROTOCOL_ID ^ 1)),
            TokenResponse::Denied(DenyReason::IncompatibleVersion)
        );
    }

    #[test]
    fn denies_invalid_names() {
        let mut invalid = request(PROTOCOL_ID);
        invalid.name = "\u{202e}".into();
        assert_eq!(
            issuer().respond(&invalid),
            TokenResponse::Denied(DenyReason::InvalidName)
        );
    }

    #[test]
    fn limits_concurrent_handshakes() {
        let handshakes = Arc::default();
        let ip = |host: u8| IpAddr::from([203, 0, 113, host]);
        // One source can only take its share...
        let mut slots: Vec<_> = (0..HANDSHAKES.per_source)
            .map(|_| Slot::acquire(&handshakes, ip(1), HANDSHAKES).unwrap())
            .collect();
        assert!(Slot::acquire(&handshakes, ip(1), HANDSHAKES).is_none());
        // ... which leaves room for others, up to the total.
        slots.extend(
            (HANDSHAKES.per_source..HANDSHAKES.total)
                .map(|i| Slot::acquire(&handshakes, ip(2 + i as u8), HANDSHAKES).unwrap()),
        );
        assert!(Slot::acquire(&handshakes, ip(200), HANDSHAKES).is_none());
        drop(slots);
        assert!(lock(&handshakes).is_empty());
        assert!(Slot::acquire(&handshakes, ip(1), HANDSHAKES).is_some());
    }

    #[test]
    fn maps_being_sent_cannot_use_up_the_handshakes() {
        let (handshakes, transfers) = (Arc::default(), Arc::default());
        let ip = |host: u8| IpAddr::from([203, 0, 113, host]);
        let held: Vec<_> = (0..TRANSFERS.total)
            .map(|i| Slot::acquire(&transfers, ip(1 + i as u8), TRANSFERS).unwrap())
            .collect();
        assert!(Slot::acquire(&transfers, ip(100), TRANSFERS).is_none());
        // Every transfer taken, a new player can still be answered.
        assert!(Slot::acquire(&handshakes, ip(100), HANDSHAKES).is_some());
        // And one source holds only a couple of them.
        drop(held);
        let mine: Vec<_> = (0..TRANSFERS.per_source)
            .map(|_| Slot::acquire(&transfers, ip(7), TRANSFERS).unwrap())
            .collect();
        assert!(Slot::acquire(&transfers, ip(7), TRANSFERS).is_none());
        drop(mine);
    }

    #[test]
    fn ipv6_sources_are_counted_by_network() {
        let source = |ip: &str| source_of(ip.parse().unwrap());
        assert_eq!(source("2001:db8:1:2::1"), source("2001:db8:1:2:ffff::9"));
        assert_ne!(source("2001:db8:1:2::1"), source("2001:db8:1:3::1"));
        // An IPv4 client of a dual-stack socket keeps its own address.
        assert_eq!(source("::ffff:203.0.113.7"), source("203.0.113.7"));
        assert_ne!(source("::ffff:203.0.113.7"), source("::ffff:203.0.113.8"));
    }
}
