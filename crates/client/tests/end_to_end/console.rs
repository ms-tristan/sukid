//! The server's console: who runs the server kills, heals, arms and moves players, lets them fly, changes the sky,
//! and has everyone start over, in a new game.

use bevy::prelude::*;
use core::time::Duration;
use sukid_client::connection::LeaveServer;
use sukid_server::{NEW_GAME, console};
use sukid_shared::battery::Power;
use sukid_shared::items::ItemKind;
use sukid_shared::life::Life;
use sukid_shared::map::Map;
use sukid_shared::player;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Actions, FramePosition, Health, PlayerInput};
use sukid_shared::sky::Weather;

use crate::harness::{Harness, folder};

fn order(harness: &mut Harness, line: &str) -> String {
    console::run(harness.server.world_mut(), line)
}

#[test]
fn the_console_rules_over_players() {
    let mut harness = Harness::new();
    let (a, peer) = harness.join_as("Ada");
    let (b, _) = harness.join_as("Bob Marley");
    let list = order(&mut harness, "players");
    assert!(
        list.contains("Ada") && list.contains("Bob Marley"),
        "{list}"
    );
    assert!(order(&mut harness, "info Carl").contains("Carl"));

    // Armed, and shown so.
    order(&mut harness, "give ada bat");
    harness.run_until("A to hold the bat", |h| {
        h.held_item(Some(a), peer) == Some(ItemKind::Bat)
    });
    let info = order(&mut harness, "info ada");
    assert!(info.contains("Bat"), "{info}");
    order(&mut harness, "give ada crate 2");
    let crates = harness.props(None, PropKind::Crate).len();
    harness.run_until("A to see the crates", |h| {
        h.props(Some(a), PropKind::Crate).len() == crates && crates >= 2
    });

    // Moved to the other, whose name has a space.
    let (_, other) = {
        let peer = harness.peer_id(b).unwrap();
        harness.server_player(peer).unwrap()
    };
    order(&mut harness, "tp ada \"bob marley\"");
    harness.run_until("A to be by B", |h| {
        h.player::<FramePosition>(Some(a), peer)
            .is_some_and(|at| at.feet.distance(other) < 1.5)
    });

    // Down first, as someone else stands; then for good.
    let life = |h: &mut Harness| h.player::<Life>(Some(a), peer);
    order(&mut harness, "kill ada");
    harness.run_until("A to go down", |h| {
        life(h).is_some_and(|life| life.down().is_some())
    });
    order(&mut harness, "kill ada");
    harness.run_until("A to die", |h| {
        life(h).is_some_and(|life| life.death().is_some())
    });

    let told = harness.skies(a).len();
    order(&mut harness, "set weather fog");
    harness.run_until("A to be told of the fog", |h| {
        let skies = h.skies(a);
        skies.len() > told && skies.last().unwrap().weather == Weather::Fog
    });
}

#[test]
fn who_flies_goes_through_walls_and_nothing_hurts_it() {
    let mut harness = Harness::new();
    let (a, ada) = harness.join_as("Ada");
    let feet = |h: &mut Harness, client| h.player::<FramePosition>(client, ada).unwrap().feet;
    // Before a wall of the city, which stops who walks.
    let (from, way) = {
        let arena = harness.arena();
        let eye = |step: usize| Vec3::new(step as f32 - 30.0, 1.0, 0.5);
        let ways = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z];
        let walls = (0..60).flat_map(|step| ways.map(|way| (eye(step), way)));
        let mut near = walls.filter_map(|(eye, way)| {
            let wall = arena.raycast(eye, way, 60.0).filter(|wall| *wall > 2.0)?;
            let feet = (eye + way * (wall - 1.5)).with_y(0.0);
            let beyond = feet + way * 3.0;
            let is_open = arena.has_room(feet, player::HEIGHT);
            (is_open && !arena.has_room(beyond, player::HEIGHT)).then_some((feet, way))
        });
        near.next().expect("a wall")
    };
    harness.teleport(a, ada, from);
    let aim = harness.aiming_at(a, ada, from + way * 20.0 + Vec3::Y);
    let ahead = PlayerInput::new(way.xz(), Actions::NONE).with_aim(aim.aim());
    harness.send(a, ahead);
    harness.run_for(Duration::from_secs(2));
    assert!(feet(&mut harness, None).distance(from) < 2.0);

    let answer = order(&mut harness, "godmode ada");
    assert!(answer.contains("flies"), "{answer}");
    harness.run_until("A to be through the wall, as it sees itself", |h| {
        [None, Some(a)]
            .into_iter()
            .all(|world| (feet(h, world) - from).dot(way) > 4.0)
    });
    // Up, and it stays there.
    harness.send(a, PlayerInput::new(Vec2::ZERO, Actions::JUMP));
    harness.run_until("A to be high up", |h| feet(h, None).y > 15.0);
    harness.send(a, PlayerInput::default());
    harness.run_for(Duration::from_millis(300));
    let high = feet(&mut harness, None).y;
    harness.run_for(Duration::from_millis(500));
    assert_eq!(feet(&mut harness, None).y, high);
    // What would kill anyone: the ground from there, a battery gone flat.
    let (entity, _) = harness.server_player(ada).unwrap();
    let world = harness.server.world_mut();
    world.entity_mut(entity).insert(Power(0.0));
    world.get_mut::<Health>(entity).unwrap().damage(70.0);
    harness.run_for(Duration::from_millis(300));
    let health = harness.player::<Health>(None, ada).unwrap();
    assert_eq!(health, Health::full());

    // Back to itself, it falls, and the console still kills who flies.
    order(&mut harness, "godmod ada");
    harness.run_until("A to fall", |h| feet(h, Some(a)).y < high - 3.0);
    order(&mut harness, "godmode ada");
    harness.run_for(Duration::from_millis(100));
    order(&mut harness, "kill ada");
    harness.run_until("A to die", |h| {
        h.player::<Life>(Some(a), ada)
            .is_some_and(|life| life.death().is_some())
    });
    assert!(order(&mut harness, "godmode ada").contains("dead"));
}

#[test]
fn a_reset_starts_a_new_game_for_everyone() {
    let folder = folder("reset");
    let mut harness = Harness::with_save(Map::town_square(), &folder);
    let (a, _) = harness.join_as("Ada");
    let (b, other) = harness.join_as("Bob");
    order(&mut harness, "give ada bat");
    harness.clients[b].world_mut().trigger(LeaveServer);
    harness.run_until("B to leave", |h| h.server_player(other).is_none());
    let players = order(&mut harness, "players");
    assert!(players.contains("Away: Bob"), "{players}");

    order(&mut harness, "reset");
    harness.run_until("the server to stop", |h| h.server.should_exit().is_some());
    let exit = harness.server.should_exit();
    assert_eq!(exit, Some(AppExit::from_code(NEW_GAME)));
    harness.restart(Map::town_square(), &folder);
    harness.run_until("A to be in the new game", |h| {
        let peer = h.peer_id(a);
        peer.is_some_and(|peer| h.client_player(a, peer).is_some())
    });
    let peer = harness.peer_id(a).unwrap();
    assert_eq!(harness.held_item(None, peer), None);
    let players = order(&mut harness, "players");
    assert!(!players.contains("Bob"), "{players}");
    std::fs::remove_dir_all(&folder).unwrap();
}
