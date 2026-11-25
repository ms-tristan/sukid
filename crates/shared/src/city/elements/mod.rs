//! Everything the city is made of. Each element knows how to build itself into the `CityBuilder` (the Command
//! pattern): the `CityPlan` orchestrator only lists elements and runs them in order.

mod ground;
mod horizon;
mod house;
mod monuments;
mod street_furniture;

pub use ground::{Boundaries, Ground};
pub use horizon::Horizon;
pub use house::{Rooftops, Row};
pub use monuments::{CouncilPalace, TownHall};
pub use street_furniture::{Bench, Canvas, Fountain, Lantern, Stall, Tree};

use super::builder::CityBuilder;

pub trait Element {
    fn build(&self, b: &mut CityBuilder);
}
