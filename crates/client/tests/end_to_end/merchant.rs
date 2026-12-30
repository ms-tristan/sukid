//! The merchant: called from a government telephone, it brings its car to the platform and sells what is behind its
//! windows for robots' parts, handing it over; shot, it shuts and goes, its telephones are busy, and another one
//! comes back, which a save remembers.

use bevy::prelude::*;
use core::time::Duration;
use lightyear::prelude::PeerId;
use sukid_server::console;
use sukid_shared::city::tunnel::PLATFORM_HEIGHT;
use sukid_shared::inventory::{Carried, Inventory};
use sukid_shared::items::ItemKind;
use sukid_shared::map::Map;
use sukid_shared::pickups::PickupKind;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Actions, Health, PlayerInput};
use sukid_shared::train::stall::{Good, HANDOVER, Stage, Stall, Tone, price};
use sukid_shared::train::{CarDoors, CarKind, CarPlace, Side};

use crate::harness::{Harness, folder, slot};
use crate::train::long_line;

/// A shelf's first aid kit, always there, and the freight bay's battery, which is only now and then.
const KIT: usize = 4;
const BATTERY: usize = 0;

/// The merchant's car, as a world sees it.
fn stall(h: &mut Harness, world: Option<usize>) -> Option<(CarPlace, CarDoors, Stall)> {
    let world = h.world_mut(world);
    let mut cars = world.query::<(&CarPlace, &CarDoors, &Stall)>();
    (cars.iter(world).next()).map(|(place, doors, stall)| (*place, *doors, stall.clone()))
}

fn tone(h: &mut Harness, world: Option<usize>) -> Option<Tone> {
    let world = h.world_mut(world);
    world.query::<&Tone>().iter(world).next().copied()
}

/// Whether it stands there, its shutters up.
fn is_open(h: &mut Harness, world: Option<usize>) -> bool {
    stall(h, world).is_some_and(|(_, doors, stall)| {
        stall.stage == Stage::Open && doors.side(Side::Right) == 1.0
    })
}

fn parts(h: &mut Harness, world: Option<usize>, peer: PeerId) -> u16 {
    (h.player::<Inventory>(world, peer)).map_or(0, |inventory| inventory.count(ItemKind::Part))
}

/// Has the player use the station's telephone.
fn call(h: &mut Harness, client: usize, peer: PeerId) {
    let (_, phone) = h.props(None, PropKind::Telephone)[0];
    h.teleport(
        client,
        peer,
        Vec3::new(phone.x, PLATFORM_HEIGHT, phone.z - 1.0),
    );
    let input = h.aiming_at(client, peer, phone);
    h.press(client, input, Actions::PICK_UP);
}

/// Has the player stand before a stand of the merchant's, off where it hands over, and press on what is there.
fn buy(h: &mut Harness, client: usize, peer: PeerId, stand: usize) {
    let (place, _, stall) = stall(h, None).unwrap();
    let layout = CarKind::Merchant.layout().stall.as_ref().unwrap();
    let (_, at) = stall.good(layout, stand).unwrap();
    let feet = place.to_world(Vec3::new(at.translation.x + 0.9, 0.0, 2.5));
    h.teleport(client, peer, feet.with_y(PLATFORM_HEIGHT));
    let input = h.aiming_at(client, peer, place.to_world(at.translation));
    h.press(client, input, Actions::PICK_UP);
}

fn with_parts(h: &mut Harness, client: usize, peer: PeerId, count: u16) {
    let mut inventory = Inventory::default();
    inventory.insert(Carried::new(ItemKind::Part, count), slot(0));
    inventory.insert(ItemKind::Rifle, slot(1));
    h.equip(client, peer, inventory);
}

