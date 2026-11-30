//! Everything the city is made of. Each element knows how to build itself into the `CityBuilder`
//! (the Command pattern): a map only lists elements, which are built in order.

mod drop_tower;
mod ground;
mod horizon;
mod house;
mod imported;
mod monuments;
mod street_furniture;
mod training_yard;

pub use drop_tower::{DROP_LEDGE_TOP, DROP_TOWER_TOP, DropTower};
pub use ground::{Boundaries, Ground, Plaza};
pub use horizon::Horizon;
pub use house::{Rooftops, Row};
pub use imported::Imported;
pub use monuments::{CouncilPalace, TownHall};
pub use street_furniture::{
    Awning, BENCH_RADIUS, Bench, FOUNTAIN_RADIUS, Fountain, LANTERN_RADIUS, Lantern, STALL_HALF,
    Stall, TREE_RADIUS, Tree,
};
pub use training_yard::{
    GENTLE_RAMP_DEGREES, STEEP_RAMP_DEGREES, TRAINING_WALL_HEIGHTS, TrainingYard, gentle_ramp,
    steep_ramp, training_wall_foot,
};

use bevy::math::Vec2;
use serde::{Deserialize, Serialize};

use super::builder::{CityBuilder, turn_by};
use crate::pose::{Freedom, Pose};

pub use crate::pose::SCALES;

/// The scale of an element that doesn't say (the files written before it existed).
fn one() -> f32 {
    1.0
}

/// How an element adds itself to the city.
trait Build {
    fn build(&self, b: &mut CityBuilder);
}

/// One piece of a map, as its file lists it: what it is, and where.
///
/// The landmarks without parameters (the ground, the drop tower, the training yard, the horizon,
/// the limits) are laid out for the town square: their geometry is still written in code.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Element {
    /// The ground: the road everywhere, and the relief of the map's terrain.
    Ground,
    /// The raised square of the town square, with its inlays, and the puddles.
    Plaza,
    Boundaries,
    Horizon,
    DropTower,
    TrainingYard,
    TownHall(TownHall),
    CouncilPalace(CouncilPalace),
    Row(Row),
    Rooftops(Rooftops),
    Fountain(Fountain),
    Stall(Stall),
    Bench(Bench),
    Tree(Tree),
    Lantern(Lantern),
    /// A model the map brings.
    Imported(Imported),
}

impl Element {
    /// Where the element stands on the ground plane, if it's built in one place: it is lifted to
    /// the height of the ground there. Houses and rooftops follow the ground one by one instead.
    pub fn anchor(&self) -> Option<Vec2> {
        match self {
            Self::TownHall(TownHall { x, z, .. })
            | Self::CouncilPalace(CouncilPalace { x, z, .. }) => Some(Vec2::new(*x, *z)),
            Self::Fountain(Fountain { center: at, .. })
            | Self::Stall(Stall { at, .. })
            | Self::Bench(Bench { at, .. })
            | Self::Tree(Tree { at, .. })
            | Self::Lantern(Lantern { at, .. })
            | Self::Imported(Imported { at, .. }) => Some(*at),
            _ => None,
        }
    }

    /// How the element stands, if it is built in one place: its anchor, and its turn and size.
    /// Rows of houses and blocks of rooftops are shaped by their own geometry instead.
    pub fn pose(&self) -> Option<Pose> {
        let at = self.anchor()?;
        let yaw = match self {
            // A bench faces a direction, not an angle.
            Self::Bench(bench) => bench.facing.x.atan2(bench.facing.y),
            _ => self.yaw().unwrap_or(0.0),
        };
        Some(Pose {
            yaw,
            scale: self.scale().unwrap_or(1.0),
            ..Pose::on_ground(at)
        })
    }

    /// What can be changed of its pose.
    pub fn freedom(&self) -> Freedom {
        if self.anchor().is_some() {
            Freedom::STANDING
        } else {
            Freedom::PLACED
        }
    }

    /// Stands the element as `pose` says, as far as it is free to: where, how turned, how big.
    pub fn set_pose(&mut self, pose: Pose) {
        self.set_anchor(pose.ground_position());
        match self {
            Self::Bench(bench) => bench.facing = turn_by(Vec2::Y, pose.yaw),
            _ => {
                if let Some(yaw) = self.yaw_mut() {
                    *yaw = pose.yaw;
                }
            }
        }
        if let Some(scale) = self.scale_mut() {
            *scale = pose.scale.clamp(*SCALES.start(), *SCALES.end());
        }
    }

