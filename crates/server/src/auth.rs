//! Issues netcode connect tokens to clients, over TCP (see [`sukid_shared::auth`]).
//!
//! This endpoint is the only way in: the UDP game server rejects every client that doesn't present
//! a token signed with the server's private key, and the token fixes the client's id.

use async_io::Timer;
use async_net::{TcpListener, TcpStream};
use bevy::prelude::*;
use bevy::tasks::IoTaskPool;
use core::net::SocketAddr;
use core::sync::atomic::{AtomicUsize, Ordering};
use core::time::Duration;
use lightyear::netcode::{ConnectToken, Key, USER_DATA_BYTES};
use std::io;
use std::sync::Arc;
use sukid_shared::auth::{self, DenyReason, HANDSHAKE_TIMEOUT, TokenRequest, TokenResponse};
use sukid_shared::config::PROTOCOL_ID;
use sukid_shared::names::PlayerName;

/// Seconds without receiving any packet after which a connection is dropped (written in tokens).
pub(crate) const CONNECTION_TIMEOUT_SECS: i32 = 5;
/// A token must be used within this delay. Tokens are used immediately, so this can stay short.
const TOKEN_EXPIRY_SECS: i32 = 30;
/// Bounds the resources an attacker can tie up by opening connections without completing them.
const MAX_CONCURRENT_HANDSHAKES: usize = 64;

/// Generates connect tokens for this server.
pub(crate) struct TokenIssuer {
    private_key: Key,
    /// The address the UDP game server is bound to. It is written in the encrypted part of every
    /// token, and the game server only accepts tokens carrying its own address.
    game_addr: SocketAddr,
}

impl TokenIssuer {
    pub(crate) fn new(private_key: Key, game_addr: SocketAddr) -> Self {
        Self {
            private_key,
            game_addr,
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
    let handshakes = Arc::new(AtomicUsize::new(0));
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
        let Some(slot) = HandshakeSlot::acquire(&handshakes) else {
            debug!("Too many concurrent token requests, dropping {peer}");
            continue;
        };
        let issuer = issuer.clone();
        IoTaskPool::get()
            .spawn(async move {
                let _slot = slot;
                match auth::with_timeout(HANDSHAKE_TIMEOUT, handshake(stream, &issuer)).await {
                    Ok(()) => debug!("Answered the token request of {peer}"),
                    Err(error) => debug!("Token request from {peer} failed: {error}"),
                }
            })
            .detach();
    }
}

async fn handshake(mut stream: TcpStream, issuer: &TokenIssuer) -> io::Result<()> {
    let request: TokenRequest = auth::receive(&mut stream).await?;
    let response = issuer.respond(&request);
    auth::send(&mut stream, &response).await
}

/// Counts an in-flight handshake for as long as it is alive.
struct HandshakeSlot(Arc<AtomicUsize>);

impl HandshakeSlot {
    fn acquire(counter: &Arc<AtomicUsize>) -> Option<Self> {
        if counter.fetch_add(1, Ordering::AcqRel) < MAX_CONCURRENT_HANDSHAKES {
            Some(Self(counter.clone()))
        } else {
            counter.fetch_sub(1, Ordering::AcqRel);
            None
        }
    }
}

impl Drop for HandshakeSlot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lightyear::netcode::generate_key;

    fn issuer() -> TokenIssuer {
        TokenIssuer::new(generate_key(), "0.0.0.0:7777".parse().unwrap())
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
        let counter = Arc::new(AtomicUsize::new(0));
        let slots: Vec<_> = (0..MAX_CONCURRENT_HANDSHAKES)
            .map(|_| HandshakeSlot::acquire(&counter).unwrap())
            .collect();
        assert!(HandshakeSlot::acquire(&counter).is_none());
        drop(slots);
        assert_eq!(counter.load(Ordering::Acquire), 0);
        assert!(HandshakeSlot::acquire(&counter).is_some());
    }
}
