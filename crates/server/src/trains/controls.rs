//! What drivers work in the trains' cars (see [`sukid_shared::train::Control`]): the brake, put on or let
//! off on every car of the train at once, whichever lever was thrown; the horns, all those the train has on
//! its cars' fronts sounding together; and its end doors' handles, which only turn.

use super::Block;
use crate::npcs::Noise;
use bevy::prelude::*;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::Position;
use sukid_shared::train::{Blasts, Car, CarControls, CarPlace, Control, is_seated};

/// How long a blast of a horn lasts, in seconds: pressed again before, its button does nothing more.
const BLAST: f32 = 2.0;
/// How far a horn is heard by creatures, in meters: further than anything else.
const HORN: f32 = 110.0;
/// And the brakes locking a train's wheels.
const BRAKES: f32 = 45.0;
/// Slower than this, they lock without a sound, in meters per second.
const ROLLING: f32 = 1.0;

/// A player works a control of a car.
#[derive(Message, Clone, Copy, Debug)]
pub(crate) struct Worked {
    pub car: Entity,
    pub control: Control,
}

/// Until when a horn sounds, in seconds since the server started.
#[derive(Component, Default)]
pub(super) struct Sounding(f32);

/// Every horn is ready to sound.
pub(super) fn fit_horns(
    horns: Query<(Entity, &PropKind), Added<PropKind>>,
    mut commands: Commands,
) {
    for (horn, _) in horns.iter().filter(|(_, kind)| **kind == PropKind::Horn) {
        commands
            .entity(horn)
            .insert((Blasts::default(), Sounding::default()));
    }
}

pub(super) fn work_controls(
    time: Res<Time<Fixed>>,
    mut worked: MessageReader<Worked>,
    blocks: Query<&Block>,
    mut cars: Query<(&Car, &CarPlace, &mut CarControls)>,
    mut horns: Query<(&PropKind, &Position, &mut Blasts, &mut Sounding)>,
    mut noises: MessageWriter<Noise>,
) {
    for Worked { car, control } in worked.read() {
        let Ok((&car, place, mut controls)) = cars.get_mut(*car) else {
            continue;
        };
        let place = *place;
        let is_coupled = |other: &Car| {
            let block = blocks.iter().find(|block| block.index_of(car).is_some());
            *other == car || block.is_some_and(|block| block.index_of(*other).is_some())
        };
        match *control {
            Control::EndDoor(end) => {
                controls.tried[end] = controls.tried[end].wrapping_add(1);
            }
            Control::Brake(_) => {
                let brake = !controls.brake;
                for (other, _, mut controls) in &mut cars {
                    if is_coupled(other) && controls.brake != brake {
                        controls.brake = brake;
                    }
                }
                if brake && place.speed.abs() > ROLLING {
                    noises.write(Noise {
                        at: place.position,
                        reach: BRAKES,
                    });
                }
            }
            Control::Button(end) => {
                controls.pressed[end] = controls.pressed[end].wrapping_add(1);
                let now = time.elapsed_secs();
                for (kind, at, mut blasts, mut sounding) in &mut horns {
                    let is_ready = now >= sounding.0
                        && cars.iter().any(|(other, place, _)| {
                            is_coupled(other) && is_seated(place.kind, *kind, place.to_local(at.0))
                        });
                    if !is_ready {
                        continue;
                    }
                    sounding.0 = now + BLAST;
                    blasts.0 = blasts.0.wrapping_add(1);
                    noises.write(Noise {
                        at: at.0,
                        reach: HORN,
                    });
                }
            }
        }
    }
}
