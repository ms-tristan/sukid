//! Creatures: the server spawns them and decides what they do; clients see them, and players pet,
//! hurt and kill them.

use bevy::prelude::*;
use core::time::Duration;
use sukid_server::Population;
use sukid_shared::inventory::Inventory;
use sukid_shared::items::{BREATH, ItemKind};
use sukid_shared::life::Life;
use sukid_shared::npc::{Activity, NpcKind, Pats};
use sukid_shared::player::{self, MAX_HEALTH};
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Actions, Health, Position, Traversal};
use sukid_shared::ragdoll::Skeleton;

use crate::harness::{Harness, slot};

#[test]
fn creatures_are_petted_strike_die_and_leave_bodies() {
    let npcs = NpcKind::ALL
        .into_iter()
        .fold(Population::none(), |population, kind| {
            population.with(kind, 1)
        });
    let mut harness = Harness::with_npcs(npcs);
    let (a, peer_a) = harness.join();
    let (b, peer_b) = harness.join();

    // The server spawns them, and everyone sees them, doing something.
    harness.run_until("everyone to see the creatures", |h| {
        NpcKind::ALL.into_iter().all(|kind| {
            [None, Some(a), Some(b)].into_iter().all(|world| {
                h.creatures(world, kind).len() == 1 && h.creature::<Activity>(world, kind).is_some()
            })
        })
    });

    // A, with empty hands, clicks a cat: one pat, which everyone sees.
    let spot = Vec3::new(20.0, 0.0, -20.0);
    harness.teleport(a, peer_a, spot);
    harness.run_for(Duration::from_millis(300));
    let (cat, _) = harness.creatures(None, NpcKind::Cat)[0];
    let cat_at = harness.place(cat, spot + Vec3::NEG_Z * 1.5);
    harness.run_for(Duration::from_millis(200));
    let input = harness.aiming_at(a, peer_a, cat_at + Vec3::Y * 0.2);
    harness.press(a, input, Actions::USE);
    harness.run_until("everyone to see A pet the cat", |h| {
        [None, Some(a), Some(b)]
            .into_iter()
            .all(|world| h.creature::<Pats>(world, NpcKind::Cat) == Some(Pats(1)))
    });

    // A zombie reaches B, who still gets up: it leaves it alone.
    let (zombie, _) = harness.creatures(None, NpcKind::Zombie)[0];
    let (entity_b, at_b) = harness.server_player(peer_b).unwrap();
    harness.place(zombie, at_b + Vec3::X * 0.8);
    for _ in 0..25 {
        let mut waking = harness.server.world_mut().entity_mut(entity_b);
        waking.insert(Traversal::Waking(0));
        harness.run_for(Duration::from_millis(100));
    }
    // Nor as B stands, while the world is still dark for it.
    harness.run_until("B to be up", |h| {
        h.player::<Traversal>(None, peer_b) == Some(Traversal::Free)
    });
    harness.place(zombie, at_b + Vec3::X * 0.8);
    harness.run_for(Duration::from_millis(1100));
    assert_eq!(harness.server_health(peer_b), Some(MAX_HEALTH));

    // Then it strikes, and B sees itself hurt.
    harness.place(zombie, at_b + Vec3::X * 0.8);
    harness.run_until("B to be struck, and to see it", |h| {
        h.server_health(peer_b)
            .is_some_and(|health| health < MAX_HEALTH)
            && h.client_health(b, peer_b)
                .is_some_and(|health| health < MAX_HEALTH)
    });

    // A shoots the zombie: everyone sees it hurt (and bleed).
    let (entity, _) = harness.server_player(peer_a).unwrap();
    let mut inventory = Inventory::default();
    inventory.insert(ItemKind::Pistol, slot(0));
    harness
        .server
        .world_mut()
        .entity_mut(entity)
        .insert(inventory);
    harness.run_until("A to hold the pistol", |h| {
        h.held_item(Some(a), peer_a) == Some(ItemKind::Pistol)
    });
    let zombie_at = harness.place(zombie, spot + Vec3::new(-6.0, 0.0, 3.0));
    harness.run_for(Duration::from_millis(150));
    let aim = harness.aiming_at(a, peer_a, zombie_at + Vec3::Y * 1.0);
    harness.press(a, aim, Actions::USE);
    let wounded = NpcKind::Zombie.definition().health - ItemKind::Pistol.definition().usage.damage;
    harness.run_until("everyone to see the zombie hurt", |h| {
        [None, Some(a), Some(b)].into_iter().all(|world| {
            h.creature::<Health>(world, NpcKind::Zombie)
                .is_some_and(|health| health.current() == wounded)
        })
    });

    // A shoots it in the head: one shot puts it down, for everyone.
    harness.run_for(Duration::from_millis(500));
    let zombie_at = harness.place(zombie, spot + Vec3::new(-6.0, 0.0, 3.0));
    harness.run_for(Duration::from_millis(150));
    let aim = harness.aiming_at(a, peer_a, zombie_at + Vec3::Y * (player::HEIGHT - 0.1));
    harness.press(a, aim, Actions::USE);
    harness.run_until("everyone to see the zombie die of one shot", |h| {
        [None, Some(a), Some(b)].into_iter().all(|world| {
            h.creature::<Life>(world, NpcKind::Zombie)
                .is_none_or(|life| !life.is_alive())
        })
    });

    // A shoots a pigeon: it dies, leaves its body for everyone to see, and goes.
    let (pigeon, _) = harness.creatures(None, NpcKind::Pigeon)[0];
    // Far enough from A and the cat not to fly off.
    harness.place(pigeon, spot + Vec3::X * 6.0);
    harness.run_for(Duration::from_millis(500));
    // It strolls: a shot may land where it was.
    harness.run_until("the pigeon to die", |h| {
        if let Some(at) = h.server.world().get::<Position>(pigeon).map(|at| at.0) {
            let aim = h.aiming_at(a, peer_a, at + Vec3::Y * 0.12);
            h.press(a, aim, Actions::USE);
        }
        h.creature::<Life>(None, NpcKind::Pigeon)
            .is_none_or(|life| !life.is_alive())
    });
    let parts = Skeleton::Pigeon.parts().len();
    assert_eq!(harness.creature_remains(None, NpcKind::Pigeon), parts);
    harness.run_until("everyone to see the pigeon's body", |h| {
        [Some(a), Some(b)]
            .into_iter()
            .all(|world| h.creature_remains(world, NpcKind::Pigeon) == parts)
    });
    harness.run_until("the pigeon to be gone, its body staying", |h| {
        [None, Some(a), Some(b)]
            .into_iter()
            .all(|world| h.creatures(world, NpcKind::Pigeon).is_empty())
    });
    assert_eq!(harness.creature_remains(Some(b), NpcKind::Pigeon), parts);
    assert!(harness.server.world().get_entity(pigeon).is_err());
}

