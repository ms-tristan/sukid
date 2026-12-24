//! The introduction: where new players wake, under a depot at the end of a network's first line
//! (the module `tunnels/introduction.ron`, laid out by `examples/tunnel_modules/introduction.rs`).
//! They climb out of a shelter, find a car hung over its track, set it down, push it to an engine,
//! and drive it through what bars the line to the first station. Nothing says so: what matters is lit,
//! and smeared with yellow by the robot that went first.
//!
//! What lies there or moves is here, in the module's coordinates (its track runs from the station
//! at the origin along `+x`): the server spawns it, the example builds around it.

use bevy::prelude::*;
use core::f32::consts::{FRAC_PI_2, PI};
use serde::{Deserialize, Serialize};

use crate::arena::Arena;
use crate::city::tunnel::ModuleKind;
use crate::city::{Element, Module, turn_by};
use crate::decorations::DecorationKind as Decor;
use crate::items::ItemKind;
use crate::map::{Map, Placement};
use crate::paint::Paint;
use crate::pickups::PickupKind;
use crate::props::PropKind;
use crate::train::{CarDoors, CarPlace, switch};

/// The floor of the shelter, that of the machine room halfway up, and the top of the depot's gallery.
pub const SHELTER: f32 = -13.0;
pub const MACHINES: f32 = -5.8;
pub const GALLERY: f32 = 3.6;
/// The top of the platform where the engine waits, level with a car's floor.
pub const PLATFORM: f32 = crate::city::tunnel::PLATFORM_HEIGHT;

/// The cradles players wake on: the middle of their tops, their feet towards `-x`.
pub const CRADLES: [Vec3; 4] = [
    Vec3::new(131.2, SHELTER + 0.55, -1.2),
    Vec3::new(131.2, SHELTER + 0.55, 1.2),
    Vec3::new(131.2, SHELTER + 0.55, -3.6),
    Vec3::new(131.2, SHELTER + 0.55, 3.6),
];
/// Where the dead come back, on their way: at the last of these a player came to, or on its cradle.
pub const CAMPS: [Vec3; 4] = [
    Vec3::new(109.0, SHELTER, 0.0),
    Vec3::new(106.5, MACHINES, 0.0),
    Vec3::new(96.0, 0.0, -7.0),
    Vec3::new(40.4, PLATFORM, -5.2),
];
/// How near a camp a player comes to be there, in meters.
pub const CAMP: f32 = 3.5;

/// The levers' stands, where they turn `x` to: the shelter door's, in the machine room, and the
/// hoist's, in its cabin on the gallery.
pub const LEVERS: [(Vec3, f32); 2] = [
    (Vec3::new(102.5, MACHINES, -4.5), 0.0),
    (Vec3::new(88.6, GALLERY, 3.9), FRAC_PI_2),
];
/// The hinges of the doors the levers open: the one up to the depot, and the one that gives way
/// as the car lands.
pub const DOORS: [Vec3; 2] = [
    Vec3::new(109.5, MACHINES, -5.25),
    Vec3::new(98.25, 0.0, 3.4),
];

/// How far along the track the middle of the car hangs, how high over it, in meters, and how fast
/// the hoist sets it down, in meters per second.
pub const CAR: f32 = 78.0;
pub const HUNG: f32 = 2.0;
pub const HOIST: f32 = 0.35;
/// The underside of the beams it hangs from.
pub const BEAMS: f32 = 6.5;

/// Where the engine lies, on the platform, and where the robot that dragged it there fell.
pub const ENGINE: Vec3 = Vec3::new(36.0, PLATFORM + 0.45, -3.1);
pub const FIRST_ROBOT: Vec3 = Vec3::new(37.3, PLATFORM + 0.05, -3.5);
/// Where the zombies wait, behind the second door: two, and one more each player.
pub const LAIR: [Vec3; 5] = [
    Vec3::new(100.2, 0.0, 3.4),
    Vec3::new(100.4, 0.0, 5.0),
    Vec3::new(100.6, 0.0, 2.0),
    Vec3::new(99.4, 0.0, 6.0),
    Vec3::new(101.0, 0.0, 4.2),
];

