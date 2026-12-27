//! Connection lifecycle of the client.
//!
//! ```text
//!  Idle ─JoinServer─▶ RequestingToken ─token─▶ Connecting ─netcode─▶ Connected
//!   ▲                     │ error                 │ failure              │ disconnection
//!   └─────────────────────┴───────────────────────┴──────────────────────┘
//! ```
//!
//! A session that ends without the player leaving it is joined again by itself ([`Rejoin`]): the server
//! starts anew once a game is over, or a network fails for a moment.
//!
//! The app has a single, persistent Lightyear client entity. Each attempt first asks the server
//! for a connect token over TCP (see [`sukid_shared::auth`]), then starts the netcode connection
//! with it. [`ConnectionStatus`] reflects the progress, and drives [`AppState`].

use crate::AppState;
use bevy::prelude::*;
use bevy::tasks::futures::check_ready;
use bevy::tasks::{IoTaskPool, Task};
use core::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use core::time::Duration;
use lightyear::netcode::{CONNECT_TOKEN_BYTES, ConnectToken};
use lightyear::prelude::client::*;
use lightyear::prelude::input::native::InputMarker;
use lightyear::prelude::*;
use std::io;
use std::sync::Arc;
use sukid_shared::auth::{self, DenyReason, HANDSHAKE_TIMEOUT, TokenRequest, TokenResponse};
use sukid_shared::config::{DEFAULT_PORT, PROTOCOL_ID};
use sukid_shared::map::LoadMap;
use sukid_shared::names::PlayerName;
use sukid_shared::pack::{MapAssets, MapPack, PackError};
use sukid_shared::protocol::{PlayerId, PlayerInput};

/// The address of a game server. As a resource: the server proposed in the menu.
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct ServerAddress {
    /// Host name, IPv4 or IPv6 address.
    pub host: String,
    pub port: u16,
}

impl Default for ServerAddress {
    fn default() -> Self {
        Self {
            host: Ipv4Addr::LOCALHOST.to_string(),
            port: DEFAULT_PORT,
        }
    }
}

/// How long a server is tried again after a session with it was lost, and how often.
const REJOIN: Duration = Duration::from_secs(60);
const REJOIN_EVERY: Duration = Duration::from_secs(1);

/// Joins a server under a name. Ignored while already connecting or connected.
#[derive(Event, Clone, Debug)]
pub struct JoinServer {
    pub server: ServerAddress,
    pub name: PlayerName,
}

/// Leaves the server, or cancels the ongoing connection attempt.
#[derive(Event, Clone, Copy, Debug, Default)]
pub struct LeaveServer;

/// Where the client is in the connection lifecycle.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub enum ConnectionStatus {
    /// Not connected, nothing in progress.
    #[default]
    Idle,
    /// Asking the server for a connect token.
    RequestingToken,
    /// Netcode handshake in progress.
    Connecting,
    Connected,
    /// The session was lost: about to join again.
    Rejoining,
    /// The last attempt or session failed, for the given reason.
    Failed(String),
}

impl ConnectionStatus {
    /// Whether an attempt is in progress or a session is active.
    pub fn is_active(&self) -> bool {
        matches!(
            self,
            Self::RequestingToken | Self::Connecting | Self::Connected | Self::Rejoining
        )
    }
}

/// The server to join again if the session with it is lost.
#[derive(Resource, Default)]
struct Rejoin {
    session: Option<JoinServer>,
    /// Until when it is tried, since the session was lost, and when next, in real time since startup.
    until: Option<Duration>,
    next: Duration,
}

impl Rejoin {
    /// What an attempt that failed `now`, or a session lost, for a `reason`, leads to.
    fn after(&mut self, reason: String, now: Duration) -> ConnectionStatus {
        if self.until.is_some_and(|until| now < until) {
            self.next = now + REJOIN_EVERY;
            return ConnectionStatus::Rejoining;
        }
        self.until = None;
        ConnectionStatus::Failed(reason)
    }
}

