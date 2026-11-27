//! Answers LAN discovery probes, so clients can list servers without typing an address.

use crate::ServerListenAddr;
use crate::ServerSettings;
use bevy::prelude::*;
use core::net::SocketAddr;
use lightyear::prelude::server::ClientOf;
use lightyear::prelude::*;
use std::io;
use std::net::UdpSocket;
use sukid_shared::config::PROTOCOL_ID;
use sukid_shared::discovery::{Announce, PROBE_LEN, Probe};

/// Probes read per run. Anything beyond waits for the next one, which bounds the work (and the
/// replies) a flood of probes can cause.
const MAX_PROBES_PER_RUN: usize = 16;

/// The address the discovery socket actually listens on (the OS picks the port if the settings
/// ask for `0`). Absent when discovery is disabled or the socket could not be bound.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiscoveryAddr(pub SocketAddr);

#[derive(Resource)]
struct DiscoverySocket(UdpSocket);

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(Startup, bind);
    app.add_systems(Update, answer.run_if(resource_exists::<DiscoverySocket>));
}

fn bind(mut commands: Commands, settings: Res<ServerSettings>) {
    let Some(addr) = settings.discovery else {
        return;
    };
    // Discovery is a convenience: the game must run without it.
    match open(addr) {
        Ok((socket, bound)) => {
            info!("Answering LAN discovery probes on UDP {bound}");
            commands.insert_resource(DiscoverySocket(socket));
            commands.insert_resource(DiscoveryAddr(bound));
        }
        Err(error) => warn!("LAN discovery disabled, cannot bind UDP {addr}: {error}"),
    }
}

fn open(addr: SocketAddr) -> io::Result<(UdpSocket, SocketAddr)> {
    let socket = UdpSocket::bind(addr)?;
    socket.set_nonblocking(true)?;
    let bound = socket.local_addr()?;
    Ok((socket, bound))
}

fn answer(
    socket: Res<DiscoverySocket>,
    settings: Res<ServerSettings>,
    listen: Option<Res<ServerListenAddr>>,
    clients: Query<(), (With<ClientOf>, With<Connected>)>,
) {
    let Some(listen) = listen else {
        return;
    };
    // One byte more than a probe, so oversized datagrams are not mistaken for valid ones.
    let mut buffer = [0; PROBE_LEN + 1];
    for _ in 0..MAX_PROBES_PER_RUN {
        let (len, sender) = match socket.0.recv_from(&mut buffer) {
            Ok(received) => received,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => return,
            Err(error) => {
                debug!("LAN discovery receive failed: {error}");
                continue;
            }
        };
        if Probe::decode(&buffer[..len]).is_none() {
            debug!("Ignoring an invalid discovery packet from {sender}");
            continue;
        }
        let announce = Announce {
            protocol_id: PROTOCOL_ID,
            game_port: listen.0.port(),
            players: u16::try_from(clients.iter().count()).unwrap_or(u16::MAX),
            max_players: u16::try_from(settings.max_players).unwrap_or(u16::MAX),
            name: settings.name.clone(),
        };
        if let Err(error) = socket.0.send_to(&announce.encode(), sender) {
            debug!("Cannot answer the discovery probe from {sender}: {error}");
        }
    }
}
