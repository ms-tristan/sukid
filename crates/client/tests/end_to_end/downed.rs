//! Downed players: with a teammate standing, who loses its last health lies as a ragdoll, keeps what
//! it carries, talks and looks around from its body, wherever that is dragged, and gets up once
//! revived; not revived in time, giving up, or with nobody left standing, it dies for good and drops its
//! things.

use bevy::prelude::*;
use core::time::Duration;
use lightyear::prelude::{LocalTimeline, PeerId};
use sukid_shared::aim::{Aim, Aiming};
use sukid_shared::config::TICK_RATE_HZ;
use sukid_shared::inventory::Inventory;
use sukid_shared::items::ItemKind;
use sukid_shared::life::{BLEED_OUT, Down, GIVE_UP_TIME, Life, REVIVED_HEALTH};
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Actions, FramePosition, Health, PlayerInput, Position, Traversal};
use sukid_shared::ragdoll::{BodyPart, Corpse, HumanPart};
use sukid_shared::train::{CarKind, CarPlace};
use sukid_shared::voice::{MAX_PACKET_BYTES, VoiceChannel, VoicePacket};

use crate::harness::{Harness, slot};
use crate::train::{long_line, shut_in};

const BAT: PropKind = PropKind::Item(ItemKind::Bat);

/// Takes a player's last health, on the server.
fn fell(h: &mut Harness, peer: PeerId) {
    let (entity, _) = h.server_player(peer).unwrap();
    let mut player = h.server.world_mut().entity_mut(entity);
    player.insert(Health::new(0.0));
}

/// How `peer` is down, as a world sees it.
fn down(h: &mut Harness, client: Option<usize>, peer: PeerId) -> Option<Down> {
    h.player::<Life>(client, peer)?.down().copied()
}

/// Where a part of the body `id` is, as a world sees it.
fn part(h: &mut Harness, client: Option<usize>, id: u32, part: HumanPart) -> Option<Vec3> {
    let world = h.world_mut(client);
    let mut parts = world.query::<(&Corpse, &PropKind, &Position)>();
    parts
        .iter(world)
        .find(|(corpse, kind, _)| {
            corpse.id == id && **kind == PropKind::Body(BodyPart::Human(part))
        })
        .map(|(.., at)| at.0)
}

/// A client's player aiming at the chest of the body `id`.
fn at_the_chest(h: &mut Harness, client: usize, peer: PeerId, id: u32) -> PlayerInput {
    let chest = part(h, Some(client), id, HumanPart::Torso).unwrap();
    h.aiming_at(client, peer, chest)
}

