//! The trains: the server puts one entity per car of every train the arena stands on the rails
//! (see [`sukid_shared::train`]), moves them along the track as players pull them by hand (see
//! [`motion`]), opens and closes their doors for the players who use them, and slides them, never
//! shutting them on a body in the doorway.
//!
//! A player grabs a car as it grabs a prop (see [`crate::grabs`]): by the point it aims at, which
//! it then pulls towards where it aims, with its strength. What goes along the track moves the
//! train, a heavy one.
//!
//! A car is a kinematic body of the physics simulation, moved by its velocity, so props bump into
//! it, lie on its floor and ride it; players and creatures meet it through the movement rules. Its
//! doors only open while it stands still, and it only moves with every door shut: who is in a car
//! stays in it while it moves.

use crate::grabs::{Holders, SLIP_DISTANCE, held_by};
use avian3d::prelude::{
    AngularVelocity, Collider, LinearVelocity, Position as BodyPosition, RigidBody,
    Rotation as BodyRotation,
};
use bevy::prelude::*;
use lightyear::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::life::Life;
use sukid_shared::obstacles;
use sukid_shared::player::PlayerMovementSystems;
use sukid_shared::player::STRENGTH;
use sukid_shared::props::Grabbed;
use sukid_shared::protocol::{FramePosition, HorizontalVelocity, PlayerId, Position, Stance};
use sukid_shared::train::motion::{self, Run};
use sukid_shared::train::rail;
use sukid_shared::train::{self, Car, CarDoors, CarPlace, SHUT, Side};

/// Where the server slides a car's doors to, on each side: 0 shut, 1 open.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct DoorTargets([f32; 2]);

/// How fast a train held near where its holder wants it closes the gap, per meter left.
const SETTLE_RATE: f32 = 2.0;
/// How long a player takes to put its strength into a train's speed, in seconds.
const GRIP_RESPONSE: f32 = 0.06;

/// Where a player grabbed a car, in the car's frame: the point it pulls.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(crate) struct Grip(pub(crate) Vec3);

/// A train as it runs: which one (see [`Car::train`]), how many cars it has, where it is on the
/// track and how fast it goes. Only the server knows it: clients see its cars.
#[derive(Component, Clone, Copy, Debug)]
struct Train {
    id: u16,
    cars: u8,
    run: Run,
}

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(
        PreUpdate,
        park_trains.run_if(resource_exists_and_changed::<Arena>),
    );
    app.add_systems(
        FixedUpdate,
        (
            run_trains
                .before(PlayerMovementSystems)
                .run_if(resource_exists::<Arena>),
            slide_doors.after(PlayerMovementSystems),
        ),
    );
}

/// One entity per car of every train of the arena, its doors shut, and one for each train.
fn park_trains(
    arena: Res<Arena>,
    parked: Query<Entity, Or<(With<Car>, With<Train>)>>,
    mut commands: Commands,
) {
    for entity in &parked {
        commands.entity(entity).despawn();
    }
    for (id, &(middle, cars)) in arena.trains().iter().enumerate() {
        let Ok(id) = u16::try_from(id) else {
            warn!("the map has more trains than the game can tell apart: the last ones stay away");
            break;
        };
        commands.spawn((
            Name::new("Train"),
            Train {
                id,
                cars,
                run: Run { middle, speed: 0.0 },
            },
        ));
        let train = id;
        for (index, place) in rail::train_places(arena.rails(), middle, cars)
            .iter()
            .enumerate()
        {
            let Ok(index) = u8::try_from(index) else {
                break;
            };
            commands.spawn((
                Name::new("Car"),
                Car { train, index },
                *place,
                CarDoors::default(),
                DoorTargets::default(),
                Replicate::to_clients(NetworkTarget::All),
                InterpolationTarget::to_clients(NetworkTarget::All),
                RigidBody::Kinematic,
                train::body(CarDoors::default()),
                BodyPosition(place.position),
                BodyRotation(place.rotation()),
            ));
        }
    }
}

/// What a player using a car's doors on `side` does to them: opens them if they're shut, shuts
/// them otherwise. A car on the move keeps them shut (and one with doors open doesn't move).
pub(crate) fn use_car_doors(doors: CarDoors, targets: &mut DoorTargets, side: Side, moving: bool) {
    let target = &mut targets.0[side as usize];
    *target = if doors.side(side) < SHUT && *target == 0.0 && !moving {
        1.0
    } else {
        0.0
    };
}