#[test]
fn the_listener_leaves_its_throat_whose_scream_drives_zombies_away() {
    let npcs = [NpcKind::Listener, NpcKind::Zombie]
        .into_iter()
        .fold(Population::none(), |all, kind| all.with(kind, 1));
    let mut harness = Harness::with_npcs(npcs);
    let (a, peer) = harness.join();
    let spot = Vec3::new(20.0, 0.0, -20.0);
    harness.teleport(a, peer, spot);

    // The Listener, about to die, is struck.
    let (listener, _) = harness.creatures(None, NpcKind::Listener)[0];
    let mut dying = harness.server.world_mut().entity_mut(listener);
    dying.insert(Health::new(1.0));
    harness.place(listener, spot + Vec3::NEG_Z * 1.4);
    harness.run_for(Duration::from_millis(200));
    let (_, at) = harness.creatures(None, NpcKind::Listener)[0];
    let blow = harness.aiming_at(a, peer, at + Vec3::Y);
    harness.press(a, blow, Actions::STRIKE);
    let throat = PropKind::Item(ItemKind::Throat);
    harness.run_until("A to see its throat", |h| {
        // The square has one of its own.
        h.prop_near(Some(a), throat, at)
            .is_some_and(|(_, lies)| lies.distance(at) < 4.0)
    });

    // Taken, with all its breath.
    harness.run_for(Duration::from_millis(800));
    let (_, lying) = harness.prop_near(None, throat, at).unwrap();
    harness.teleport(a, peer, lying + Vec3::Z * 1.2);
    let take = harness.aiming_at(a, peer, lying);
    harness.press(a, take, Actions::PICK_UP);

    let breath = |h: &mut Harness, client: Option<usize>| {
        let inventory: Inventory = h.player(client, peer)?;
        Some(inventory.carried(slot(0))?.loaded)
    };
    harness.run_until("A to hold it", |h| breath(h, Some(a)) == Some(BREATH));

    // A zombie comes for A, who makes it scream: the zombie runs away, and A stays unhurt.
    let (_, feet) = harness.server_player(peer).unwrap();
    let (zombie, _) = harness.creatures(None, NpcKind::Zombie)[0];
    harness.place(zombie, feet + Vec3::X * 4.0);
    let away = |h: &mut Harness| h.creatures(None, NpcKind::Zombie)[0].1.distance(feet);
    harness.run_until("the zombie to come", |h| away(h) < 3.0);
    let health = harness.server_health(peer);
    harness.press(a, take, Actions::USE);
    harness.run_until("the zombie to run away", |h| away(h) > 10.0);
    assert_eq!(harness.server_health(peer), health);

    // Out of breath, it doesn't scream again, and catches it slowly, as A foresees.
    let spent = breath(&mut harness, None).unwrap();
    assert!((1..BREATH).contains(&spent), "{spent}");
    harness.press(a, take, Actions::USE);
    harness.run_until("both to count its breath coming back", |h| {
        let [server, client] = [None, Some(a)].map(|world| breath(h, world).unwrap());
        server > spent && client > spent && server.abs_diff(client) <= 1
    });
}