#[test]
fn called_the_merchant_docks_and_hands_over_what_is_bought() {
    let mut harness = Harness::with_map(long_line());
    let (a, ada) = harness.join_as("Ada");
    let (b, _) = harness.join_as("Bob");
    let everyone = [None, Some(a), Some(b)];
    harness.run_until("everyone to see the telephone", |h| {
        (everyone.into_iter()).all(|world| h.props(world, PropKind::Telephone).len() == 1)
    });
    with_parts(&mut harness, a, ada, 13);
    call(&mut harness, a, ada);
    harness.run_until("B to hear it ring", |h| {
        tone(h, Some(b)) == Some(Tone::Ringing)
    });
    assert_eq!(stall(&mut harness, None), None);
    harness.run_until("everyone to see the merchant come, shut", |h| {
        (everyone.into_iter()).all(|world| {
            stall(h, world).is_some_and(|(place, doors, stall)| {
                stall.stage == Stage::Coming && place.speed != 0.0 && doors.side(Side::Right) == 0.0
            })
        })
    });
    assert_eq!(tone(&mut harness, Some(b)), Some(Tone::Answered));
    harness.run_until_within(Duration::from_secs(40), "everyone to see it open", |h| {
        everyone.into_iter().all(|world| is_open(h, world))
    });

    // It stands by the platform, its windows towards it.
    let (place, ..) = stall(&mut harness, None).unwrap();
    let stop = harness.arena().stops()[0];
    let stop = sukid_shared::train::rail::point(harness.arena().rails(), stop);
    assert!(place.position.distance(stop) < 0.5, "{place:?}");
    let (_, phone) = harness.props(None, PropKind::Telephone)[0];
    assert!(place.to_local(phone).z > 0.0);

    // Bought, a kit leaves its shelf for the tray, for everyone, and A has two parts less.
    // The station has kits of its own.
    let layout = CarKind::Merchant.layout().stall.as_ref().unwrap();
    let tray = place.to_world(layout.tray);
    let kit = move |h: &mut Harness, world: Option<usize>| {
        let kits = PropKind::Pickup(PickupKind::FirstAid);
        (h.prop_near(world, kits, tray)).filter(|(_, at)| at.distance(tray) < 0.4)
    };
    assert_eq!(kit(&mut harness, None), None);
    buy(&mut harness, a, ada, KIT);
    harness.run_until("B to see it handed over", |h| {
        stall(h, Some(b)).is_some_and(|(.., stall)| stall.handing == Some(KIT as u8))
    });
    harness.run_until("A to have paid", |h| parts(h, Some(a), ada) == 11);
    // It hands over one thing at a time.
    buy(&mut harness, a, ada, 6);
    harness.run_until("everyone to see the kit on the tray", |h| {
        (everyone.into_iter()).all(|world| kit(h, world).is_some())
    });
    harness.run_for(Duration::from_millis(500));
    assert_eq!(parts(&mut harness, None, ada), 11);
    let left = stall(&mut harness, Some(b)).unwrap().2;
    assert_eq!((left.goods[KIT], left.handing), (None, None));

    // A battery, if it hasn't one this time, costs more than A has left: it is refused.
    let kind = PropKind::Battery;
    let price = price(kind).unwrap();
    let world = harness.server.world_mut();
    let mut stall_of = world.query::<&mut Stall>().single_mut(world).unwrap();
    stall_of.goods[BATTERY] = Some(Good { kind, price });
    buy(&mut harness, a, ada, BATTERY);
    harness.run_until("B to see A refused", |h| {
        stall(h, Some(b)).is_some_and(|(.., stall)| stall.refused == 1)
    });
    assert_eq!(parts(&mut harness, None, ada), 11);
    // With enough, it is set on the platform, once A is out of its way.
    with_parts(&mut harness, a, ada, price);
    buy(&mut harness, a, ada, BATTERY);
    let before = place.to_world(layout.stands[BATTERY].with_z(layout.apron));
    harness.run_for(Duration::from_secs_f32(HANDOVER + 0.5));
    let waits = stall(&mut harness, Some(a)).unwrap().2;
    assert_eq!(waits.handing, Some(BATTERY as u8));
    harness.teleport(a, ada, before + Vec3::new(2.0, 0.0, 0.5));
    harness.run_until("everyone to see the battery on the platform", |h| {
        everyone.into_iter().all(|world| {
            h.prop_near(world, PropKind::Battery, before)
                .is_some_and(|(_, at)| at.distance(before) < 0.6 && at.y > PLATFORM_HEIGHT)
        })
    });
    harness.run_until("A to have no part left", |h| parts(h, Some(a), ada) == 0);

    // The kit is taken from the tray by hand, by who needs it.
    let (hurt, _) = harness.server_player(ada).unwrap();
    let mut hurt = harness.server.world_mut().entity_mut(hurt);
    hurt.insert(Health::new(40.0));
    let feet = place.to_world(Vec3::new(0.0, 0.0, 2.2));
    harness.teleport(a, ada, feet.with_y(PLATFORM_HEIGHT));
    let (_, lies) = kit(&mut harness, None).unwrap();
    let input = harness.aiming_at(a, ada, lies);
    harness.press(a, input, Actions::PICK_UP);
    harness.run_until("B to see the tray empty", |h| kit(h, Some(b)).is_none());
}