/// Whether a car moved since the last tick: its place changed after it was put there.
pub(crate) fn is_moving(place: &Ref<CarPlace>) -> bool {
    place.is_changed() && !place.is_added()
}

/// Moves every train with every door shut along the track, as the players who grabbed its cars
/// pull it (see [`motion`]), and its cars' bodies with it: by their velocities, so that what lies
/// in them rides along. A grip lets go as a prop's does.
#[allow(clippy::type_complexity)]
fn run_trains(
    time: Res<Time<Fixed>>,
    arena: Res<Arena>,
    mut trains: Query<&mut Train>,
    mut cars: Query<(
        (Entity, &Car),
        &mut CarPlace,
        &CarDoors,
        &DoorTargets,
        (Option<&Grabbed>, Option<&Grip>),
        &mut BodyPosition,
        &mut BodyRotation,
        &mut LinearVelocity,
        &mut AngularVelocity,
    )>,
    holders: Holders,
    riders: Query<(&PlayerId, &FramePosition, &HorizontalVelocity)>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    for mut train in &mut trains {
        let mass = f32::from(train.cars) * motion::CAR_MASS;
        let mut shut = true;
        let mut force = 0.0;
        for ((entity, car), place, doors, targets, grip, ..) in &cars {
            if car.train != train.id {
                continue;
            }
            shut &= doors.0 == [0.0; 2] && targets.0 == [0.0; 2];
            let (Some(grabbed), Some(grip)) = grip else {
                continue;
            };
            let point = place.to_world(grip.0);
            // Nobody pulls a train it rides.
            let walker = riders
                .iter()
                .find(|(id, frame, _)| id.0 == grabbed.by && frame.car.is_none());
            let Some(((eye, direction), (.., walking))) = held_by(grabbed.by, &holders)
                .filter(|(eye, _)| eye.distance(point) <= SLIP_DISTANCE)
                .zip(walker)
            else {
                commands.entity(entity).try_remove::<(Grabbed, Grip)>();
                continue;
            };
            let along = place.rotation() * Vec3::X;
            let offset = (eye + direction * grabbed.distance - point).dot(along);
            let pace = walking.0.dot(Vec2::new(along.x, along.z));
            force += hand_force(mass, offset, train.run.speed, pace);
        }
        let run = if shut {
            motion::advanced(
                arena.rails(),
                arena.stops(),
                train.cars,
                train.run,
                force,
                dt,
            )
        } else {
            Run {
                speed: 0.0,
                ..train.run
            }
        };
        train.run = run;
        let places = rail::train_places(arena.rails(), run.middle, train.cars);
        for ((_, car), mut place, _, _, _, mut position, mut rotation, mut linear, mut angular) in
            &mut cars
        {
            let Some(&next) = places
                .get(usize::from(car.index))
                .filter(|_| car.train == train.id)
            else {
                continue;
            };
            // From where it is to where it goes, over the tick; a turn the shortest way round.
            position.0 = place.position;
            rotation.0 = place.rotation();
            linear.0 = (next.position - place.position) / dt;
            let turn = (next.yaw - place.yaw + core::f32::consts::PI)
                .rem_euclid(core::f32::consts::TAU)
                - core::f32::consts::PI;
            angular.0 = Vec3::Y * turn / dt;
            place.set_if_neq(next);
        }
    }
}

/// How hard, along the track, a player pulls a train of `mass` kilograms going at `speed`, holding
/// it `offset` meters behind where it wants it, itself going at `pace` along the track: at its own
/// pace, plus what brings the train to where it holds it braking in time not to go past it, within
/// its strength. A train is too heavy to follow a hand at once as a prop does: it would swing to
/// and fro around it.
fn hand_force(mass: f32, offset: f32, speed: f32, pace: f32) -> f32 {
    let brake = STRENGTH / mass;
    let closing = (2.0 * brake * offset.abs())
        .sqrt()
        .min(SETTLE_RATE * offset.abs());
    let wanted = pace + closing.copysign(offset);
    ((wanted - speed) * mass / GRIP_RESPONSE).clamp(-STRENGTH, STRENGTH)
}

