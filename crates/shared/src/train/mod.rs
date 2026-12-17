//! The metro's trains, the players' hubs: a train is one or more cars on a rail.
//!
//! Each car is an entity of its own and a reference frame of its own ([`CarPlace`]): everything of
//! it, its walls, its doors, its lamps, is laid out in its frame ([`CarLayout`], written by
//! `tools/blender/fixtures/models/train.py` with its model) and placed in the world through it.
//! Nothing of a car is baked into the city: it collides with bodies as obstacles of their
//! movement ([`blocking_cars`]), as doors do, so the same car can stand anywhere on the rails.
//!
//! Its doors slide, a side at a time ([`CarDoors`]): the server opens and closes them for the
//! players who use them, and the leaves' places are a pure function of how far they're open, which
//! both sides compute alike. Its end doors open onto the gangway to the next car while one is
//! coupled there, and only then: a player walks from car to car of a moving train, never out of
//! it.
//!
//! A car stands on the rails by its two bogies, [`car::BOGIES`] apart (see [`rail`]): its middle
//! between their pivots, turned from the rear one to the front one. The server moves trains along
//! the track (see [`motion`]).
//!
//! An engine set on a car's mount drives its train ([`Lever`]): it stays a prop, which the server
//! holds there, so players drag it in and out as they drag any other.
//!
//! A player in a car moves in its frame (see [`crate::protocol::FramePosition`]): where it stands there
//! is what its client predicts, which a moving car never changes. Its doors only open at a stop,
//! so players only step in or out of a car standing still.

mod layout;
pub mod motion;
pub mod rail;

pub use layout::{
    CarDoorway, CarLamp, CarLayout, FILE as LAYOUT_FILE, Gangway, Mount, MountKind, Side, layout,
};

use avian3d::prelude::Collider;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

use crate::arena::Arena;
use crate::city::tunnel::{PLATFORM_EDGE, PLATFORM_HEIGHT, Stretch, car, right_of};
use crate::obstacles::Obstacle;
use crate::player;

/// How long a car's doors take to open or close, in seconds.
pub const DOOR_TIME: f32 = 1.5;
/// Doors count as shut below this opening: the next use opens them.
pub const SHUT: f32 = 0.02;
/// How much further than its leaves a door reaches whoever aims at it to use it, in meters: aiming
/// at its edge is enough, as with a door of the city.
const USE_MARGIN: f32 = 0.1;
/// How far past its coupler's face a car's gangway still holds who walks through it, in meters:
/// on the tightest bend, two coupled cars' faces stand 0.17 m apart there.
const GANGWAY_OVERLAP: f32 = 0.25;

/// A car of a train: which train, and its place in it from the front (0).
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
#[component(immutable)]
pub struct Car {
    pub train: u16,
    pub index: u8,
}

/// Where a car is: the frame its layout is placed by. Its origin is on the rail tops under its
/// middle; its front is along its yaw (as [`crate::city::tunnel::heading`] turns), its right side
/// to its right. And how fast it goes, which who steps on or off it takes off or keeps.
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub struct CarPlace {
    pub position: Vec3,
    pub yaw: f32,
    /// Its speed along its front, in meters per second: negative going backwards.
    pub speed: f32,
}

impl Ease for CarPlace {
    fn interpolating_curve_unbounded(start: Self, end: Self) -> impl Curve<Self> {
        // The shortest way round: a car never turns more than a little between two updates.
        let turn = (end.yaw - start.yaw + core::f32::consts::PI).rem_euclid(core::f32::consts::TAU)
            - core::f32::consts::PI;
        FunctionCurve::new(Interval::EVERYWHERE, move |t| Self {
            position: start.position.lerp(end.position, t),
            yaw: start.yaw + turn * t,
            speed: start.speed.lerp(end.speed, t),
        })
    }
}

impl CarPlace {
    pub fn rotation(&self) -> Quat {
        Quat::from_rotation_y(self.yaw)
    }

    /// Its velocity on the ground plane: what a body on it moves at in the world, besides its own
    /// steps.
    pub fn velocity(&self) -> Vec2 {
        (self.rotation() * Vec3::X * self.speed).xz()
    }