/// Why a connection attempt failed before reaching the game server.
#[derive(Debug, thiserror::Error)]
pub enum JoinError {
    #[error("Unknown server \"{host}\" ({source})")]
    Resolve { host: String, source: io::Error },
    #[error("Could not reach the server ({0})")]
    Unreachable(io::Error),
    #[error("The server did not answer properly ({0})")]
    Handshake(io::Error),
    #[error("The server refused to let you in: {0}")]
    Denied(DenyReason),
    #[error("The server sent an invalid connect token")]
    InvalidToken,
    #[error("The server runs a broken map ({0})")]
    InvalidMap(PackError),
}

pub(crate) struct ConnectionPlugin {
    pub server: ServerAddress,
    pub link_conditions: Option<LinkConditionerConfig>,
}

impl Plugin for ConnectionPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.server.clone());
        app.init_resource::<ConnectionStatus>();
        app.init_resource::<Rejoin>();
        // Lightyear only runs client-side prediction when this resource exists.
        app.insert_resource(PredictionManager::default());
        app.world_mut().spawn((
            Name::new("Client"),
            Client,
            ReplicationReceiver,
            UdpIo::default(),
            Link::default()
                .with_conditioner(self.link_conditions.clone().map(RecvLinkConditioner::new)),
        ));
        app.add_observer(join)
            .add_observer(leave)
            .add_observer(on_connected)
            .add_observer(on_disconnected);
        app.add_systems(Update, (finish_token_request, join_again));
        app.add_systems(PreUpdate, take_control.after(ReplicationSystems::Receive));
    }
}

/// An in-flight connect token request.
#[derive(Component)]
struct PendingToken(Task<Result<Ticket, JoinError>>);

/// A connect token, the address of the game server it was issued for, and the map it runs with
/// its assets.
struct Ticket {
    token: ConnectToken,
    server_addr: SocketAddr,
    pack: MapPack,
}

fn join(
    trigger: On<JoinServer>,
    client: Single<Entity, With<Client>>,
    mut status: ResMut<ConnectionStatus>,
    mut rejoin: ResMut<Rejoin>,
    mut proposed_server: ResMut<ServerAddress>,
    mut commands: Commands,
) {
    if status.is_active() && *status != ConnectionStatus::Rejoining {
        return;
    }
    rejoin.session = Some(trigger.event().clone());
    let JoinServer { server, name } = trigger.event().clone();
    info!("Joining {}:{} as {name}", server.host, server.port);
    *proposed_server = server.clone();
    let request = IoTaskPool::get().spawn(request_token(server, name));
    commands.entity(*client).insert(PendingToken(request));
    *status = ConnectionStatus::RequestingToken;
}

/// Joins again the server whose session was lost.
fn join_again(
    time: Res<Time<Real>>,
    status: Res<ConnectionStatus>,
    rejoin: Res<Rejoin>,
    mut commands: Commands,
) {
    if *status == ConnectionStatus::Rejoining
        && time.elapsed() >= rejoin.next
        && let Some(session) = rejoin.session.clone()
    {
        commands.trigger(session);
    }
}

fn leave(
    _: On<LeaveServer>,
    client: Single<(Entity, Has<PendingToken>), With<Client>>,
    mut status: ResMut<ConnectionStatus>,
    mut rejoin: ResMut<Rejoin>,
    mut commands: Commands,
) {
    rejoin.until = None;
    let (client, requesting_token) = *client;
    if requesting_token || *status == ConnectionStatus::Rejoining {
        // Dropping the task cancels the request.
        commands.entity(client).remove::<PendingToken>();
        *status = ConnectionStatus::Idle;
    } else {
        // The outcome is reported by `on_disconnected`.
        commands.trigger(Disconnect { entity: client });
    }
}

