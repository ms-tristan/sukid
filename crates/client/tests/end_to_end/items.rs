//! Items: picked up within reach and room, used, thrown, held by one player at a time and dropped
//! when leaving; guns fired and reloaded, and supplies taken.

use bevy::prelude::*;
use core::time::Duration;
use sukid_client::connection::LeaveServer;
use sukid_shared::aim::Aim;
use sukid_shared::inventory::{Inventory, SLOT_COUNT};
use sukid_shared::items::{AmmoKind, ItemKind, LastUse, Loaded, UseKind};
use sukid_shared::map::{Map, Placement};
use sukid_shared::pickups::PickupKind;
use sukid_shared::player::MAX_HEALTH;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Actions, Health, Latency, PlayerInput};

use crate::harness::{Harness, HoldingButtons, slot};

#[test]
fn players_pick_up_use_and_throw_items() {
    let mut harness = Harness::new();
    let (a, peer_a) = harness.join();
    let (b, peer_b) = harness.join();
    harness.run_for(Duration::from_secs(1));
    let kind = PropKind::Item(ItemKind::Pistol);
    let (pistol, position) = harness
        .prop_near(None, kind, Vec3::new(6.5, 0.0, 4.0))
        .unwrap();
    let count = harness.props(None, kind).len();

    // Too far to be picked up.
    let input = harness.aiming_at(a, peer_a, position);
    harness.press(a, input, Actions::PICK_UP);
    assert_eq!(harness.props(None, kind).len(), count);

    // Close enough: the item leaves the world, for everyone, and ends up in A's hands.
    let beside = Vec3::new(position.x - 1.5, 0.0, position.z);
    harness.teleport(a, peer_a, beside);
    let input = harness.aiming_at(a, peer_a, position);
    harness.press(a, input, Actions::PICK_UP);
    harness.run_until("everyone to see A hold the pistol", |h| {
        [None, Some(a), Some(b)].into_iter().all(|world| {
            h.held_item(world, peer_a) == Some(ItemKind::Pistol)
                && h.props(world, kind).len() == count - 1
        })
    });
    assert!(harness.server.world().get_entity(pistol).is_err());
    assert_eq!(harness.held_item(None, peer_b), None);

    // Selecting another slot empties A's hands, and the others see it.
    harness.send(a, input.with_slot(slot(3)));
    harness.run_until("everyone to see A's empty hands", |h| {
        [None, Some(a), Some(b)]
            .into_iter()
            .all(|world| h.held_item(world, peer_a).is_none())
    });
    harness.send(a, input);

    // Shooting a ball pushes it away, and everyone sees the shot.
    harness.teleport(a, peer_a, Vec3::new(-3.0, 0.0, 2.0));
    let (ball, start) = harness
        .prop_near(None, PropKind::Ball, Vec3::new(-8.0, 0.3, 2.0))
        .unwrap();
    let input = harness.aiming_at(a, peer_a, start);
    harness.press(a, input, Actions::USE);
    let moved = harness.server_prop(ball);
    assert!(moved.x < start.x - 0.3, "{start} -> {moved}");
    harness.run_until("everyone to see the shot", |h| {
        let last_use: LastUse = h.player(None, peer_a).unwrap();
        assert!(last_use.is_some_and(|last| last.item == Some(ItemKind::Pistol)));
        [Some(a), Some(b)]
            .into_iter()
            .all(|world| h.player::<LastUse>(world, peer_a) == Some(last_use))
    });

    // With an item in hand, the button doesn't grab.
    let (crate_entity, position) = harness
        .prop_near(None, PropKind::Crate, Vec3::new(0.9, 0.4, -9.0))
        .unwrap();
    harness.teleport(a, peer_a, Vec3::new(0.9, 0.0, -7.0));
    let input = harness.aiming_at(a, peer_a, position);
    harness.send(a, input.holding(Actions::USE));
    harness.run_for(Duration::from_millis(150));
    assert_eq!(harness.holder(crate_entity), None);
    harness.send(a, PlayerInput::default());

    // Throwing it puts it back in the world, where A aims.
    harness.teleport(a, peer_a, Vec3::new(0.0, 0.0, 5.0));
    let right = PlayerInput::default().with_aim(Aim::from_direction(Vec3::X));
    harness.press(a, right, Actions::THROW);
    harness.run_until("everyone to see the thrown pistol", |h| {
        [None, Some(a), Some(b)].into_iter().all(|world| {
            h.held_item(world, peer_a).is_none() && h.props(world, kind).len() == count
        })
    });
    harness.run_for(Duration::from_secs(1));
    let (_, thrown) = harness
        .prop_near(None, kind, Vec3::new(4.0, 0.0, 5.0))
        .unwrap();
    assert!(thrown.x > 1.0 && thrown.y < 1.0, "thrown to {thrown}");
    // There's nothing left to throw.
    harness.press(a, PlayerInput::default(), Actions::THROW);
    assert_eq!(harness.props(None, kind).len(), count);
}

