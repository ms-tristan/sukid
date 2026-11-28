//! LAN discovery, client side: while the menu is shown, probe the local network over UDP and list
//! the servers that answer.
//!
//! The socket is a plain non-blocking `std` one polled every frame: probes are tiny and rare, so
//! it needs no task or thread. Everything fails soft: without a socket (no network, firewall) the
//! list stays empty and the manual join keeps working.

use crate::AppState;
use bevy::prelude::*;
use core::time::Duration;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use sukid_shared::config::DISCOVERY_PORT;
use sukid_shared::discovery::{Announce, PROBE_LEN, Probe};

/// Time between two probes. The first one goes out as soon as discovery starts.
const PROBE_INTERVAL: Duration = Duration::from_secs(2);

/// A server that hasn't answered for this long is dropped (three missed probes).
const SERVER_TTL: Duration = Duration::from_secs(6);

/// Replies read per frame at most, so a flood of forged announces can't stall a frame.
const MAX_REPLIES_PER_FRAME: usize = 32;

/// Servers shown at most, for the same reason: the list is built from unauthenticated packets.
const MAX_SERVERS: usize = 32;

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<LanServers>()
        .init_resource::<DiscoveryTargets>()
        .init_resource::<DiscoverySocket>()
        .add_systems(OnEnter(AppState::Menu), reset)
        .add_systems(
            Update,
            (send_probes, receive_announces)
                .chain()
                .run_if(in_state(AppState::Menu)),
        );
}

/// A server found on the local network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanServer {
    pub name: String,
    /// Where to join: the address the announce came from, with the announced game port.
    pub addr: SocketAddr,
    pub players: u16,
    pub max_players: u16,
    /// Whether this build can join it (same protocol).
    pub compatible: bool,
    /// When it last answered, as `Time::elapsed`.
    pub last_seen: Duration,
}

/// The servers currently answering, sorted by name then address. Only changes (for change
/// detection) when what a menu would show changes, not each time a server answers again.
#[derive(Resource, Default, Debug)]
pub struct LanServers(pub Vec<LanServer>);

/// Where probes are sent. Tests point it at a server's `DiscoveryAddr` alone.
#[derive(Resource, Clone, Debug)]
pub struct DiscoveryTargets {
    /// Fixed addresses: the broadcast address, and the local machine (a broadcast doesn't always
    /// loop back to a server on the same host).
    pub addrs: Vec<SocketAddr>,
    /// Also probe the broadcast address of each local network, like `192.168.1.255`. A VPN
    /// usually routes `255.255.255.255` into its tunnel, where no server answers, but leaves each
    /// local network's own broadcast address on that network.
    pub interface_broadcasts: bool,
}

impl Default for DiscoveryTargets {
    fn default() -> Self {
        Self {
            addrs: vec![
                SocketAddr::new(IpAddr::V4(Ipv4Addr::BROADCAST), DISCOVERY_PORT),
                SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), DISCOVERY_PORT),
            ],
            interface_broadcasts: true,
        }
    }
}

/// The probing socket, opened on first use. `failed` stops retrying (and logging) every frame.
#[derive(Resource, Default)]
struct DiscoverySocket {
    socket: Option<UdpSocket>,
    failed: bool,
    last_probe: Option<Duration>,
    /// This machine's addresses, to list a server on it once, as `127.0.0.1`, rather than once
    /// per address it answered from.
    own_ips: Vec<IpAddr>,
}

fn open_socket() -> std::io::Result<UdpSocket> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    socket.set_broadcast(true)?;
    socket.set_nonblocking(true)?;
    Ok(socket)
}

fn reset(mut servers: ResMut<LanServers>, mut socket: ResMut<DiscoverySocket>) {
    if !servers.0.is_empty() {
        servers.0.clear();
    }
    socket.last_probe = None;
}

fn send_probes(
    time: Res<Time<Real>>,
    targets: Res<DiscoveryTargets>,
    mut state: ResMut<DiscoverySocket>,
) {
    let now = time.elapsed();
    if state
        .last_probe
        .is_some_and(|last| now.saturating_sub(last) < PROBE_INTERVAL)
    {
        return;
    }
    if state.socket.is_none() && !state.failed {
        match open_socket() {
            Ok(socket) => state.socket = Some(socket),
            Err(error) => {
                warn!("LAN discovery is unavailable: {error}");
                state.failed = true;
            }
        }
    }
    let mut addrs = targets.addrs.clone();
    if targets.interface_broadcasts {
        let interfaces = if_addrs::get_if_addrs().unwrap_or_else(|error| {
            debug!("Cannot list the network interfaces: {error}");
            Vec::new()
        });
        state.own_ips = interfaces.iter().map(|interface| interface.ip()).collect();
        addrs.extend(broadcast_addrs(&interfaces));
    }
    let Some(socket) = &state.socket else {
        return;
    };
    let probe = Probe.encode();
    for target in &addrs {
        // Often fails harmlessly (no route for a broadcast on a machine without a network).
        if let Err(error) = socket.send_to(&probe, target) {
            debug!("LAN discovery probe to {target} failed: {error}");
        }
    }
    state.last_probe = Some(now);
}

