//! The introduction: where new players wake, under a depot at the end of a network's first line
//! (the module `tunnels/introduction.ron`, laid out by `examples/tunnel_modules/introduction.rs`).
//! They climb out of a shelter, find a handcar on a track, load a charger like those they woke in, push that
//! to a pump, and drive it through what bars the line to the first station. Nothing says so: what matters is lit.
//! Over the track, a hoist still lifts what is left under it, for whoever climbs to its lever.
//!
//! What lies there or moves is here, in the module's coordinates (its track runs from the station
//! at the origin along `+x`): the server spawns it, the example builds around it.

use bevy::prelude::*;
use core::f32::consts::{FRAC_PI_2, PI};
use serde::{Deserialize, Serialize};

use crate::arena::Arena;
use crate::city::tunnel::ModuleKind;
use crate::city::{Element, Module, ParkedTrain, turn_by};
use crate::decorations::DecorationKind as Decor;
use crate::items::ItemKind;
use crate::map::{Map, Placement};
use crate::paint::Paint;
use crate::pickups::PickupKind;
use crate::props::PropKind;
use crate::train::{CarDoors, CarKind, CarPlace, switch};

/// The floor of the shelter, that of the machine room halfway up, and the top of the depot's gallery.
pub const SHELTER: f32 = -13.0;
pub const MACHINES: f32 = -5.8;
pub const GALLERY: f32 = 3.6;
/// The top of the platform where the pump waits, level with a car's floor.
pub const PLATFORM: f32 = crate::city::tunnel::PLATFORM_HEIGHT;

/// Where players wake, their feet, each before its charger, which faces `-x`, its back to the wall.
pub const CRADLES: [Vec3; 4] = [
    Vec3::new(131.4, SHELTER, -1.2),
    Vec3::new(131.4, SHELTER, 1.2),
    Vec3::new(131.4, SHELTER, -3.6),
    Vec3::new(131.4, SHELTER, 3.6),
];
/// The one the first robot woke in, long ago: its feet, before a charger which faces `-z`.
pub const FIRST_CRADLE: Vec3 = Vec3::new(125.6, SHELTER, 3.4);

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
/// Which of them is the hoist's, the only one that goes back.
pub const HOIST_LEVER: usize = 1;
/// The hinges of two doors: the one the first lever opens, up to the depot, and the one that gives way as the
/// handcar first rolls.
pub const DOORS: [Vec3; 2] = [
    Vec3::new(109.5, MACHINES, -5.25),
    Vec3::new(98.25, 0.0, 3.4),
];

/// How far along the track the middle of the handcar stands, and that of the hoist beside it.
pub const HANDCAR: f32 = 77.0;
pub const HOIST: f32 = 84.0;
/// The underside of the beams it hangs from.
pub const BEAMS: f32 = 6.5;
/// How far under them its hooks stay, wound up, in meters.
pub const WOUND: f32 = 0.8;

/// The charger to be taken along, in the depot, by the track: its middle.
pub const CHARGER: Vec3 = Vec3::new(80.2, 0.8, -4.9);
/// Where the pump lies, on the platform, and where the robot that dragged it there fell.
pub const PUMP: Vec3 = Vec3::new(36.0, PLATFORM + 0.56, -3.1);
pub const FIRST_ROBOT: Vec3 = Vec3::new(37.3, PLATFORM + 0.05, -3.5);
/// Where the zombies wait, behind the second door: two, and one more each player.
pub const LAIR: [Vec3; 5] = [
    Vec3::new(100.2, 0.0, 3.4),
    Vec3::new(100.4, 0.0, 5.0),
    Vec3::new(100.6, 0.0, 2.0),
    Vec3::new(99.4, 0.0, 6.0),
    Vec3::new(101.0, 0.0, 4.2),
];

