//! The first train, which players make themselves of what they find: axles, which roll along the rails they
//! stand on, a pallet let go over two of them, which is a car of the track from then on, and a pump set on
//! it (see [`sukid_shared::train::pump`]), a part on its mount as an engine is.
//!
//! The introduction's pallet hangs from the hoist until its lever is pulled: onto axles rolled under it, or
//! else down to the ground, for players to lift it on.

use super::{Block, Landed, Line, Train, spawn_block};
use avian3d::prelude::{
    AngularVelocity, Gravity, GravityScale, LinearVelocity, Position as BodyPosition, RigidBody,
    Rotation as BodyRotation,
};
use bevy::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::city::tunnel::{RAIL_TOP, heading};
use sukid_shared::introduction::{HOIST, Levers, PALLET};
use sukid_shared::life::Life;
use sukid_shared::player;
use sukid_shared::props::{Grabbed, PropKind};
use sukid_shared::protocol::{PlayerId, Position};
use sukid_shared::train::motion::Run;
use sukid_shared::train::rail::{self, RailPlace, Track};
use sukid_shared::train::{Car, CarKind, Crash};

/// How far off the rails, to a side and up or down, an axle still finds them, in meters: pulled further
/// aside, it is off.
const FINDS: f32 = 0.3;
/// How far from square across the track it may lie, as the sine of that angle.
const ASKEW: f32 = 0.4;
/// How quickly it settles on them, per second, and at most how fast, in meters per second.
const SETTLES: f32 = 10.0;
const SETTLING: f32 = 1.5;
/// How fast it slows down as it rolls, in meters per second squared.
const ROLLING: f32 = 0.25;
/// Slower than this, or nearer its place, it stands still, in meters per second and meters.
const STILL: f32 = 0.02;
/// How far apart two axles under a pallet may be, in meters...
const APART: core::ops::Range<f32> = 0.95..2.6;
/// ...how far from the middle between them the pallet's may be, and how high over its place on them.
const ASIDE: f32 = 0.8;
const OVER: f32 = 1.1;
/// How loud it falls into place, as a train that hits something this fast, in meters per second.
const THUD: f32 = 1.2;

/// A pallet the hoist holds.
#[derive(Component)]
pub(crate) struct Hung;

/// The radius of an axle's wheels, in meters.
fn wheel() -> f32 {
    PropKind::Axle.definition().shape.size().x / 2.0
}

/// How high over the floor of the tunnel the middle of a pallet is, on its axles.
fn deck() -> f32 {
    let thick = PropKind::Pallet.definition().shape.size().y;
    RAIL_TOP + CarKind::Handcar.layout().floor() - thick / 2.0
}

/// Where on the track an axle at `at`, turned by `turn`, stands, and where its middle is there, if it is on
/// the rails: across them, its wheels on them or nearly.
fn on_rails(rails: &Track, at: Vec3, turn: Quat) -> Option<(RailPlace, Vec3)> {
    let up = Vec3::Y * (RAIL_TOP + wheel());
    let place = rail::snap(rails, at - up, FINDS * 1.5)?;
    let stands = rail::point(rails, place) + up;
    let along = heading(rails[place.stretch].yaw_at(place.along));
    let off = at - stands;
    let across = (turn * Vec3::Y).dot(along.cross(Vec3::Y)).abs();
    let finds = off.dot(along.cross(Vec3::Y)).abs() < FINDS && off.y.abs() < FINDS;
    (finds && across > (1.0 - ASKEW * ASKEW).sqrt()).then_some((place, stands))
}

