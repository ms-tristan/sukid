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
//! A car stands on the rails by its two bogies, [`CarKind::bogies`] apart (see [`rail`]): its middle
//! between their pivots, turned from the rear one to the front one. The server moves trains along
//! the track (see [`motion`]), and at a junction the way its switch is set to (see [`switch`]).
//!
//! An engine set on a car's mount drives its train ([`Lever`]): it stays a prop, which the server
//! holds there, so players drag it in and out as they drag any other. So does a horn, on the bracket of
//! a car's front. A driver's post at each end of a car has its brake and the horn's button (see
//! [`CarControls`]).
//!
//! A player in a car moves in its frame (see [`crate::protocol::FramePosition`]): where it stands there
//! is what its client predicts, which a moving car never changes. Its doors only open at a stop,
//! so players only step in or out of a car standing still.

mod controls;
mod layout;
pub mod motion;
pub mod pump;
pub mod rail;
pub(crate) mod switch;

pub use controls::{Blasts, CarControls, Control, used_control};
pub use layout::{
    Block, CarDoorway, CarKind, CarLamp, CarLayout, FILES as LAYOUT_FILES, Gangway, Mount,
    MountKind, Side,
};
pub use switch::{Points, STAND, Switch, used_switch};

use avian3d::prelude::Collider;
use bevy::math::Vec3Swizzles;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

use crate::arena::Arena;
use crate::city::tunnel::car;
use crate::glass::crossed;
use crate::obstacles::{Obstacle, PIERCED};
use crate::player;
use crate::props::PropKind;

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
    /// What is laid out in it.
    pub kind: CarKind,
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
            kind: end.kind,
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
        let reach = self.kind.length() / 2.0 + player::HEIGHT;
        self.position.distance_squared(feet) < reach * reach
    }

    /// Whether `point` is inside the car's body: between its floor, its sides, its ends and its
    /// roof.
    pub fn holds(&self, point: Vec3) -> bool {
        inside(self.kind, self.to_local(point))
    }
}

/// Whether `local`, a point of the frame of a car of a `kind`, is inside its body, its gangways out to its
/// couplers' faces included. A player whose middle is in there rides the car: walking through a
/// gangway, it rides the next car as soon as it leaves this one.
pub fn inside(kind: CarKind, local: Vec3) -> bool {
    let within = |(low, high): (Vec3, Vec3)| local.cmpge(low).all() && local.cmple(high).all();
    let layout = kind.layout();
    within(layout.inside)
        || (0..2).filter_map(|end| layout.passage(end)).any(|passage| {
            let half = passage.size / 2.0 + Vec3::X * GANGWAY_OVERLAP;
            within((passage.center - half, passage.center + half))
        })
}

/// How far over a car's roof a body's feet still ride it, in meters: past the top of a jump.
const OVER_ROOF: f32 = 2.0;

