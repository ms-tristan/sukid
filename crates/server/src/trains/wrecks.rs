//! What others left on the rails of a journey (see [`sukid_shared::city::tunnel::network`]), and what a crew
//! makes of it: the pieces on them are bolted, and come off held long enough, with a noise; a car coupled to a
//! train that has power comes back to life, and one with walls is where its crew lives from then on.

use super::{Block, Home};
use crate::npcs::Noise;
use crate::props::PropSpawn;
use bevy::prelude::*;
use lightyear::prelude::input::native::ActionState;
use sukid_shared::battery::{Charge, Supply};
use sukid_shared::life::Life;
use sukid_shared::player;
use sukid_shared::props::{PropCaster, PropKind};
use sukid_shared::protocol::{Actions, PlayerId, PlayerInput, Position, Stance};
use sukid_shared::train::rail::{self, RailPlace, Track};
use sukid_shared::train::{self, Bolted, Car, CarDoors, CarKind, CarPlace};
use sukid_shared::uses::SwitchedOff;

/// How long a piece takes to unbolt, in seconds, how many times the wrench is heard meanwhile, and how far by
/// creatures, in meters.
const UNBOLTS: f32 = 4.0;
const TURNS: f32 = 6.0;
const HEARD: f32 = 28.0;
/// What is left in the battery of the wagon whose headlamp still shines.
const LEFT: f32 = 0.4;
/// How far the track goes on ahead of a car whose headlamp looks down it, in meters.
const AHEAD: f32 = 12.0;
/// Which windows of a dead car are broken, and how far its doors on a side were forced.
const BROKEN: u32 = 0b0010_0100_0001;
const FORCED: f32 = 0.6;

/// How the doors of a car of a `kind`, left for dead, are.
pub(super) fn doors(kind: CarKind) -> CarDoors {
    match kind {
        CarKind::Metro => CarDoors {
            broken: BROKEN,
            ..CarDoors::sides([FORCED, 0.0])
        },
        CarKind::Handcar | CarKind::Flat => CarDoors::default(),
    }
}

/// Puts on the car at `place`, left with its middle at `middle`, what is still on it.
pub(super) fn dress(commands: &mut Commands, rails: &Track, middle: RailPlace, place: CarPlace) {
    let on = |kind: PropKind, seat: Transform| {
        let spawn = PropSpawn {
            orientation: place.rotation() * seat.rotation,
            ..PropSpawn::new(kind, place.to_world(seat.translation))
        };
        spawn.bundle()
    };
    let seats = |kind| train::seats(place.kind, kind);
    match place.kind {
        // Dead: nothing is left in it.
        CarKind::Metro => {}
        // Another crew's: its battery is gone, and its pump with it.
        CarKind::Handcar => {
            for kind in [PropKind::Side, PropKind::Horn] {
                for seat in seats(kind) {
                    commands.spawn((on(kind, seat), Bolted::default()));
                }
            }
        }
        CarKind::Flat => {
            // Back the way a crew comes from.
            let ahead = rail::reached(rails, middle, AHEAD).is_some();
            let lamp = seats(PropKind::Headlamp).find(|seat| (seat.translation.x > 0.0) == ahead);
            if let Some(seat) = lamp {
                commands.spawn((on(PropKind::Headlamp, seat), Bolted::default()));
            }
            if let Some(seat) = seats(PropKind::Battery).next() {
                commands.spawn((on(PropKind::Battery, seat), Charge(LEFT)));
            }
        }
    }
}

/// Players holding the pick-up button on a bolted piece loosen it, together all the faster.
pub(super) fn unbolt(
    time: Res<Time<Fixed>>,
    caster: PropCaster,
    players: Query<(&ActionState<PlayerInput>, &Position, &Stance, &Life), With<PlayerId>>,
    mut pieces: Query<(&Position, &mut Bolted)>,
    mut noises: MessageWriter<Noise>,
    mut commands: Commands,
) {
    for (input, feet, stance, life) in &players {
        if !life.is_alive() || !input.0.actions().contains(Actions::PICK_UP) {
            continue;
        }
        let eye = player::eye_position(feet.0, *stance);
        let Some(hit) = caster.target(eye, input.0.aim()) else {
            continue;
        };
        let Ok((at, mut bolted)) = pieces.get_mut(hit.entity) else {
            continue;
        };
        let before = bolted.0;
        bolted.0 += time.delta_secs() / UNBOLTS;
        if (before * TURNS).floor() < (bolted.0 * TURNS).floor() {
            noises.write(Noise {
                at: at.0,
                reach: HEARD,
            });
        }
        if bolted.0 >= 1.0 {
            commands.entity(hit.entity).try_remove::<Bolted>();
        }
    }
}

/// A headlamp shines on a car that has power, and falters as its batteries drain, as its own lamps do; off
/// it, it is out.
#[allow(clippy::type_complexity)]
pub(super) fn light(
    cars: Query<(&CarPlace, &Supply), (With<Car>, Without<SwitchedOff>)>,
    lamps: Query<(
        Entity,
        &PropKind,
        &Position,
        Has<SwitchedOff>,
        Option<&Supply>,
    )>,
    mut commands: Commands,
) {
    for (lamp, kind, at, is_off, shown) in &lamps {
        if *kind != PropKind::Headlamp {
            continue;
        }
        let supply = (cars.iter())
            .find(|(place, _)| train::is_seated(place.kind, *kind, place.to_local(at.0)))
            .map(|(_, supply)| *supply);
        let mut lamp = commands.entity(lamp);
        match supply {
            Some(supply) => {
                if is_off {
                    lamp.remove::<SwitchedOff>();
                }
                if shown != Some(&supply) {
                    lamp.insert(supply);
                }
            }
            None if !is_off => {
                lamp.insert(SwitchedOff);
            }
            None => {}
        }
    }
}

/// The crew of a train without walls lives in a car that has some, as soon as one of theirs has power: there
/// they wake, and come back.
pub(super) fn move_in(
    mut home: ResMut<Home>,
    blocks: Query<&Block>,
    cars: Query<(&Car, &CarPlace, Has<SwitchedOff>, Has<Supply>)>,
) {
    let Some(block) = blocks.iter().find(|block| block.has(*home)) else {
        return;
    };
    let is_open =
        (cars.iter()).any(|(car, place, ..)| home.0 == Some(*car) && !place.kind.is_closed());
    let better = (cars.iter()).find(|(car, place, is_flat, is_known)| {
        place.kind.is_closed() && !is_flat && *is_known && block.index_of(**car).is_some()
    });
    if let Some((car, ..)) = better.filter(|_| is_open) {
        info!("The crew moves into a car with walls");
        home.0 = Some(*car);
    }
}
