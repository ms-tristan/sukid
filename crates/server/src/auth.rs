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
    self, DenyReason, HANDSHAKE_TIMEOUT, PACK_TIMEOUT, TokenRequest, TokenResponse,
};
use sukid_shared::config::PROTOCOL_ID;
use sukid_shared::names::PlayerName;

/// Seconds without receiving any packet after which a connection is dropped (written in tokens).
pub(crate) const CONNECTION_TIMEOUT_SECS: i32 = 5;
/// A token must be used within this delay. Tokens are used immediately, so this can stay short.
const TOKEN_EXPIRY_SECS: i32 = 30;
/// Bounds the resources an attacker can tie up by opening connections without completing them.
const MAX_CONCURRENT_HANDSHAKES: usize = 64;
/// How many of those one source may hold, so that it can't keep everyone else out. Enough for
/// players behind the same router, as a handshake only takes a moment.
const MAX_HANDSHAKES_PER_SOURCE: usize = 8;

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
        let Some(slot) = HandshakeSlot::acquire(&handshakes, peer.ip()) else {
            debug!("Too many concurrent token requests, dropping {peer}");
            continue;
        };
        let issuer = issuer.clone();
        IoTaskPool::get()
            .spawn(async move {
                let _slot = slot;
                match handshake(stream, &issuer).await {
                    Ok(()) => debug!("Answered the token request of {peer}"),
                    Err(error) => debug!("Token request from {peer} failed: {error}"),
                }
            })
            .detach();
    }
}

async fn handshake(mut stream: TcpStream, issuer: &TokenIssuer) -> io::Result<()> {
    let response = auth::with_timeout(HANDSHAKE_TIMEOUT, async {
        let request: TokenRequest = auth::receive(&mut stream, auth::MAX_REQUEST_LEN).await?;
        let response = issuer.respond(&request);
        auth::send(&mut stream, &response).await?;
        Ok(response)
    })
    .await?;
    if matches!(response, TokenResponse::Granted { .. }) {
        // The map can be big: it has more time than the exchange of messages.
        auth::with_timeout(PACK_TIMEOUT, auth::send_blob(&mut stream, &issuer.pack)).await?;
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

/// The sources of the in-flight handshakes, one entry each: at most [`MAX_CONCURRENT_HANDSHAKES`].
type Handshakes = Mutex<Vec<IpAddr>>;

/// Counts an in-flight handshake for as long as it is alive.
struct HandshakeSlot {
    handshakes: Arc<Handshakes>,
    source: IpAddr,
}

impl HandshakeSlot {
    fn acquire(handshakes: &Arc<Handshakes>, peer: IpAddr) -> Option<Self> {
        let source = source_of(peer);
        let mut held = lock(handshakes);
        let from_source = held.iter().filter(|&&other| other == source).count();
        if held.len() >= MAX_CONCURRENT_HANDSHAKES || from_source >= MAX_HANDSHAKES_PER_SOURCE {
            return None;
        }
        held.push(source);
        Some(Self {
            handshakes: handshakes.clone(),
            source,
        })
    }
}

impl Drop for HandshakeSlot {
    fn drop(&mut self) {
        let mut held = lock(&self.handshakes);
        if let Some(index) = held.iter().position(|&other| other == self.source) {
            held.swap_remove(index);
        }
    }
}

/// The list stays consistent even if a thread panicked while holding it: each change is one call.
fn lock(handshakes: &Handshakes) -> MutexGuard<'_, Vec<IpAddr>> {
    handshakes.lock().unwrap_or_else(PoisonError::into_inner)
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
        let mut slots: Vec<_> = (0..MAX_HANDSHAKES_PER_SOURCE)
            .map(|_| HandshakeSlot::acquire(&handshakes, ip(1)).unwrap())
            .collect();
        assert!(HandshakeSlot::acquire(&handshakes, ip(1)).is_none());
        // ... which leaves room for others, up to the total.
        slots.extend(
            (MAX_HANDSHAKES_PER_SOURCE..MAX_CONCURRENT_HANDSHAKES)
                .map(|i| HandshakeSlot::acquire(&handshakes, ip(2 + i as u8)).unwrap()),
        );
        assert!(HandshakeSlot::acquire(&handshakes, ip(200)).is_none());
        drop(slots);
        assert!(lock(&handshakes).is_empty());
        assert!(HandshakeSlot::acquire(&handshakes, ip(1)).is_some());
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