/// Whether a body with its feet at `feet`, a point of the frame of a car of a `kind`, rides the car: in it (its
/// middle, see [`inside`]), or over it from its floor up, past a jump over its roof: on its roof,
/// in a doorway.
pub fn carries(kind: CarKind, feet: Vec3) -> bool {
    let half = Vec2::new(kind.length(), kind.width()) / 2.0;
    inside(kind, feet + Vec3::Y * 0.5)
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
/// its rear then its front, are open: while another car is coupled there. And which of its panes are
/// broken, a bit each (see [`panes`]): all that opens in its shell.
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub struct CarDoors {
    pub sides: [f32; 2],
    pub ends: [bool; 2],
    pub broken: u32,
}

impl Ease for CarDoors {
    fn interpolating_curve_unbounded(start: Self, end: Self) -> impl Curve<Self> {
        FunctionCurve::new(Interval::EVERYWHERE, move |t| Self {
            sides: [0, 1].map(|i| start.sides[i] + (end.sides[i] - start.sides[i]) * t),
            ends: if t < 1.0 { start.ends } else { end.ends },
            broken: if t < 1.0 { start.broken } else { end.broken },
        })
    }
}

impl CarDoors {
    /// Its side doors as open as `sides` says, its end doors shut.
    pub const fn sides(sides: [f32; 2]) -> Self {
        Self {
            sides,
            ends: [false; 2],
            broken: 0,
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

/// Everything of a car that stops a body or a prop, in the world: its walls, its floor, its roof, its
/// doors' leaves as open as `doors` says, its end doors that are shut, and its windows that aren't
/// broken. Their colliders live as long as the program: any shorter lifetime will do.
pub fn obstacles<'b>(
    place: CarPlace,
    doors: CarDoors,
) -> impl Iterator<Item = Obstacle<'b>> + Clone {
    shell(place, doors).chain(windows(place, doors))
}

/// The windows of a car that aren't broken. Not its doors', in their leaves: nobody fits through.
fn windows<'b>(place: CarPlace, doors: CarDoors) -> impl Iterator<Item = Obstacle<'b>> + Clone {
    let built = place.kind.built();
    placed(place, &built.layout.panes, &built.panes)
        .enumerate()
        .filter(move |(index, _)| doors.broken & (1 << index) == 0)
        .map(|(_, window)| window)
}

/// Blocks of a car, as `colliders`, in the world.
fn placed<'b>(
    place: CarPlace,
    blocks: &'static [Block],
    colliders: &'static [Collider],
) -> impl Iterator<Item = Obstacle<'b>> + Clone {
    let orientation = place.rotation();
    (blocks.iter().zip(colliders)).map(move |(block, collider)| Obstacle {
        collider,
        position: place.to_world(block.center),
        orientation,
    })
}

/// [`obstacles`] without the windows.
fn shell<'b>(place: CarPlace, doors: CarDoors) -> impl Iterator<Item = Obstacle<'b>> + Clone {
    let built = place.kind.built();
    let layout = &built.layout;
    let rotation = place.rotation();
    let walls = placed(place, &layout.solids, &built.solids);
    let leaves = layout.doors.iter().flat_map(move |doorway| {
        doorway
            .leaves(doors.side(doorway.side))
            .map(|middle| Obstacle {
                collider: &built.leaf,
                position: place.to_world(middle),
                orientation: rotation,
            })
    });
    let ends = (0..2)
        .filter(move |&end| !doors.ends[end])
        .filter_map(move |end| {
            Some(Obstacle {
                collider: built.end_door.as_ref()?,
                position: place.to_world(layout.passage(end)?.center),
                orientation: rotation,
            })
        });
    walls.chain(leaves).chain(ends)
}

/// Every pane of a car of a `kind`, whole or broken, in its frame, by its bit in [`CarDoors::broken`]: its
/// windows', then its doors' leaves', then its end doors', if they are shut.
pub fn panes(kind: CarKind, doors: CarDoors) -> impl Iterator<Item = (usize, Block)> {
    let layout = kind.layout();
    let pane = layout.leaf_pane;
    let first_end = layout.panes.len() + 2 * layout.doors.len();
    let leaves = layout.doors.iter().flat_map(move |doorway| {
        doorway
            .leaves(doors.side(doorway.side))
            .map(|middle| Block {
                center: middle + pane.center,
                ..pane
            })
    });
    let ends = [0, 1].into_iter().flat_map(move |end| {
        (layout.end_leaves(end).into_iter().flatten()).map(move |middle| Block {
            center: middle + pane.center,
            size: pane.size.zyx(),
        })
    });
    layout
        .panes
        .iter()
        .copied()
        .chain(leaves)
        .chain(ends)
        .enumerate()
        .filter(move |(index, _)| {
            let end = index.checked_sub(first_end).map(|leaf| leaf / 2);
            end.is_none_or(|end| !doors.ends[end])
        })
}

/// The panes of a car that the line from `origin` along `direction` (a unit vector) breaks within
/// `range`: the bits of those broken before, and of its own.
pub fn broken_along(
    place: CarPlace,
    doors: CarDoors,
    origin: Vec3,
    direction: Vec3,
    range: f32,
) -> u32 {
    let turn = place.rotation().inverse();
    let (origin, direction) = (place.to_local(origin), turn * direction);
    broken(place.kind, doors, |pane| {
        crossed(pane.center, pane.size / 2.0, 0.0, origin, direction, range).is_some()
    })
}