    /// A point of the car's frame, in the world.
    pub fn to_world(&self, local: Vec3) -> Vec3 {
        self.position + self.rotation() * local
    }

    /// A point of the world, in the car's frame.
    pub fn to_local(&self, world: Vec3) -> Vec3 {
        self.rotation().inverse() * (world - self.position)
    }

    pub fn transform(&self) -> Transform {
        Transform::from_translation(self.position).with_rotation(self.rotation())
    }

    /// Whether a body at `feet` could touch the car: a quick test before exact ones.
    pub fn is_near(&self, feet: Vec3) -> bool {
        let reach = car::LENGTH / 2.0 + player::HEIGHT;
        self.position.distance_squared(feet) < reach * reach
    }

    /// Whether `point` is inside the car's body: between its floor, its sides, its ends and its
    /// roof.
    pub fn holds(&self, point: Vec3) -> bool {
        inside(self.to_local(point))
    }
}

/// Whether `local`, a point of a car's frame, is inside its body, its gangways out to its
/// couplers' faces included. A player whose middle is in there rides the car: walking through a
/// gangway, it rides the next car as soon as it leaves this one.
pub fn inside(local: Vec3) -> bool {
    let within = |(low, high): (Vec3, Vec3)| local.cmpge(low).all() && local.cmple(high).all();
    let layout = layout();
    within(layout.inside)
        || (0..2).any(|end| {
            let passage = layout.passage(end);
            let half = passage.size / 2.0 + Vec3::X * GANGWAY_OVERLAP;
            within((passage.center - half, passage.center + half))
        })
}

/// How far over a car's roof a body's feet still ride it, in meters: past the top of a jump.
const OVER_ROOF: f32 = 2.0;

/// Whether a body with its feet at `feet`, a point of a car's frame, rides the car: in it (its
/// middle, see [`inside`]), or over it from its floor up, past a jump over its roof: on its roof,
/// in a doorway.
pub fn carries(feet: Vec3) -> bool {
    let half = Vec2::new(car::LENGTH, car::WIDTH) / 2.0;
    inside(feet + Vec3::Y * 0.5)
        || (feet.xz().abs().cmple(half).all()
            && (car::FLOOR - 0.01..=car::HEIGHT + OVER_ROOF).contains(&feet.y))
}

/// The world as a player on a car sees it, in the car's frame: nothing but the car's own
/// obstacles, the ground far below its floor. Only the car stops who is in it; who is outside it
/// (on its roof, in a doorway) is knocked off by what has no room for it (see
/// `player::move_players`).
pub fn interior() -> &'static Arena {
    static INTERIOR: LazyLock<Arena> =
        LazyLock::new(|| Arena::new(&crate::map::Map::empty(Vec2::splat(car::LENGTH))));
    &INTERIOR
}

/// How far a car's doors are open, from 0 (shut) to 1, on its left side then its right side (see
/// [`Side`]): a side's doors open together, as a driver opens them. And whether its end doors, at
/// its rear then its front, are open: while another car is coupled there.
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub struct CarDoors {
    pub sides: [f32; 2],
    pub ends: [bool; 2],
}

impl Ease for CarDoors {
    fn interpolating_curve_unbounded(start: Self, end: Self) -> impl Curve<Self> {
        FunctionCurve::new(Interval::EVERYWHERE, move |t| Self {
            sides: [0, 1].map(|i| start.sides[i] + (end.sides[i] - start.sides[i]) * t),
            ends: if t < 1.0 { start.ends } else { end.ends },
        })
    }
}

impl CarDoors {
    /// Its side doors as open as `sides` says, its end doors shut.
    pub const fn sides(sides: [f32; 2]) -> Self {
        Self {
            sides,
            ends: [false; 2],
        }
    }

    pub fn side(&self, side: Side) -> f32 {
        self.sides[side as usize]
    }

    /// The opening of `side`'s doors after `dt` seconds going towards `target`.
    pub fn slid(&self, side: Side, target: f32, dt: f32) -> f32 {
        let now = self.side(side);
        let step = dt / DOOR_TIME;
        if (target - now).abs() <= step {
            target
        } else {
            now + step.copysign(target - now)
        }
    }
}

