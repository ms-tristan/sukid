//! A station under a surface: a player wakes in its train at the platform, a newcomer's arrives
//! through the tunnel and couples to it, and a player walks up the stairs to the street and back
//! down, its own client agreeing with the server all the way.

use bevy::prelude::*;
use core::time::Duration;
use lightyear::prelude::PeerId;
use std::path::Path;
use sukid_shared::city::tunnel::{self, ModuleKind};
use sukid_shared::city::{Element, turn_by};
use sukid_shared::map::Map;
use sukid_shared::protocol::FramePosition;
use sukid_shared::train::{Car, CarPlace, rail};

use crate::harness::Harness;

/// A snowfield over a station with stairs, track on either side of it.
fn outpost() -> Map {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../shared/maps/outpost.ron");
    Map::load(&path).expect("the map opens")
}

fn place_of(harness: &mut Harness, car: Car) -> Option<CarPlace> {
    let world = harness.world_mut(None);
    let mut query = world.query::<(&Car, &CarPlace)>();
    query
        .iter(world)
        .find(|(other, _)| **other == car)
        .map(|(_, place)| *place)
}

/// Where a player stands on the server and on its own client, once it stood still a moment.
fn settled(harness: &mut Harness, client: usize, peer: PeerId) -> Vec3 {
    harness.set_input(client, Vec2::ZERO);
    harness.run_for(Duration::from_millis(500));
    let (_, server) = harness.server_player(peer).unwrap();
    harness.run_until("the client to agree where its player is", |h| {
        h.player::<FramePosition>(Some(client), peer)
            .is_some_and(|shown| shown.car.is_none() && shown.feet.distance(server) < 0.05)
    });
    server
}

#[test]
fn players_wake_at_the_platform_and_walk_up_its_stairs_to_the_street() {
    let map = outpost();
    let station = map
        .elements
        .iter()
        .find_map(|element| match element {
            Element::Module(module) if module.kind == ModuleKind::StationExitEnd => Some(*module),
            _ => None,
        })
        .unwrap();
    let at = |local: Vec3| {
        let flat = turn_by(local.xz(), station.yaw);
        Vec3::new(flat.x, local.y, flat.y) + station.pivot()
    };
    let mut harness = Harness::with_map(map);
    let (a, peer_a) = harness.join();

    // The first wakes in a train standing at the platform.
    let stop = rail::point(harness.arena().rails(), harness.arena().stops()[0]);
    let car_a = harness
        .player::<FramePosition>(None, peer_a)
        .unwrap()
        .car
        .unwrap();
    let place_a = place_of(&mut harness, car_a).unwrap();
    assert!(
        place_a.position.xz().distance(stop.xz()) < 1.0,
        "{place_a:?} away from {stop}"
    );

    // A newcomer's arrives from down the short line, and couples to it.
    let (_, peer_b) = harness.join();
    let car_b = harness
        .player::<FramePosition>(None, peer_b)
        .unwrap()
        .car
        .unwrap();
    harness.run_until_within(Duration::from_secs(30), "B's train to couple to A's", |h| {
        place_of(h, car_b).is_some_and(|place| {
            place.speed.abs() < 0.01
                && place.position.distance(place_a.position) < tunnel::car::LENGTH + 1.0
        })
    });

    // A steps onto the platform, before the stairs, and walks up them to the street.
    let platform = at(Vec3::new(53.0, tunnel::PLATFORM_HEIGHT, 3.6));
    harness.teleport(a, peer_a, platform);
    assert!(harness.arena().is_underground(platform));
    let up = (at(Vec3::new(53.0, 0.0, 30.0)) - platform).xz().normalize();
    harness.set_input(a, up);
    harness.run_for(Duration::from_secs(9));
    let street = settled(&mut harness, a, peer_a);
    let ground = harness.arena().floor(street.xz());
    assert!(
        street.y > ground - 0.01 && street.y < ground + 0.2,
        "{street} over {ground}"
    );
    assert!(!harness.arena().is_underground(street));

    // And back down to the platform.
    harness.set_input(a, -up);
    harness.run_for(Duration::from_secs(9));
    let back = settled(&mut harness, a, peer_a);
    assert!((back.y - platform.y).abs() < 0.1, "{back}");
    assert!(harness.arena().is_underground(back));
}
