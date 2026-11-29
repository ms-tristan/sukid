//! Finding servers on the LAN, failing to reach one, and what strangers on the network cannot do
//! to a running server.

use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use core::time::Duration;
use lightyear::prelude::server::LinkOf;
use std::io::ErrorKind;
use std::net::{TcpStream, UdpSocket};
use sukid_client::ClientNetworkPlugin;
use sukid_client::connection::{ConnectionStatus, ServerAddress};
use sukid_client::discovery::{DiscoveryTargets, LanServers};
use sukid_server::DiscoveryAddr;

use crate::harness::Harness;

#[test]
fn a_menu_client_finds_the_server_on_the_lan() {
    let mut harness = Harness::with_discovery(Some("127.0.0.1:0".parse().unwrap()));
    let discovery = harness.server.world().resource::<DiscoveryAddr>().0;
    // A client that stays in the menu, probing the server's discovery socket directly.
    let mut client = App::new();
    client.add_plugins((MinimalPlugins, StatesPlugin));
    client.add_plugins(ClientNetworkPlugin {
        server: ServerAddress::default(),
        link_conditions: None,
    });
    client.insert_resource(DiscoveryTargets {
        addrs: vec![discovery],
        interface_broadcasts: false,
    });
    client.finish();
    client.cleanup();
    harness.clients.push(client);
    harness.run_until("the server to be listed", |h| {
        !h.clients[0].world().resource::<LanServers>().0.is_empty()
    });
    let port = harness.port;
    let servers = &harness.clients[0].world().resource::<LanServers>().0;
    assert_eq!(servers.len(), 1);
    assert_eq!(servers[0].name, "Test");
    assert_eq!(servers[0].addr.port(), port);
    assert!(servers[0].compatible);
    assert_eq!(servers[0].players, 0);
}

#[test]
fn unreachable_servers_are_reported() {
    let mut harness = Harness::new();
    // Point the client to a port nothing listens on (reserved, then released right away).
    harness.port = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let client = harness.add_client();
    harness.run_until("the attempt to fail", |h| {
        matches!(h.status(client), ConnectionStatus::Failed(_))
    });
    let ConnectionStatus::Failed(reason) = harness.status(client) else {
        unreachable!()
    };
    assert!(reason.starts_with("Could not reach the server"), "{reason}");
}

#[test]
fn strangers_cannot_pile_up_links_nor_hold_every_handshake() {
    let mut harness = Harness::new();
    let (a, _) = harness.join();
    let links = |h: &mut Harness| {
        let world = h.server.world_mut();
        let mut query = world.query_filtered::<(), With<LinkOf>>();
        query.iter(world).count()
    };
    // Junk from new addresses gets links, which don't last since they never authenticate.
    let senders: Vec<_> = (0..20)
        .map(|_| UdpSocket::bind("127.0.0.1:0").unwrap())
        .collect();
    for sender in &senders {
        sender
            .send_to(&[0x55; 64], ("127.0.0.1", harness.port))
            .unwrap();
    }
    harness.run_until("the junk to get links", |h| links(h) == 21);
    harness.run_until("those links to be dropped", |h| links(h) == 1);
    assert_eq!(harness.status(a), ConnectionStatus::Connected);
    // Their addresses are forgotten too: a single datagram is enough to be new again. (Upstream
    // Lightyear would still remember them, and swallow that datagram.)
    for sender in &senders {
        sender
            .send_to(&[0x55; 64], ("127.0.0.1", harness.port))
            .unwrap();
    }
    harness.run_until("the same addresses to get links again", |h| links(h) == 21);
    harness.run_until("those links to be dropped too", |h| links(h) == 1);

    // Silent connections to the token endpoint: one source only keeps its share of them.
    let silent: Vec<_> = (0..20)
        .map(|_| {
            let stream = TcpStream::connect(("127.0.0.1", harness.port)).unwrap();
            stream.set_nonblocking(true).unwrap();
            stream
        })
        .collect();
    harness.run_for(Duration::from_millis(500));
    let held = silent
        .iter()
        .filter(|stream| {
            matches!(stream.peek(&mut [0]), Err(error) if error.kind() == ErrorKind::WouldBlock)
        })
        .count();
    assert_eq!(held, 8, "silent connections kept open");
    // Once they are gone, the same source can join again.
    drop(silent);
    harness.run_for(Duration::from_millis(200));
    harness.join();
}
