//! What the rules need of a car, in its own frame (see [`super::CarPlace`]): `trains/car.ron` and
//! `trains/handcar.ron` in this crate, `trains/flat.ron` and `trains/merchant.ron`, written with their models by
//! `train.py`, `handcar.py`, `upgrades.py` and `merchant.py` in `tools/blender/fixtures/models/`.

use std::sync::LazyLock;

use avian3d::prelude::Collider;
use bevy::math::Vec3;
use serde::{Deserialize, Serialize};

use super::stall::StallLayout;
use crate::city::LampKind;
use crate::city::tunnel::car;

/// The layout of every kind of car, in their order, as the scripts wrote them: part of
/// [`crate::config::PROTOCOL_ID`], as both sides build every car from their own copy.
pub const FILES: &[&str] = &[
    include_str!("../../trains/car.ron"),
    include_str!("../../trains/handcar.ron"),
    include_str!("../../trains/flat.ron"),
    include_str!("../../trains/merchant.ron"),
];

/// A side of a car, seen from inside facing its front.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, bevy::reflect::Reflect,
)]
pub enum Side {
    Left = 0,
    Right = 1,
}

impl Side {
    pub const BOTH: [Self; 2] = [Self::Left, Self::Right];

    /// Which way the side faces in the car's frame, along `z`.
    pub const fn sign(self) -> f32 {
        match self {
            Self::Left => -1.0,
            Self::Right => 1.0,
        }
    }
}

/// A box of the car that stops what meets it, along the car's axes.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Block {
    pub center: Vec3,
    pub size: Vec3,
}

/// A doorway in a side of the car: two leaves riding outside the side, which part along the car
/// to open it.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct CarDoorway {
    /// The middle of the opening on the floor, in the plane the leaves ride in.
    pub at: Vec3,
    pub width: f32,
    pub height: f32,
    pub side: Side,
}

impl CarDoorway {
    /// The middles of its two leaves, open by `open` (0 to 1): the rear one, then the front one.
    pub fn leaves(&self, open: f32) -> [Vec3; 2] {
        let leaf = self.width / 2.0;
        let along = leaf / 2.0 + leaf * open.clamp(0.0, 1.0);
        [-along, along].map(|dx| self.at + Vec3::new(dx, self.height / 2.0, 0.0))
    }
}

/// The opening in each end wall onto the next car, on the floor in its middle.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Gangway {
    pub width: f32,
    pub height: f32,
}

/// A lamp of the car, which it carries along.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct CarLamp {
    pub at: Vec3,
    pub kind: LampKind,
    /// As bright as a street lamp at 350,000.
    pub intensity: f32,
    pub range: f32,
}

/// What may be mounted in a car later: its places are marked in the bare shell.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, bevy::reflect::Reflect,
)]
pub enum MountKind {
    /// What drives the car by itself: a bare shell is moved by hand.
    Engine,
    /// What the engine and the lamps draw on, and where the crew wakes (see [`crate::battery`]): it faces the
    /// middle of the car.
    Charger,
    /// What a crew drives a car with, by hand, until it has an engine for it (see [`super::pump`]).
    Pump,
    /// Where a crew leaves what it brings back.
    Cargo,
    /// What warns who is on the track: on a bracket outside, on the car's front end.
    Horn,
    /// What lights the track ahead, beside the horn.
    Headlamp,
    /// What stands on the edge of a deck, for its crew to have cover.
    Side,
}

/// A place on the car where a part is mounted: the room it gives, standing on the floor (or its bracket)
/// at `center`.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Mount {
    pub kind: MountKind,
    pub center: Vec3,
    pub size: Vec3,
}

/// What the rules need of a car, in its own frame.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CarLayout {
    /// The box around everything it draws, couplers included.
    pub min: Vec3,
    pub max: Vec3,
    /// The room inside it, from its floor to its ceiling, between its sides and its ends.
    pub inside: (Vec3, Vec3),
    /// What stops bodies, props and shots.
    pub solids: Vec<Block>,
    /// Its windows' glass, which breaks: whole, it stops them too.
    pub panes: Vec<Block>,
    /// The glass of a leaf of its doors, from the leaf's middle.
    pub leaf_pane: Block,
    pub doors: Vec<CarDoorway>,
    /// The size of a leaf of its doors: its width along the car, its height, its thickness.
    pub leaf: Vec3,
    /// None on an open car, which has no ends to walk out of.
    pub gangway: Option<Gangway>,
    pub lamps: Vec<CarLamp>,
    /// Where its couplers' faces are, the rear one first: another car's meets them there.
    pub couplers: Vec<Vec3>,
    pub mounts: Vec<Mount>,
    /// The pivot of the beam of its pump, once that is on its mount.
    #[serde(default)]
    pub pump: Option<Vec3>,
    /// Where a driver works it at each of its ends, the rear one first: the pivots of its brake's levers,
    /// and the buttons of its horn.
    pub brakes: Vec<Vec3>,
    pub buttons: Vec<Vec3>,
    /// What the merchant's alone has.
    #[serde(default)]
    pub stall: Option<StallLayout>,
}

impl CarLayout {
    /// The height of its floor over the rail tops.
    pub fn floor(&self) -> f32 {
        self.inside.0.y
    }