/// The same for those a blast at `at` breaks, `radius` around it.
pub fn broken_around(place: CarPlace, doors: CarDoors, at: Vec3, radius: f32) -> u32 {
    let at = place.to_local(at);
    broken(place.kind, doors, |pane| {
        pane.center.distance(at) < radius + pane.size.max_element() / 2.0
    })
}

fn broken(kind: CarKind, doors: CarDoors, breaks: impl Fn(&Block) -> bool) -> u32 {
    panes(kind, doors)
        .filter(|(_, pane)| breaks(pane))
        .fold(doors.broken, |broken, (index, _)| broken | 1 << index)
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
        .filter(|(_, place, _)| place.position.distance(origin) < range + place.kind.length())
        .filter_map(|(car, place, doors)| {
            Some((car, cast(*place, *doors, origin, direction, range)?))
        })
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
}

/// How far a shot from `origin` along `direction` (a unit vector) goes before a car stops it, within
/// `range`, and which: through its glass, its sides and its leaves, thinner than [`PIERCED`], not
/// through its floor.
pub fn stops_shot<'a, T>(
    cars: impl IntoIterator<Item = (T, &'a CarPlace, &'a CarDoors)>,
    origin: Vec3,
    direction: Vec3,
    range: f32,
) -> Option<(T, f32)> {
    let end = origin + direction * range;
    cars.into_iter()
        .filter(|(_, place, _)| place.position.distance(origin) < range + place.kind.length())
        .filter_map(|(car, place, doors)| {
            let hit = shell(*place, *doors)
                .filter_map(|wall| {
                    let cast = |from, direction| {
                        let (collider, at, turn) = (wall.collider, wall.position, wall.orientation);
                        collider.cast_ray(at, turn, from, direction, range, true)
                    };
                    let (enter, _) = cast(origin, direction)?;
                    let (left, _) = cast(end, -direction)?;
                    (range - left - enter > PIERCED).then_some(enter)
                })
                .min_by(f32::total_cmp)?;
            Some((car, hit))
        })
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
}

/// How far a line from `origin` along `direction` (a unit vector) goes before what can't be seen through of
/// the car at `place`, its glass and its leaves apart, within `range`.
pub fn opaque_wall(place: CarPlace, origin: Vec3, direction: Vec3, range: f32) -> Option<f32> {
    let built = place.kind.built();
    placed(place, &built.layout.solids, &built.solids)
        .filter_map(|wall| {
            let (at, turn) = (wall.position, wall.orientation);
            let hit = wall
                .collider
                .cast_ray(at, turn, origin, direction, range, true)?;
            Some(hit.0)
        })
        .min_by(f32::total_cmp)
}