#[test]
fn an_item_is_only_picked_up_once_and_kept_by_who_leaves() {
    let mut harness = Harness::new();
    let (a, peer_a) = harness.join_as("Ada");
    let (b, peer_b) = harness.join_as("Bob");
    harness.run_for(Duration::from_secs(1));
    let kind = PropKind::Item(ItemKind::Hammer);
    let count = harness.props(None, kind).len();
    let (_, position) = harness
        .prop_near(None, kind, Vec3::new(-6.5, 0.0, 4.0))
        .unwrap();

    // Both players go for the same item, at the same time.
    harness.teleport(a, peer_a, Vec3::new(position.x - 1.3, 0.0, position.z));
    harness.teleport(b, peer_b, Vec3::new(position.x + 1.3, 0.0, position.z));
    for (client, peer) in [(a, peer_a), (b, peer_b)] {
        let input = harness.aiming_at(client, peer, position);
        harness.send(client, input.holding(Actions::PICK_UP));
    }
    harness.run_for(Duration::from_millis(500));
    let held = [peer_a, peer_b].map(|peer| harness.held_item(None, peer));
    assert_eq!(held.iter().flatten().count(), 1, "{held:?}");
    assert_eq!(harness.props(None, kind).len(), count - 1);

    // Whoever has it leaves with it, and has it when it is back.
    let (leaving, staying) = if held[0].is_some() { (a, b) } else { (b, a) };
    harness.clients[leaving].world_mut().trigger(LeaveServer);
    let left = if leaving == a { peer_a } else { peer_b };
    harness.run_until("it to be gone", |h| h.server_player(left).is_none());
    harness.run_for(Duration::from_millis(500));
    assert_eq!(harness.props(Some(staying), kind).len(), count - 1);
    let (back, peer) = harness.join_as(if leaving == a { "Ada" } else { "Bob" });
    assert_eq!(harness.held_item(Some(back), peer), Some(ItemKind::Hammer));
}

#[test]
fn full_inventories_leave_items_in_the_world() {
    let mut harness = Harness::new();
    let (a, peer_a) = harness.join();
    let (entity, _) = harness.server_player(peer_a).unwrap();
    let mut inventory = Inventory::default();
    for _ in 0..SLOT_COUNT {
        inventory.insert(ItemKind::Bat, slot(0));
    }
    harness
        .server
        .world_mut()
        .entity_mut(entity)
        .insert(inventory.clone());
    let kind = PropKind::Item(ItemKind::Pistol);
    let count = harness.props(None, kind).len();
    let (_, position) = harness
        .prop_near(None, kind, Vec3::new(6.5, 0.0, 4.0))
        .unwrap();
    harness.teleport(a, peer_a, Vec3::new(position.x - 1.5, 0.0, position.z));
    let input = harness.aiming_at(a, peer_a, position);
    harness.press(a, input, Actions::PICK_UP);
    assert_eq!(harness.props(None, kind).len(), count);
    assert_eq!(harness.player::<Inventory>(None, peer_a), Some(inventory));
}

