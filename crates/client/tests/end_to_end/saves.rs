//! Saves: a player finds its train again as it left it, after it left the game and after the server
//! stopped, the engine on its mount, the horn on its bracket, its decorations, the paint on them and on the car, and what it
//! carried aboard, and none of it stays behind.

use avian3d::prelude::{LinearVelocity, Position as BodyPosition};
use bevy::prelude::*;
use lightyear::prelude::PeerId;
use sukid_client::connection::LeaveServer;
use sukid_shared::city::tunnel::PLATFORM_HEIGHT;
use sukid_shared::decorations::DecorationKind;
use sukid_shared::inventory::Inventory;
use sukid_shared::items::ItemKind;
use sukid_shared::map::{Map, Placement};
use sukid_shared::paint::{Paint, Splat};
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{FramePosition, Position};
use sukid_shared::train::{self, Car, CarPlace, layout};
use sukid_shared::uses::SwitchedOff;

use crate::harness::{Harness, slot};
use crate::train::long_line;

const GNOME: PropKind = PropKind::Decoration(DecorationKind::Gnome);
const LAMP: PropKind = PropKind::Decoration(DecorationKind::StandingLamp);

/// The long line, a gnome and a lamp on its platform: its station has an engine of its own.
fn line_with_a_gnome() -> Map {
    let mut map = long_line();
    let at = Vec3::new(30.0, PLATFORM_HEIGHT + 0.25, 4.0);
    map.props.push(Placement::new(GNOME, at, 0.0));
    let at = at + Vec3::new(2.0, 0.6, 0.0);
    map.props.push(Placement::new(LAMP, at, 0.0));
    map
}

/// The car `peer` rides, as a world sees it: its entity and its place.
fn car_of(h: &mut Harness, client: Option<usize>, peer: PeerId) -> Option<(Entity, CarPlace)> {
    let car = h.player::<FramePosition>(client, peer)?.car?;
    let world = h.world_mut(client);
    let mut cars = world.query::<(Entity, &Car, &CarPlace)>();
    cars.iter(world)
        .find(|(_, other, _)| **other == car)
        .map(|(entity, _, place)| (entity, *place))
}

/// The props of a kind in the car `peer` rides, as a world sees them, in the car's frame.
fn aboard(
    h: &mut Harness,
    client: Option<usize>,
    peer: PeerId,
    kind: PropKind,
) -> Vec<(Entity, Vec3)> {
    let Some((_, place)) = car_of(h, client, peer) else {
        return Vec::new();
    };
    h.props(client, kind)
        .into_iter()
        .filter(|(_, at)| place.holds(*at))
        .map(|(prop, at)| (prop, place.to_local(at)))
        .collect()
}

/// The paint on an entity, as a world sees it.
fn paint_on(h: &mut Harness, client: Option<usize>, on: Entity) -> Vec<(Vec3, Paint)> {
    let world = h.world_mut(client);
    let mut splats = world.query::<&Splat>();
    splats
        .iter(world)
        .filter(|splat| splat.on == on)
        .map(|splat| (splat.at, splat.paint))
        .collect()
}

/// Waits for a client to see the train it left: an engine on its mount, a horn on its bracket, one painted gnome at
/// `gnome`, a lamp switched off, the paint on its car, and the bat it carried.
fn finds_its_train(h: &mut Harness, client: usize, peer: PeerId, gnome: Vec3) {
    h.run_until("the player to find its train as it left it", |h| {
        let world = Some(client);
        let Some((car, place)) = car_of(h, world, peer) else {
            return false;
        };
        let engines = aboard(h, world, peer, PropKind::Engine);
        let gnomes = aboard(h, world, peer, GNOME);
        let lamps = aboard(h, world, peer, LAMP);
        let ([(_, engine)], [(painted, at)], [(lamp, _)]) = (&engines[..], &gnomes[..], &lamps[..])
        else {
            return false;
        };
        let is_horn_on = (h.props(world, PropKind::Horn).iter())
            .any(|(_, at)| train::is_seated(PropKind::Horn, place.to_local(*at)));
        is_horn_on
            && train::is_seated(PropKind::Engine, *engine)
            && at.distance(gnome) < 0.05
            && h.world_mut(world).get::<SwitchedOff>(*lamp).is_some()
            && paint_on(h, world, *painted) == [(Vec3::Y * 0.2, Paint::Blue)]
            && paint_on(h, world, car) == [(Vec3::new(1.0, 2.0, 1.4), Paint::Red)]
            && h.held_item(world, peer) == Some(ItemKind::Bat)
    });
}

