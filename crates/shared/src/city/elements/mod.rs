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

use super::builder::CityBuilder;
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
    /// What every element placed in one spot has: where it stands on the ground plane, how far it
    /// is turned around its middle (radians) and how many times bigger than it is laid out (see
    /// [`SCALES`]). Rows of houses and blocks of rooftops are shaped by their own geometry instead.
    fn spot_mut(&mut self) -> Option<(&mut Vec2, &mut f32, &mut f32)> {
        match self {
            Self::TownHall(e) => Some((&mut e.at, &mut e.yaw, &mut e.scale)),
            Self::CouncilPalace(e) => Some((&mut e.at, &mut e.yaw, &mut e.scale)),
            Self::Fountain(e) => Some((&mut e.at, &mut e.yaw, &mut e.scale)),
            Self::Stall(e) => Some((&mut e.at, &mut e.yaw, &mut e.scale)),
            Self::Bench(e) => Some((&mut e.at, &mut e.yaw, &mut e.scale)),
            Self::Tree(e) => Some((&mut e.at, &mut e.yaw, &mut e.scale)),
            Self::Lantern(e) => Some((&mut e.at, &mut e.yaw, &mut e.scale)),
            Self::Imported(e) => Some((&mut e.at, &mut e.yaw, &mut e.scale)),
            _ => None,
        }
    }

    /// Where the element stands on the ground plane, if it's built in one place: it is lifted to
    /// the height of the ground there. Houses and rooftops follow the ground one by one instead.
    pub fn anchor(&self) -> Option<Vec2> {
        self.pose().map(|pose| pose.ground_position())
    }

    /// How the element stands, if it is built in one place: its anchor, and its turn and size.
    pub fn pose(&self) -> Option<Pose> {
        let mut copy = *self;
        let (at, yaw, scale) = copy.spot_mut()?;
        Some(Pose {
            yaw: *yaw,
            scale: *scale,
            ..Pose::on_ground(*at)
        })
    }

    /// What can be changed of its pose.
    pub fn freedom(&self) -> Freedom {
        if self.pose().is_some() {
            Freedom::STANDING
        } else {
            Freedom::PLACED
        }
    }

    /// Stands the element as `pose` says: where, how turned, how big.
    pub fn set_pose(&mut self, pose: Pose) {
        if let Some((at, yaw, scale)) = self.spot_mut() {
            *at = pose.ground_position();
            *yaw = pose.yaw;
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
                if let Some((at, _, _)) = element.spot_mut() {
                    *at += by;
                }
            }
        }
    }

    /// How many times bigger than it is laid out an element is made, if it can be.
    pub fn scale(&self) -> Option<f32> {
        self.pose().map(|pose| pose.scale)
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
