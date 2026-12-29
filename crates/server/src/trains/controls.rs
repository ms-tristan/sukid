//! What drivers work in the trains' cars (see [`sukid_shared::train::Control`]): the brake, put on or let
//! off on every car of the train at once, whichever lever was thrown; the horns, all those the train has on
//! its cars' fronts sounding together; its end doors' handles, which only turn; and the couplers' levers,
//! which part it in two.

use super::{Block, Line, Run, Train};
use crate::npcs::Noise;
use bevy::prelude::*;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::Position;
use sukid_shared::train::rail::{self, Track};
use sukid_shared::train::{Blasts, Car, CarControls, CarPlace, Control, is_seated};

/// How long a blast of a horn lasts, in seconds: pressed again before, its button does nothing more.
const BLAST: f32 = 2.0;
/// How far a horn is heard by creatures, in meters: further than anything else.
const HORN: f32 = 110.0;
/// And the brakes locking a train's wheels, and a coupler letting go.
const BRAKES: f32 = 45.0;
const LETS_GO: f32 = 35.0;
/// How fast the two halves of a train let go of each other, in meters per second: its buffers were pressed.
const PARTING: f32 = 0.35;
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
            // See `uncouple`.
            Control::Coupler(_) => {}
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

/// The two trains `block` makes once parted behind its `ahead`th train from the front, each where it stands,
/// the front one first. None if there is nothing to part there.
fn parted(rails: &Track, block: &Block, ahead: usize) -> Option<[Block; 2]> {
    let (front, rear) = block.trains.split_at_checked(ahead)?;
    if front.is_empty() || rear.is_empty() {
        return None;
    }
    let half = block.half();
    let part = |trains: &[Train], way: f32| {
        let part = Block {
            trains: trains.to_vec(),
            ..block.clone()
        };
        let by = (half - part.half()) * way;
        Block {
            run: Run {
                middle: rail::moved(rails, block.run.middle, by),
                speed: block.run.speed + PARTING * way,
            },
            ..part
        }
    };
    Some([part(front, 1.0), part(rear, -1.0)])
}

/// A coupler's lever lets go of the train it holds: each half goes on by itself.
pub(super) fn uncouple(
    line: Res<Line>,
    mut worked: MessageReader<Worked>,
    mut blocks: Query<&mut Block>,
    cars: Query<(&Car, &CarPlace)>,
    mut noises: MessageWriter<Noise>,
    mut commands: Commands,
) {
    for Worked { car, control } in worked.read() {
        let (Control::Coupler(end), Ok((car, place))) = (control, cars.get(*car)) else {
            continue;
        };
        let Some(mut block) = blocks
            .iter_mut()
            .find(|block| block.index_of(*car).is_some())
        else {
            continue;
        };
        let Some(index) = (block.trains.iter()).position(|train| train.id == car.train) else {
            continue;
        };
        // Behind it, or behind the one ahead of it.
        let ahead = if *end == 0 { index + 1 } else { index };
        let Some([front, rear]) = parted(&line, &block, ahead) else {
            continue;
        };
        *block = front;
        commands.spawn((Name::new("Train"), rear));
        noises.write(Noise {
            at: place.position,
            reach: LETS_GO,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sukid_shared::city::tunnel::Stretch;
    use sukid_shared::train::CarKind;
    use sukid_shared::train::rail::RailPlace;

    #[test]
    fn a_train_parted_stands_where_it_stood_in_two() {
        let rails = Track::new(vec![Stretch {
            start: Vec3::ZERO,
            yaw: 0.0,
            length: 400.0,
            bend: 0.0,
        }]);
        let train = |id, kind| Train { id, cars: 1, kind };
        let block = Block {
            trains: vec![
                train(3, CarKind::Metro),
                train(1, CarKind::Flat),
                train(2, CarKind::Handcar),
            ],
            run: Run {
                middle: RailPlace {
                    stretch: 0,
                    along: 200.0,
                },
                speed: 1.0,
            },
            hung: 0.0,
        };
        let stood: Vec<_> = block.places(&rails).collect();
        for ahead in [1, 2] {
            let [front, rear] = parted(&rails, &block, ahead).unwrap();
            assert_eq!((front.trains.len(), rear.trains.len()), (ahead, 3 - ahead));
            let now = front.places(&rails).chain(rear.places(&rails));
            for ((car, was), (other, is)) in stood.iter().zip(now) {
                assert_eq!(*car, other);
                assert!(was.position.distance(is.position) < 1e-3, "{car:?}");
            }
            // Away from each other, so that they don't couple again at once.
            assert!(front.run.speed > block.run.speed && rear.run.speed < block.run.speed);
        }
        assert!(parted(&rails, &block, 0).is_none() && parted(&rails, &block, 3).is_none());
    }
}