#[test]
fn players_fire_reload_and_take_supplies() {
    let mut harness = Harness::new();
    let (a, peer_a) = harness.join();
    let (b, _) = harness.join();
    harness.run_for(Duration::from_secs(1));
    let mut inventory = Inventory::default();
    inventory.insert(ItemKind::Pistol, slot(0));
    inventory.insert(ItemKind::Rifle, slot(1));
    harness.equip(a, peer_a, inventory);
    let capacity = |item: ItemKind| item.capacity();
    let pistol = capacity(ItemKind::Pistol);

    // A pistol fires once per press: the server and A's prediction spend the same rounds.
    harness.teleport(a, peer_a, Vec3::new(20.0, 0.0, -20.0));
    let ahead = PlayerInput::default().with_aim(Aim::from_direction(Vec3::new(0.0, 0.1, -1.0)));
    for _ in 0..3 {
        harness.press(a, ahead, Actions::USE);
    }
    harness.run_until("everyone to count three shots", |h| {
        let fired = Some((pistol - 3, 0));
        h.rounds(None, peer_a) == fired && h.rounds(Some(a), peer_a) == fired
    });
    // Without rounds to load, reloading does nothing.
    harness.press(a, ahead, Actions::RELOAD);
    assert_eq!(harness.rounds(None, peer_a), Some((pistol - 3, 0)));

    // A full first aid kit is left where it is; a hurt player takes it, and heals.
    let kit = PropKind::Pickup(PickupKind::FirstAid);
    let kits = harness.props(None, kit).len();
    let (_, at) = harness
        .prop_near(None, kit, Vec3::new(-5.5, 0.0, 6.0))
        .unwrap();
    harness.teleport(a, peer_a, Vec3::new(at.x + 1.5, 0.0, at.z));
    let take = harness.aiming_at(a, peer_a, at);
    harness.press(a, take, Actions::PICK_UP);
    assert_eq!(harness.props(None, kit).len(), kits);
    let (entity, _) = harness.server_player(peer_a).unwrap();
    harness
        .server
        .world_mut()
        .entity_mut(entity)
        .insert(Health::new(30.0));
    harness.press(a, take, Actions::PICK_UP);
    harness.run_until("A to be healed, and everyone to see the kit gone", |h| {
        h.client_health(a, peer_a) == Some(80.0)
            && [None, Some(a), Some(b)]
                .into_iter()
                .all(|world| h.props(world, kit).len() == kits - 1)
    });

    // A box of rounds restocks every kind, and the gun is reloaded from them.
    let ammunition = PropKind::Pickup(PickupKind::Ammo);
    let (_, at) = harness
        .prop_near(None, ammunition, Vec3::new(5.5, 0.0, 6.0))
        .unwrap();
    harness.teleport(a, peer_a, Vec3::new(at.x - 1.5, 0.0, at.z));
    let take = harness.aiming_at(a, peer_a, at);
    harness.press(a, take, Actions::PICK_UP);
    harness.run_until("A to carry rounds", |h| {
        h.player::<Inventory>(Some(a), peer_a)
            .is_some_and(|inventory| {
                AmmoKind::ALL
                    .into_iter()
                    .all(|kind| inventory.ammunition().rounds(kind) > 0)
            })
    });
    let (_, carried) = harness.rounds(None, peer_a).unwrap();
    harness.press(a, take, Actions::RELOAD);
    harness.run_until("everyone to see A reload", |h| {
        [Some(a), Some(b)].into_iter().all(|world| {
            h.player::<LastUse>(world, peer_a)
                .and_then(|last| last.0)
                .is_some_and(|last| last.kind == UseKind::Reload)
        })
    });
    harness.run_until("the rounds to go in", |h| {
        let reloaded = Some((pistol, carried - 3));
        h.rounds(None, peer_a) == reloaded && h.rounds(Some(a), peer_a) == reloaded
    });

    // Held down, the rifle fires again and again.
    harness.send(a, ahead.with_slot(slot(1)));
    harness.run_until("A to hold the rifle", |h| {
        h.held_item(None, peer_a) == Some(ItemKind::Rifle)
    });
    let rifle = capacity(ItemKind::Rifle);
    harness.send(a, ahead.with_slot(slot(1)).holding(Actions::USE));
    harness.run_for(Duration::from_millis(500));
    harness.send(a, ahead.with_slot(slot(1)));
    let (loaded, _) = harness.rounds(None, peer_a).unwrap();
    assert!(loaded < rifle - 3, "{loaded} rounds left of {rifle}");
    harness.run_until("A's prediction to agree", |h| {
        h.rounds(Some(a), peer_a) == h.rounds(None, peer_a)
    });

    // Everyone knows how long A's messages take, for the list of players.
    harness.run_until("B to know A's latency", |h| {
        h.player::<Latency>(Some(b), peer_a).is_some()
    });
}

