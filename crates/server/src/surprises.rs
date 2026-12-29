//! What players don't expect up in the streets:
//!
//! - a parked car hit or pushed sounds its horn a while, and wakes the neighbourhood ([`Alarm`]);
//! - somewhere, someone's radio still calls ([`Calling`]), its supplies beside it: the dead hear it
//!   too, and stand around;
//! - now and then the power is cut, every lamp out (see [`Blackout`]), and something comes;
//! - a strongbox opens for whoever beats it long enough, or blows it up, both heard from afar
//!   (see [`crate::explosions`]).
//!
//! None but the strongboxes, which the map places, on a server without zombies.

use crate::explosions::{Burst, Wear};
use crate::npcs::{Noise, Pack, somewhere_open};
use crate::props::PropSpawn;
use crate::settings::ServerSettings;
use avian3d::prelude::LinearVelocity;
use bevy::prelude::*;
use lightyear::prelude::*;
use serde::{Deserialize, Serialize};
use sukid_shared::arena::Arena;
use sukid_shared::blackout::Blackout;
use sukid_shared::city::rng::Rng;
use sukid_shared::decorations::{Calling, DecorationKind};
use sukid_shared::items::ItemKind;
use sukid_shared::life::Life;
use sukid_shared::npc::NpcKind;
use sukid_shared::pickups::PickupKind;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{PlayerId, Position};
use sukid_shared::vehicles::{Alarm, VehicleKind, Wrecked};

/// How long an alarm sounds, in seconds, and how far it is heard, in meters.
const ALARM_TIME: f32 = 20.0;
const ALARM_REACH: f32 = 80.0;
/// A car moved faster than this, in meters per second, sounds its alarm, once parked for a while,
/// in seconds.
const JOLT: f32 = 0.3;
const PARKED: f32 = 3.0;
/// How often a radio is heard, in seconds, how far, and how far it is moved before it falls
/// silent, in meters.
const CALL_EVERY: f32 = 5.0;
const CALL_REACH: f32 = 28.0;
const MOVED: f32 = 0.6;
/// How long players are up in the streets between two blackouts, in seconds, and how long one lasts.
const BETWEEN_BLACKOUTS: (f32, f32) = (240.0, 420.0);
const BLACKOUT: f32 = 28.0;

pub(crate) fn plugin(app: &mut App) {
    let mut rng = Rng::new(rand::random());
    app.insert_resource(Blackouts {
        until: rng.range(BETWEEN_BLACKOUTS.0, BETWEEN_BLACKOUTS.1),
        left: 0.0,
    });
    let zombies = |settings: Res<ServerSettings>| settings.npcs.of(NpcKind::Zombie) > 0;
    app.add_systems(Startup, leave_a_radio.run_if(zombies));
    app.add_systems(Startup, |mut commands: Commands| {
        commands.spawn((
            Name::new("Blackout"),
            Blackout::default(),
            Replicate::to_clients(NetworkTarget::All),
        ));
    });
    app.add_systems(FixedUpdate, open_strongboxes);
    app.add_systems(
        FixedUpdate,
        (park, sound_alarms, call, cut_the_power)
            .run_if(resource_exists::<Arena>)
            .run_if(zombies),
    );
}

/// A car with an alarm: how long it has stood still and how worn down it was, and how long its alarm
/// still sounds, in seconds.
#[derive(Component, Default, Debug)]
struct Parked {
    still: f32,
    worn: f32,
    sounding: f32,
}

fn park(vehicles: Query<(Entity, &PropKind), Added<PropKind>>, mut commands: Commands) {
    for (vehicle, kind) in &vehicles {
        if *kind == PropKind::Vehicle(VehicleKind::Zhiguli) {
            commands.entity(vehicle).insert(Parked::default());
        }
    }
}

fn sound_alarms(
    time: Res<Time<Fixed>>,
    wear: Res<Wear>,
    mut cars: Query<(
        Entity,
        &Position,
        &LinearVelocity,
        Has<Wrecked>,
        &mut Parked,
    )>,
    mut noises: MessageWriter<Noise>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    for (car, at, velocity, wrecked, mut parked) in &mut cars {
        let worn = wear.of(car);
        let hit = worn > parked.worn;
        parked.worn = worn;
        if parked.sounding > 0.0 {
            // Heard again every second.
            if parked.sounding.fract() < dt {
                noises.write(Noise {
                    at: at.0,
                    reach: ALARM_REACH,
                });
            }
            parked.sounding -= dt;
            if parked.sounding <= 0.0 || wrecked {
                *parked = Parked { worn, ..default() };
                commands.entity(car).remove::<Alarm>();
            }
            continue;
        }
        let speed = velocity.length();
        if !wrecked && parked.still > PARKED && (hit || speed > JOLT) {
            parked.sounding = ALARM_TIME;
            commands.entity(car).insert(Alarm);
        }
        parked.still = match speed < JOLT / 3.0 {
            true => parked.still + dt,
            false => 0.0,
        };
    }
}

