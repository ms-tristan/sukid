//! The zombies' kin: the Porter that throws whoever it runs into, the Leech that drinks batteries and never the last of
//! them, the Crawler that a car running over it takes along.

use bevy::prelude::*;
use core::time::Duration;
use sukid_server::Population;
use sukid_shared::battery::{Charger, LOW, Power};
use sukid_shared::items::{ItemKind, Loaded, Salvage};
use sukid_shared::life::Life;
use sukid_shared::npc::{Activity, NpcKind};
use sukid_shared::pack::MapPack;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Actions, Health, Position};
use sukid_shared::train;

use crate::battery::{charger, set_power};
use crate::handcar::{make, parts, place_of, pumping};
use crate::harness::{Harness, HoldingButtons};
use crate::train::long_line;

/// Has the only creature of a `kind`, about to die, struck by a player before it.
fn finish(h: &mut Harness, (client, peer): (usize, lightyear::prelude::PeerId), kind: NpcKind) {
    let (creature, at) = h.creatures(None, kind)[0];
    let dying = Health::new(1.0);
    h.server.world_mut().entity_mut(creature).insert(dying);
    h.teleport(client, peer, at + Vec3::X * 1.3);
    let (_, at) = h.creatures(None, kind)[0];
    let blow = h.aiming_at(client, peer, at + Vec3::Y);
    h.press(client, blow, Actions::STRIKE);
    h.run_until("it to die", |h| {
        h.creature::<Life>(None, kind)
            .is_none_or(|life| !life.is_alive())
    });
}

#[test]
fn a_porter_throws_who_it_runs_into_and_leaves_three_parts() {
    let mut harness = Harness::with_npcs(Population::none().with(NpcKind::Porter, 1));
    let (a, peer) = harness.join();
    let spot = Vec3::new(20.0, 0.0, -20.0);
    harness.teleport(a, peer, spot);
    let (porter, _) = harness.creatures(None, NpcKind::Porter)[0];
    harness.place(porter, spot + Vec3::X * 7.0);

    // A sees it coming: it braces itself first.
    let does = |h: &mut Harness, activity| {
        h.creature::<Activity>(Some(a), NpcKind::Porter) == Some(activity)
    };
    harness.run_until("A to see it brace itself", |h| does(h, Activity::Brace));
    assert_eq!(harness.server_health(peer), Some(100.0));
    harness.run_until("A to see it rush", |h| does(h, Activity::Rush));
    harness.run_until("A to be hurt", |h| h.server_health(peer) == Some(90.0));
    harness.run_until("A to land further on, where it foresees it", |h| {
        let (_, at) = h.server_player(peer).unwrap();
        let sees: Position = h.player(Some(a), peer).unwrap();
        at.x < spot.x - 1.5 && sees.distance(at) < 0.3
    });

    finish(&mut harness, (a, peer), NpcKind::Porter);
    let body = |h: &mut Harness| {
        let world = h.world_mut(None);
        let mut bodies = world.query_filtered::<&Position, With<Salvage>>();
        bodies.iter(world).next().map(|at| at.0)
    };
    harness.run_until("its body to have parts in it", |h| body(h).is_some());
    harness.run_for(Duration::from_secs(2));
    let lies = body(&mut harness).unwrap();
    harness.teleport(a, peer, lies + Vec3::Z * 1.1);
    let aim = harness.aiming_at(a, peer, lies);
    harness.send(a, aim.holding(Actions::PICK_UP));
    harness.run_until("A to see the three of them come out", |h| {
        let world = h.world_mut(Some(a));
        let mut props = world.query::<(&PropKind, &Loaded)>();
        let part = PropKind::Item(ItemKind::Part);
        (props.iter(world)).any(|(kind, count)| *kind == part && count.0 == 3)
    });
}

