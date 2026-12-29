//! What the streets hide: a car's alarm, a strongbox beaten open, a radio calling, the power cut;
//! the samovar's warmth; and the monster that hears it all.

use avian3d::prelude::LinearVelocity;
use bevy::prelude::*;
use core::time::Duration;
use sukid_server::{Blackouts, Population};
use sukid_shared::blackout::Blackout;
use sukid_shared::decorations::{Calling, DecorationKind};
use sukid_shared::map::{Creature, Map, Placement};
use sukid_shared::npc::NpcKind;
use sukid_shared::pack::MapPack;
use sukid_shared::pickups::PickupKind;
use sukid_shared::player::MAX_HEALTH;
use sukid_shared::pose::Pose;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Actions, Health, Orientation, PlayerInput};
use sukid_shared::vehicles::{Alarm, VehicleKind};

use crate::harness::Harness;

const CAR: PropKind = PropKind::Vehicle(VehicleKind::Zhiguli);
const RADIO: PropKind = PropKind::Decoration(DecorationKind::Radio);

/// Open ground where players appear in the middle, with `props` on it, and a zombie somewhere.
fn yard(props: Vec<Placement>) -> Harness {
    let mut map = Map::empty(Vec2::splat(60.0));
    map.spawns = vec![Pose::at(Vec3::ZERO)];
    map.props = props;
    let one = Population::none().with(NpcKind::Zombie, 1);
    Harness::with(None, one, MapPack::of(map))
}

/// How many entities have `T`, as `client` or the server sees it.
fn count<T: Component>(harness: &mut Harness, client: Option<usize>) -> usize {
    let world = harness.world_mut(client);
    world.query::<&T>().iter(world).count()
}

#[test]
fn a_parked_car_pushed_sounds_its_alarm_a_while() {
    let height = VehicleKind::Zhiguli.size().y;
    let parked = Vec3::new(0.0, height / 2.0 + 0.02, -8.0);
    let mut harness = yard(vec![Placement::new(CAR, parked, 0.0)]);
    let (a, _) = harness.join();
    harness.run_for(Duration::from_secs(4));
    assert_eq!(
        count::<Alarm>(&mut harness, None),
        0,
        "settling isn't theft"
    );

    let (car, _) = harness.props(None, CAR)[0];
    let mut body = harness.server.world_mut().entity_mut(car);
    body.insert(LinearVelocity(Vec3::X * 2.0));
    harness.run_until("A to know of the alarm", |h| {
        count::<Alarm>(h, Some(a)) == 1
    });
    harness.run_until_within(Duration::from_secs(25), "the alarm to stop", |h| {
        count::<Alarm>(h, Some(a)) == 0
    });
}

#[test]
fn a_strongbox_beaten_long_enough_opens() {
    let at = Vec3::new(0.0, 0.5, -1.3);
    let mut harness = yard(vec![Placement::new(PropKind::Strongbox, at, 0.0)]);
    let (a, peer) = harness.join();
    harness.run_until("A to see the strongbox", |h| {
        !h.props(Some(a), PropKind::Strongbox).is_empty()
    });
    let ammo = PropKind::Pickup(PickupKind::Ammo);
    let before = harness.props(None, ammo).len();
    // With bare hands: it takes a while, and its noise.
    let mut blows = 0;
    while !harness.props(None, PropKind::Strongbox).is_empty() {
        let (_, box_at) = harness.props(None, PropKind::Strongbox)[0];
        let aim = harness.aiming_at(a, peer, box_at);
        harness.press(a, aim, Actions::STRIKE);
        harness.run_for(Duration::from_millis(500));
        blows += 1;
        assert!(blows < 60, "it never opens");
    }
    assert!(blows > 8, "open after {blows} blows");
    harness.run_until("A to see what it kept", |h| {
        h.props(Some(a), ammo).len() > before
    });
}