/// Keeps the axles that are on the rails there: they roll along them, however they are pushed, and come off
/// only pulled aside.
#[allow(clippy::type_complexity)]
pub(super) fn roll(
    time: Res<Time<Fixed>>,
    line: Res<Line>,
    gravity: Res<Gravity>,
    mut axles: Query<(
        Entity,
        &PropKind,
        Has<Grabbed>,
        Option<&GravityScale>,
        &BodyPosition,
        &BodyRotation,
        &mut LinearVelocity,
        &mut AngularVelocity,
    )>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    for (axle, kind, grabbed, weight, at, turn, mut linear, mut angular) in &mut axles {
        if *kind != PropKind::Axle {
            continue;
        }
        let Some((place, stands)) = on_rails(&line, at.0, turn.0) else {
            if weight.is_some() {
                commands.entity(axle).remove::<GravityScale>();
            }
            continue;
        };
        // The rails hold it up: they collide with nothing.
        if weight.is_none() {
            commands.entity(axle).insert(GravityScale(0.0));
            linear.y -= gravity.0.y * dt;
        }
        let along = heading(line[place.stretch].yaw_at(place.along));
        let right = along.cross(Vec3::Y);
        let speed = linear.dot(along);
        let mut speed = speed - speed.signum() * speed.abs().min(ROLLING * dt);
        // Its wheels stop where the rails do.
        if rail::reached(&line, place, wheel().copysign(speed)).is_none() {
            speed = 0.0;
        }
        let off = at.0 - stands;
        let settles = |off: f32| (-off * SETTLES).clamp(-SETTLING, SETTLING);
        let aside = match grabbed {
            true => linear.dot(right) / 2.0,
            false => settles(off.dot(right)),
        };
        let pin = turn.0 * Vec3::Y;
        let square = pin.cross(right * pin.dot(right).signum());
        let rests = !grabbed && speed.abs() < STILL && off.reject_from(along).length() < STILL;
        let (next, spin) = match rests && square.length() < STILL {
            true => (Vec3::ZERO, Vec3::ZERO),
            false => (
                along * speed + right * aside + Vec3::Y * settles(off.y),
                square * SETTLES - right * speed / wheel(),
            ),
        };
        // Left alone once it stands, for it to sleep, and not to be sent again.
        if linear.0 != next {
            linear.0 = next;
        }
        if angular.0 != spin {
            angular.0 = spin;
        }
    }
}

/// Hangs the introduction's pallet from the hoist, until its lever is pulled: also as a saved game goes on.
pub(super) fn hang(
    arena: Res<Arena>,
    levers: Query<&Levers>,
    pallets: Query<(Entity, &PropKind, &BodyPosition), Without<Hung>>,
    mut commands: Commands,
) {
    let Some(site) = arena.introduction() else {
        return;
    };
    if levers.iter().any(|levers| levers.is_pulled(1)) {
        return;
    }
    for (pallet, kind, at) in &pallets {
        if *kind == PropKind::Pallet && at.distance(site.at(PALLET)) < 0.5 {
            commands.entity(pallet).insert((
                Hung,
                RigidBody::Static,
                BodyPosition(site.at(PALLET)),
            ));
        }
    }
}

/// Sets the pallet down once the lever is pulled, not on whoever is under it.
pub(super) fn lower(
    time: Res<Time<Fixed>>,
    arena: Res<Arena>,
    levers: Query<&Levers>,
    mut pallets: Query<(Entity, &mut BodyPosition, &BodyRotation), With<Hung>>,
    players: Query<(&Position, &Life), With<PlayerId>>,
    mut landed: MessageWriter<Landed>,
    mut crashes: MessageWriter<Crash>,
    mut commands: Commands,
) {
    if !levers.iter().any(|levers| levers.is_pulled(1)) {
        return;
    }
    let size = PropKind::Pallet.definition().shape.size();
    for (pallet, mut at, turn) in &mut pallets {
        let is_under = |feet: Vec3| {
            let local = turn.0.inverse() * (feet - at.0);
            let reach = size / 2.0 + player::RADIUS;
            local.y < 0.0 && local.x.abs() < reach.x && local.z.abs() < reach.z
        };
        if (players.iter()).any(|(feet, life)| life.is_alive() && is_under(feet.0)) {
            continue;
        }
        at.0.y -= HOIST * time.delta_secs();
        let ground = arena.ground(at.0) + size.y / 2.0;
        if at.0.y <= ground {
            at.0.y = ground;
            commands
                .entity(pallet)
                .remove::<Hung>()
                .insert(RigidBody::Dynamic);
            landed.write(Landed);
            crashes.write(Crash {
                position: at.0,
                speed: THUD,
            });
        }
    }
}

