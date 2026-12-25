//! The server's console: who runs the server kills, heals, arms and moves players, changes the sky,
//! and has one start over, in its introduction, where who has a save doesn't wake.

use bevy::prelude::*;
use core::time::Duration;
use sukid_server::console;
use sukid_shared::items::ItemKind;
use sukid_shared::life::Life;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{FramePosition, Traversal};
use sukid_shared::sky::Weather;

use crate::harness::Harness;
use crate::introduction::{line, site};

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
    assert!(order(&mut harness, "reset ada").contains("wait"));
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
fn a_player_reset_starts_over_in_the_introduction() {
    let folder = std::env::temp_dir().join(format!("sukid-reset-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    // It played before: it wakes in a train of its own, with what it had.
    let save = "V1((slots: [Some((item: Bat, loaded: 0))]))";
    std::fs::write(folder.join("player-ada.ron"), save).unwrap();
    let mut harness = Harness::with_saves(line(), folder.clone());
    let (a, peer) = harness.join_as("ada");
    harness.run_until("A to wake in its car", |h| {
        h.player::<FramePosition>(Some(a), peer)
            .is_some_and(|at| at.car.is_some())
    });
    assert_eq!(harness.held_item(None, peer), Some(ItemKind::Bat));

    let answer = order(&mut harness, "reset ada");
    assert!(answer.contains("ada will start over"), "{answer}");
    let introduction = site(&harness);
    harness.run_until("A to sleep on its cradle, with nothing", |h| {
        h.player::<FramePosition>(Some(a), peer)
            .is_some_and(|at| at.car.is_none() && introduction.contains(at.feet))
            && h.held_item(Some(a), peer).is_none()
    });
    harness.run_until("A to get up", |h| {
        h.player::<Traversal>(None, peer) == Some(Traversal::default())
    });
    harness.run_for(Duration::from_millis(200));
    assert!(!folder.join("player-ada.ron").exists());
    assert!(folder.join("player-ada.ron.reset").exists());

    // The same for who isn't there: everyone, with the names typed as they are.
    std::fs::write(folder.join("player-%42ob.ron"), save).unwrap();
    assert!(order(&mut harness, "players").contains("Bob"));
    let answer = order(&mut harness, "reset bob");
    assert!(answer.contains("Bob will start over"), "{answer}");
    assert!(order(&mut harness, "reset bob").contains("neither"));
    let _ = std::fs::remove_dir_all(&folder);
}
