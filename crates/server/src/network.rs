//! Starts the netcode server and the connect-token endpoint, and manages client links.

use crate::ServerSettings;
use crate::auth::{self, CONNECTION_TIMEOUT_SECS, TokenIssuer};
use bevy::prelude::*;
use bevy::tasks::{IoTaskPool, Task};
use core::net::SocketAddr;
use core::time::Duration;
use lightyear::prelude::server::*;
use lightyear::prelude::*;
use std::io;
use sukid_shared::config::{PROTOCOL_ID, TICK_DURATION};
use sukid_shared::map::Map;
use sukid_shared::pack::MapPack;

/// How often the server sends replication updates: every 2 ticks (32 Hz).
///
/// A shorter interval reduces the interpolation delay of remote players at the cost of bandwidth.
const REPLICATION_INTERVAL: Duration = Duration::from_nanos(2 * TICK_DURATION.as_nanos() as u64);

/// How long a link may stay unauthenticated. A netcode handshake takes a few round trips, and
/// Lightyear creates a link for any datagram from a new address, junk included.
const AUTHENTICATION_TIMEOUT: Duration = Duration::from_secs(5);

/// When a link appeared, in real time since startup.
#[derive(Component)]
struct LinkedAt(Duration);

/// The address the server actually listens on (the OS picks the port if the settings ask for `0`).
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServerListenAddr(pub SocketAddr);

/// Keeps the connect-token endpoint running: dropping it cancels the task and closes the socket.
#[derive(Resource)]
struct TokenEndpoint(#[expect(dead_code, reason = "only held for its drop")] Task<()>);

pub(crate) fn plugin(app: &mut App) {
    app.insert_resource(ReplicationMetadata::new(REPLICATION_INTERVAL));
    app.add_systems(Startup, (start, check_started).chain());
    app.add_systems(Update, drop_unauthenticated_links);
    app.add_observer(enable_replication);
    // Disconnect clients cleanly (instead of letting them time out) when the app exits.
    app.add_systems(PostUpdate, stop_on_exit.before(ConnectionSystems::Send));
}

fn start(
    mut commands: Commands,
    settings: Res<ServerSettings>,
    map: Res<Map>,
    mut exit: MessageWriter<AppExit>,
) {
    // The TCP listener is bound first: it fails fast if the address is unavailable, and resolves
    // port 0 to a concrete port that the game socket then reuses.
    let (addr, listener) = match bind_token_listener(settings.bind) {
        Ok(bound) => bound,
        Err(error) => {
            error!("Cannot listen on {}: {error}", settings.bind);
            exit.write(AppExit::error());
            return;
        }
    };
    let pack = MapPack {
        map: map.clone(),
        assets: settings.assets.clone(),
    };
    let bytes = match pack.to_bytes() {
        Ok(bytes) => bytes,
        Err(error) => {
            error!("Cannot pack the map: {error}");
            exit.write(AppExit::error());
            return;
        }
    };
    let issuer = TokenIssuer::new(settings.private_key, addr, bytes);
    commands.insert_resource(TokenEndpoint(
        IoTaskPool::get().spawn(auth::serve(listener, issuer)),
    ));
    commands.insert_resource(ServerListenAddr(addr));

    let server = commands
        .spawn((
            Name::new("Game server"),
            NetcodeServer::new(NetcodeConfig {
                protocol_id: PROTOCOL_ID,
                private_key: settings.private_key,
                max_clients: settings.max_players,
                client_timeout_secs: CONNECTION_TIMEOUT_SECS,
                ..default()
            }),
            LocalAddr(addr),
            ServerUdpIo,
        ))
        .id();
    commands.trigger(Start { entity: server });
}

fn bind_token_listener(addr: SocketAddr) -> io::Result<(SocketAddr, async_net::TcpListener)> {
    let listener = std::net::TcpListener::bind(addr)?;
    Ok((
        listener.local_addr()?,
        async_net::TcpListener::try_from(listener)?,
    ))
}

/// The UDP socket is bound when the server starts: exit if that failed.
fn check_started(
    servers: Query<Has<Linked>, With<NetcodeServer>>,
    addr: Option<Res<ServerListenAddr>>,
    mut exit: MessageWriter<AppExit>,
) {
    let (Ok(linked), Some(addr)) = (servers.single(), addr) else {
        return; // Already failed in `start`.
    };
    if linked {
        info!(
            "Server listening on {} (UDP: game, TCP: connect tokens), protocol {PROTOCOL_ID:#018x}",
            addr.0
        );
    } else {
        error!("Cannot bind the game socket on UDP {}", addr.0);
        exit.write(AppExit::error());
    }
}

/// Every link may receive replicated entities once it's connected.
///
/// A link is created as soon as a datagram arrives from a new address, but nothing is replicated
/// to it until netcode has authenticated it (`Connected`).
fn enable_replication(trigger: On<Add<LinkOf>>, time: Res<Time<Real>>, mut commands: Commands) {
    commands
        .entity(trigger.entity)
        .insert((ReplicationSender, LinkedAt(time.elapsed())));
}

/// Without this, every address that ever sent a datagram would cost an entity until shutdown.
/// Dropping the link also makes our patched `lightyear_udp` forget the address (see
/// `vendor/README.md`).
fn drop_unauthenticated_links(
    time: Res<Time<Real>>,
    links: Query<(Entity, &LinkedAt), (With<LinkOf>, Without<Connected>)>,
    mut commands: Commands,
) {
    for (link, &LinkedAt(since)) in &links {
        if time.elapsed().saturating_sub(since) >= AUTHENTICATION_TIMEOUT {
            commands.entity(link).try_despawn();
        }
    }
}

fn stop_on_exit(
    mut exits: MessageReader<AppExit>,
    servers: Query<Entity, (With<NetcodeServer>, With<Started>)>,
    mut commands: Commands,
) {
    if exits.read().next().is_none() {
        return;
    }
    for server in &servers {
        info!("Shutting down: disconnecting every client");
        commands.trigger(Stop { entity: server });
    }
}