/// Makes a car of a pallet let go, or set down by the hoist, over two axles on the rails, nobody in between.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(super) fn assemble(
    arena: Res<Arena>,
    line: Res<Line>,
    props: Query<(Entity, &PropKind, &BodyPosition, &BodyRotation, Has<Hung>), Without<Grabbed>>,
    cars: Query<&Car>,
    players: Query<(&Position, &Life), With<PlayerId>>,
    mut landed: MessageWriter<Landed>,
    mut crashes: MessageWriter<Crash>,
    mut commands: Commands,
) {
    let pallets = props
        .iter()
        .filter(|(_, kind, ..)| **kind == PropKind::Pallet);
    for (pallet, _, at, turn, is_hung) in pallets {
        // Its place in the world of the map's trains, or after them.
        let Some(id) = (arena.trains().len() as u16..u16::MAX)
            .find(|id| cars.iter().all(|car| car.train != *id))
        else {
            continue;
        };
        let axles: Vec<_> = (props.iter())
            .filter(|(_, kind, axle, ..)| {
                **kind == PropKind::Axle && axle.distance(at.0) < APART.end
            })
            .filter_map(|(axle, _, at, turn, _)| Some((axle, on_rails(&line, at.0, turn.0)?.1)))
            .collect();
        let pairs = (axles.iter().enumerate())
            .flat_map(|(i, a)| axles[i + 1..].iter().map(move |b| (a, b)));
        let under = pairs
            .filter(|(a, b)| APART.contains(&a.1.distance(b.1)))
            .map(|(a, b)| ([a.0, b.0], (a.1 + b.1) / 2.0))
            .min_by(|(_, a), (_, b)| a.distance(at.0).total_cmp(&b.distance(at.0)));
        let Some((axles, middle)) = under else {
            continue;
        };
        let half = CarKind::Handcar.length() / 2.0;
        let floor = middle - Vec3::Y * (RAIL_TOP + wheel());
        let Some(place) =
            rail::snap(&line, floor, FINDS).filter(|&place| rail::fits(&line, place, half))
        else {
            continue;
        };
        let along = heading(line[place.stretch].yaw_at(place.along));
        let stands = rail::point(&line, place) + Vec3::Y * deck();
        let off = at.0 - stands;
        let is_over = match is_hung {
            true => off.y <= 0.0,
            false => (-0.2..OVER).contains(&off.y),
        };
        let is_flat = (turn.0 * Vec3::Y).y > 0.7 && (turn.0 * Vec3::X).dot(along).abs() > 0.7;
        if !is_over || !is_flat || off.with_y(0.0).length() > ASIDE {
            continue;
        }
        let size = PropKind::Pallet.definition().shape.size() / 2.0 + player::RADIUS;
        let is_in_the_way = |feet: Vec3| {
            let away = feet - stands;
            let (x, z) = (away.dot(along), away.dot(along.cross(Vec3::Y)));
            x.abs() < size.x && z.abs() < size.z && away.y < 0.0
        };
        if (players.iter()).any(|(feet, life)| life.is_alive() && is_in_the_way(feet.0)) {
            continue;
        }
        for part in axles.into_iter().chain([pallet]) {
            commands.entity(part).despawn();
        }
        let block = Block {
            trains: vec![Train {
                id,
                cars: 1,
                kind: CarKind::Handcar,
            }],
            run: Run {
                middle: place,
                speed: 0.0,
            },
            hung: 0.0,
        };
        spawn_block(&mut commands, &line, block);
        if is_hung {
            landed.write(Landed);
        }
        crashes.write(Crash {
            position: stands,
            speed: THUD,
        });
        // Its axles are taken: the next pallet, on the next tick.
        break;
    }
}
