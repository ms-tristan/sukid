//! Everything the city is made of. Each element knows how to build itself into the `CityBuilder`
//! (the Command pattern): a map only lists elements, which are built in order.

mod drop_tower;
mod ground;
mod horizon;
mod house;
mod monuments;
mod street_furniture;
mod training_yard;

pub use drop_tower::{DROP_LEDGE_TOP, DROP_TOWER_TOP, DropTower};
pub use ground::{Boundaries, Ground};
pub use horizon::Horizon;
pub use house::{Rooftops, Row};
pub use monuments::{CouncilPalace, TownHall};
pub use street_furniture::{Awning, Bench, Fountain, Lantern, Stall, Tree};
pub use training_yard::{
    GENTLE_RAMP_DEGREES, STEEP_RAMP_DEGREES, TRAINING_WALL_HEIGHTS, TrainingYard, gentle_ramp,
    steep_ramp, training_wall_foot,
};

use serde::{Deserialize, Serialize};

use super::builder::CityBuilder;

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
    Ground,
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
}

impl Element {
    pub(super) fn build(&self, b: &mut CityBuilder) {
        match self {
            Self::Ground => Ground.build(b),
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
        }
    }
}