#[test]
fn a_downed_player_talks_is_dragged_and_revived_or_dies_for_good() {
    let mut harness = Harness::new();
    let (a, peer_a) = harness.join();
    let (b, peer_b) = harness.join();
    let spot = Vec3::new(20.0, 0.0, -20.0);
    harness.teleport(a, peer_a, spot);
    harness.teleport(b, peer_b, spot + Vec3::Z * 1.8);
    let mut inventory = Inventory::default();
    inventory.insert(ItemKind::Bat, slot(0));
    harness.equip(a, peer_a, inventory);
    let bats = harness.props(None, BAT).len();

    // A goes down: everyone sees it, and its body. It keeps its bat.
    fell(&mut harness, peer_a);
    harness.run_until("everyone to see A down, and its body", |h| {
        [None, Some(a), Some(b)].into_iter().all(|world| {
            down(h, world, peer_a)
                .is_some_and(|down| part(h, world, down.corpse, HumanPart::Torso).is_some())
        })
    });
    harness.run_for(Duration::from_secs(2));
    let body = down(&mut harness, None, peer_a).unwrap().corpse;
    assert_eq!(harness.held_item(None, peer_a), Some(ItemKind::Bat));
    assert_eq!(harness.props(None, BAT).len(), bats);

    // It looks around, which B sees; and goes nowhere.
    let looks = Aim::from_direction(Vec3::new(1.0, 0.5, 0.2));
    let (_, feet) = harness.server_player(peer_a).unwrap();
    harness.send(a, PlayerInput::new(Vec2::X, Actions::RUN).with_aim(looks));
    harness.run_until("B to see where A looks", |h| {
        h.player::<Aiming>(Some(b), peer_a) == Some(Aiming(Some(looks)))
    });
    harness.run_for(Duration::from_millis(300));
    assert_eq!(harness.server_player(peer_a).unwrap().1, feet);
    harness.send(a, PlayerInput::default());

    // B drags the body away.
    let before = part(&mut harness, None, body, HumanPart::Torso).unwrap();
    let grab = at_the_chest(&mut harness, b, peer_b, body);
    let drag = PlayerInput::new(Vec2::Y, Actions::USE).with_aim(grab.aim());
    harness.send(b, grab);
    harness.run_for(Duration::from_millis(100));
    harness.send(
        b,
        PlayerInput::new(Vec2::ZERO, Actions::USE).with_aim(grab.aim()),
    );
    harness.run_for(Duration::from_millis(200));
    harness.send(b, drag);
    harness.run_until("B to drag A's body", |h| {
        part(h, None, body, HumanPart::Torso)
            .unwrap()
            .distance(before)
            > 1.5
    });
    harness.send(b, PlayerInput::default());
    harness.run_for(Duration::from_secs(1));

    // A's voice comes from its body, not from where it fell: B, beside the body, hears it.
    let (entity, _) = harness.server_player(peer_a).unwrap();
    let far = -Vec3::X * harness.arena().half_extent().x * 0.8;
    harness
        .server
        .world_mut()
        .entity_mut(entity)
        .insert((Position(far), FramePosition::world(far)));
    let packet = VoicePacket {
        sequence: 1,
        blocks: vec![0; MAX_PACKET_BYTES],
    };
    harness.send_message::<_, VoiceChannel>(a, packet);
    harness.run_until("B to hear A", |h| {
        h.voices(b).iter().any(|frame| frame.speaker == peer_a)
    });

    // B starts reviving it, which A sees, and gives up: A is still down.
    let near = part(&mut harness, None, body, HumanPart::Pelvis).unwrap() + Vec3::Z * 1.5;
    harness.teleport(b, peer_b, near);
    let aim = at_the_chest(&mut harness, b, peer_b, body);
    let revive = PlayerInput::new(Vec2::ZERO, Actions::PICK_UP).with_aim(aim.aim());
    harness.send(b, revive);
    harness.run_until("A to see B reviving it", |h| {
        down(h, Some(a), peer_a)
            .and_then(|down| down.revival)
            .is_some_and(|revival| revival.by == peer_b)
    });
    harness.send(b, aim);
    harness.run_until("A to see B give up", |h| {
        down(h, Some(a), peer_a).is_some_and(|down| down.revival.is_none())
    });
    // It takes it up again, to the end: A gets up where its body lay, with some health and its bat.
    let lay = part(&mut harness, None, body, HumanPart::Pelvis).unwrap();
    harness.send(b, revive);
    harness.run_until("everyone to see A up", |h| {
        [None, Some(a), Some(b)].into_iter().all(|world| {
            h.player::<Life>(world, peer_a) == Some(Life::Alive)
                && part(h, world, body, HumanPart::Pelvis).is_none()
        })
    });
    harness.send(b, PlayerInput::default());
    assert_eq!(harness.server_health(peer_a), Some(REVIVED_HEALTH));
    assert_eq!(harness.held_item(None, peer_a), Some(ItemKind::Bat));
    let (_, up) = harness.server_player(peer_a).unwrap();
    assert!(up.xz().distance(lay.xz()) < 0.2, "{up}, lay at {lay}");
    harness.run_until("A to be on its feet", |h| {
        h.player::<Traversal>(Some(a), peer_a) == Some(Traversal::Free)
    });

    // Down again, nobody revives it in time: it dies for good, and drops its bat by its body.
    fell(&mut harness, peer_a);
    harness.run_until("A to go down again", |h| down(h, None, peer_a).is_some());
    let late = down(&mut harness, None, peer_a).unwrap();
    let tick = harness.server.world().resource::<LocalTimeline>().tick();
    harness
        .server
        .world_mut()
        .entity_mut(entity)
        .insert(Life::Downed(Down {
            until: tick,
            ..late
        }));
    harness.run_until("everyone to see A dead", |h| {
        [None, Some(a), Some(b)].into_iter().all(|world| {
            h.player::<Life>(world, peer_a)
                .is_some_and(|life| life.death().is_some())
        })
    });
    assert_eq!(harness.held_item(None, peer_a), None);
    assert_eq!(harness.props(None, BAT).len(), bats + 1);
    // Its body stays; it comes back as the dead do.
    assert!(part(&mut harness, None, late.corpse, HumanPart::Torso).is_some());

    // B goes down with nobody standing: it's dead.
    fell(&mut harness, peer_b);
    harness.run_until("B to die at once", |h| {
        h.player::<Life>(None, peer_b)
            .is_some_and(|life| !life.is_alive())
    });
    assert!(down(&mut harness, None, peer_b).is_none());
}

