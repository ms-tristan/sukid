//! Hurting and killing: shots, falls, the blasts of barrels and the currents of rivers, which only
//! the server decides, the bodies the dead leave, and their coming back.

use bevy::prelude::*;
use core::time::Duration;
use lightyear::prelude::LocalTimeline;
use sukid_shared::city::DROP_TOWER_TOP;
use sukid_shared::config::TICK_RATE_HZ;
use sukid_shared::hits::Outcome;
use sukid_shared::inventory::Inventory;
use sukid_shared::items::{ItemKind, LastUse, UseKind, blow};
use sukid_shared::life::{DeathCause, Down, Life, RESPAWN_DELAY};
use sukid_shared::player::{self, MAX_HEALTH};
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Actions, PlayerInput, Position};
use sukid_shared::ragdoll::{Corpse, Remains, Skeleton};

use crate::harness::{Harness, slot};

#[test]
fn players_are_hurt_die_and_come_back() {
    let mut harness = Harness::new();
    let (a, peer_a) = harness.join();
    let (b, peer_b) = harness.join();
    harness.run_for(Duration::from_secs(1));

    // A has a pistol, and shoots B in the chest: B loses health, and both clients see it.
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
    let target = Vec3::new(20.0, 0.0, -25.0);
    harness.teleport(a, peer_a, Vec3::new(20.0, 0.0, -20.0));
    harness.teleport(b, peer_b, target);
    let damage = ItemKind::Pistol.definition().usage.damage;
    let chest = target.with_y(harness.arena().ground(target) + 1.0);
    let aim = harness.aiming_at(a, peer_a, chest);
    harness.press(a, aim, Actions::USE);
    harness.run_until("everyone to see B hurt", |h| {
        let hurt = Some(MAX_HEALTH - damage);
        h.server_health(peer_b) == hurt
            && h.client_health(b, peer_b) == hurt
            && h.client_health(a, peer_b) == hurt
    });
    assert_eq!(harness.server_health(peer_a), Some(MAX_HEALTH));

    // A shoots B in the head: it hurts two and a half times as much.
    harness.run_for(Duration::from_millis(500));
    let head = target.with_y(harness.arena().ground(target) + player::HEIGHT - 0.1);
    let aim = harness.aiming_at(a, peer_a, head);
    harness.press(a, aim, Actions::USE);
    harness.run_until("everyone to see B shot in the head", |h| {
        let hurt = Some(MAX_HEALTH - damage - damage * 2.5);
        h.server_health(peer_b) == hurt
            && h.client_health(b, peer_b) == hurt
            && h.client_health(a, peer_b) == hurt
    });

    // A walks off the top of the drop tower: the fall puts it down, and as nobody revives it (see
    // `downed`), kills it, for everyone.
    let pistols = harness.props(None, PropKind::Item(ItemKind::Pistol)).len();
    // By its west edge: the props of the platform are on the other side.
    harness.teleport(a, peer_a, DROP_TOWER_TOP + Vec3::new(-1.2, 0.0, 1.0));
    harness.set_input(a, Vec2::NEG_X);
    harness.run_until("A to fall", |h| {
        h.player::<Life>(None, peer_a)
            .is_some_and(|life| !life.is_alive())
    });
    harness.set_input(a, Vec2::ZERO);
    let life: Life = harness.player(None, peer_a).unwrap();
    let down = *life.down().unwrap();
    let (entity, _) = harness.server_player(peer_a).unwrap();
    let late = Life::Downed(Down {
        until: harness.server.world().resource::<LocalTimeline>().tick(),
        ..down
    });
    harness.server.world_mut().entity_mut(entity).insert(late);
    harness.run_until("A to die for good", |h| {
        h.player::<Life>(None, peer_a)
            .is_some_and(|life| life.death().is_some())
    });
    let life: Life = harness.player(None, peer_a).unwrap();
    let death = *life.death().unwrap();
    assert_eq!(death.cause, DeathCause::Fall);
    harness.run_until("everyone to see A dead", |h| {
        [Some(a), Some(b)]
            .into_iter()
            .all(|world| h.player::<Life>(world, peer_a) == Some(life))
    });

    // It left its body, a ragdoll everyone sees, and dropped its pistol.
    let parts = |h: &mut Harness, client: Option<usize>| {
        let world = h.world_mut(client);
        let mut query = world.query::<(&Corpse, &PropKind)>();
        query
            .iter(world)
            .filter(|(corpse, _)| corpse.id == death.corpse && corpse.of == Remains::Player(peer_a))
            .count()
    };
    assert_eq!(parts(&mut harness, None), Skeleton::Human.parts().len());
    harness.run_until("B to see A's body", |h| {
        parts(h, Some(b)) == Skeleton::Human.parts().len()
    });
    assert_eq!(harness.held_item(None, peer_a), None);
    assert_eq!(
        harness.props(None, PropKind::Item(ItemKind::Pistol)).len(),
        pistols + 1
    );

    // A waits, and stays dead until it presses Jump: then it comes back as new at a spawn point,
    // and its body stays.
    harness.run_for(Duration::from_secs_f32(
        RESPAWN_DELAY as f32 / TICK_RATE_HZ as f32 + 0.5,
    ));
    assert!(!harness.player::<Life>(None, peer_a).unwrap().is_alive());
    harness.press(a, PlayerInput::default(), Actions::JUMP);
    harness.run_until("A to come back", |h| {
        h.player::<Life>(Some(a), peer_a) == Some(Life::Alive)
            && h.client_health(a, peer_a) == Some(MAX_HEALTH)
    });
    let (_, spawn) = harness.server_player(peer_a).unwrap();
    assert!(
        harness
            .arena()
            .spawn_points()
            .any(|point| point.distance(spawn) < 0.01),
        "came back at {spawn}"
    );
    harness.run_until("A's prediction to be at the spawn point", |h| {
        h.client_player(a, peer_a)
            .is_some_and(|(_, predicted, _)| predicted.distance(spawn) < 0.02)
    });
    assert_eq!(parts(&mut harness, Some(b)), Skeleton::Human.parts().len());
}