#[test]
fn a_radio_calls_from_somewhere_until_moved() {
    let mut harness = yard(Vec::new());
    let (a, _) = harness.join();
    harness.run_until("A to hear of the radio", |h| {
        count::<Calling>(h, Some(a)) == 1 && h.props(Some(a), RADIO).len() == 1
    });
    let (radio, _) = harness.props(None, RADIO)[0];
    let mut body = harness.server.world_mut().entity_mut(radio);
    body.insert(LinearVelocity(Vec3::new(3.0, 3.0, 0.0)));
    harness.run_until("the radio to fall silent", |h| {
        count::<Calling>(h, Some(a)) == 0
    });
}

#[test]
fn the_power_is_cut_while_players_are_up_and_a_pack_comes() {
    let mut harness = yard(Vec::new());
    let (a, _) = harness.join();
    let dark = |h: &mut Harness| {
        let world = h.world_mut(Some(a));
        world.query::<&Blackout>().iter(world).any(|cut| cut.0)
    };
    harness.run_for(Duration::from_millis(500));
    assert!(!dark(&mut harness));
    harness.server.world_mut().resource_mut::<Blackouts>().until = 0.1;
    harness.run_until("A to be in the dark", dark);
    harness.run_until("the pack to come", |h| {
        h.creatures(Some(a), NpcKind::Zombie).len() == 4
    });
}

#[test]
fn a_samovar_standing_warms_who_is_by_it() {
    let at = Vec3::new(0.0, 0.54, -1.5);
    let mut harness = yard(vec![Placement::new(PropKind::Samovar, at, 0.0)]);
    let (a, peer) = harness.join();
    harness.run_until("A to see the samovar", |h| {
        !h.props(Some(a), PropKind::Samovar).is_empty()
    });
    let hurt = |h: &mut Harness| {
        let (player, _) = h.server_player(peer).unwrap();
        let mut player = h.server.world_mut().entity_mut(player);
        player.insert(Health::new(MAX_HEALTH / 2.0));
    };
    hurt(&mut harness);
    harness.run_for(Duration::from_millis(3500));
    let warmed = harness.server_health(peer).unwrap();
    assert!(warmed > MAX_HEALTH / 2.0, "{warmed}");

    // Tipped over, it's cold.
    let (samovar, _) = harness.props(None, PropKind::Samovar)[0];
    let lying = Quat::from_rotation_x(core::f32::consts::FRAC_PI_2);
    let mut body = harness.server.world_mut().entity_mut(samovar);
    body.insert((avian3d::prelude::Rotation(lying), Orientation(lying)));
    harness.run_for(Duration::from_millis(1100));
    hurt(&mut harness);
    harness.run_for(Duration::from_millis(2500));
    assert_eq!(harness.server_health(peer), Some(MAX_HEALTH / 2.0));
}

#[test]
fn the_listener_hears_who_runs_and_not_who_creeps() {
    let mut map = Map::empty(Vec2::splat(60.0));
    map.spawns = vec![Pose::at(Vec3::new(0.0, 0.0, 10.0))];
    map.creatures = vec![Creature::new(NpcKind::Listener, Vec2::ZERO, 0.0)];
    let mut harness = Harness::with_map(map);
    let (a, peer) = harness.join();
    harness.run_until("A to see the Listener", |h| {
        h.creatures(Some(a), NpcKind::Listener).len() == 1
    });
    let of = |h: &mut Harness| h.creatures(None, NpcKind::Listener)[0].1;
    let home = of(&mut harness);
    // Crouched, across its room.
    let creep = PlayerInput::new(Vec2::X, Actions::CROUCH);
    harness.send(a, creep);
    harness.run_for(Duration::from_secs(2));
    assert!(of(&mut harness).distance(home) < 0.5, "it heard A creep");
    // Running, it comes and strikes.
    harness.send(a, PlayerInput::new(Vec2::X, Actions::RUN));
    harness.run_for(Duration::from_millis(600));
    harness.send(a, PlayerInput::default());
    harness.run_until_within(Duration::from_secs(8), "the Listener to strike A", |h| {
        h.server_health(peer) < Some(MAX_HEALTH)
    });
}