fn receive_announces(
    time: Res<Time<Real>>,
    state: Res<DiscoverySocket>,
    mut servers: ResMut<LanServers>,
) {
    let now = time.elapsed();
    let mut changed = false;
    // Read around the change detection, then flag only a visible change.
    let list = servers.bypass_change_detection();
    if let Some(socket) = &state.socket {
        // One byte more than a probe, to tell packets that are too big.
        let mut buffer = [0; PROBE_LEN + 1];
        for _ in 0..MAX_REPLIES_PER_FRAME {
            let Ok((len, source)) = socket.recv_from(&mut buffer) else {
                break;
            };
            if let Some(announce) = Announce::decode(&buffer[..len]) {
                let source = local_as_loopback(source, &state.own_ips);
                changed |= record(&mut list.0, server_from(&announce, source, now));
            }
        }
    }
    changed |= expire(&mut list.0, now, SERVER_TTL);
    if changed {
        servers.set_changed();
    }
}

/// The broadcast address of each local IPv4 network, on the discovery port.
fn broadcast_addrs(interfaces: &[if_addrs::Interface]) -> impl Iterator<Item = SocketAddr> {
    interfaces
        .iter()
        .filter(|interface| !interface.is_loopback())
        .filter_map(|interface| match &interface.addr {
            if_addrs::IfAddr::V4(addr) => addr.broadcast,
            if_addrs::IfAddr::V6(_) => None,
        })
        .map(|broadcast| SocketAddr::new(IpAddr::V4(broadcast), DISCOVERY_PORT))
}

/// A server on this machine answers from each address the probes reached: list it once.
fn local_as_loopback(source: SocketAddr, own_ips: &[IpAddr]) -> SocketAddr {
    if own_ips.contains(&source.ip()) {
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), source.port())
    } else {
        source
    }
}

fn server_from(announce: &Announce, source: SocketAddr, now: Duration) -> LanServer {
    LanServer {
        name: announce.name.clone(),
        addr: SocketAddr::new(source.ip(), announce.game_port),
        players: announce.players,
        max_players: announce.max_players,
        compatible: announce.is_compatible(),
        last_seen: now,
    }
}

/// Adds or refreshes `server` (one entry per address), keeping the list sorted. Returns whether
/// anything but `last_seen` changed.
fn record(list: &mut Vec<LanServer>, server: LanServer) -> bool {
    if let Some(known) = list.iter_mut().find(|known| known.addr == server.addr) {
        let same = LanServer {
            last_seen: known.last_seen,
            ..server.clone()
        } == *known;
        *known = server;
        if same {
            return false;
        }
    } else if list.len() >= MAX_SERVERS {
        return false;
    } else {
        list.push(server);
    }
    list.sort_by(|a, b| a.name.cmp(&b.name).then(a.addr.cmp(&b.addr)));
    true
}

/// Drops the servers not seen for `ttl`. Returns whether any was dropped.
fn expire(list: &mut Vec<LanServer>, now: Duration, ttl: Duration) -> bool {
    let before = list.len();
    list.retain(|server| now.saturating_sub(server.last_seen) < ttl);
    list.len() != before
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(name: &str, port: u16, seen: u64) -> LanServer {
        LanServer {
            name: name.into(),
            addr: SocketAddr::new(Ipv4Addr::new(192, 168, 1, 5).into(), port),
            players: 1,
            max_players: 8,
            compatible: true,
            last_seen: Duration::from_secs(seen),
        }
    }

    #[test]
    fn record_deduplicates_and_sorts() {
        let mut list = Vec::new();
        assert!(record(&mut list, server("Zed", 7779, 0)));
        assert!(record(&mut list, server("Abe", 7777 + 1, 0)));
        assert!(record(&mut list, server("Abe", 7777, 0)));
        let names: Vec<_> = list
            .iter()
            .map(|s| (s.name.as_str(), s.addr.port()))
            .collect();
        assert_eq!(names, [("Abe", 7777), ("Abe", 7778), ("Zed", 7779)]);
    }

    #[test]
    fn refreshing_is_not_a_visible_change() {
        let mut list = vec![server("A", 7777, 0)];
        assert!(!record(&mut list, server("A", 7777, 4)));
        assert_eq!(list[0].last_seen, Duration::from_secs(4));
        let mut busier = server("A", 7777, 5);
        busier.players = 2;
        assert!(record(&mut list, busier));
        assert_eq!(list[0].players, 2);
    }

    #[test]
    fn expires_silent_servers() {
        let mut list = vec![server("Old", 1, 0), server("New", 2, 5)];
        let ttl = Duration::from_secs(6);
        assert!(!expire(&mut list, Duration::from_secs(5), ttl));
        assert!(expire(&mut list, Duration::from_secs(7), ttl));
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "New");
    }

    #[test]
    fn list_is_bounded() {
        let mut list = Vec::new();
        for port in 0..(MAX_SERVERS as u16 + 5) {
            record(&mut list, server("S", port, 0));
        }
        assert_eq!(list.len(), MAX_SERVERS);
    }
}
