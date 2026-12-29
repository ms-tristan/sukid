//! The mission: an engine lies at one of the town's places, never in its station; dragged midway, it
//! draws a pack of zombies, once, which everyone sees come from afar; no other is there when
//! it sinks. And a player brings it down the station's stairs, onto the platform.

use avian3d::prelude::{LinearVelocity, Position as BodyPosition};
use bevy::prelude::*;
use core::time::Duration;
use std::path::Path;
use sukid_server::Population;
use sukid_shared::aim::Aim;
use sukid_shared::city::tunnel::PLATFORM_HEIGHT;
use sukid_shared::map::Placement;
use sukid_shared::npc::NpcKind;
use sukid_shared::pack::MapPack;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Actions, PlayerInput};

use crate::harness::Harness;

fn kedrovy() -> MapPack {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../shared/maps/kedrovy.sukmap");
    MapPack::load(&path).expect("the town opens")
}

/// The only engine a world knows.
fn engine(harness: &mut Harness, client: Option<usize>) -> Option<(Entity, Vec3)> {
    match harness.props(client, PropKind::Engine)[..] {
        [engine] => Some(engine),
        [] => None,
        ref several => panic!("one engine, not {several:?}"),
    }
}

fn put(harness: &mut Harness, prop: Entity, at: Vec3) {
    let world = harness.server.world_mut();
    let body = (BodyPosition(at), LinearVelocity::ZERO);
    world.entity_mut(prop).insert(body);
}

#[test]
fn an_engine_waits_in_the_town_and_draws_a_pack_midway() {
    let pack = kedrovy();
    let places: Vec<Vec3> = (pack.map.props.iter())
        .filter(|prop| prop.kind == PropKind::Engine)
        .map(|prop| prop.pose.position)
        .collect();
    assert_eq!(places.len(), 3);
    let one = Population::none().with(NpcKind::Zombie, 1);
    let mut harness = Harness::with(None, one, pack);
    let (a, _) = harness.join();
    harness.run_until("A to see the engine and the town's zombie", |h| {
        engine(h, Some(a)).is_some() && h.creatures(Some(a), NpcKind::Zombie).len() == 1
    });
    let nearest = |at: Vec3| {
        places
            .iter()
            .map(|p| p.distance(at))
            .fold(f32::MAX, f32::min)
    };
    let (prop, at) = engine(&mut harness, None).unwrap();
    assert!(nearest(at) < 0.5, "{at} is none of the map's places");

    // Dragged a little, nothing comes; midway, in the middle of the town, a pack does.
    put(&mut harness, prop, at + Vec3::Y * 0.5);
    harness.run_for(Duration::from_millis(500));
    assert_eq!(harness.creatures(None, NpcKind::Zombie).len(), 1);
    let middle = Vec3::new(11.5, 4.6, -1.15);
    assert!(middle.distance(at) > 25.0);
    put(&mut harness, prop, middle);
    harness.run_until("the pack to come, as A sees it", |h| {
        h.creatures(Some(a), NpcKind::Zombie).len() == 7
    });
    let arena_is_underground = |h: &Harness, at| h.arena().is_underground(at);
    let far = (harness.creatures(None, NpcKind::Zombie).into_iter())
        .filter(|&(_, zombie)| (25.0..60.0).contains(&zombie.distance(middle)))
        .filter(|&(_, zombie)| !arena_is_underground(&harness, zombie))
        .count();
    assert!(far >= 6, "{far} from around, out of sight");
    // Once.
    put(&mut harness, prop, at + Vec3::Y * 0.5);
    harness.run_for(Duration::from_millis(300));
    put(&mut harness, prop, middle);
    harness.run_for(Duration::from_millis(700));
    assert_eq!(harness.creatures(None, NpcKind::Zombie).len(), 7);

    // Sunk in the river, it is lost: there was only one.
    let river = (0..200)
        .map(|z| Vec3::new(0.0, 0.0, 40.0 + z as f32 * 0.2))
        .find(|&at| harness.arena().drowns(at))
        .expect("a river to the south");
    put(&mut harness, prop, river);
    harness.run_for(Duration::from_millis(1500));
    let engines = harness.props(None, PropKind::Engine);
    assert!(
        engines.iter().all(|(other, _)| *other == prop),
        "{engines:?}"
    );
}