/// Everything of a car that stops a body, a shot or a prop, in the world: its walls, its floor,
/// its roof, its doors' leaves as open as `doors` says, and its end doors that are shut. Their colliders live as long as the
/// program: any shorter lifetime will do.
pub fn obstacles<'b>(
    place: CarPlace,
    doors: CarDoors,
) -> impl Iterator<Item = Obstacle<'b>> + Clone {
    let layout = layout();
    let rotation = place.rotation();
    let walls =
        layout
            .solids
            .iter()
            .zip(layout::solid_colliders())
            .map(move |(solid, collider)| Obstacle {
                collider,
                position: place.to_world(solid.center),
                orientation: rotation,
            });
    let leaves = layout.doors.iter().flat_map(move |doorway| {
        doorway
            .leaves(doors.side(doorway.side))
            .map(|middle| Obstacle {
                collider: layout::leaf_collider(),
                position: place.to_world(middle),
                orientation: rotation,
            })
    });
    let ends = (0..2)
        .filter(move |&end| !doors.ends[end])
        .map(move |end| Obstacle {
            collider: layout::end_door_collider(),
            position: place.to_world(layout.passage(end).center),
            orientation: rotation,
        });
    walls.chain(leaves).chain(ends)
}

/// The cars near `feet` that stop a body there, as obstacles of its movement.
pub fn blocking_cars<'a, 'b>(
    cars: impl Iterator<Item = (&'a CarPlace, &'a CarDoors)> + Clone + 'a,
    feet: Vec3,
) -> impl Iterator<Item = Obstacle<'b>> + Clone {
    cars.filter(move |(place, _)| place.is_near(feet))
        .flat_map(|(place, doors)| obstacles(*place, *doors))
}

/// How far along the line from `origin` along `direction` (a unit vector) a car is, up to `range`:
/// its walls and its leaves stop shots as the city does.
pub fn cast(
    place: CarPlace,
    doors: CarDoors,
    origin: Vec3,
    direction: Vec3,
    range: f32,
) -> Option<f32> {
    obstacles(place, doors)
        .filter_map(|obstacle| {
            obstacle
                .collider
                .cast_ray(
                    obstacle.position,
                    obstacle.orientation,
                    origin,
                    direction,
                    range,
                    true,
                )
                .map(|(distance, _)| distance)
        })
        .min_by(f32::total_cmp)
}

/// The nearest car along the line from `origin` along `direction` (a unit vector), within `range`:
/// whatever names it, and how far it is.
pub fn nearest<'a, T>(
    cars: impl IntoIterator<Item = (T, &'a CarPlace, &'a CarDoors)>,
    origin: Vec3,
    direction: Vec3,
    range: f32,
) -> Option<(T, f32)> {
    cars.into_iter()
        .filter(|(_, place, _)| place.position.distance(origin) < range + car::LENGTH)
        .filter_map(|(car, place, doors)| {
            Some((car, cast(*place, *doors, origin, direction, range)?))
        })
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
}