#[test]
fn the_shooter_is_told_when_a_shot_hurts_and_when_it_kills() {
    let mut harness = Harness::new();
    let (a, peer_a) = harness.join();
    let (b, peer_b) = harness.join();
    harness.run_for(Duration::from_secs(1));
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
    let target = Vec3::new(20.0, 0.0, -25.0);
    harness.teleport(a, peer_a, Vec3::new(20.0, 0.0, -20.0));
    harness.teleport(b, peer_b, target);
    let chest = target.with_y(harness.arena().ground(target) + 1.0);
    let aim = harness.aiming_at(a, peer_a, chest);
    assert!(harness.hit_confirmations(a).is_empty());

    // A shot into the sky hurts no one: nothing to confirm.
    let sky = harness.aiming_at(a, peer_a, Vec3::new(20.0, 60.0, -15.0));
    harness.press(a, sky, Actions::USE);
    harness.run_for(Duration::from_millis(300));
    assert!(harness.hit_confirmations(a).is_empty());

    // Each shot into B's chest is confirmed to A as a hit, and the last one, which kills, as such.
    let shots = (MAX_HEALTH / ItemKind::Pistol.definition().usage.damage).ceil() as usize;
    for _ in 0..shots {
        harness.press(a, aim, Actions::USE);
    }
    harness.run_until("A to be told about every shot", |h| {
        h.hit_confirmations(a).len() == shots
    });
    let outcomes: Vec<Outcome> = harness
        .hit_confirmations(a)
        .iter()
        .map(|hit| hit.outcome)
        .collect();
    assert!(outcomes[..shots - 1].iter().all(|o| *o == Outcome::Hurt));
    assert_eq!(outcomes[shots - 1], Outcome::Killed);
    // B was only on the receiving end: it isn't told anything.
    assert!(harness.hit_confirmations(b).is_empty());
}

#[test]
fn shot_barrels_go_off_and_hurt_who_is_around() {
    let mut harness = Harness::new();
    let (a, peer_a) = harness.join();
    let (b, peer_b) = harness.join();
    harness.run_for(Duration::from_secs(1));
    let mut inventory = Inventory::default();
    inventory.insert(ItemKind::Pistol, slot(0));
    harness.equip(a, peer_a, inventory);
    let barrels = harness.props(None, PropKind::Barrel).len();
    let (barrel, at) = harness
        .prop_near(None, PropKind::Barrel, Vec3::new(9.0, 0.0, -1.5))
        .unwrap();

    // A shoots a barrel of the stack from out of reach of the blast; B stands right behind it.
    harness.teleport(a, peer_a, Vec3::new(at.x - 6.0, 0.0, at.z));
    harness.teleport(b, peer_b, Vec3::new(at.x + 2.5, 0.0, at.z));
    let aim = harness.aiming_at(a, peer_a, at);
    harness.press(a, aim, Actions::USE);

    // It goes off, and sets off the barrels around it: everyone is told each explosion, and sees
    // them gone.
    harness.run_until("everyone to hear the barrels go off", |h| {
        [a, b]
            .into_iter()
            .all(|client| h.explosions(client).len() >= 4)
    });
    assert!(harness.server.world().get_entity(barrel).is_err());
    let first = harness.explosions(a)[0].position;
    assert!(first.distance(at) < 0.1, "{first} for a barrel at {at}");
    harness.run_until("everyone to see the barrels gone", |h| {
        [None, Some(a), Some(b)]
            .into_iter()
            .all(|world| h.props(world, PropKind::Barrel).len() == barrels - 4)
    });

    // The blasts put down B, who was too close, and spared A.
    harness.run_until("B to go down, for everyone to see", |h| {
        [None, Some(a), Some(b)].into_iter().all(|world| {
            h.player::<Life>(world, peer_b)
                .and_then(|life| life.down().copied())
                .is_some_and(|down| down.cause == DeathCause::Exploded)
        })
    });
    assert_eq!(harness.server_health(peer_a), Some(MAX_HEALTH));
}

