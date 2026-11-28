//! Everything the city is made of. Each element knows how to build itself into the `CityBuilder` (the Command
//! pattern): the `CityPlan` orchestrator only lists elements and runs them in order.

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
pub use street_furniture::{Bench, Canvas, Fountain, Lantern, Stall, Tree};
pub use training_yard::{
    GENTLE_RAMP_DEGREES, STEEP_RAMP_DEGREES, TRAINING_WALL_HEIGHTS, TrainingYard, gentle_ramp,
    steep_ramp, training_wall_foot,
};

use super::builder::CityBuilder;

pub trait Element {
    fn build(&self, b: &mut CityBuilder);
}