/// The side of a car whose doors a player whose eyes are at `eye`, aiming along `direction` (a
/// unit vector), uses when it picks up what it aims at: the leaf aimed at within reach, unless the
/// city, the car's own walls or the prop aimed at (`prop` meters away) are nearer. With how far
/// the leaf is.
///
/// The server decides with this, among every car (the nearest wins, and over a door of the city).
pub fn used_side(
    arena: &Arena,
    place: CarPlace,
    doors: CarDoors,
    eye: Vec3,
    direction: Vec3,
    prop: Option<f32>,
) -> Option<(Side, f32)> {
    let range = player::REACH;
    let wall = arena.raycast(eye, direction, range);
    let layout = layout();
    let rotation = place.rotation();
    // Its walls stop the aim, but not where its leaves ride: a margin over the leaves' thickness.
    let solids = layout
        .solids
        .iter()
        .zip(layout::solid_colliders())
        .filter_map(|(solid, collider)| {
            collider
                .cast_ray(
                    place.to_world(solid.center),
                    rotation,
                    eye,
                    direction,
                    range,
                    true,
                )
                .map(|(distance, _)| distance)
        })
        .min_by(f32::total_cmp);
    layout
        .doors
        .iter()
        .flat_map(|doorway| {
            let open = doors.side(doorway.side);
            doorway
                .leaves(open)
                .map(move |middle| (doorway.side, middle))
        })
        .filter_map(|(side, middle)| {
            let (distance, _) = layout::leaf_handle().cast_ray(
                place.to_world(middle),
                rotation,
                eye,
                direction,
                range,
                true,
            )?;
            Some((side, distance))
        })
        .filter(|&(_, distance)| wall.is_none_or(|wall| distance <= wall))
        .filter(|&(_, distance)| solids.is_none_or(|solid| distance <= solid + USE_MARGIN))
        .filter(|&(_, distance)| prop.is_none_or(|prop| distance < prop))
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
}

/// The lever of the engine on a car's mount: reverse (-1), stop (0), slow (1) or full ahead (2), a
/// notch at a time. An engine without one stands at stop.
#[derive(
    Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect,
)]
pub struct Lever(pub i8);

impl Lever {
    /// The lever a notch towards the car's front if `ahead`, else towards its rear.
    pub fn moved(self, ahead: bool) -> Self {
        Self((self.0 + if ahead { 1 } else { -1 }).clamp(-1, 2))
    }

    /// How fast it drives the car, in meters per second, towards its front if positive.
    pub fn speed(self) -> f32 {
        match self.0 {
            2.. => motion::FULL_SPEED,
            1 => motion::SLOW_SPEED,
            0 => 0.0,
            _ => -motion::SLOW_SPEED,
        }
    }
}

/// Where an engine sits on a car's mount, in the car's frame: its middle, on the floor.
pub fn engine_seat() -> Option<Vec3> {
    let mount = layout()
        .mounts
        .iter()
        .find(|m| m.kind == MountKind::Engine)?;
    let height = crate::props::PropKind::Engine.definition().shape.size().y;
    Some(mount.center + Vec3::Y * height / 2.0)
}

/// Whether an engine whose middle is at `point` is on the mount of the car at `place`: within the
/// room the mount gives, where the car takes it.
pub fn on_engine_mount(place: &CarPlace, point: Vec3) -> bool {
    let local = place.to_local(point);
    layout()
        .mounts
        .iter()
        .filter(|mount| mount.kind == MountKind::Engine)
        .any(|mount| {
            let low = mount.center - mount.size * Vec3::new(0.5, 0.0, 0.5);
            local.cmpge(low).all() && local.cmple(low + mount.size).all()
        })
}

/// Where a prop of `kind` waits on the platform of the station whose middle is `stop`, `along`
/// meters from it along the track: on the platform, beside the track (on its right, where a
/// station has its platform), in its middle, clear of who steps into a train and of what stands by
/// its back wall, turned along it. With its turn.
pub fn on_platform(
    rails: &[Stretch],
    stop: rail::RailPlace,
    along: f32,
    kind: crate::props::PropKind,
) -> Option<(Vec3, Quat)> {
    let place = rail::reached(rails, stop, along)?;
    let yaw = rails.get(place.stretch)?.yaw_at(place.along);
    let height = kind.definition().shape.size().y;
    let at = rail::point(rails, place)
        + right_of(yaw) * (PLATFORM_EDGE + 2.4)
        + Vec3::Y * (PLATFORM_HEIGHT + height / 2.0);
    Some((at, Quat::from_rotation_y(yaw)))
}

/// The collider of a whole car, its leaves as open as `doors` says, in its own frame: what the
/// physics knows it by (props and bodies bump into it).
pub fn body(doors: CarDoors) -> Collider {
    let parts = obstacles(CarPlace::default(), doors)
        .map(|obstacle| {
            (
                obstacle.position,
                obstacle.orientation,
                obstacle.collider.clone(),
            )
        })
        .collect();
    Collider::compound(parts)
}

#[cfg(test)]
mod tests;
