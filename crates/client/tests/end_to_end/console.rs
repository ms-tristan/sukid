//! The server's console: who runs the server kills, heals, arms and moves players, changes the sky,
//! and has everyone start over, in a new game.

use bevy::prelude::*;
use sukid_client::connection::LeaveServer;
use sukid_server::{NEW_GAME, console};
use sukid_shared::items::ItemKind;
use sukid_shared::life::Life;
use sukid_shared::map::Map;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::FramePosition;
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