/// Slides every car's doors towards where they go, unless a living body is in the doorway of
/// doors closing.
fn slide_doors(
    time: Res<Time<Fixed>>,
    mut cars: Query<(&CarPlace, &mut CarDoors, &DoorTargets, &mut Collider)>,
    bodies: Query<(&Position, Option<&Stance>, &Life), Without<Car>>,
) {
    let dt = time.delta_secs();
    for (place, mut doors, targets, mut collider) in &mut cars {
        let mut next = *doors;
        for side in Side::BOTH {
            next.0[side as usize] = doors.slid(side, targets.0[side as usize], dt);
        }
        if next == *doors {
            continue;
        }
        // How deep the leaves are in the bodies around the car, as open as `doors` says: closing,
        // they must not go deeper.
        let depth = |doors: CarDoors| {
            let leaves: Vec<_> = train::obstacles(*place, doors).collect();
            bodies
                .iter()
                .filter(|(feet, _, life)| life.is_alive() && place.is_near(feet.0))
                .flat_map(|(feet, stance, _)| {
                    let stance = stance.copied().unwrap_or_default();
                    let (body, center) = obstacles::player_body(feet.0, stance);
                    leaves
                        .iter()
                        .filter_map(move |leaf| leaf.touch(body, center, 0.0))
                })
                .map(|contact| contact.penetration)
                .fold(0.0_f32, f32::max)
        };
        let closing = Side::BOTH
            .into_iter()
            .any(|side| next.side(side) < doors.side(side));
        if closing && depth(next) > obstacles::CONTACT_MARGIN.max(depth(*doors) + 1e-4) {
            continue;
        }
        *doors = next;
        *collider = train::body(next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where a car held `offset` meters short of where its holder wants it, rolling at `speed`,
    /// ends up after `seconds` of the holder going at `pace`: its offset and speed then.
    fn held(mut offset: f32, mut speed: f32, pace: f32, seconds: f32) -> (f32, f32) {
        let mass = motion::CAR_MASS;
        let dt = 1.0 / 64.0;
        for _ in 0..(seconds / dt) as usize {
            speed += hand_force(mass, offset, speed, pace) / mass * dt;
            offset += (pace - speed) * dt;
        }
        (offset, speed)
    }

    #[test]
    fn a_hand_brings_a_car_to_rest_where_it_holds_it() {
        // Rolling past its holder standing still, it stops, without going far past nor swinging
        // back and forth.
        let (offset, speed) = held(0.0, motion::PUSH_SPEED, 0.0, 20.0);
        assert!(
            offset.abs() < 0.01 && speed.abs() < 0.01,
            "{offset} {speed}"
        );
        let mut worst: f32 = 0.0;
        for tenth in 1..200 {
            let (offset, _) = held(0.0, motion::PUSH_SPEED, 0.0, tenth as f32 / 10.0);
            worst = worst.min(offset);
        }
        let stopping = motion::PUSH_SPEED.powi(2) / (2.0 * STRENGTH / motion::CAR_MASS);
        assert!(worst > -stopping - 0.1, "{worst}");
        // Walked along, it keeps up with its holder's pace, within its strength.
        let (offset, speed) = held(0.5, 0.0, 1.0, 10.0);
        assert!(
            (speed - 1.0).abs() < 0.01 && offset.abs() < 0.05,
            "{offset} {speed}"
        );
        assert!(hand_force(motion::CAR_MASS, 100.0, 0.0, 9.0) <= STRENGTH);
    }

    #[test]
    fn using_a_cars_doors_opens_them_then_shuts_them() {
        let mut targets = DoorTargets::default();
        use_car_doors(CarDoors::default(), &mut targets, Side::Right, false);
        assert_eq!(targets.0, [0.0, 1.0]);
        // Opening, or open, a use shuts them.
        use_car_doors(CarDoors([0.0, 0.4]), &mut targets, Side::Right, false);
        assert_eq!(targets.0, [0.0, 0.0]);
        // A car on the move keeps them shut.
        use_car_doors(CarDoors::default(), &mut targets, Side::Left, true);
        assert_eq!(targets.0, [0.0, 0.0]);
    }
}
