//! The connect-token handshake, performed before the game connection.
//!
//! Lightyear secures the game connection with [netcode.io](https://github.com/mas-bandwidth/netcode):
//! every UDP packet is encrypted and authenticated, and a client can only connect with a *connect
//! token* generated with the server's private key. The token also assigns the client's id, so a
//! client can neither impersonate another one nor connect without being granted access.
//!
//! The private key never leaves the server: Sukid servers issue tokens themselves, over TCP on the
//! same port number as the game, with this request/response protocol (length-prefixed
//! [`postcard`] messages):
//!
//! 1. client → server: [`TokenRequest`]
//! 2. server → client: [`TokenResponse`].
//! 3. when a token was granted, server → client: the map the server runs, as a
//!    [`MapPack`](crate::pack::MapPack) (the map and the assets it brings, compressed), so the
//!    client simulates the same world before its first packet. It is a *blob*: a length of four
//!    bytes, which allows maps much bigger than a message.
//!
//! A connect token contains the keys encrypting the session, so outside of trusted networks it
//! must travel over an encrypted channel: either put this endpoint behind TLS, or issue tokens from
//! an HTTPS backend (account / matchmaking service) that shares the private key with the servers.

use async_io::Timer;
use core::net::SocketAddr;
use core::time::Duration;
use futures_lite::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, future};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::io;

use crate::pack::MAX_PACK_LEN;

/// Maximum size of a request, which anyone can send. Anything bigger is rejected before being read.
pub const MAX_REQUEST_LEN: usize = 4096;

/// Maximum size of a response: the most the length prefix can say.
pub const MAX_RESPONSE_LEN: usize = u16::MAX as usize;

/// Maximum duration of the transfer of the map, which may be big.
pub const PACK_TIMEOUT: Duration = Duration::from_secs(60);

/// How long a transfer may go without the receiver taking anything.
pub const PACK_STALL: Duration = Duration::from_secs(5);

/// Maximum duration of each step of the handshake (connecting, then exchanging messages).
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);

/// Sent by a client to get a connect token.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TokenRequest {
    /// The client's [`PROTOCOL_ID`](crate::config::PROTOCOL_ID): incompatible clients are refused
    /// with an explicit reason, before any game traffic.
    pub protocol_id: u64,
    /// The game server address as the client sees it. The client will send its UDP packets there;
    /// the server writes it in the token's public part, while the encrypted part carries the
    /// server's own address. It therefore only affects the requesting client.
    pub server_addr: SocketAddr,
    /// The name the player chose. The server checks it (see [`crate::names::PlayerName`]) and
    /// seals it in the token.
    pub name: String,
}

/// The server's answer to a [`TokenRequest`].
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum TokenResponse {
    /// A serialized netcode connect token.
    Granted { connect_token: Vec<u8> },
    /// The server refuses to let the client join.
    Denied(DenyReason),
}

/// Why a server refused to issue a connect token.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum DenyReason {
    #[error("the client and the server run incompatible versions")]
    IncompatibleVersion,
    #[error("this name can't be used")]
    InvalidName,
    #[error("the server could not issue a connect token")]
    ServerError,
}

/// Writes one length-prefixed message.
pub async fn send(
    stream: &mut (impl AsyncWrite + Unpin),
    message: &impl Serialize,
) -> io::Result<()> {
    let payload = postcard::to_stdvec(message).map_err(invalid_data)?;
    let len = u16::try_from(payload.len()).map_err(|_| invalid_data("message too long"))?;
    stream.write_all(&len.to_be_bytes()).await?;
    stream.write_all(&payload).await?;
    stream.flush().await
}

/// Writes a blob: its length on four bytes, then the bytes themselves.
pub async fn send_blob(stream: &mut (impl AsyncWrite + Unpin), bytes: &[u8]) -> io::Result<()> {
    let len = u32::try_from(bytes.len()).map_err(|_| invalid_data("blob too long"))?;
    stream.write_all(&len.to_be_bytes()).await?;
    stream.write_all(bytes).await?;
    stream.flush().await
}

