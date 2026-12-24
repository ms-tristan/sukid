//! The horde: a train standing for long draws a wave of zombies, which players are warned of, and
//! which comes down the tunnel and up onto the platform to them.

use bevy::prelude::*;
use core::time::Duration;
use std::path::Path;
use sukid_server::{HordeClock, Population};
use sukid_shared::city::tunnel::PLATFORM_HEIGHT;
use sukid_shared::horde::Horde;
use sukid_shared::npc::NpcKind;
use sukid_shared::pack::MapPack;
use sukid_shared::protocol::Health;
use sukid_shared::train::rail;

use crate::harness::Harness;

/// What a client is told of the horde.
fn told(harness: &mut Harness, client: usize) -> Option<Horde> {
    let world = harness.clients[client].world_mut();
    let mut query = world.query::<&Horde>();
    query.iter(world).next().copied()
}

#[test]
fn a_train_that_stays_draws_a_wave_up_onto_its_platform() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../shared/maps/outpost.ron");
    let pack = MapPack::load(&path).expect("the outpost opens");
    let one = Population::none().with(NpcKind::Zombie, 1);
    let mut harness = Harness::with(None, one, pack);
    let (a, peer) = harness.join();
    harness.run_until("A to be told of a quiet horde", |h| {
        told(h, a) == Some(Horde::default())
    });
    let below = |h: &mut Harness| -> Vec<Vec3> {
        let zombies = h.creatures(Some(a), NpcKind::Zombie);
        let zombies = zombies.into_iter().map(|(_, at)| at);
        zombies.filter(|&at| h.arena().is_underground(at)).collect()
    };
    assert_eq!(below(&mut harness), []);

    // On the platform, five minutes later but for a few seconds.
    let arena = harness.arena();
    let stop = rail::point(arena.rails(), arena.stops()[0]);
    let platform = stop + Vec3::new(0.0, PLATFORM_HEIGHT, -2.5);
    harness.teleport(a, peer, platform);
    let late = |h: &mut Harness, seconds: f32| {
        h.server.world_mut().resource_mut::<HordeClock>().stood = seconds;
    };
    late(&mut harness, 290.0);
    harness.run_until("A to be warned", |h| {
        told(h, a).is_some_and(|horde| horde.coming && horde.dread > 5)
    });
    assert_eq!(below(&mut harness), []);
    late(&mut harness, 299.5);
    harness.run_until("A to see the wave", |h| below(h).len() == 2);
    let far = below(&mut harness);
    assert!(
        far.iter().all(|at| at.distance(platform) > 30.0),
        "{far:?} near {platform}"
    );
    harness.run_until_within(Duration::from_secs(60), "the wave to strike A", |h| {
        let (player, _) = h.server_player(peer).unwrap();
        let health = h.server.world().get::<Health>(player);
        health.unwrap().current() < Health::full().current()
    });
    assert!(!told(&mut harness, a).unwrap().coming);
}