/// What is left in the only item of a kind lying in the world, as seen by the server, or by a client.
fn lying(h: &mut Harness, client: Option<usize>, item: ItemKind) -> Option<u16> {
    let world = h.world_mut(client);
    let mut items = world.query::<(&PropKind, &Loaded)>();
    (items.iter(world))
        .find(|(kind, _)| **kind == PropKind::Item(item))
        .map(|(_, loaded)| loaded.0)
}

#[test]
fn a_flashlight_dropped_on_stays_on_and_a_blow_turns_it_off_or_on() {
    let item = ItemKind::Flashlight;
    let mut harness = Harness::with_map(Map::empty(Vec2::splat(40.0)));
    let (a, ada) = harness.join();
    let (b, bob) = harness.join();
    // Out of the way of the blows.
    harness.teleport(b, bob, Vec3::Z * 9.0);
    let mut inventory = Inventory::default();
    inventory.insert(item, slot(0));
    harness.equip(a, ada, inventory);
    let down = PlayerInput::default().with_aim(Aim::from_direction(Vec3::new(0.0, -1.0, -0.6)));
    harness.press(a, down, Actions::THROW);
    for left in [1, 0, 1] {
        harness.run_until(&format!("everyone to see it left at {left}"), |h| {
            [None, Some(a), Some(b)]
                .into_iter()
                .all(|world| lying(h, world, item) == Some(left))
        });
        // It stays so, until A strikes it where it stopped: a blow sends it far.
        let mut at = Vec3::INFINITY;
        harness.run_until("it to lie still", |h| {
            h.run_for(Duration::from_millis(200));
            let before = core::mem::replace(&mut at, h.props(None, PropKind::Item(item))[0].1);
            at.distance(before) < 1e-3
        });
        assert_eq!(lying(&mut harness, Some(b), item), Some(left));
        harness.teleport(a, ada, at + Vec3::Z * 0.8);
        let input = harness.aiming_at(a, ada, at);
        harness.press(a, input, Actions::STRIKE);
    }
}

#[test]
fn a_gun_struck_on_the_ground_fires_the_way_it_lies() {
    let item = ItemKind::Pistol;
    let at = Vec3::new(3.0, 0.1, 0.0);
    let mut map = Map::empty(Vec2::splat(40.0));
    // Its barrel towards -Z.
    map.props = vec![Placement::new(PropKind::Item(item), at, 0.0)];
    let mut harness = Harness::with_map(map);
    let (a, ada) = harness.join();
    let (b, bob) = harness.join();
    harness.teleport(b, bob, at - Vec3::Z * 2.0);
    harness.teleport(a, ada, at + Vec3::X * 0.9);
    let (_, lies) = harness.props(None, PropKind::Item(item))[0];
    let input = harness.aiming_at(a, ada, lies);
    harness.press(a, input, Actions::STRIKE);
    let capacity = item.capacity();
    harness.run_until("everyone to see it fire, and B hurt", |h| {
        [a, b].into_iter().all(|client| {
            let world = h.world_mut(Some(client));
            let mut items = world.query::<(&PropKind, &LastUse)>();
            let fired = (items.iter(world)).any(|(_, last)| {
                last.is_some_and(|last| last.item == Some(item) && last.kind == UseKind::Use)
            });
            fired
                && lying(h, Some(client), item) == Some(capacity - 1)
                && h.client_health(client, bob) == Some(MAX_HEALTH - item.definition().usage.damage)
        })
    });
    assert_eq!(harness.server_health(ada), Some(MAX_HEALTH));
    // Nobody aimed it: A isn't told of a hit.
    assert!(harness.hit_confirmations(a).is_empty());
}