/// Writes a blob like [`send_blob`], but a receiver that stops reading for `stall` is given up on,
/// whatever the total time: a transfer must keep making progress, a slow one is welcome.
pub async fn send_blob_while_reading(
    stream: &mut (impl AsyncWrite + Unpin),
    bytes: &[u8],
    stall: Duration,
) -> io::Result<()> {
    /// Small enough that a few seconds of a slow link move one.
    const CHUNK: usize = 64 * 1024;
    let len = u32::try_from(bytes.len()).map_err(|_| invalid_data("blob too long"))?;
    with_timeout(stall, stream.write_all(&len.to_be_bytes())).await?;
    for chunk in bytes.chunks(CHUNK) {
        with_timeout(stall, stream.write_all(chunk)).await?;
    }
    with_timeout(stall, stream.flush()).await
}

/// Reads a blob of at most [`MAX_PACK_LEN`] bytes. What the length says is not trusted: it is
/// read piece by piece, so that a lying sender can't make the receiver allocate in advance.
pub async fn receive_blob(stream: &mut (impl AsyncRead + Unpin)) -> io::Result<Vec<u8>> {
    let mut len = [0; 4];
    stream.read_exact(&mut len).await?;
    let len = u32::from_be_bytes(len) as usize;
    if len > MAX_PACK_LEN {
        return Err(invalid_data("blob too long"));
    }
    let mut bytes = Vec::with_capacity(len.min(1 << 20));
    stream.take(len as u64).read_to_end(&mut bytes).await?;
    if bytes.len() != len {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(bytes)
}

/// Reads one length-prefixed message, rejecting those over `max_len` bytes without allocating
/// them.
pub async fn receive<T: DeserializeOwned>(
    stream: &mut (impl AsyncRead + Unpin),
    max_len: usize,
) -> io::Result<T> {
    let mut len = [0; 2];
    stream.read_exact(&mut len).await?;
    let len = usize::from(u16::from_be_bytes(len));
    if len > max_len {
        return Err(invalid_data("message too long"));
    }
    let mut payload = vec![0; len];
    stream.read_exact(&mut payload).await?;
    postcard::from_bytes(&payload).map_err(invalid_data)
}

/// Fails with [`io::ErrorKind::TimedOut`] if `future` doesn't complete within `duration`.
pub async fn with_timeout<T>(
    duration: Duration,
    future: impl Future<Output = io::Result<T>>,
) -> io::Result<T> {
    future::or(future, async {
        Timer::after(duration).await;
        Err(io::ErrorKind::TimedOut.into())
    })
    .await
}

fn invalid_data(error: impl Into<Box<dyn core::error::Error + Send + Sync>>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_lite::future::block_on;
    use futures_lite::io::Cursor;

    #[test]
    fn messages_round_trip() {
        let request = TokenRequest {
            protocol_id: 42,
            server_addr: "192.168.1.10:7777".parse().unwrap(),
            name: "Carl".into(),
        };
        let mut buffer = Cursor::new(Vec::new());
        block_on(send(&mut buffer, &request)).unwrap();
        buffer.set_position(0);
        assert_eq!(
            block_on(receive::<TokenRequest>(&mut buffer, MAX_REQUEST_LEN)).unwrap(),
            request
        );
    }

    #[test]
    fn blobs_of_any_size_round_trip_and_liars_are_refused() {
        let bytes: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        let mut buffer = Cursor::new(Vec::new());
        block_on(send_blob(&mut buffer, &bytes)).unwrap();
        buffer.set_position(0);
        assert_eq!(block_on(receive_blob(&mut buffer)).unwrap(), bytes);
        // Says a lot, sends a little.
        let mut lie = Cursor::new([&1_000_000u32.to_be_bytes()[..], &[1, 2, 3]].concat());
        assert!(block_on(receive_blob(&mut lie)).is_err());
        // Says more than allowed.
        let mut huge = Cursor::new(u32::MAX.to_be_bytes().to_vec());
        assert!(block_on(receive_blob(&mut huge)).is_err());
    }

    #[test]
    fn oversized_messages_are_rejected() {
        let mut buffer = Cursor::new(u16::MAX.to_be_bytes().to_vec());
        let error = block_on(receive::<TokenRequest>(&mut buffer, MAX_REQUEST_LEN)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn garbage_is_rejected() {
        let mut buffer = Cursor::new(vec![0, 3, 0xff, 0xff, 0xff]);
        assert!(block_on(receive::<TokenRequest>(&mut buffer, MAX_REQUEST_LEN)).is_err());
    }

    #[test]
    fn timeouts_fire() {
        let pending = future::pending::<io::Result<()>>();
        let error = block_on(with_timeout(Duration::from_millis(10), pending)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    }
}
