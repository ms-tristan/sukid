//! A map that brings assets: they travel to the clients with the map, however big they are.

use bevy::prelude::*;
use sukid_shared::map::Map;
use sukid_shared::pack::{Asset, AssetKind, MapAssets, MapPack};

use crate::harness::Harness;

/// Bytes that don't compress, so that the transfer really is bigger than the old 64 KiB limit.
fn noise(len: usize) -> Vec<u8> {
    let mut state = 0x2545_f491_4f6c_dd1du64;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 24) as u8
        })
        .collect()
}

#[test]
fn a_map_brings_its_assets_to_the_clients() {
    let assets = vec![
        Asset {
            name: "statue.glb".into(),
            kind: AssetKind::Model,
            bytes: noise(300_000),
        },
        Asset {
            name: "moss.png".into(),
            kind: AssetKind::Texture,
            bytes: noise(20_000),
        },
    ];
    let pack = MapPack {
        map: Map::empty(Vec2::splat(40.0)),
        assets: assets.clone(),
    };
    let mut harness = Harness::with_pack(pack.clone());
    let (a, _) = harness.join();

    let client = harness.clients[a].world();
    assert_eq!(client.resource::<Map>(), &pack.map);
    assert_eq!(*client.resource::<MapAssets>().0, assets);
}