    /// Moves the element by `by` on the ground plane, whatever it is made of.
    pub fn translate(&mut self, by: Vec2) {
        match self {
            Self::Row(Row { start, end, .. }) => {
                *start += by;
                *end += by;
            }
            Self::Rooftops(Rooftops { x0, x1, z0, z1 }) => {
                *x0 += by.x;
                *x1 += by.x;
                *z0 += by.y;
                *z1 += by.y;
            }
            element => {
                if let Some(at) = element.anchor() {
                    element.set_anchor(at + by);
                }
            }
        }
    }

    /// Moves what is built in one place, so that it stands at `at`.
    pub fn set_anchor(&mut self, at: Vec2) {
        match self {
            Self::TownHall(TownHall { x, z, .. })
            | Self::CouncilPalace(CouncilPalace { x, z, .. }) => {
                (*x, *z) = (at.x, at.y);
            }
            Self::Fountain(Fountain { center, .. }) => *center = at,
            Self::Stall(Stall { at: here, .. })
            | Self::Bench(Bench { at: here, .. })
            | Self::Tree(Tree { at: here, .. })
            | Self::Lantern(Lantern { at: here, .. })
            | Self::Imported(Imported { at: here, .. }) => *here = at,
            _ => {}
        }
    }

    /// How far an element is turned around its middle, in radians, if it has a yaw of its own:
    /// everything placed in one place does. Rows, benches and blocks of rooftops are turned
    /// through their own geometry instead.
    pub fn yaw(&self) -> Option<f32> {
        let mut copy = *self;
        copy.yaw_mut().map(|yaw| *yaw)
    }

    /// The same, to change it.
    pub fn yaw_mut(&mut self) -> Option<&mut f32> {
        match self {
            Self::TownHall(TownHall { yaw, .. })
            | Self::CouncilPalace(CouncilPalace { yaw, .. })
            | Self::Fountain(Fountain { yaw, .. })
            | Self::Stall(Stall { yaw, .. })
            | Self::Tree(Tree { yaw, .. })
            | Self::Lantern(Lantern { yaw, .. })
            | Self::Imported(Imported { yaw, .. }) => Some(yaw),
            _ => None,
        }
    }

    /// How many times bigger than it is laid out an element is made, if it can be: everything
    /// placed in one spot can. Rows and blocks of rooftops are resized through their own geometry.
    pub fn scale(&self) -> Option<f32> {
        let mut copy = *self;
        copy.scale_mut().map(|scale| *scale)
    }

    /// The same, to change it.
    pub fn scale_mut(&mut self) -> Option<&mut f32> {
        match self {
            Self::TownHall(TownHall { scale, .. })
            | Self::CouncilPalace(CouncilPalace { scale, .. })
            | Self::Fountain(Fountain { scale, .. })
            | Self::Stall(Stall { scale, .. })
            | Self::Bench(Bench { scale, .. })
            | Self::Tree(Tree { scale, .. })
            | Self::Lantern(Lantern { scale, .. })
            | Self::Imported(Imported { scale, .. }) => Some(scale),
            _ => None,
        }
    }

    pub(super) fn build(&self, b: &mut CityBuilder) {
        match self.anchor() {
            Some(at) => b.stand_on_ground_at(at),
            None => b.stand_on_the_floor(),
        }
        match self {
            Self::Ground => Ground.build(b),
            Self::Plaza => Plaza.build(b),
            Self::Boundaries => Boundaries.build(b),
            Self::Horizon => Horizon.build(b),
            Self::DropTower => DropTower.build(b),
            Self::TrainingYard => TrainingYard.build(b),
            Self::TownHall(element) => element.build(b),
            Self::CouncilPalace(element) => element.build(b),
            Self::Row(element) => element.build(b),
            Self::Rooftops(element) => element.build(b),
            Self::Fountain(element) => element.build(b),
            Self::Stall(element) => element.build(b),
            Self::Bench(element) => element.build(b),
            Self::Tree(element) => element.build(b),
            Self::Lantern(element) => element.build(b),
            Self::Imported(element) => element.build(b),
        }
    }
}