#[test]
fn shot_the_merchant_shuts_and_goes_and_another_one_comes_back() {
    let folder = folder("merchant");
    let mut harness = Harness::with_save(long_line(), &folder);
    let (a, ada) = harness.join_as("Ada");
    with_parts(&mut harness, a, ada, 50);
    call(&mut harness, a, ada);
    harness.run_until_within(Duration::from_secs(40), "A to see it open", |h| {
        is_open(h, Some(a))
    });
    let (place, _, first) = stall(&mut harness, None).unwrap();
    assert_eq!(first.look, 0);

    // Shot at through its window until it breaks.
    harness.teleport(
        a,
        ada,
        (place.to_world(Vec3::new(0.0, 0.0, 3.5))).with_y(PLATFORM_HEIGHT),
    );
    let layout = CarKind::Merchant.layout().stall.as_ref().unwrap();
    let keeper = place.to_world(layout.keeper.center);
    let armed = harness.aiming_at(a, ada, keeper).with_slot(slot(1));
    harness.send(a, armed);
    harness.run_until("A to hold its rifle", |h| {
        h.held_item(None, ada) == Some(ItemKind::Rifle)
    });
    let mut shots = 0;
    while stall(&mut harness, None).is_some_and(|(.., stall)| stall.stage == Stage::Open) {
        shots += 1;
        assert!(shots < 20, "it takes any shot");
        harness.press(a, armed, Actions::USE);
    }
    assert!(shots > 1, "a single shot broke it");
    assert!(!is_open(&mut harness, None));

    // It sells nothing more, shuts, and goes away.
    buy_nothing(&mut harness, a, ada);
    harness.run_until_within(Duration::from_secs(12), "A to see it leave, shut", |h| {
        stall(h, Some(a)).is_some_and(|(place, doors, stall)| {
            stall.stage == Stage::Broken && place.speed != 0.0 && doors.sides == [0.0; 2]
        })
    });
    harness.run_until_within(Duration::from_secs(40), "A to see it gone", |h| {
        stall(h, Some(a)).is_none()
    });

    // The telephone is busy, as long as it is repaired: over a restart too.
    harness.server.world_mut().write_message(AppExit::Success);
    harness.run_for(Duration::from_millis(300));
    harness.restart(Map::empty(Vec2::splat(10.0)), &folder);
    harness.run_until("A to be back", |h| {
        let peer = h.peer_id(a);
        peer.is_some_and(|peer| h.client_player(a, peer).is_some())
    });
    let ada = harness.peer_id(a).unwrap();
    call(&mut harness, a, ada);
    harness.run_until("A to hear it is busy", |h| {
        tone(h, Some(a)) == Some(Tone::Busy)
    });
    harness.run_until("A to hang up", |h| tone(h, Some(a)).is_none());
    assert_eq!(stall(&mut harness, None), None);

    // Then another one answers.
    console::run(harness.server.world_mut(), "merchant ada");
    harness.run_until("A to see another merchant", |h| {
        stall(h, Some(a)).is_some_and(|(.., stall)| stall.look == first.look + 1)
    });
    drop(harness);
    std::fs::remove_dir_all(folder).unwrap();
}

/// Has the player press on what the broken merchant still shows: nothing is sold.
fn buy_nothing(h: &mut Harness, client: usize, peer: PeerId) {
    let before = parts(h, None, peer);
    buy(h, client, peer, KIT);
    assert_eq!(parts(h, None, peer), before);
    h.send(client, PlayerInput::default());
}