#[test]
fn a_downed_player_gives_up_holding_jump() {
    let mut harness = Harness::new();
    let (a, peer_a) = harness.join();
    let jump = PlayerInput::new(Vec2::ZERO, Actions::JUMP);
    let hold = Duration::from_secs(1) * GIVE_UP_TIME / TICK_RATE_HZ as u32;
    let left = |h: &mut Harness| {
        let now = h.server.world().resource::<LocalTimeline>().tick();
        down(h, None, peer_a).map(|down| down.ticks_left(now) as u32)
    };

    // It falls jumping: the button it held doesn't give up for it.
    harness.send(a, jump);
    harness.run_until("A to jump", |h| h.server_player(peer_a).unwrap().1.y > 0.1);
    // Someone has just joined, not heard from yet: that's enough for A to be down only.
    harness.join();
    fell(&mut harness, peer_a);
    harness.run_until("A to go down", |h| down(h, None, peer_a).is_some());
    harness.run_for(hold);
    assert!(left(&mut harness).unwrap() > BLEED_OUT * 9 / 10);

    // Pressed anew, it runs its time out, which A sees; let go, A hangs on.
    harness.send(a, PlayerInput::default());
    harness.run_for(Duration::from_millis(200));
    harness.send(a, jump);
    harness.run_until("A to see its time run out", |h| {
        let now = h.clients[a].world().resource::<LocalTimeline>().tick();
        down(h, Some(a), peer_a)
            .is_some_and(|down| (down.ticks_left(now) as u32) < BLEED_OUT * 3 / 4)
    });
    harness.send(a, PlayerInput::default());
    harness.run_for(hold);
    assert!(left(&mut harness).unwrap() > BLEED_OUT / 10);

    // Held on to, it dies for good.
    harness.send(a, jump);
    harness.run_until_within(hold * 2, "A to die", |h| {
        h.player::<Life>(Some(a), peer_a)
            .is_some_and(|life| life.death().is_some())
    });
}

#[test]
fn everyone_down_is_dead_and_who_falls_in_a_car_gets_up_in_it() {
    let mut harness = Harness::with_map(long_line());
    let (a, peer_a) = harness.join();
    let (b, peer_b) = harness.join();
    let car = harness.player::<FramePosition>(None, peer_a).unwrap().car;
    assert!(car.is_some());

    // A falls in its car, clear of the charger; B, brought in there, revives it: it stands on the car's floor.
    shut_in(&mut harness, peer_a, car.unwrap());
    // Moved there at once, it would fall with the speed of it.
    harness.run_for(Duration::from_millis(300));
    fell(&mut harness, peer_a);
    harness.run_until("A to go down", |h| down(h, None, peer_a).is_some());
    harness.run_for(Duration::from_secs(2));
    let body = down(&mut harness, None, peer_a).unwrap().corpse;
    let (entity, _) = harness.server_player(peer_b).unwrap();
    let place = {
        let world = harness.server.world_mut();
        let mut cars = world.query::<(&sukid_shared::train::Car, &CarPlace)>();
        *cars
            .iter(world)
            .find(|(other, _)| Some(**other) == car)
            .unwrap()
            .1
    };
    let lay = part(&mut harness, None, body, HumanPart::Pelvis).unwrap();
    assert!(place.holds(lay), "{lay} out of its car");
    let floor = CarKind::Metro.layout().floor();
    let local = place.to_local(lay).with_y(floor);
    let aside = local + Vec3::X * if local.x > 0.0 { -1.4 } else { 1.4 };
    let frame = FramePosition { car, feet: aside };
    harness
        .server
        .world_mut()
        .entity_mut(entity)
        .insert((Position(place.to_world(aside)), frame));
    harness.run_until("B to be beside it, seeing the body", |h| {
        h.player::<FramePosition>(Some(b), peer_b)
            .is_some_and(|shown| shown.car == car && shown.feet.distance(aside) < 0.1)
            && part(h, Some(b), body, HumanPart::Torso).is_some()
    });
    harness.run_for(Duration::from_millis(300));
    let aim = at_the_chest(&mut harness, b, peer_b, body);
    let revive = PlayerInput::new(Vec2::ZERO, Actions::PICK_UP).with_aim(aim.aim());
    harness.send(b, revive);
    harness.run_until("A to get up", |h| {
        h.player::<Life>(Some(a), peer_a) == Some(Life::Alive)
    });
    harness.send(b, PlayerInput::default());
    let up = harness.player::<FramePosition>(None, peer_a).unwrap();
    assert_eq!(up.car, car);
    assert!((up.feet.y - floor).abs() < 0.05, "{up:?}");
    assert!(up.feet.distance(local) < 0.6, "{up:?}, lay at {local}");

    // A goes down, then B: nobody is left to help, both are dead.
    fell(&mut harness, peer_a);
    harness.run_until("A to go down again", |h| down(h, None, peer_a).is_some());
    fell(&mut harness, peer_b);
    harness.run_until("both to be dead", |h| {
        [peer_a, peer_b].into_iter().all(|peer| {
            h.player::<Life>(None, peer)
                .is_some_and(|life| life.death().is_some())
        })
    });
}
