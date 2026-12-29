//! Everything the city is made of. Each element knows how to build itself into the `CityBuilder`
//! (the Command pattern): a map only lists elements, which are built in order.

mod drop_tower;
mod fixture;
mod ground;
mod horizon;
mod house;
mod imported;
mod module;
mod monuments;
mod part;
mod street_furniture;
mod train;
mod training_yard;

pub use drop_tower::{DROP_LEDGE_TOP, DROP_TOWER_TOP, DropTower};
pub use fixture::{Ambient, Clip, Fixture};
pub use ground::{Boundaries, Ground, Plaza};
pub use horizon::Horizon;
pub use house::{Rooftops, Row};
pub use imported::Imported;
pub use module::Module;
pub use monuments::{CouncilPalace, TownHall};
pub use part::{Face, Faces, MAX_PART_SIZE, Part, PartShape, box_faces};
pub use street_furniture::{
    Awning, BENCH_RADIUS, Bench, FOUNTAIN_RADIUS, Fountain, LANTERN_RADIUS, Lantern, STALL_HALF,
    Stall, TREE_RADIUS, Tree,
};
pub use train::{MAX_PARKED_CARS, ParkedTrain, StandingTrain};
pub use training_yard::{
    GENTLE_RAMP_DEGREES, STEEP_RAMP_DEGREES, TRAINING_WALL_HEIGHTS, TrainingYard, gentle_ramp,
    steep_ramp, training_wall_foot,
};

use bevy::math::Vec2;
use serde::{Deserialize, Serialize};

use super::builder::CityBuilder;
use crate::pose::{Freedom, Pose, Turns};
use bevy::math::Vec3;

pub use crate::pose::SCALES;

/// The scale of an element that doesn't say (the files written before it existed).
fn one() -> f32 {
    1.0
}

/// What an element placed in one spot lets be changed of how it stands.
struct Spot<'a> {
    at: &'a mut Vec2,
    height: &'a mut f32,
    yaw: Option<&'a mut f32>,
    scale: Option<&'a mut f32>,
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
    DropTower(DropTower),
    TrainingYard(TrainingYard),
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
    /// A building or street furniture of the game (see [`crate::city::FixtureKind`]).
    Fixture(Fixture),
    /// A wall only bodies meet, which the game doesn't draw.
    Clip(Clip),
    /// A sound looping in one place.
    Ambient(Ambient),
    /// A piece of a fixture broken apart: it stands where it says in the world.
    Part(Part),
    /// A tunnel module (see [`crate::city::tunnel`]): it stands where it says in the world.
    Module(Module),
    /// A train standing on the rails (see [`crate::train`]): it stands where it says in the world.
    Train(ParkedTrain),
}

impl Element {
    /// What every element placed in one spot has: where it stands on the ground plane, and, for
    /// most, how far it is turned around its middle (radians) and how many times bigger than it
    /// is laid out (see [`SCALES`]). Rows of houses and blocks of rooftops are shaped by their own
    /// geometry instead.
    fn spot_mut(&mut self) -> Option<Spot<'_>> {
        macro_rules! turning {
            ($e:expr) => {
                Spot {
                    at: &mut $e.at,
                    height: &mut $e.height,
                    yaw: Some(&mut $e.yaw),
                    scale: Some(&mut $e.scale),
                }
            };
        }
        match self {
            Self::TownHall(e) => Some(turning!(e)),
            Self::CouncilPalace(e) => Some(turning!(e)),
            Self::Fountain(e) => Some(turning!(e)),
            Self::Stall(e) => Some(turning!(e)),
            Self::Bench(e) => Some(turning!(e)),
            Self::Tree(e) => Some(turning!(e)),
            Self::Lantern(e) => Some(turning!(e)),
            Self::Imported(e) => Some(turning!(e)),
            Self::Clip(e) => Some(turning!(e)),
            // Made for a player's size: its stairs and doors would stop fitting.
            Self::Fixture(e) => Some(Spot {
                at: &mut e.at,
                height: &mut e.height,
                yaw: Some(&mut e.yaw),
                scale: None,
            }),
            // Made to meet other modules: it only moves and turns.
            Self::Module(e) => Some(Spot {
                at: &mut e.at,
                height: &mut e.height,
                yaw: Some(&mut e.yaw),
                scale: None,
            }),
            Self::Ambient(e) => Some(Spot {
                at: &mut e.at,
                height: &mut e.height,
                yaw: None,
                scale: None,
            }),
            // Laid out along the axes, with ramps: they only move.
            Self::DropTower(e) => Some(Spot {
                at: &mut e.at,
                height: &mut e.height,
                yaw: None,
                scale: None,
            }),
            Self::TrainingYard(e) => Some(Spot {
                at: &mut e.at,
                height: &mut e.height,
                yaw: None,
                scale: None,
            }),
            // It faces along the track it stands on.
            Self::Train(e) => Some(Spot {
                at: &mut e.at,
                height: &mut e.height,
                yaw: None,
                scale: None,
            }),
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
        let spot = copy.spot_mut()?;
        // The `y` of the position is how high above the ground it floats.
        Some(Pose {
            yaw: spot.yaw.map_or(0.0, |yaw| *yaw),
            scale: spot.scale.map_or(1.0, |scale| *scale),
            position: Vec3::new(spot.at.x, *spot.height, spot.at.y),
            ..Pose::default()
        })
    }

