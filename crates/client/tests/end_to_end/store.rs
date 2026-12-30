//! The department store: whoever throws its breaker, or hits Grandfather Frost, gives it power, which opens its
//! strongroom and wakes him, whose staff hurts, whose cold empties batteries, and who leaves his own once he is down.
//! And a camera's flash, which dazzles whoever sees it.

use bevy::prelude::*;
use core::time::Duration;
use std::path::Path;
use sukid_client::connection::ConnectionStatus;
use sukid_server::Population;
use sukid_shared::battery::Power;
use sukid_shared::inventory::{Carried, Inventory};
use sukid_shared::items::{FLASH, ItemKind};
use sukid_shared::map::Map;
use sukid_shared::npc::{Activity, NpcKind};
use sukid_shared::pack::MapPack;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Actions, Heading, Health};
use sukid_shared::uses::SwitchedOff;

use crate::harness::{Harness, folder, slot};

/// The store, where nobody waits but Grandfather Frost.
fn mall() -> Map {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../shared/maps/mall.sukmap");
    let mut map = MapPack::load(&path).expect("the store opens").map;
    (map.creatures).retain(|creature| creature.kind == NpcKind::Frost);
    map
}

#[test]
fn the_breaker_opens_the_strongroom_and_wakes_grandfather_frost() {
    let folder = folder("store");
    let mut harness = Harness::with_save(mall(), &folder);
    let (a, peer) = harness.join();
    let (b, _) = harness.join();
    let does =
        |h: &mut Harness, client: usize| h.creature::<Activity>(Some(client), NpcKind::Frost);
    harness.run_until("everyone to see him asleep, and the shutter", |h| {
        [a, b].into_iter().all(|client| {
            does(h, client) == Some(Activity::Sleep)
                && h.props(Some(client), PropKind::Shutter).len() == 1
        })
    });
    let (_, plinth) = harness.creatures(None, NpcKind::Frost)[0];

    let (_, breaker) = harness.props(None, PropKind::Breaker)[0];
    harness.teleport(a, peer, breaker + Vec3::NEG_X * 1.6);
    let throws = harness.aiming_at(a, peer, breaker);
    harness.press(a, throws, Actions::PICK_UP);
    harness.run_until("B to see the breaker thrown, and him awake", |h| {
        let world = h.world_mut(Some(b));
        let mut off = world.query_filtered::<&PropKind, With<SwitchedOff>>();
        let thrown = !off.iter(world).any(|kind| *kind == PropKind::Breaker);
        thrown && does(h, b).is_some_and(|activity| activity != Activity::Sleep)
    });
    harness.run_until("the shutter to be up, and gone", |h| {
        h.props(Some(b), PropKind::Shutter).is_empty()
    });

    // He comes for who stands before him, and strikes; the cold round him empties their battery meanwhile.
    let (entity, _) = harness.server_player(peer).unwrap();
    let power = |h: &Harness| h.server.world().get::<Power>(entity).map(|power| power.0);
    let full = power(&harness).expect("a battery of its own");
    harness.teleport(a, peer, plinth.with_y(4.2) + Vec3::NEG_X * 5.0);
    harness.run_until("his staff to land on A", |h| {
        h.server_health(peer).is_some_and(|health| health <= 55.0)
    });
    assert!(power(&harness).unwrap() < full - 0.01, "his cold is felt");

    // About to fall, he is shot: what he ran on lies there.
    let (frost, at) = harness.creatures(None, NpcKind::Frost)[0];
    let world = harness.server.world_mut();
    world.entity_mut(frost).insert(Health::new(1.0));
    world.entity_mut(entity).insert(Health::new(100.0));
    let before = harness.props(None, PropKind::Battery).len();
    let mut inventory = Inventory::default();
    inventory.insert(Carried::new(ItemKind::Rifle, 30), slot(0));
    harness.equip(a, peer, inventory);
    let shot = harness.aiming_at(a, peer, at + Vec3::Y * 1.4);
    harness.press(a, shot, Actions::USE);
    harness.run_until("everyone to see his body and his battery", |h| {
        [a, b].into_iter().all(|client| {
            h.creature_remains(Some(client), NpcKind::Frost) > 0
                && h.props(Some(client), PropKind::Battery).len() == before + 1
        })
    });

    // The game goes on so: its power on, its strongroom open, nobody on the plinth.
    harness.server.world_mut().write_message(AppExit::Success);
    harness.run_until("A to lose the server", |h| {
        h.status(a) == ConnectionStatus::Rejoining
    });
    harness.restart(mall(), &folder);
    harness.run_until("A to be in the store again", |h| {
        let peer = h.peer_id(a);
        peer.is_some_and(|peer| h.client_player(a, peer).is_some())
            && h.props(Some(a), PropKind::Battery).len() == before + 1
    });
    let world = harness.server.world_mut();
    let mut off = world.query_filtered::<&PropKind, With<SwitchedOff>>();
    assert!(!off.iter(world).any(|kind| *kind == PropKind::Breaker));
    assert!(harness.props(None, PropKind::Shutter).is_empty());
    assert!(harness.creatures(None, NpcKind::Frost).is_empty());
    drop(harness);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn who_hits_grandfather_frost_in_the_dark_lights_his_store() {
    let mut harness = Harness::with_map(mall());
    let (a, peer) = harness.join();
    let is_dark = |h: &mut Harness| {
        let world = h.world_mut(Some(a));
        let mut off = world.query_filtered::<&PropKind, With<SwitchedOff>>();
        off.iter(world).any(|kind| *kind == PropKind::Breaker)
    };
    harness.run_until("A to see him asleep in the dark", |h| {
        is_dark(h) && h.creature::<Activity>(Some(a), NpcKind::Frost) == Some(Activity::Sleep)
    });
    let (_, at) = harness.creatures(None, NpcKind::Frost)[0];
    harness.teleport(a, peer, at.with_y(4.2) + Vec3::NEG_X * 8.0);
    let mut inventory = Inventory::default();
    inventory.insert(Carried::new(ItemKind::Rifle, 30), slot(0));
    harness.equip(a, peer, inventory);
    let shot = harness.aiming_at(a, peer, at + Vec3::Y * 1.4);
    harness.press(a, shot, Actions::USE);
    harness.run_until("the breaker to be thrown, and the shutter gone", |h| {
        !is_dark(h) && h.props(Some(a), PropKind::Shutter).is_empty()
    });
}

#[test]
fn a_flash_dazzles_a_zombie_and_the_camera_charges_again() {
    let mut harness = Harness::with_npcs(Population::none().with(NpcKind::Zombie, 1));
    let (a, peer) = harness.join();
    let spot = Vec3::new(20.0, 0.0, -20.0);
    harness.teleport(a, peer, spot);
    let mut inventory = Inventory::default();
    inventory.insert(Carried::new(ItemKind::Camera, FLASH), slot(0));
    harness.equip(a, peer, inventory);
    // It comes for A, facing it.
    let (zombie, _) = harness.creatures(None, NpcKind::Zombie)[0];
    let at = harness.place(zombie, spot + Vec3::NEG_Z * 5.0);
    (harness.server.world_mut().entity_mut(zombie)).insert(Heading::new(core::f32::consts::PI));
    let does = |h: &mut Harness| h.creature::<Activity>(Some(a), NpcKind::Zombie);
    harness.run_until("the zombie to come", |h| {
        matches!(does(h), Some(Activity::Walk | Activity::Run))
    });
    let flash = harness.aiming_at(a, peer, at + Vec3::Y * 1.4);
    harness.press(a, flash, Actions::USE);
    harness.run_until("A to see it dazzled", |h| {
        does(h) == Some(Activity::Dazzled)
    });
    let (_, stands) = harness.creatures(None, NpcKind::Zombie)[0];
    harness.run_for(Duration::from_secs(1));
    let (_, after) = harness.creatures(None, NpcKind::Zombie)[0];
    assert!(
        stands.distance(after) < 0.3,
        "it stays there: {stands} {after}"
    );
    let charge = |h: &mut Harness| {
        let inventory: Inventory = h.player(Some(a), peer)?;
        Some(inventory.carried(slot(0))?.loaded)
    };
    assert!(charge(&mut harness).unwrap() < FLASH);
    harness.run_until("the camera to be charged again", |h| {
        charge(h) == Some(FLASH)
    });
}