#[test]
fn a_player_drags_the_engine_down_the_stairs_to_the_platform() {
    // At the top of the station's stairs, across them: the worst way to go over their edge.
    let top = Vec3::new(-25.0, 4.5, 13.0);
    let mut pack = kedrovy();
    pack.map.props.retain(|prop| prop.kind != PropKind::Engine);
    (pack.map.props).push(Placement::new(PropKind::Engine, top, 1.57));
    let mut harness = Harness::with_pack(pack);
    let (a, peer) = harness.join();
    harness.run_until("A to see the engine", |h| engine(h, Some(a)).is_some());
    let (prop, _) = engine(&mut harness, None).unwrap();
    harness.teleport(a, peer, top.with_y(4.03) + Vec3::Z * 2.2);
    let input = harness.aiming_at(a, peer, top + Vec3::Y * 0.2);
    harness.send(a, input);
    harness.run_for(Duration::from_millis(100));
    let aim = input.aim();
    harness.send(a, PlayerInput::new(Vec2::ZERO, Actions::USE).with_aim(aim));
    harness.run_until("A to hold the engine", |h| h.holder(prop) == Some(peer));
    // Down the stairs, towing it behind, waiting for it.
    harness.run_until_within(Duration::from_secs(40), "the engine to come down", |h| {
        let engine = h.server_prop(prop);
        let (_, feet) = h.server_player(peer).unwrap();
        assert_eq!(h.holder(prop), Some(peer), "it slipped at {engine}");
        let slow = feet.distance(engine) > 2.6;
        let walk = Vec2::new(top.x - feet.x, 1.0) * if slow { 0.1 } else { 0.4 };
        let towing = Aim::from_direction(Vec3::new(0.0, -1.1, -1.5));
        h.send(a, PlayerInput::new(walk, Actions::USE).with_aim(towing));
        engine.y < -4.0 + PLATFORM_HEIGHT + 0.6
    });
}

/// Out of the boiler house, there is only the operator's booth, from one door to the other: what is
/// worth going in for has to go through it.
#[test]
fn a_player_hauls_the_samovar_out_of_the_boiler_house() {
    // By the booth's door, in the hall.
    let hall = Vec3::new(44.2, 4.8, -43.5);
    let booth = Vec3::new(44.4, 4.25, -40.9);
    let street = -36.0;
    let mut pack = kedrovy();
    pack.map.props = vec![Placement::new(PropKind::Samovar, hall, 0.0)];
    let mut harness = Harness::with_pack(pack);
    let (a, peer) = harness.join();
    harness.run_until("A to see the samovar", |h| {
        !h.props(Some(a), PropKind::Samovar).is_empty()
    });
    let (samovar, _) = harness.props(None, PropKind::Samovar)[0];
    harness.teleport(a, peer, booth);
    for door in [Vec3::new(44.3, 5.0, -41.97), Vec3::new(44.8, 5.2, -37.6)] {
        let input = harness.aiming_at(a, peer, door);
        harness.press(a, input, Actions::PICK_UP);
        harness.run_for(Duration::from_millis(900));
        let input = harness.aiming_at(a, peer, Vec3::new(44.8, 5.2, -37.6));
        // Nearer the way out, for the second.
        harness.send(
            a,
            PlayerInput::new(Vec2::Y * 0.4, Actions::NONE).with_aim(input.aim()),
        );
        harness.run_for(Duration::from_millis(500));
        harness.send(a, PlayerInput::default());
    }
    harness.run_for(Duration::from_millis(500));
    harness.teleport(a, peer, booth);
    let at = harness.server_prop(samovar);
    let aim = harness.aiming_at(a, peer, at).aim();
    let hold = |walk: Vec2| PlayerInput::new(walk, Actions::USE).with_aim(aim);
    harness.send(a, PlayerInput::default().with_aim(aim));
    harness.run_for(Duration::from_millis(100));
    harness.send(a, hold(Vec2::ZERO));
    harness.run_until("A to hold the samovar", |h| h.holder(samovar) == Some(peer));
    harness.run_until_within(Duration::from_secs(40), "the samovar to come out", |h| {
        let samovar_at = h.server_prop(samovar);
        let (_, feet) = h.server_player(peer).unwrap();
        assert_eq!(h.holder(samovar), Some(peer), "it slipped at {samovar_at}");
        // To the middle of the way out, then through it, waiting for what is behind.
        let slow = feet.distance(samovar_at) > 2.4;
        // Straight through the first door, not across its frame.
        let middle = if samovar_at.z < -41.2 { 44.4 } else { 44.85 };
        let walk = Vec2::new(middle - feet.x, 1.0) * if slow { 0.1 } else { 0.4 };
        let towing = Aim::from_direction(Vec3::new(0.0, -1.1, -1.5));
        h.send(a, PlayerInput::new(walk, Actions::USE).with_aim(towing));
        samovar_at.z > street
    });
}