#[test]
fn a_leech_drinks_a_robot_then_its_train_never_to_the_last_and_gives_it_back() {
    let npcs = Population::none().with(NpcKind::Leech, 1);
    let mut harness = Harness::with(None, npcs, MapPack::of(long_line()));
    let (a, peer) = harness.join();
    let world = harness.server.world_mut();
    let mut cars = world.query::<&train::CarPlace>();
    let place = *cars.iter(world).next().expect("a train");
    let power = |h: &mut Harness, world| h.player::<Power>(world, peer).unwrap().0;

    // On the track, clear of the train.
    let spot = Vec3::new(place.position.x + 40.0, 0.0, 0.0);
    harness.teleport(a, peer, spot);
    set_power(&mut harness, peer, LOW + 0.2);
    let (leech, _) = harness.creatures(None, NpcKind::Leech)[0];
    harness.place(leech, spot + Vec3::X * 3.0);
    harness.run_until("A to see it drink", |h| {
        h.creature::<Activity>(Some(a), NpcKind::Leech) == Some(Activity::Drain)
    });
    harness.run_until("A to see what is left", |h| power(h, Some(a)) < LOW + 0.01);
    harness.run_for(Duration::from_secs(1));
    let left = power(&mut harness, None);
    assert!((LOW - 0.02..=LOW).contains(&left), "{left}");
    assert_eq!(harness.server_health(peer), Some(100.0), "it hurts nobody");

    // In the car, it goes for the charger, and has enough of it at the same.
    let (at, _) = charger(&mut harness, None, place).unwrap();
    let world = harness.server.world_mut();
    let mut full = world.get_mut::<Charger>(at).unwrap();
    full.batteries = [Some(LOW + 0.03), None];
    let beside = train::seat(place.kind, PropKind::Charger).unwrap();
    let feet = Vec3::new(beside.x, place.kind.layout().floor(), 0.0);
    let aboard = Position(place.to_world(feet));
    harness.server.world_mut().entity_mut(leech).insert(aboard);
    harness.run_until("it to drink from the train", |h| {
        h.creature::<Activity>(None, NpcKind::Leech) == Some(Activity::Drain)
    });
    harness.run_until("it to have enough", |h| {
        h.creature::<Activity>(None, NpcKind::Leech) != Some(Activity::Drain)
    });
    let (_, left) = charger(&mut harness, None, place).unwrap();
    assert!((LOW - 0.01..LOW + 0.01).contains(&left), "{left}");

    // Killed, it gives back what it took.
    harness.place(leech, spot + Vec3::X * 2.0);
    finish(&mut harness, (a, peer), NpcKind::Leech);
    harness.run_until("A to see its battery filled again", |h| {
        power(h, Some(a)) > LOW + 0.18
    });
}

#[test]
fn a_crawler_run_over_holds_on_to_a_handcar_and_climbs_onto_it() {
    let (map, at) = parts();
    let npcs = Population::none().with(NpcKind::Crawler, 1);
    let mut harness = Harness::with(None, npcs, MapPack::of(map));
    let (a, peer) = harness.join();
    let car = make(&mut harness, at);
    pumping(&mut harness, (a, peer), car, 1.0);
    let place = |h: &mut Harness| place_of(h, None, car);
    harness.run_until("the handcar to go", |h| place(h).speed.abs() > 1.5);

    let (crawler, _) = harness.creatures(None, NpcKind::Crawler)[0];
    let ahead = place(&mut harness).to_world(Vec3::X * 4.0);
    harness.place(crawler, ahead);
    harness.run_until("A to see it hold on", |h| {
        h.creature::<Activity>(Some(a), NpcKind::Crawler) == Some(Activity::Cling)
    });
    let caught = place(&mut harness).position;
    harness.run_until("it to be on the deck, with the car", |h| {
        let (place, at) = (place(h), h.creatures(None, NpcKind::Crawler)[0].1);
        let local = place.to_local(at);
        local.x.abs() < place.kind.length() / 2.0 && local.y > place.kind.layout().floor() - 0.05
    });
    let went = place(&mut harness).position.distance(caught);
    assert!(went > 1.0, "{went} m with it");
    harness.run_until("A to be caught by the ankles", |h| {
        h.client_health(a, peer)
            .is_some_and(|health| health < 100.0)
    });
    let life: Life = harness.creature(None, NpcKind::Crawler).unwrap();
    assert!(life.is_alive(), "a car running over it does nothing to it");
}