/// Starts the netcode connection once the server granted a connect token.
fn finish_token_request(
    time: Res<Time<Real>>,
    mut clients: Query<(Entity, &mut PendingToken), With<Client>>,
    mut status: ResMut<ConnectionStatus>,
    mut rejoin: ResMut<Rejoin>,
    mut commands: Commands,
) {
    for (client, mut request) in &mut clients {
        let Some(result) = check_ready(&mut request.0) else {
            continue;
        };
        commands.entity(client).remove::<PendingToken>();
        let ticket = match result {
            Ok(ticket) => ticket,
            Err(error) => {
                warn!("Could not join the server: {error}");
                *status = rejoin.after(error.to_string(), time.elapsed());
                continue;
            }
        };
        match NetcodeClient::new(
            Authentication::Token(ticket.token),
            NetcodeConfig::default(),
        ) {
            Ok(netcode) => {
                // Before the first tick: what the server simulates, the client predicts.
                commands.insert_resource(MapAssets(Arc::new(ticket.pack.assets)));
                commands.queue(LoadMap(ticket.pack.map));
                commands
                    .entity(client)
                    .insert((netcode, LocalAddr(unspecified_addr(ticket.server_addr))));
                commands.trigger(Connect { entity: client });
                *status = ConnectionStatus::Connecting;
            }
            Err(error) => {
                error!("Invalid connect token: {error}");
                *status = ConnectionStatus::Failed(JoinError::InvalidToken.to_string());
            }
        }
    }
}

fn on_connected(
    trigger: On<Add<Connected>>,
    clients: Query<(), With<Client>>,
    mut status: ResMut<ConnectionStatus>,
    mut rejoin: ResMut<Rejoin>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    if clients.contains(trigger.entity) {
        info!("Connected to the server");
        rejoin.until = None;
        *status = ConnectionStatus::Connected;
        next_state.set(AppState::InGame);
    }
}

fn on_disconnected(
    trigger: On<Add<Disconnected>>,
    time: Res<Time<Real>>,
    clients: Query<&Disconnected, With<Client>>,
    mut status: ResMut<ConnectionStatus>,
    mut rejoin: ResMut<Rejoin>,
    mut next_state: ResMut<NextState<AppState>>,
    mut commands: Commands,
) {
    let Ok(Disconnected { reason }) = clients.get(trigger.entity) else {
        return;
    };
    // `Unknown` is the initial state of a client that never connected: nothing ended.
    if *reason == DisconnectedReason::Unknown {
        return;
    }
    info!("Disconnected from the server: {reason}");
    let now = time.elapsed();
    if *status == ConnectionStatus::Connected {
        rejoin.until = Some(now + REJOIN);
    }
    *status = match reason {
        DisconnectedReason::UserRequested(_) => ConnectionStatus::Idle,
        reason => rejoin.after(describe(reason), now),
    };
    // Netcode leaves the socket open: close it, so that the next attempt starts afresh with a new
    // port (the server may not have noticed the end of this session yet) and the right IP version.
    commands.trigger(Unlink {
        entity: trigger.entity,
        reason: UnlinkReason::UserRequested(None),
    });
    next_state.set(AppState::Menu);
}

/// The server marks the player we control as [`Controlled`]: mark it in turn, so that Lightyear
/// buffers our inputs for it and sends them to the server.
fn take_control(
    players: Query<
        Entity,
        (
            With<PlayerId>,
            With<Controlled>,
            Without<InputMarker<PlayerInput>>,
        ),
    >,
    mut commands: Commands,
) {
    for player in &players {
        commands
            .entity(player)
            .insert(InputMarker::<PlayerInput>::default());
    }
}