/// The cross the first robot barred the lair's wall with, in red: where each dab is, which way its
/// hand went. Nothing else is painted: light alone says where to go.
pub const CROSS: [(Vec3, Vec3); 5] = {
    const fn dab(y: f32, z: f32) -> (Vec3, Vec3) {
        (Vec3::new(98.0, y, z), Vec3::X)
    }
    [
        dab(1.9, 5.4),
        dab(1.3, 6.0),
        dab(1.6, 5.7),
        dab(1.9, 6.0),
        dab(1.3, 5.4),
    ]
};

/// What lies there when the server starts: a kind, where its middle is, its yaw.
const PROPS: [(PropKind, Vec3, f32); 54] = {
    use PropKind::{
        Barrel, Battery, Charger, Crate, Decoration, HeavyCrate, Item, Pickup, Plank, Pump,
        SteelBlock,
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
        // One each. The first was left on (see the server's `level.rs`), and shines along the bench.
        (
            Item(ItemKind::Flashlight),
            at(121.62, S + 0.94, -3.12),
            -2.2,
        ),
        (Item(ItemKind::Flashlight), at(121.3, S + 0.94, -2.96), 0.3),
        (
            Item(ItemKind::Flashlight),
            at(121.32, S + 0.94, -2.66),
            -0.2,
        ),
        (Item(ItemKind::Flashlight), at(121.75, S + 0.94, -1.62), 1.2),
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
        (Decoration(Decor::TeddyBear), at(126.4, S + 0.31, 3.9), PI),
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
        // Left under the hoist, between the rails.
        (HeavyCrate, at(HOIST, 0.56, 0.0), 0.0),
        // As those they woke in, empty: it faces the track.
        (Charger, CHARGER, -FRAC_PI_2),
        // What the first robot carried to the platform, for the handcar.
        (Pump, PUMP, 0.25),
        (Battery, at(34.2, P + 0.36, -3.0), 0.5),
        (Item(ItemKind::Pistol), at(38.6, P + 0.05, -4.4), 0.8),
        (Pickup(PickupKind::Ammo), at(39.2, P + 0.12, -5.2), 0.2),
        (Pickup(PickupKind::FirstAid), at(34.0, P + 0.1, -6.6), 0.0),
        (
            Item(ItemKind::Spray(Paint::Red)),
            at(37.9, P + 0.12, -2.4),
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

/// Which levers of the introduction are pulled, one bit each: the first stays so.
#[derive(
    Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect,
)]
pub struct Levers(pub u8);

impl Levers {
    pub const fn is_pulled(self, lever: usize) -> bool {
        self.0 & (1 << lever) != 0
    }

    /// Pulls a lever, or puts the hoist's back.
    pub const fn pull(&mut self, lever: usize) {
        if lever == HOIST_LEVER {
            self.0 ^= 1 << lever;
        } else {
            self.0 |= 1 << lever;
        }
    }
}

/// The hoist's four hooks, as the server moves them, in the introduction's frame: the middle between them, and
/// how far apart they hold: each is at `at`, more or less one arm along the track, and one across it.
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Reflect)]
pub struct Hooks {
    pub at: Vec3,
    pub arms: [Vec2; 2],
}

impl Default for Hooks {
    /// Wound up, right under where their cables come from.
    fn default() -> Self {
        Self {
            at: Vec3::new(HOIST, BEAMS - WOUND, 0.0),
            arms: [Vec2::new(1.2, 0.0), Vec2::new(0.0, 1.26)],
        }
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

    /// The handcar that stands there when the server starts, bare.
    pub(crate) fn handcar(&self) -> ParkedTrain {
        let at = self.at(Vec3::X * HANDCAR);
        ParkedTrain {
            at: at.xz(),
            height: at.y,
            cars: 1,
            kind: CarKind::Handcar,
            dead: false,
        }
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
/// as it would a switch's (see [`switch::used_switch`]), if it can be.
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
        .filter(|&(lever, _)| lever == HOIST_LEVER || !levers.is_pulled(lever));
    switch::aimed_stand(arena, left, cars, eye, direction, other)
}