/// Where a radio calls from.
#[derive(Component, Debug)]
pub(crate) struct LeftAt(pub(crate) Vec3);

/// Puts the radio somewhere in the streets, and what its owner had beside it.
fn leave_a_radio(arena: Res<Arena>, mut commands: Commands) {
    let mut rng = Rng::new(rand::random());
    let Some(camp) = somewhere_open(&arena, &mut rng) else {
        return;
    };
    info!("A radio calls from {camp}");
    let laid = |kind: PropKind, aside: Vec3| {
        let half = kind.definition().shape.size().y / 2.0;
        let feet = camp + aside;
        PropSpawn::new(
            kind,
            feet.with_y(arena.ground(feet + Vec3::Y) + half + 0.02),
        )
    };
    let radio = laid(PropKind::Decoration(DecorationKind::Radio), Vec3::ZERO);
    let at = radio.position;
    commands.spawn((radio.bundle(), Calling, LeftAt(at)));
    for (kind, aside) in [
        (PropKind::Pickup(PickupKind::FirstAid), Vec3::X * 0.8),
        (PropKind::Pickup(PickupKind::Ammo), Vec3::NEG_X * 0.8),
        (PropKind::Item(ItemKind::Pistol), Vec3::Z * 0.8),
    ] {
        commands.spawn(laid(kind, aside).bundle());
    }
}

/// The radio is heard until someone moves it.
fn call(
    time: Res<Time<Fixed>>,
    radios: Query<(Entity, &Position, &LeftAt), With<Calling>>,
    mut noises: MessageWriter<Noise>,
    mut commands: Commands,
) {
    let beat = time.elapsed_secs() % CALL_EVERY < time.delta_secs();
    for (radio, at, left) in &radios {
        if at.distance(left.0) > MOVED {
            commands.entity(radio).remove::<(Calling, LeftAt)>();
        } else if beat {
            noises.write(Noise {
                at: at.0,
                reach: CALL_REACH,
            });
        }
    }
}

/// When the power is next cut, and for how long it still is, in seconds. The first only counts
/// while someone is up in the streets.
#[derive(Resource, Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Blackouts {
    pub until: f32,
    left: f32,
}

fn cut_the_power(
    time: Res<Time<Fixed>>,
    arena: Res<Arena>,
    mut blackouts: ResMut<Blackouts>,
    players: Query<(&Position, &Life), With<PlayerId>>,
    mut cut: Query<&mut Blackout>,
    mut packs: MessageWriter<Pack>,
) {
    let dt = time.delta_secs();
    let outside = players
        .iter()
        .find(|(at, life)| life.is_alive() && !arena.is_underground(at.0));
    if blackouts.left > 0.0 {
        blackouts.left -= dt;
    } else if let Some((at, _)) = outside {
        blackouts.until -= dt;
        if blackouts.until <= 0.0 {
            let mut rng = Rng::new(rand::random());
            *blackouts = Blackouts {
                until: rng.range(BETWEEN_BLACKOUTS.0, BETWEEN_BLACKOUTS.1),
                left: BLACKOUT,
            };
            packs.write(Pack {
                around: at.0,
                count: 1 + 2 * players.iter().count(),
            });
        }
    }
    for mut cut in &mut cut {
        cut.set_if_neq(Blackout(blackouts.left > 0.0));
    }
}

/// What a strongbox kept falls where it stood.
fn open_strongboxes(mut opened: MessageReader<Burst>, mut commands: Commands) {
    for Burst(at) in opened.read() {
        for (index, kind) in [
            PropKind::Item(ItemKind::Rifle),
            PropKind::Pickup(PickupKind::Ammo),
            PropKind::Pickup(PickupKind::Ammo),
            PropKind::Pickup(PickupKind::FirstAid),
        ]
        .into_iter()
        .enumerate()
        {
            let aside = Quat::from_rotation_y(index as f32 * 1.6) * Vec3::X * 0.35;
            commands.spawn(PropSpawn::new(kind, *at + aside).bundle());
        }
    }
}