#[test]
fn a_river_sweeps_away_who_wades_into_it() {
    use sukid_shared::city::{Element, Part, PartShape};
    use sukid_shared::map::Map;
    use sukid_shared::pose::Pose;
    let mut map = Map::empty(Vec2::splat(40.0));
    // A river across the map, 0.6 m deep over flat ground: deeper than a wade.
    map.elements = vec![
        Element::Ground,
        Element::Part(Part {
            group: 0,
            at: Vec3::new(0.0, 0.6, 10.0),
            yaw: 0.0,
            shape: PartShape::Water {
                size: Vec3::new(80.0, 2.0, 8.0),
                drop: 0.0,
                speed: 4.0,
            },
        }),
    ];
    map.spawns = vec![Pose::at(Vec3::new(0.0, 0.0, -10.0))];
    let mut harness = Harness::with_map(map);
    let (a, peer_a) = harness.join();
    // On the bank, A lives; walking in, the current takes it, and everyone sees how.
    harness.teleport(a, peer_a, Vec3::new(0.0, 0.0, 4.0));
    harness.run_for(Duration::from_millis(300));
    assert!(harness.player::<Life>(None, peer_a).unwrap().is_alive());
    harness.set_input(a, Vec2::Y);
    harness.run_until("A to drown", |h| {
        h.player::<Life>(Some(a), peer_a)
            .and_then(|life| life.death().copied())
            .is_some_and(|death| death.cause == DeathCause::Drowned)
    });
    harness.set_input(a, Vec2::ZERO);
    let life: Life = harness.player(None, peer_a).unwrap();
    assert_eq!(
        life.death().map(|death| death.cause),
        Some(DeathCause::Drowned)
    );
}

#[test]
fn a_shot_breaks_the_glass_of_a_window_for_everyone() {
    use sukid_shared::city::{Element, Material, Part, PartShape};
    use sukid_shared::glass::BrokenPanes;
    use sukid_shared::map::Map;
    use sukid_shared::pose::Pose;
    let mut map = Map::empty(Vec2::splat(40.0));
    let part = |at: Vec3, size: Vec3, material: Material, solid: bool| {
        Element::Part(Part {
            group: 0,
            at,
            yaw: 0.0,
            shape: PartShape::Box {
                size,
                material,
                faces: Default::default(),
                tilt: Vec2::ZERO,
                solid,
            },
        })
    };
    // A window: its pane in the middle of a wall, as solid as it until it breaks.
    let window = Vec3::new(0.0, 1.5, -5.0);
    map.elements = vec![
        Element::Ground,
        Element::Part(Part {
            group: 0,
            at: Vec3::new(0.0, 2.5, -5.0),
            yaw: 0.0,
            shape: PartShape::Collider {
                size: Vec3::new(80.0, 5.0, 0.3),
                clip: false,
            },
        }),
        part(window, Vec3::new(1.2, 1.2, 0.01), Material::Glass, false),
    ];
    map.spawns = vec![Pose::at(Vec3::new(0.0, 0.0, 5.0))];
    let mut harness = Harness::with_map(map);
    let (a, peer_a) = harness.join();
    assert_eq!(harness.arena().panes().len(), 1);
    let broken = |h: &mut Harness, client: Option<usize>| {
        let world = h.world_mut(client);
        let mut glazing = world.query::<&BrokenPanes>();
        glazing.iter(world).next().map(|panes| panes.is_broken(0))
    };
    harness.run_until("A to know the glass", |h| broken(h, Some(a)) == Some(false));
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
    harness.teleport(a, peer_a, Vec3::new(0.3, 0.0, 0.0));
    let aim = harness.aiming_at(a, peer_a, window);
    harness.press(a, aim, Actions::USE);
    harness.run_until("everyone to see the window broken", |h| {
        broken(h, None) == Some(true) && broken(h, Some(a)) == Some(true)
    });
    // Then A climbs through it, as it predicts and as the server has it.
    harness.teleport(a, peer_a, Vec3::new(0.0, 0.0, -4.0));
    harness.set_input_with_actions(a, Vec2::NEG_Y, Actions::JUMP);
    harness.run_until("A to be past the wall", |h| {
        [None, Some(a)].into_iter().all(|world| {
            h.player::<sukid_shared::protocol::Position>(world, peer_a)
                .is_some_and(|at| at.0.z < -5.5)
        })
    });
}