    /// The way through the gangway at its rear end (0) or its front end (1), from the room inside
    /// out to the coupler's face, where the next car's starts: what a player walks through, and
    /// what its end door fills while nothing is coupled there. None without a gangway.
    pub fn passage(&self, end: usize) -> Option<Block> {
        let gangway = self.gangway?;
        let (inner, outer) = (self.inside.1.x, self.couplers[end].x.abs());
        let sign = if end == 0 { -1.0 } else { 1.0 };
        Some(Block {
            center: Vec3::new(
                sign * (inner + outer) / 2.0,
                self.floor() + gangway.height / 2.0,
                0.0,
            ),
            size: Vec3::new(outer - inner, gangway.height, gangway.width),
        })
    }

    /// The middles of the two leaves shutting the gangway at an end (see [`Self::passage`]), if it has one.
    pub fn end_leaves(&self, end: usize) -> Option<[Vec3; 2]> {
        let gangway = self.gangway?;
        let sign = if end == 0 { -1.0 } else { 1.0 };
        Some([-0.25, 0.25].map(|share| {
            Vec3::new(
                sign * (self.inside.1.x + self.leaf.z),
                self.floor() + gangway.height / 2.0,
                share * gangway.width,
            )
        }))
    }
}

/// What a car is: its layout, and what the track and the motion need of it.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, bevy::reflect::Reflect,
)]
pub enum CarKind {
    /// A car of the metro, which the tunnels are built for (see [`car`]).
    #[default]
    Metro,
    /// The handcar a team starts with: a pallet on two axles, pumped along by hand, open to everything.
    Handcar,
    /// A flat wagon, for what a crew hauls: a deck, open to everything, which nothing drives.
    Flat,
    /// The merchant's: an old tram, whose side opens onto what it sells (see [`super::stall`]).
    /// Nobody gets in, and nothing couples to it.
    Merchant,
}

impl CarKind {
    pub const ALL: [Self; 4] = [Self::Metro, Self::Handcar, Self::Flat, Self::Merchant];

    /// Its layout (see the module's documentation).
    pub fn layout(self) -> &'static CarLayout {
        &self.built().layout
    }

    /// Whether it has walls to be shut in: a handcar is open to everything.
    pub fn is_closed(self) -> bool {
        self.layout().gangway.is_some()
    }

    /// Whether players pull it by hand: not the merchant's.
    pub fn is_pulled(self) -> bool {
        self != Self::Merchant
    }

    /// Its length along the track, from coupler to coupler, in meters.
    pub const fn length(self) -> f32 {
        match self {
            Self::Metro => car::LENGTH,
            Self::Handcar => 3.2,
            Self::Flat => 7.0,
            Self::Merchant => 13.2,
        }
    }

    /// How wide it is, what rides outside its walls included, in meters.
    pub const fn width(self) -> f32 {
        match self {
            Self::Metro => car::WIDTH,
            Self::Handcar => 2.4,
            Self::Flat => 2.7,
            Self::Merchant => car::WIDTH,
        }
    }

    /// The distance between its bogies' pivots, or its axles, around its middle, in meters.
    pub const fn bogies(self) -> f32 {
        match self {
            Self::Metro => car::BOGIES,
            Self::Handcar => 1.6,
            Self::Flat => 3.8,
            Self::Merchant => 7.2,
        }
    }

    /// How heavy it is, in kilograms.
    pub const fn mass(self) -> f32 {
        match self {
            Self::Metro => super::motion::CAR_MASS,
            Self::Handcar => 250.0,
            Self::Flat => 600.0,
            Self::Merchant => super::motion::CAR_MASS,
        }
    }

    pub(super) fn built(self) -> &'static Built {
        static BUILT: LazyLock<Vec<Built>> =
            LazyLock::new(|| FILES.iter().map(|file| Built::of(file)).collect());
        &BUILT[self as usize]
    }
}

/// A layout, and the colliders of what it lays out, each made once.
pub(super) struct Built {
    pub layout: CarLayout,
    /// Those of its solids and of its panes, in their order.
    pub solids: Vec<Collider>,
    pub panes: Vec<Collider>,
    /// That of a leaf of its doors, and as big as a player aiming at it to use it needs it.
    pub leaf: Collider,
    pub handle: Collider,
    /// That of a shut end door, if it has any: as big as its gangway's passage.
    pub end_door: Option<Collider>,
}

impl Built {
    fn of(file: &str) -> Self {
        // Checked by the tests: the file is the one the script wrote.
        let layout: CarLayout =
            ron::from_str(file).unwrap_or_else(|error| panic!("a car's layout: {error}"));
        let cuboid = |size: Vec3| Collider::cuboid(size.x, size.y, size.z);
        let all = |blocks: &[Block]| blocks.iter().map(|block| cuboid(block.size)).collect();
        Self {
            solids: all(&layout.solids),
            panes: all(&layout.panes),
            leaf: cuboid(layout.leaf),
            handle: cuboid(layout.leaf + Vec3::splat(2.0 * super::USE_MARGIN)),
            end_door: layout.passage(0).map(|passage| cuboid(passage.size)),
            layout,
        }
    }
}
