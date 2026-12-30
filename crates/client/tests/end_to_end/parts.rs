//! The parts players take out of the zombies' bodies: got out by holding the pick-up button, carried as one
//! stack, dropped one at a time, or all of them by who crouches.

use bevy::prelude::*;
use core::time::Duration;
use sukid_server::Population;
use sukid_shared::inventory::{Carried, Inventory};
use sukid_shared::items::{ItemKind, Loaded, Salvage};
use sukid_shared::npc::NpcKind;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Actions, Health, PlayerInput, Position, Stance};

use crate::harness::{Harness, HoldingButtons, slot};

const PART: PropKind = PropKind::Item(ItemKind::Part);

#[test]
fn a_zombies_body_gives_one_part_which_goes_with_the_others() {
    let mut harness = Harness::with_npcs(Population::none().with(NpcKind::Zombie, 1));
    let (a, peer) = harness.join();
    let (b, _) = harness.join();
    let spot = Vec3::new(20.0, 0.0, -20.0);
    harness.teleport(a, peer, spot);
    // The one on show on the square would be taken for the body's.
    let (shown, _) = harness.props(None, PART)[0];
    harness.server.world_mut().despawn(shown);
    let mut inventory = Inventory::default();
    inventory.insert(Carried::new(ItemKind::Part, 4), slot(0));
    harness.equip(a, peer, inventory);

    // About to die, it is struck.
    let (zombie, _) = harness.creatures(None, NpcKind::Zombie)[0];
    harness
        .server
        .world_mut()
        .entity_mut(zombie)
        .insert(Health::new(1.0));
    harness.place(zombie, spot + Vec3::NEG_Z * 1.4);
    harness.run_for(Duration::from_millis(100));
    let (_, at) = harness.creatures(None, NpcKind::Zombie)[0];
    let blow = harness.aiming_at(a, peer, at + Vec3::Y);
    harness.press(a, blow, Actions::STRIKE);
    let left = |h: &mut Harness, world: Option<usize>| {
        let world = h.world_mut(world);
        let mut bodies = world.query::<(&Salvage, &Position)>();
        bodies.iter(world).next().map(|(out, at)| (out.0, at.0))
    };
    harness.run_until("everyone to see that there is a part in its body", |h| {
        [None, Some(a), Some(b)]
            .into_iter()
            .all(|world| left(h, world).is_some_and(|(out, _)| out == 0.0))
    });

    // Held long enough, it comes out: one, and there is no other.
    harness.run_for(Duration::from_secs(2));
    let (_, body) = left(&mut harness, None).unwrap();
    harness.teleport(a, peer, body + Vec3::Z * 1.1);
    let aim = harness.aiming_at(a, peer, body);
    harness.send(a, aim.holding(Actions::PICK_UP));
    harness.run_until("B to see it coming out, before it is", |h| {
        left(h, Some(b)).is_some_and(|(out, _)| out > 0.0) && h.props(None, PART).is_empty()
    });
    harness.run_until("everyone to see the part", |h| {
        [None, Some(a), Some(b)]
            .into_iter()
            .all(|world| h.props(world, PART).len() == 1 && left(h, world).is_none())
    });
    harness.send(a, aim);
    harness.run_for(Duration::from_secs(1));

    // Picked up, it goes with the four A had.
    let count = |h: &mut Harness, world: Option<usize>| {
        h.player::<Inventory>(world, peer)
            .map(|inventory| inventory.count(ItemKind::Part))
    };
    let (_, lies) = harness.props(None, PART)[0];
    harness.teleport(a, peer, lies + Vec3::Z * 1.0);
    let take = harness.aiming_at(a, peer, lies);
    harness.press(a, take, Actions::PICK_UP);
    harness.run_until("A to have five parts", |h| {
        count(h, Some(a)) == Some(5) && h.props(Some(b), PART).is_empty()
    });

    // On its feet, A drops one; crouching, all those left, a pile everyone knows the size of.
    harness.teleport(a, peer, Vec3::new(20.0, 0.0, -10.0));
    let ahead = PlayerInput::default();
    harness.press(a, ahead, Actions::THROW);
    harness.run_until("A to have dropped one", |h| count(h, Some(a)) == Some(4));
    harness.send(a, ahead.holding(Actions::CROUCH));
    harness.run_until("A to crouch", |h| {
        h.stance(None, peer) == Some(Stance::Crouching)
    });
    harness.send(a, ahead.holding(Actions::CROUCH | Actions::THROW));
    harness.run_until("A to have dropped them all", |h| {
        count(h, Some(a)) == Some(0)
    });
    harness.send(a, ahead);
    let piles = |h: &mut Harness| {
        let world = h.world_mut(Some(b));
        let mut props = world.query::<(&PropKind, &Loaded)>();
        let mut piles: Vec<_> = (props.iter(world))
            .filter(|(kind, _)| **kind == PART)
            .map(|(_, loaded)| loaded.0)
            .collect();
        piles.sort_unstable();
        piles
    };
    harness.run_until("B to see one part and a pile of four", |h| {
        piles(h) == [1, 4]
    });
}
