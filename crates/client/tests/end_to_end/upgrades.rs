//! What robots are improved with: a kit is put on by who has none of its sort, everybody sees it, it does what it says,
//! and stays with its player when it dies, leaves, or the server starts again.

use bevy::prelude::*;
use core::time::Duration;
use lightyear::prelude::PeerId;
use sukid_client::connection::ConnectionStatus;
use sukid_server::console;
use sukid_shared::battery::{Power, ROBOT};
use sukid_shared::city::tunnel::PLATFORM_HEIGHT;
use sukid_shared::inventory::Inventory;
use sukid_shared::items::ItemKind;
use sukid_shared::life::Life;
use sukid_shared::player::{HEIGHT, MAX_HEALTH};
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Actions, Health, PlayerInput};
use sukid_shared::upgrades::{Upgrade, Upgrades};

use crate::battery::drained;
use crate::harness::{Harness, folder, slot};
use crate::train::long_line;

const SPOT: Vec3 = Vec3::new(40.0, PLATFORM_HEIGHT, 5.0);

fn wears(h: &mut Harness, world: Option<usize>, peer: PeerId, kit: Upgrade) -> bool {
    h.player::<Upgrades>(world, peer)
        .is_some_and(|upgrades| upgrades.has(kit))
}

/// Lays a kit before A, which uses it.
fn put_on(h: &mut Harness, client: usize, peer: PeerId, kit: Upgrade) {
    let kind = PropKind::Upgrade(kit);
    let line = format!("give ada {kit:?}").to_lowercase();
    console::run(h.server.world_mut(), &line);
    h.run_until("A to see the kit", |h| {
        !h.props(Some(client), kind).is_empty()
    });
    // It falls to the floor.
    h.run_for(Duration::from_millis(600));
    let (_, at) = h.props(None, kind)[0];
    let input = h.aiming_at(client, peer, at);
    h.press(client, input, Actions::PICK_UP);
}

#[test]
fn a_kit_is_put_on_once_seen_by_all_and_does_what_it_says() {
    let mut harness = Harness::with_map(long_line());
    let (a, ada) = harness.join_as("Ada");
    let (b, bob) = harness.join_as("Bob");
    harness.teleport(a, ada, SPOT);
    harness.teleport(b, bob, SPOT + Vec3::X * 4.0);

    put_on(&mut harness, a, ada, Upgrade::Armour);
    harness.run_until("B to see A in its armour, the kit gone", |h| {
        wears(h, Some(b), ada, Upgrade::Armour)
            && h.props(Some(b), PropKind::Upgrade(Upgrade::Armour))
                .is_empty()
    });
    assert!(!wears(&mut harness, None, bob, Upgrade::Armour));
    // One of the same sort stays for another.
    put_on(&mut harness, a, ada, Upgrade::Armour);
    harness.run_for(Duration::from_millis(300));
    let kits = harness.props(None, PropKind::Upgrade(Upgrade::Armour));
    assert_eq!(kits.len(), 1);

    // B's shot hurts A a quarter less than it would.
    let mut pistol = Inventory::default();
    pistol.insert(ItemKind::Pistol, slot(0));
    harness.equip(b, bob, pistol);
    let chest = SPOT + Vec3::Y * HEIGHT * 0.6;
    let input = harness.aiming_at(b, bob, chest);
    harness.press(b, input, Actions::USE);
    let full = ItemKind::Pistol.definition().usage.damage;
    harness.run_until("A to be hurt", |h| {
        h.client_health(a, ada)
            .is_some_and(|left| left < MAX_HEALTH)
    });
    let lost = MAX_HEALTH - harness.server_health(ada).unwrap();
    assert!((lost - 0.75 * full).abs() < 0.01, "{lost} of {full}");

    // Its battery drains slower with a second one.
    put_on(&mut harness, a, ada, Upgrade::BigBattery);
    harness.run_until("A to wear its pack", |h| {
        wears(h, Some(a), ada, Upgrade::BigBattery)
    });
    let power = |h: &mut Harness| h.player::<Power>(None, ada).unwrap().0;
    let drains = drained(&mut harness, "A to drain", power);
    assert!((drains - 0.75 / ROBOT).abs() < 1e-5, "{drains}");
}

#[test]
fn kits_stay_with_who_dies_leaves_and_comes_back_to_the_save() {
    let folder = folder("upgrades");
    let mut harness = Harness::with_save(long_line(), &folder);
    let (a, ada) = harness.join_as("Ada");
    harness.teleport(a, ada, SPOT);
    put_on(&mut harness, a, ada, Upgrade::StrongArms);
    harness.run_until("A to wear its rams", |h| {
        wears(h, Some(a), ada, Upgrade::StrongArms)
    });

    let (player, _) = harness.server_player(ada).unwrap();
    let world = harness.server.world_mut();
    world.entity_mut(player).insert(Health::new(0.0));
    harness.run_until("A to die", |h| {
        matches!(h.player::<Life>(None, ada), Some(Life::Dead(_)))
    });
    harness.run_until("A to come back in its rams", |h| {
        h.send(a, PlayerInput::new(Vec2::ZERO, Actions::JUMP));
        h.run_for(Duration::from_millis(100));
        h.send(a, PlayerInput::default());
        h.player::<Life>(Some(a), ada) == Some(Life::Alive)
    });
    assert!(wears(&mut harness, Some(a), ada, Upgrade::StrongArms));

    // The server stops and starts again: A joins it by itself.
    harness.server.world_mut().write_message(AppExit::Success);
    harness.run_until("A to lose the server", |h| {
        h.status(a) == ConnectionStatus::Rejoining
    });
    harness.restart(long_line(), &folder);
    harness.run_until("A to be in the game again, in its rams", |h| {
        h.peer_id(a)
            .is_some_and(|peer| wears(h, Some(a), peer, Upgrade::StrongArms))
    });
    drop(harness);
    std::fs::remove_dir_all(folder).unwrap();
}