/// What the first robot smeared on its way: where, which way its hand went, and its colour. It
/// barred the lair's wall in red.
pub const MARKS: [(Vec3, Vec3, Paint); 24] = {
    use Paint::{Red, Yellow};
    const fn at(x: f32, y: f32, z: f32) -> Vec3 {
        Vec3::new(x, y, z)
    }
    [
        // Its cradle, the way to the window, the pipe it crawled under.
        (at(126.0, SHELTER + 0.55, 4.2), Vec3::NEG_Y, Yellow),
        (at(125.6, SHELTER, 3.1), Vec3::NEG_Y, Yellow),
        (at(123.4, SHELTER, 1.0), Vec3::NEG_Y, Yellow),
        (at(121.0, SHELTER + 1.5, -1.5), Vec3::NEG_X, Yellow),
        (at(117.1, SHELTER + 1.2, 0.5), Vec3::NEG_X, Yellow),
        (at(113.0, SHELTER, -0.4), Vec3::NEG_Y, Yellow),
        // The well's ledges.
        (at(104.5, -9.2, 0.4), Vec3::NEG_X, Yellow),
        (at(108.0, -8.8, -2.4), Vec3::X, Yellow),
        (at(109.6, -7.6, 2.2), Vec3::Z, Yellow),
        (at(107.5, MACHINES - 0.15, 3.4), Vec3::NEG_X, Yellow),
        // The hole to the lever, the door it opens.
        (at(105.25, MACHINES + 1.35, -3.4), Vec3::NEG_X, Yellow),
        (at(109.1, MACHINES + 1.5, -5.0), Vec3::NEG_Z, Yellow),
        // Up onto the shelves, and across the car.
        (at(98.0, 1.5, -5.9), Vec3::X, Yellow),
        (at(88.4, 0.8, -5.2), Vec3::NEG_X, Yellow),
        (at(83.6, 2.55, -2.7), Vec3::NEG_Y, Yellow),
        (at(83.5, GALLERY, 3.2), Vec3::NEG_Y, Yellow),
        (at(85.9, GALLERY, 5.3), Vec3::NEG_Y, Yellow),
        // A cross beside the lair's door.
        (at(98.0, 1.9, 5.4), Vec3::X, Red),
        (at(98.0, 1.3, 6.0), Vec3::X, Red),
        (at(98.0, 1.6, 5.7), Vec3::X, Red),
        (at(98.0, 1.9, 6.0), Vec3::X, Red),
        (at(98.0, 1.3, 5.4), Vec3::X, Red),
        // Along the tunnel.
        (at(60.0, 1.4, -3.5), Vec3::NEG_Z, Yellow),
        (at(50.6, 0.55, -2.6), Vec3::NEG_Y, Yellow),
    ]
};
/// What it smeared on the car, in its frame: the mount it was bringing the engine to.
pub const MOUNT_MARKS: [(Vec3, Vec3); 2] = [
    (Vec3::new(-8.4, 1.12, 0.45), Vec3::NEG_Y),
    (Vec3::new(-7.9, 2.2, 1.42), Vec3::Z),
];

/// What lies there when the server starts: a kind, where its middle is, its yaw.
const PROPS: [(PropKind, Vec3, f32); 48] = {
    use PropKind::{
        Barrel, Crate, Decoration, Engine, HeavyCrate, Item, Pickup, Plank, SteelBlock,
    };
    const fn at(x: f32, y: f32, z: f32) -> Vec3 {
        Vec3::new(x, y, z)
    }
    const S: f32 = SHELTER;
    const M: f32 = MACHINES;
    const P: f32 = PLATFORM;
    [
        // Where the one who made them lived: a chair facing the cradles, what kept them company.
        (Item(ItemKind::Hammer), at(121.7, S + 1.0, -2.2), 0.5),
        (Pickup(PickupKind::FirstAid), at(121.6, S + 1.0, -3.6), 0.2),
        (
            Decoration(Decor::Armchair),
            at(127.6, S + 0.5, 0.0),
            -FRAC_PI_2,
        ),
        (
            Decoration(Decor::StandingLamp),
            at(127.4, S + 0.85, 1.3),
            0.0,
        ),
        (
            Decoration(Decor::PottedPlant),
            at(122.0, S + 0.55, 4.3),
            0.0,
        ),
        (Decoration(Decor::Gnome), at(123.9, S + 1.1, -4.55), PI),
        (Decoration(Decor::TeddyBear), at(127.0, S + 0.85, 4.35), PI),
        // The well: what to climb on.
        (HeavyCrate, at(109.0, S + 0.56, 3.6), 0.3),
        (Crate, at(103.0, S + 0.41, 4.2), 0.2),
        (Crate, at(103.9, S + 0.41, 4.3), -0.3),
        (Plank, at(105.4, S + 0.05, 4.3), 1.3),
        // In the hole to the lever.
        (HeavyCrate, at(105.85, M + 0.56, -3.4), 0.0),
        (Crate, at(103.2, M + 0.41, 3.9), 0.5),
        (Crate, at(103.3, M + 1.22, 3.9), 0.1),
        (Barrel, at(110.2, M + 0.51, 0.2), 0.0),
        (Barrel, at(110.4, M + 0.51, -0.8), 0.0),
        // The depot: a workshop.
        (SteelBlock, at(70.6, 0.46, -7.2), 0.1),
        (Crate, at(73.0, 0.41, -7.6), 0.0),
        (Crate, at(74.0, 0.41, -7.5), 0.4),
        (Crate, at(73.5, 1.22, -7.6), 0.1),
        (HeavyCrate, at(92.5, 0.56, -7.6), 0.0),
        (Barrel, at(94.8, 0.51, 6.9), 0.0),
        (Barrel, at(93.9, 0.51, 7.2), 0.0),
        (Plank, at(66.0, 0.05, 5.0), 0.8),
        (Pickup(PickupKind::Ammo), at(91.6, GALLERY + 0.12, 7.0), 0.4),
        (Item(ItemKind::Bat), at(90.6, GALLERY + 0.95, 7.2), 1.4),
        (Decoration(Decor::Radio), at(92.0, GALLERY + 1.05, 7.2), PI),
        // What the first robot carried to the platform, for the car.
        (Engine, ENGINE, 0.25),
        (Item(ItemKind::Pistol), at(38.6, P + 0.05, -4.4), 0.8),
        (Pickup(PickupKind::Ammo), at(39.2, P + 0.12, -5.2), 0.2),
        (Pickup(PickupKind::FirstAid), at(34.0, P + 0.1, -6.6), 0.0),
        (
            Item(ItemKind::Spray(Paint::Yellow)),
            at(37.9, P + 0.12, -2.4),
            0.0,
        ),
        (
            Item(ItemKind::Spray(Paint::Red)),
            at(33.0, P + 0.12, -7.3),
            0.0,
        ),
        (
            Decoration(Decor::PottedPlant),
            at(31.2, P + 0.55, -7.3),
            0.0,
        ),
        // What bars the line, heaped by those who stopped the trains: a train goes through it.
        (Crate, at(10.0, 0.41, -2.6), 0.1),
        (Crate, at(10.1, 0.41, -1.5), -0.2),
        (Crate, at(10.0, 0.41, -0.4), 0.3),
        (Crate, at(9.9, 0.41, 0.7), 0.0),
        (Crate, at(10.1, 0.41, 1.8), 0.2),
        (Crate, at(10.0, 0.41, 2.8), -0.1),
        (Crate, at(10.0, 1.22, -2.0), 0.2),
        (Crate, at(10.1, 1.22, -0.8), 0.0),
        (Crate, at(10.0, 1.22, 0.4), -0.2),
        (Crate, at(10.0, 1.22, 1.6), 0.1),
        (Crate, at(10.1, 2.03, -1.1), 0.2),
        (Crate, at(10.0, 2.03, 0.9), -0.1),
        (Decoration(Decor::Armchair), at(8.6, 0.5, 1.0), 0.6),
        (Plank, at(11.2, 0.05, -1.0), 0.4),
    ]
};

