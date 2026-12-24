//! A headless server answers a LAN discovery probe over a real socket.

use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use lightyear::netcode::generate_key;
use std::net::UdpSocket;
use std::time::Duration;
use sukid_server::{DiscoveryAddr, Population, ServerListenAddr, ServerPlugin, ServerSettings};
use sukid_shared::config::PROTOCOL_ID;
use sukid_shared::discovery::{Announce, Probe};
use sukid_shared::map::Map;

#[test]
fn server_answers_probes() {
    let mut server = App::new();
    server.add_plugins((MinimalPlugins, StatesPlugin));
    server.add_plugins(ServerPlugin {
        settings: ServerSettings {
            bind: "127.0.0.1:0".parse().unwrap(),
            max_players: 4,
            name: "Test server".into(),
            discovery: Some("127.0.0.1:0".parse().unwrap()),
            private_key: generate_key(),
            npcs: Population::none(),
            // Nothing to see: only the network matters here.
            map: Map::empty(Vec2::splat(10.0)),
            assets: Vec::new(),
            day_seconds: sukid_shared::sky::DEFAULT_DAY_SECONDS,
            saves: None,
        },
    });
    server.finish();
    server.cleanup();
    server.update();
    let game_port = server.world().resource::<ServerListenAddr>().0.port();
    let discovery = server.world().resource::<DiscoveryAddr>().0;

    let client = UdpSocket::bind("127.0.0.1:0").unwrap();
    client
        .set_read_timeout(Some(Duration::from_millis(20)))
        .unwrap();
    client.send_to(&[1, 2, 3], discovery).unwrap(); // Ignored.
    client.send_to(&Probe.encode(), discovery).unwrap();

    let mut buffer = [0; 128];
    for _ in 0..200 {
        server.update();
        if let Ok((len, from)) = client.recv_from(&mut buffer) {
            assert_eq!(from, discovery);
            let announce = Announce::decode(&buffer[..len]).unwrap();
            assert_eq!(
                announce,
                Announce {
                    protocol_id: PROTOCOL_ID,
                    game_port,
                    players: 0,
                    max_players: 4,
                    name: "Test server".into(),
                }
            );
            return;
        }
    }
    panic!("no announce received");
}
