//! What the rules need of a car, in its own frame (see [`super::CarPlace`]): `trains/car.ron` in
//! this crate, written with its model by `tools/blender/fixtures/models/train.py`.

use std::sync::LazyLock;

use avian3d::prelude::Collider;
use bevy::math::Vec3;
use serde::{Deserialize, Serialize};

use crate::city::LampKind;

/// The car's layout, as the script wrote it: part of [`crate::config::PROTOCOL_ID`], as both sides
/// build every car from their own copy.
pub const FILE: &str = include_str!("../../trains/car.ron");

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
    /// A failing tube: its light comes and goes.
    #[serde(default)]
    pub flicker: bool,
}

/// What may be mounted in a car later: its places are marked in the bare shell.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, bevy::reflect::Reflect,
)]
pub enum MountKind {
    /// What drives the car by itself: a bare shell is moved by hand.
    Engine,
    /// What the engine draws on, the lamps and the charger (see [`crate::battery`]).
    Battery,
    /// Where a crew leaves what it brings back.
    Cargo,
    /// What warns who is on the track: on a bracket outside, on the car's front end.
    Horn,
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
    pub gangway: Gangway,
    pub lamps: Vec<CarLamp>,
    /// Where its couplers' faces are, the rear one first: another car's meets them there.
    pub couplers: Vec<Vec3>,
    pub mounts: Vec<Mount>,
    /// Where robots charge, standing: the middle of its plate, on the floor.
    pub charger: Vec3,
    /// Where a driver works it at each of its ends, the rear one first: the pivots of its brake's levers,
    /// and the buttons of its horn.
    pub brakes: Vec<Vec3>,
    pub buttons: Vec<Vec3>,
}

impl CarLayout {
    /// The height of its floor over the rail tops.
    pub fn floor(&self) -> f32 {
        self.inside.0.y
    }

    /// The way through the gangway at its rear end (0) or its front end (1), from the room inside
    /// out to the coupler's face, where the next car's starts: what a player walks through, and
    /// what its end door fills while nothing is coupled there.
    pub fn passage(&self, end: usize) -> Block {
        let (inner, outer) = (self.inside.1.x, self.couplers[end].x.abs());
        let sign = if end == 0 { -1.0 } else { 1.0 };
        Block {
            center: Vec3::new(
                sign * (inner + outer) / 2.0,
                self.floor() + self.gangway.height / 2.0,
                0.0,
            ),
            size: Vec3::new(outer - inner, self.gangway.height, self.gangway.width),
        }
    }

    /// The middles of the two leaves shutting the gangway at an end (see [`Self::passage`]).
    pub fn end_leaves(&self, end: usize) -> [Vec3; 2] {
        let sign = if end == 0 { -1.0 } else { 1.0 };
        [-0.25, 0.25].map(|share| {
            Vec3::new(
                sign * (self.inside.1.x + self.leaf.z),
                self.floor() + self.gangway.height / 2.0,
                share * self.gangway.width,
            )
        })
    }
}

/// The car's layout (see the module's documentation).
pub fn layout() -> &'static CarLayout {
    static LAYOUT: LazyLock<CarLayout> = LazyLock::new(|| {
        // Checked by the tests: the file is the one the script wrote.
        ron::from_str(FILE).unwrap_or_else(|error| panic!("trains/car.ron: {error}"))
    });
    &LAYOUT
}

/// The colliders of its solids, in their order.
pub(super) fn solid_colliders() -> &'static [Collider] {
    static COLLIDERS: LazyLock<Vec<Collider>> = LazyLock::new(|| colliders(&layout().solids));
    &COLLIDERS
}

/// The colliders of its panes, in their order.
pub(super) fn pane_colliders() -> &'static [Collider] {
    static COLLIDERS: LazyLock<Vec<Collider>> = LazyLock::new(|| colliders(&layout().panes));
    &COLLIDERS
}

fn colliders(blocks: &[Block]) -> Vec<Collider> {
    let cuboid = |block: &Block| Collider::cuboid(block.size.x, block.size.y, block.size.z);
    blocks.iter().map(cuboid).collect()
}

/// The collider of a leaf of its doors.
pub(super) fn leaf_collider() -> &'static Collider {
    static LEAF: LazyLock<Collider> = LazyLock::new(|| {
        let leaf = layout().leaf;
        Collider::cuboid(leaf.x, leaf.y, leaf.z)
    });
    &LEAF
}

/// The collider of a shut end door: as big as its gangway's passage.
pub(super) fn end_door_collider() -> &'static Collider {
    static END_DOOR: LazyLock<Collider> = LazyLock::new(|| {
        let size = layout().passage(0).size;
        Collider::cuboid(size.x, size.y, size.z)
    });
    &END_DOOR
}

/// A leaf as big as a player aiming at it to use it needs it.
pub(super) fn leaf_handle() -> &'static Collider {
    static HANDLE: LazyLock<Collider> = LazyLock::new(|| {
        let leaf = layout().leaf + Vec3::splat(2.0 * super::USE_MARGIN);
        Collider::cuboid(leaf.x, leaf.y, leaf.z)
    });
    &HANDLE
}