/// Which levers of the introduction were pulled, one bit each: they stay so.
#[derive(
    Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect,
)]
pub struct Levers(pub u8);

impl Levers {
    pub const fn is_pulled(self, lever: usize) -> bool {
        self.0 & (1 << lever) != 0
    }

    pub const fn pull(&mut self, lever: usize) {
        self.0 |= 1 << lever;
    }
}

/// The introduction of a map, where it lies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Site(Module);

impl Site {
    pub fn of(map: &Map) -> Option<Self> {
        Self::among(map.elements.iter().filter_map(|element| match element {
            Element::Module(module) => Some(*module),
            _ => None,
        }))
    }

    pub(crate) fn among(modules: impl IntoIterator<Item = Module>) -> Option<Self> {
        let mut modules = modules.into_iter();
        modules
            .find(|module| module.kind == ModuleKind::Introduction)
            .map(Self)
    }

    /// Where a point of it is in the world.
    pub fn at(&self, local: Vec3) -> Vec3 {
        self.0.pivot() + self.along(local)
    }

    /// Which way a direction of it goes in the world.
    pub fn along(&self, local: Vec3) -> Vec3 {
        let flat = turn_by(local.xz(), self.0.yaw);
        Vec3::new(flat.x, local.y, flat.y)
    }

    /// The yaw in the world of one of it.
    pub fn yaw(&self, local: f32) -> f32 {
        self.0.yaw + local
    }

    /// Whether a point of the world is down in it.
    pub fn contains(&self, at: Vec3) -> bool {
        self.0.contains(at)
    }

    /// Which of the arena's doors the `index`th of [`DOORS`] is.
    pub fn door(&self, arena: &Arena, index: usize) -> Option<usize> {
        let hinge = self.at(*DOORS.get(index)?);
        (arena.doors().iter()).position(|door| door.hinge.distance(hinge) < 0.05)
    }

    /// The feet of its levers' stands.
    pub fn stands(self) -> impl Iterator<Item = Transform> {
        LEVERS.into_iter().map(move |(at, yaw)| {
            Transform::from_translation(self.at(at))
                .with_rotation(Quat::from_rotation_y(self.yaw(yaw)))
        })
    }

    /// What lies in it when the server starts.
    pub fn props(self) -> impl Iterator<Item = Placement> {
        PROPS
            .into_iter()
            .map(move |(kind, at, yaw)| Placement::new(kind, self.at(at), self.yaw(yaw)))
    }
}

/// The lever of the introduction a player whose eyes are at `eye`, aiming along `direction`, pulls,
/// as it would a switch's (see [`switch::used_switch`]), if it isn't pulled yet.
pub fn used_lever<'a>(
    arena: &Arena,
    levers: Levers,
    cars: impl IntoIterator<Item = (&'a CarPlace, &'a CarDoors)>,
    eye: Vec3,
    direction: Vec3,
    other: Option<f32>,
) -> Option<usize> {
    let stands = arena.introduction()?.stands();
    let left = stands
        .enumerate()
        .filter(|&(lever, _)| !levers.is_pulled(lever));
    switch::aimed_stand(arena, left, cars, eye, direction, other)
}