/// The server tells clients a train hit something here, at this speed (in meters per second): the end
/// of the track, another train, a creature on its way. For them to show, sound and shake it.
#[derive(Message, Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Crash {
    pub position: Vec3,
    pub speed: f32,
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
    let built = place.kind.built();
    let layout = &built.layout;
    let rotation = place.rotation();
    // Its walls stop the aim, but not where its leaves ride: a margin over the leaves' thickness.
    let solids = placed(place, &layout.solids, &built.solids)
        .chain(windows(place, doors))
        .filter_map(|wall| {
            let (at, turn) = (wall.position, wall.orientation);
            (wall.collider)
                .cast_ray(at, turn, eye, direction, range, true)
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
            let (distance, _) = built.handle.cast_ray(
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

/// What a prop of `kind` is mounted as on a car, if it is: an engine, a horn, a battery, a side.
pub fn mounted(kind: PropKind) -> Option<MountKind> {
    match kind {
        PropKind::Engine => Some(MountKind::Engine),
        PropKind::Horn => Some(MountKind::Horn),
        PropKind::Battery => Some(MountKind::Battery),
        PropKind::Pump => Some(MountKind::Pump),
        PropKind::Headlamp => Some(MountKind::Headlamp),
        PropKind::Side => Some(MountKind::Side),
        _ => None,
    }
}

/// A piece still bolted where others left it, and how far it is loosened, from 0 to 1: nobody drags it before it
/// is (see the server's `trains/wrecks.rs`).
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub struct Bolted(pub f32);

/// The mounts of a `car` a prop of `kind` is set on.
fn mounts(car: CarKind, kind: PropKind) -> impl Iterator<Item = &'static Mount> {
    let mounted = mounted(kind);
    (car.layout().mounts.iter()).filter(move |mount| Some(mount.kind) == mounted)
}

/// Where a prop of `kind` sits on its mount, in the frame of a `car`: its middle. On the first, if it has
/// several.
pub fn seat(car: CarKind, kind: PropKind) -> Option<Vec3> {
    seats(car, kind).next().map(|seat| seat.translation)
}

/// Where props of `kind` sit on their mounts, in the frame of a `car`: a side faces out, a headlamp
/// away from the car, everything else as the car does.
pub fn seats(car: CarKind, kind: PropKind) -> impl Iterator<Item = Transform> {
    let up = Vec3::Y * kind.definition().shape.size().y / 2.0;
    mounts(car, kind).map(move |mount| {
        let is_turned = match mount.kind {
            MountKind::Side => mount.center.z < 0.0,
            MountKind::Headlamp => mount.center.x < 0.0,
            _ => false,
        };
        let yaw = if is_turned {
            core::f32::consts::PI
        } else {
            0.0
        };
        Transform::from_translation(mount.center + up).with_rotation(Quat::from_rotation_y(yaw))
    })
}

/// How far out of a mount's room a prop let go of is still taken, in meters: one held up from the
/// track hangs against the bracket's edge rather than over it.
const SLACK: f32 = 0.15;

/// Whether a prop of `kind` whose middle is at `local`, a point of the frame of a `car`, is on its mount:
/// within the room the mount gives, or nearly, where the car takes it; never through its walls.
pub fn is_seated(car: CarKind, kind: PropKind, local: Vec3) -> bool {
    mounts(car, kind).any(|mount| {
        let low = mount.center - mount.size * Vec3::new(0.5, 0.0, 0.5);
        local.cmpge(low - SLACK).all()
            && local.cmple(low + mount.size + SLACK).all()
            && inside(car, local) == inside(car, mount.center)
    })
}

/// How far along the line from `origin` along `direction` (a unit vector) the mount of a prop of `kind`
/// on the car at `place` is, up to `range`: what tells who looks at it what goes there.
pub fn cast_mount(
    kind: PropKind,
    place: &CarPlace,
    origin: Vec3,
    direction: Vec3,
    range: f32,
) -> Option<f32> {
    let mount = mounts(place.kind, kind).next()?;
    cast_room(place, (mount.center, mount.size), origin, direction, range)
}

/// The room a robot takes at a car's charger, standing on its plate.
const CHARGER: Vec3 = Vec3::new(0.66, 1.9, 0.8);

/// How far along the line from `origin` along `direction` (a unit vector) the charger of the car at
/// `place` is, up to `range`.
pub fn cast_charger(place: &CarPlace, origin: Vec3, direction: Vec3, range: f32) -> Option<f32> {
    cast_room(
        place,
        (place.kind.layout().charger?, CHARGER),
        origin,
        direction,
        range,
    )
}

/// How far along a line a room of the car at `place` is, `size` big, standing on the middle of its floor.
fn cast_room(
    place: &CarPlace,
    (floor, size): (Vec3, Vec3),
    origin: Vec3,
    direction: Vec3,
    range: f32,
) -> Option<f32> {
    let middle = place.to_world(floor + Vec3::Y * size.y / 2.0);
    Collider::cuboid(size.x, size.y, size.z)
        .cast_ray(middle, place.rotation(), origin, direction, range, true)
        .map(|(distance, _)| distance)
}

/// The collider of a whole car of a `kind`, its leaves as open as `doors` says, in its own frame: what the
/// physics knows it by (props and bodies bump into it).
pub fn body(kind: CarKind, doors: CarDoors) -> Collider {
    let place = CarPlace { kind, ..default() };
    let parts = obstacles(place, doors)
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