#[test]
fn a_barrel_going_off_beside_a_car_wrecks_it_and_throws_it() {
    use sukid_shared::map::{Map, Placement};
    use sukid_shared::pose::Pose;
    use sukid_shared::vehicles::{VehicleKind, Wrecked};
    let car = PropKind::Vehicle(VehicleKind::Zhiguli);
    let height = VehicleKind::Zhiguli.size().y;
    let mut map = Map::empty(Vec2::splat(40.0));
    map.spawns = vec![Pose::at(Vec3::new(0.0, 0.0, 8.0))];
    map.props = vec![
        Placement::new(car, Vec3::new(0.0, height / 2.0 + 0.02, -6.0), 0.0),
        Placement::new(PropKind::Barrel, Vec3::new(1.3, 0.52, -6.0), 0.0),
    ];
    let mut harness = Harness::with_map(map);
    let (a, peer_a) = harness.join();
    harness.run_until("A to see the car and the barrel", |h| {
        !h.props(Some(a), car).is_empty() && !h.props(Some(a), PropKind::Barrel).is_empty()
    });
    harness.run_for(Duration::from_millis(500));
    let (_, before) = harness.props(None, car)[0];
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
    let (_, barrel) = harness.props(None, PropKind::Barrel)[0];
    let aim = harness.aiming_at(a, peer_a, barrel);
    harness.press(a, aim, Actions::USE);
    let wrecked = |h: &mut Harness, client: Option<usize>| {
        let world = h.world_mut(client);
        let mut wrecks = world.query_filtered::<&PropKind, With<Wrecked>>();
        wrecks.iter(world).any(|kind| *kind == car)
    };
    // Its own blast throws it up, and everyone sees it a wreck.
    harness.run_until("the car to be thrown up", |h| {
        h.props(None, car)[0].1.y > before.y + 0.2
    });
    harness.run_until("everyone to see the car wrecked", |h| {
        wrecked(h, None) && wrecked(h, Some(a))
    });
}

#[test]
fn bare_hands_and_guns_strike() {
    let mut harness = Harness::new();
    let (a, peer_a) = harness.join();
    let (b, peer_b) = harness.join();
    let open = Vec3::new(20.0, 0.0, -20.0);
    harness.teleport(a, peer_a, open);
    harness.teleport(b, peer_b, open + Vec3::X * 1.2);
    harness.run_until("A to see B beside it", |h| {
        h.client_player(a, peer_b)
            .is_some_and(|(_, seen, _)| seen.xz().distance(open.xz()) < 1.5)
    });
    let feet: Position = harness.player(None, peer_b).unwrap();
    let mut left = MAX_HEALTH;
    for item in [None, Some(ItemKind::Pistol)] {
        let mut inventory = Inventory::default();
        if let Some(item) = item {
            inventory.insert(item, slot(0));
        }
        harness.equip(a, peer_a, inventory);
        let rounds = harness.rounds(None, peer_a);
        let input = harness
            .aiming_at(a, peer_a, feet.0 + Vec3::Y)
            .with_slot(slot(0));
        harness.press(a, input, Actions::STRIKE);
        left -= blow(item).damage;
        harness.run_until("B to be struck, everyone seeing it", |h| {
            [a, b].into_iter().all(|client| {
                h.client_health(client, peer_b) == Some(left)
                    && h.player::<LastUse>(Some(client), peer_a)
                        .and_then(|last| last.0)
                        .is_some_and(|last| last.kind == UseKind::Strike && last.item == item)
            })
        });
        assert_eq!(harness.rounds(None, peer_a), rounds);
        harness.run_for(Duration::from_millis(600));
    }
}