#[test]
fn a_player_finds_its_train_as_it_left_it() {
    let folder = std::env::temp_dir().join(format!("sukid-saves-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let mut harness = Harness::with_saves(line_with_a_gnome(), folder.clone());
    let (a, peer) = harness.join_as("Ada");
    harness.run_until("A to wake in its car", |h| {
        car_of(h, Some(a), peer).is_some()
    });
    assert!(aboard(&mut harness, None, peer, PropKind::Engine).is_empty());

    // The station's engine on its mount, its gnome on the floor, both painted, a bat in hand.
    let (car, place) = car_of(&mut harness, None, peer).unwrap();
    let floor = Vec3::new(3.0, layout().floor() + 0.25, 0.3);
    for (kind, at) in [
        (PropKind::Engine, train::seat(PropKind::Engine).unwrap()),
        (PropKind::Horn, train::seat(PropKind::Horn).unwrap()),
        (GNOME, floor),
        (LAMP, floor + Vec3::new(1.5, 0.55, 0.0)),
    ] {
        let (prop, _) = harness.props(None, kind)[0];
        let world = harness.server.world_mut();
        world.entity_mut(prop).insert((
            BodyPosition(place.to_world(at)),
            Position(place.to_world(at)),
            LinearVelocity::ZERO,
        ));
    }
    let (lamp, _) = harness.props(None, LAMP)[0];
    let world = harness.server.world_mut();
    world.entity_mut(lamp).insert(SwitchedOff);
    let (gnome, _) = harness.props(None, GNOME)[0];
    for (on, at, paint) in [
        (car, Vec3::new(1.0, 2.0, 1.4), Paint::Red),
        (gnome, Vec3::Y * 0.2, Paint::Blue),
    ] {
        harness.server.world_mut().spawn((
            Splat {
                on,
                at,
                direction: Vec3::Z,
                paint,
            },
            lightyear::prelude::Replicate::to_clients(lightyear::prelude::NetworkTarget::All),
        ));
    }
    let mut inventory = Inventory::default();
    inventory.insert(ItemKind::Bat, slot(0));
    harness.equip(a, peer, inventory);
    finds_its_train(&mut harness, a, peer, floor);

    // It leaves: nothing of what was aboard stays behind.
    harness.clients[a].world_mut().trigger(LeaveServer);
    harness.run_until("A's train to go with what is in it", |h| {
        h.server_player(peer).is_none()
            && h.props(None, PropKind::Engine).is_empty()
            && h.props(None, PropKind::Horn).is_empty()
            && h.props(None, GNOME).is_empty()
            && h.props(None, PropKind::Item(ItemKind::Bat)).is_empty()
    });

    // It comes back to it; someone else has a bare car, that arrives.
    let (a, peer) = harness.join_as("Ada");
    finds_its_train(&mut harness, a, peer, floor);
    let (_, other) = harness.join_as("Bob");
    assert!(aboard(&mut harness, None, other, PropKind::Engine).is_empty());

    // The server stops with A in the game: another one has its train, once, beside the engine that
    // waits in the station.
    harness.server.world_mut().write_message(AppExit::Success);
    harness.server.update();
    drop(harness);
    let mut harness = Harness::with_saves(line_with_a_gnome(), folder.clone());
    // B first: A's train arrives through the tunnel, what is in it riding along.
    harness.join_as("Bob");
    let (a, peer) = harness.join_as("Ada");
    let speed = car_of(&mut harness, None, peer).unwrap().1.speed;
    assert!(speed.abs() > 1.0, "not arriving: {speed}");
    finds_its_train(&mut harness, a, peer, floor);
    harness.run_until_within(core::time::Duration::from_secs(40), "A to arrive", |h| {
        car_of(h, None, peer).is_some_and(|(_, place)| place.speed == 0.0)
    });
    finds_its_train(&mut harness, a, peer, floor);
    assert_eq!(harness.props(None, PropKind::Engine).len(), 2);
    drop(harness);
    std::fs::remove_dir_all(folder).unwrap();
}