    /// What can be changed of its pose.
    pub fn freedom(&self) -> Freedom {
        if let Self::Part(_) = self {
            // Sized along each of its sides, not all at once.
            return Freedom {
                height: true,
                turn: Some(Turns::Free),
                ..Freedom::PLACED
            };
        }
        if matches!(self, Self::Row(_) | Self::Rooftops(_)) {
            // Shaped by their own geometry, but floating like the rest.
            return Freedom {
                height: true,
                ..Freedom::PLACED
            };
        }
        let mut copy = *self;
        match copy.spot_mut() {
            Some(spot) => Freedom {
                height: true,
                turn: spot.yaw.map(|_| Turns::Free),
                scale: spot.scale.is_some(),
                ..Freedom::PLACED
            },
            None => Freedom::PLACED,
        }
    }

    /// Stands the element as `pose` says, as far as it is free to: where, how turned, how big.
    pub fn set_pose(&mut self, pose: Pose) {
        if let Some(spot) = self.spot_mut() {
            *spot.at = pose.ground_position();
            *spot.height = pose.position.y;
            if let Some(yaw) = spot.yaw {
                *yaw = pose.yaw;
            }
            if let Some(scale) = spot.scale {
                *scale = pose.scale.clamp(*SCALES.start(), *SCALES.end());
            }
        }
    }

    /// Moves the element by `by` on the ground plane, whatever it is made of.
    pub fn translate(&mut self, by: Vec2) {
        match self {
            Self::Part(part) => part.at += Vec3::new(by.x, 0.0, by.y),
            Self::Row(Row { start, end, .. }) => {
                *start += by;
                *end += by;
            }
            Self::Rooftops(Rooftops { x0, x1, z0, z1, .. }) => {
                *x0 += by.x;
                *x1 += by.x;
                *z0 += by.y;
                *z1 += by.y;
            }
            element => {
                if let Some(spot) = element.spot_mut() {
                    *spot.at += by;
                }
            }
        }
    }

    /// How many times bigger than it is laid out an element is made, if it can be.
    pub fn scale(&self) -> Option<f32> {
        self.pose().map(|pose| pose.scale)
    }

    /// Whether every number of the element is one a world can be made of: positions and angles
    /// that are numbers, a scale within [`SCALES`], a height that is a number.
    pub fn is_sound(&self) -> bool {
        let geometry = match self {
            Self::Part(part) => part.is_sound(),
            Self::Row(Row {
                start, end, facing, ..
            }) => start.is_finite() && end.is_finite() && facing.is_finite(),
            Self::Rooftops(Rooftops { x0, x1, z0, z1, .. }) => {
                [x0, x1, z0, z1].into_iter().all(|v| v.is_finite())
            }
            Self::Clip(clip) => {
                let pose = Pose {
                    position: Vec3::new(clip.at.x, clip.height, clip.at.y),
                    yaw: clip.yaw,
                    scale: clip.scale,
                    ..Pose::default()
                };
                pose.is_sound() && clip.size.is_finite() && clip.size.cmpgt(Vec3::ZERO).all()
            }
            element => element.pose().is_none_or(|pose| pose.is_sound()),
        };
        geometry && self.height().is_none_or(f32::is_finite)
    }

    /// How high above the ground the element floats, in meters, if it can: everything but the
    /// four that cover the whole map.
    pub fn height(&self) -> Option<f32> {
        match self {
            Self::Row(row) => Some(row.height),
            Self::Rooftops(roofs) => Some(roofs.height),
            element => element.pose().map(|pose| pose.position.y),
        }
    }

    /// Floats the element `height` meters above the ground.
    pub fn set_height(&mut self, height: f32) {
        match self {
            Self::Row(row) => row.height = height,
            Self::Rooftops(roofs) => roofs.height = height,
            element => {
                if let Some(spot) = element.spot_mut() {
                    *spot.height = height;
                }
            }
        }
    }

    pub(super) fn build(&self, b: &mut CityBuilder) {
        match self {
            // Where they say, whatever the ground.
            Self::Part(part) => {
                b.elevate(0.0);
                b.stand_on_the_floor();
                part.build(b);
                return;
            }
            Self::Module(module) => {
                b.elevate(0.0);
                b.stand_on_the_floor();
                module.build(b);
                return;
            }
            Self::Train(train) => {
                train.build(b);
                return;
            }
            _ => {}
        }
        b.elevate(self.height().unwrap_or(0.0));
        match self.anchor() {
            Some(at) => b.stand_on_ground_at(at),
            None => b.stand_on_the_floor(),
        }
        match self {
            Self::Ground => Ground.build(b),
            Self::Plaza => Plaza.build(b),
            Self::Boundaries => Boundaries.build(b),
            Self::Horizon => Horizon.build(b),
            Self::DropTower(element) => element.build(b),
            Self::TrainingYard(element) => element.build(b),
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
            Self::Fixture(element) => element.build(b),
            Self::Clip(element) => element.build(b),
            Self::Ambient(element) => element.build(b),
            Self::Part(_) | Self::Module(_) | Self::Train(_) => {}
        }
    }
}