async fn request_token(server: ServerAddress, name: PlayerName) -> Result<Ticket, JoinError> {
    // Also accept IPv6 addresses written between brackets, as in URLs.
    let host = server
        .host
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_owned();
    let candidates = async_net::resolve((host.clone(), server.port))
        .await
        .map_err(|source| JoinError::Resolve { host, source })?;
    let mut stream = auth::with_timeout(
        HANDSHAKE_TIMEOUT,
        async_net::TcpStream::connect(candidates.as_slice()),
    )
    .await
    .map_err(JoinError::Unreachable)?;
    // Of all the resolved addresses, use the one that answered for the game connection too.
    let server_addr = stream.peer_addr().map_err(JoinError::Unreachable)?;
    let response = auth::with_timeout(HANDSHAKE_TIMEOUT, async {
        let request = TokenRequest {
            protocol_id: PROTOCOL_ID,
            server_addr,
            name: name.into(),
        };
        auth::send(&mut stream, &request).await?;
        auth::receive::<TokenResponse>(&mut stream, auth::MAX_RESPONSE_LEN).await
    })
    .await
    .map_err(JoinError::Handshake)?;
    match response {
        TokenResponse::Granted { connect_token } if connect_token.len() == CONNECT_TOKEN_BYTES => {
            let token = ConnectToken::try_from_bytes(&connect_token)
                .map_err(|_| JoinError::InvalidToken)?;
            // The map follows the token: it can be big (assets), so it has its own time.
            let bytes = auth::with_timeout(auth::PACK_TIMEOUT, auth::receive_blob(&mut stream))
                .await
                .map_err(JoinError::Handshake)?;
            let pack = MapPack::from_bytes(&bytes).map_err(JoinError::InvalidMap)?;
            Ok(Ticket {
                token,
                server_addr,
                pack,
            })
        }
        TokenResponse::Granted { .. } => Err(JoinError::InvalidToken),
        TokenResponse::Denied(reason) => Err(JoinError::Denied(reason)),
    }
}

/// The local address to bind the game socket to: any port, same IP version as the server.
fn unspecified_addr(server: SocketAddr) -> SocketAddr {
    match server {
        SocketAddr::V4(_) => (Ipv4Addr::UNSPECIFIED, 0).into(),
        SocketAddr::V6(_) => (Ipv6Addr::UNSPECIFIED, 0).into(),
    }
}

/// Explains to the player why a session ended.
fn describe(reason: &DisconnectedReason) -> String {
    match reason {
        DisconnectedReason::ByPeer(_) => "The server closed the connection.".into(),
        // Netcode reports the name of the state its client ended in.
        DisconnectedReason::TransportError(state) => match state.as_str() {
            "ConnectionDenied" => "The server refused the connection (it may be full).".into(),
            "ConnectionRequestTimedOut" | "ChallengeResponseTimedOut" => {
                "The game server did not answer (is its UDP port open?).".into()
            }
            "ConnectionTimedOut" => "Lost the connection to the server.".into(),
            "ConnectTokenExpired" => "The connection attempt took too long.".into(),
            _ => format!("Connection error: {state}."),
        },
        reason => format!("Disconnected: {reason}."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lost_session_is_tried_again_for_a_while() {
        let mut rejoin = Rejoin::default();
        let failed = |reason: &str| ConnectionStatus::Failed(reason.into());
        // A first attempt that fails isn't tried again.
        assert_eq!(rejoin.after("no".into(), Duration::ZERO), failed("no"));
        rejoin.until = Some(REJOIN);
        let now = REJOIN / 2;
        assert_eq!(rejoin.after("no".into(), now), ConnectionStatus::Rejoining);
        assert_eq!(rejoin.next, now + REJOIN_EVERY);
        assert_eq!(rejoin.after("no".into(), REJOIN), failed("no"));
        assert_eq!(rejoin.until, None);
    }

    #[test]
    fn netcode_failures_are_explained() {
        let denied = DisconnectedReason::TransportError("ConnectionDenied".into());
        assert!(describe(&denied).contains("refused"));
        let timeout = DisconnectedReason::TransportError("ConnectionTimedOut".into());
        assert!(describe(&timeout).contains("Lost"));
        assert!(describe(&DisconnectedReason::ByPeer(None)).contains("closed"));
    }

    #[test]
    fn game_socket_matches_server_ip_version() {
        assert!(unspecified_addr("10.0.0.1:7777".parse().unwrap()).is_ipv4());
        assert!(unspecified_addr("[::1]:7777".parse().unwrap()).is_ipv6());
    }
}
