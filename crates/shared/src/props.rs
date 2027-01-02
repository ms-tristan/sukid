//! Props: the physical objects of the world. Some are [items](crate::items), some
//! [supplies](crate::pickups).
//!
//! Only the server simulates them. Clients display them slightly in the past, between two server
//! updates, and use the same shapes as the server to find what their player aims at and bumps into.
//!
//! Adding a prop is adding a [`PropKind`] and its [`PropDefinition`] (and its model on the client).

use crate::aim::Aim;
use crate::arena::Arena;
use crate::city::tunnel::{HALF_WIDTH, HEIGHT};
use crate::decorations::DecorationKind;
use crate::items::ItemKind;
use crate::pickups::PickupKind;
use crate::player;
use crate::protocol::{Orientation, Position};
use crate::ragdoll::BodyPart;
use crate::train::{self, CarDoors, CarPlace};
use crate::upgrades::Upgrade;
use crate::vehicles::VehicleKind;
use avian3d::collision::collider::contact_query;
use avian3d::prelude::Collider;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use core::f32::consts::PI;
use lightyear::prelude::PeerId;
use serde::{Deserialize, Serialize};

/// How close to the aimed line a prop must be to be targeted when nothing is exactly on it, in
/// meters: small items lying on the floor would be tedious to aim at otherwise.
const TARGETING_TOLERANCE: f32 = 0.18;

/// Players can't walk through props at least this heavy, in kilograms. They push lighter ones away.
const BLOCKING_MASS: f32 = 30.0;

/// Gives props their collision shape.
pub struct PropPlugin;

impl Plugin for PropPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(kind_added).add_observer(scale_added);
    }
}

/// How many times bigger than its definition a prop is, which a map can ask for: its collider
/// follows, and so does its mass (the density stays the same). A prop without it is its normal
/// size.
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Reflect)]
#[component(immutable)]
pub struct PropScale(pub f32);

/// The radius of the smallest sphere around a prop's collider, whatever the prop's scale.
pub fn collider_radius(collider: &Collider) -> f32 {
    collider.shape().compute_local_bounding_sphere().radius()
}

impl PropShape {
    /// The same shape, `scale` times bigger.
    pub const fn scaled(self, scale: f32) -> Self {
        match self {
            Self::Cuboid { size } => Self::Cuboid {
                size: Vec3::new(size.x * scale, size.y * scale, size.z * scale),
            },
            Self::Sphere { radius } => Self::Sphere {
                radius: radius * scale,
            },
            Self::Cylinder { radius, height } => Self::Cylinder {
                radius: radius * scale,
                height: height * scale,
            },
            Self::Capsule { radius, length } => Self::Capsule {
                radius: radius * scale,
                length: length * scale,
            },
            Self::Basket { size, floor } => Self::Basket {
                size: Vec3::new(size.x * scale, size.y * scale, size.z * scale),
                floor: floor * scale,
            },
        }
    }
}

/// Gives a prop its collider once its kind is known, and again if its scale arrives after it.
fn kind_added(
    trigger: On<Add<PropKind>>,
    props: Query<(&PropKind, Option<&PropScale>)>,
    commands: Commands,
) {
    add_collider(trigger.entity, props, commands);
}

fn scale_added(
    trigger: On<Add<PropScale>>,
    props: Query<(&PropKind, Option<&PropScale>)>,
    commands: Commands,
) {
    add_collider(trigger.entity, props, commands);
}

fn add_collider(
    entity: Entity,
    props: Query<(&PropKind, Option<&PropScale>)>,
    mut commands: Commands,
) {
    if let Ok((kind, scale)) = props.get(entity) {
        let scale = scale.map_or(1.0, |scale| scale.0);
        commands
            .entity(entity)
            .insert(kind.definition().shape.scaled(scale).collider());
    }
}

/// What a prop is.
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
#[component(immutable)]
pub enum PropKind {
    Crate,
    Barrel,
    Ball,
    Plank,
    HeavyCrate,
    SteelBlock,
    /// What drives a train's car once set on its mount (see [`crate::train::Lever`]).
    Engine,
    /// What a driver warns with, once set on the bracket of a car's front (see [`crate::train::Blasts`]).
    Horn,
    /// What a train runs on, once set on a car's mount (see [`crate::battery`]).
    Battery,
    /// Warms who stays by it (see [`crate::samovar`]).
    Samovar,
    /// A safe, which blows and blasts wear down until its door gives: two make short work of it,
    /// one makes a lot of noise.
    Strongbox,
    /// What came down from a tunnel's ceiling and fills it, wall to wall: nothing goes by, trains no more
    /// than players, until a blast beside it clears it.
    Rockfall,
    /// Two wheels on their axle, lying, as under a handcar.
    Axle,
    /// A freight pallet, as a handcar's deck.
    Pallet,
    /// What a handcar is driven by, set on its deck (see [`crate::train::pump`]).
    Pump,
    /// What lights the track ahead of a train, once set on its front: with that train's power.
    Headlamp,
    /// The government's, in a station: calls the merchant (see [`crate::train::stall`]).
    Telephone,
    /// A sheet of steel out of a car's side, which stands on the edge of a deck.
    Side,
    /// Where robots wake, charge and come back to, wherever it is carried: it holds the batteries that feed them,
    /// and the train it is set on (see [`crate::battery::Charger`]).
    Charger,
    /// What gives a great hall its power, once it is thrown (see [`crate::hall`]): once, for good.
    Breaker,
    /// The steel shutter of a strongroom, which goes up once its hall has power (see [`crate::hall`]).
    Shutter,
    /// A shopping trolley: what is laid in its basket goes where it is pushed.
    Trolley,
    /// What gives a place its light, standing on a [`Self::FuseBoard`] (see [`crate::gate`]): as heavy as a sack of
    /// cement, one carries it in both hands.
    Fuse,
    /// Where a fuse stands: without one, what it feeds is dark.
    FuseBoard,
    /// One of the two leaves of the sealed gate.
    GateLeaf,
    /// An item lying in the world.
    Item(ItemKind),
    /// Supplies lying in the world.
    Pickup(PickupKind),
    /// A part of a body (see [`crate::ragdoll`]).
    Body(BodyPart),
    /// A car or a lorry (see [`crate::vehicles`]).
    Vehicle(VehicleKind),
    /// What a train is decorated with (see [`crate::decorations`]).
    Decoration(DecorationKind),
    /// What a robot is improved with, in its straps (see [`crate::upgrades`]).
    Upgrade(Upgrade),
}

/// The physical properties of a prop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PropDefinition {
    pub label: &'static str,
    pub shape: PropShape,
    /// In kilograms.
    pub mass: f32,
    pub friction: f32,
    /// How much it bounces, from 0 to 1.
    pub restitution: f32,
}

/// The shape of a prop, centered on its center of mass. Dimensions are in meters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PropShape {
    Cuboid {
        size: Vec3,
    },
    Sphere {
        radius: f32,
    },
    /// Upright: along the `Y` axis.
    Cylinder {
        radius: f32,
        height: f32,
    },
    /// Along the `Y` axis; `length` is that of the cylinder between the two half spheres.
    Capsule {
        radius: f32,
        length: f32,
    },
    /// A box open at the top, its bottom `floor` over the feet of the whole: what is laid in it stays.
    Basket {
        size: Vec3,
        floor: f32,
    },
}

/// How a prop and the body of a player affect each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerContact {
    /// Players walk over items and supplies without kicking them around.
    Ignored,
    /// Players push the prop away, and are never slowed down by it. As it can't affect them, its
    /// replication delay can't make them mispredict their movement.
    Pushed,
    /// Players can't walk through the prop, and may stand on it.
    Blocked,
}

impl PropKind {
    /// Every kind of prop, besides the items and the bodies.
    pub const BASIC: [Self; 25] = [
        Self::Crate,
        Self::Barrel,
        Self::Ball,
        Self::Plank,
        Self::HeavyCrate,
        Self::SteelBlock,
        Self::Engine,
        Self::Horn,
        Self::Battery,
        Self::Samovar,
        Self::Strongbox,
        Self::Rockfall,
        Self::Axle,
        Self::Pallet,
        Self::Pump,
        Self::Headlamp,
        Self::Side,
        Self::Charger,
        Self::Telephone,
        Self::Breaker,
        Self::Shutter,
        Self::Trolley,
        Self::Fuse,
        Self::FuseBoard,
        Self::GateLeaf,
    ];

    /// Every kind of prop the level places: all of them but the bodies, which only dead players
    /// leave.
    pub fn all() -> impl Iterator<Item = Self> {
        Self::BASIC
            .into_iter()
            .chain(ItemKind::ALL.into_iter().map(Self::Item))
            .chain(PickupKind::ALL.into_iter().map(Self::Pickup))
            .chain(VehicleKind::ALL.into_iter().map(Self::Vehicle))
            .chain(DecorationKind::ALL.into_iter().map(Self::Decoration))
            .chain(Upgrade::ALL.into_iter().map(Self::Upgrade))
    }

    /// The vehicle it is, if it's one.
    pub const fn vehicle(self) -> Option<VehicleKind> {
        match self {
            Self::Vehicle(vehicle) => Some(vehicle),
            _ => None,
        }
    }

    /// How much shots, blows and blasts it takes before it gives (in the damage they do to
    /// players), for what they wear down: a vehicle goes off, a strongbox opens.
    pub const fn toughness(self) -> Option<f32> {
        match self {
            Self::Vehicle(vehicle) => Some(vehicle.toughness()),
            Self::Strongbox => Some(320.0),
            _ => None,
        }
    }

    /// Whether nothing moves it: no hand, no blow, no train.
    pub const fn is_fixed(self) -> bool {
        matches!(
            self,
            Self::Rockfall
                | Self::Telephone
                | Self::Breaker
                | Self::Shutter
                | Self::FuseBoard
                | Self::GateLeaf
        )
    }

    /// The item players get by picking the prop up, if it's one.
    pub const fn item(self) -> Option<ItemKind> {
        match self {
            Self::Item(item) => Some(item),
            _ => None,
        }
    }

    /// The supplies players get by picking the prop up, if it's some.
    pub const fn pickup(self) -> Option<PickupKind> {
        match self {
            Self::Pickup(pickup) => Some(pickup),
            _ => None,
        }
    }

    /// Whether a shot sets it off (see [`crate::explosions`]): the red barrels.
    pub const fn explodes(self) -> bool {
        matches!(self, Self::Barrel)
    }

    pub const fn definition(self) -> PropDefinition {
        match self {
            Self::Crate => PropDefinition {
                label: "Crate",
                shape: PropShape::Cuboid {
                    size: Vec3::splat(0.8),
                },
                mass: 18.0,
                friction: 0.6,
                restitution: 0.1,
            },
            Self::Barrel => PropDefinition {
                label: "Barrel",
                shape: PropShape::Cylinder {
                    radius: 0.35,
                    height: 1.0,
                },
                mass: 42.0,
                friction: 0.5,
                restitution: 0.1,
            },
            Self::Ball => PropDefinition {
                label: "Ball",
                shape: PropShape::Sphere { radius: 0.3 },
                mass: 4.0,
                friction: 0.7,
                restitution: 0.7,
            },
            Self::Plank => PropDefinition {
                label: "Plank",
                shape: PropShape::Cuboid {
                    size: Vec3::new(0.35, 0.08, 2.2),
                },
                mass: 9.0,
                friction: 0.6,
                restitution: 0.2,
            },
            Self::HeavyCrate => PropDefinition {
                label: "Heavy crate",
                shape: PropShape::Cuboid {
                    size: Vec3::splat(1.1),
                },
                mass: 90.0,
                friction: 0.2,
                restitution: 0.0,
            },
            Self::SteelBlock => PropDefinition {
                label: "Steel block",
                shape: PropShape::Cuboid {
                    size: Vec3::new(1.6, 0.9, 1.2),
                },
                mass: 400.0,
                friction: 0.6,
                restitution: 0.0,
            },
            // Dragged by one player on a car's floor or a platform, and through a doorway however
            // it turns: its diagonal is under a doorway's width.
            Self::Engine => PropDefinition {
                label: "Engine",
                shape: PropShape::Cuboid {
                    size: Vec3::new(1.1, 0.85, 0.65),
                },
                mass: 100.0,
                friction: 0.2,
                restitution: 0.0,
            },
            // Light enough to be lifted onto its bracket.
            Self::Horn => PropDefinition {
                label: "Train horn",
                shape: PropShape::Cuboid {
                    size: Vec3::new(0.36, 0.3, 0.42),
                },
                mass: 8.0,
                friction: 0.6,
                restitution: 0.1,
            },
            // Dragged as the engine is, and as easily through a doorway.
            Self::Battery => PropDefinition {
                label: "Train battery",
                shape: PropShape::Cuboid {
                    size: Vec3::new(0.8, 0.7, 0.55),
                },
                mass: 80.0,
                friction: 0.2,
                restitution: 0.0,
            },
            Self::Axle => PropDefinition {
                label: "Axle and its wheels",
                shape: PropShape::Cylinder {
                    radius: 0.42,
                    height: 1.76,
                },
                mass: 70.0,
                friction: 0.6,
                restitution: 0.0,
            },
            // As big as it is, one player alone lifts it, and the pump too.
            Self::Pallet => PropDefinition {
                label: "Pallet",
                shape: PropShape::Cuboid {
                    size: Vec3::new(3.0, 0.22, 2.4),
                },
                mass: 42.0,
                friction: 0.5,
                restitution: 0.0,
            },
            Self::Pump => PropDefinition {
                label: "Handcar pump",
                shape: PropShape::Cuboid {
                    size: Vec3::new(0.98, 1.1, 0.6),
                },
                mass: 46.0,
                friction: 0.5,
                restitution: 0.0,
            },
            Self::Headlamp => PropDefinition {
                label: "Headlamp",
                shape: PropShape::Cuboid {
                    size: Vec3::new(0.42, 0.5, 0.42),
                },
                mass: 18.0,
                friction: 0.6,
                restitution: 0.1,
            },
            Self::Side => PropDefinition {
                label: "Steel side",
                shape: PropShape::Cuboid {
                    size: Vec3::new(1.44, 1.0, 0.08),
                },
                mass: 36.0,
                friction: 0.5,
                restitution: 0.0,
            },
            // As tall as a robot, and one alone lifts it still, whatever it holds.
            Self::Charger => PropDefinition {
                label: "Charger",
                shape: PropShape::Cuboid {
                    size: Vec3::new(1.1, 1.6, 0.64),
                },
                mass: 45.0,
                friction: 0.5,
                restitution: 0.0,
            },
            // As the battery is.
            Self::Samovar => PropDefinition {
                label: "Samovar",
                shape: PropShape::Cylinder {
                    radius: 0.32,
                    height: 1.05,
                },
                mass: 60.0,
                friction: 0.4,
                restitution: 0.05,
            },
            Self::Strongbox => PropDefinition {
                label: "Strongbox",
                shape: PropShape::Cuboid {
                    size: Vec3::new(0.75, 0.95, 0.7),
                },
                mass: 260.0,
                friction: 0.6,
                restitution: 0.0,
            },
            // An iron post against a station's wall, as high as who calls.
            Self::Telephone => PropDefinition {
                label: "Government telephone",
                shape: PropShape::Cuboid {
                    size: Vec3::new(0.56, 1.8, 0.4),
                },
                mass: 200.0,
                friction: 0.6,
                restitution: 0.0,
            },
            // On a wall, as high as who throws it.
            Self::Breaker => PropDefinition {
                label: "Main breaker",
                shape: PropShape::Cuboid {
                    size: Vec3::new(1.1, 1.5, 0.3),
                },
                mass: 200.0,
                friction: 0.6,
                restitution: 0.0,
            },
            // As wide and as high as the way in it shuts.
            Self::Shutter => PropDefinition {
                label: "Steel shutter",
                shape: PropShape::Cuboid {
                    size: Vec3::new(3.44, 3.36, 0.1),
                },
                mass: 400.0,
                friction: 0.6,
                restitution: 0.0,
            },
            Self::Trolley => PropDefinition {
                label: "Shopping trolley",
                shape: PropShape::Basket {
                    size: Vec3::new(1.1, 1.0, 0.66),
                    floor: 0.48,
                },
                mass: 24.0,
                friction: 0.08,
                restitution: 0.05,
            },
            // Under what players walk into without moving it: it gives way before who carries it.
            Self::Fuse => PropDefinition {
                label: "Fuse",
                shape: PropShape::Cuboid {
                    size: Vec3::new(0.24, 0.74, 0.24),
                },
                mass: 25.0,
                friction: 0.7,
                restitution: 0.0,
            },
            // A slate on its iron stand, as high as one reaches.
            Self::FuseBoard => PropDefinition {
                label: "Fuse board",
                shape: PropShape::Cuboid {
                    size: Vec3::new(0.7, 2.0, 0.2),
                },
                mass: 200.0,
                friction: 0.6,
                restitution: 0.0,
            },
            // Wider than the way it shuts, and half as high: it turns its flat to who comes, along `x`.
            Self::GateLeaf => PropDefinition {
                label: "Gate leaf",
                shape: PropShape::Cuboid {
                    size: Vec3::new(0.2, 2.2, 5.0),
                },
                mass: 6_000.0,
                friction: 0.6,
                restitution: 0.0,
            },
            // As wide and as high as a tunnel inside.
            Self::Rockfall => PropDefinition {
                label: "Rockfall",
                shape: PropShape::Cuboid {
                    size: Vec3::new(2.6, HEIGHT, 2.0 * HALF_WIDTH),
                },
                mass: 200_000.0,
                friction: 0.8,
                restitution: 0.0,
            },
            Self::Item(item) => item.definition().prop,
            Self::Pickup(pickup) => pickup.definition(),
            Self::Body(part) => part.definition(),
            Self::Vehicle(vehicle) => vehicle.definition(),
            Self::Upgrade(upgrade) => upgrade.definition(),
            Self::Decoration(decoration) => decoration.definition(),
        }
    }

    pub fn player_contact(self) -> PlayerContact {
        if self.item().is_some() || self.pickup().is_some() {
            PlayerContact::Ignored
        } else if self == Self::Axle {
            // As heavy as it is, it rolls away from who walks into it.
            PlayerContact::Pushed
        } else if self.definition().mass >= BLOCKING_MASS {
            PlayerContact::Blocked
        } else {
            PlayerContact::Pushed
        }
    }
}

impl PropShape {
    pub fn collider(self) -> Collider {
        match self {
            Self::Cuboid { size } => Collider::cuboid(size.x, size.y, size.z),
            Self::Sphere { radius } => Collider::sphere(radius),
            Self::Cylinder { radius, height } => Collider::cylinder(radius, height),
            Self::Capsule { radius, length } => Collider::capsule(radius, length),
            Self::Basket { size, floor } => basket(size, floor),
        }
    }

    /// The size of the box around the shape, in meters.
    pub fn size(self) -> Vec3 {
        match self {
            Self::Cuboid { size } | Self::Basket { size, .. } => size,
            Self::Sphere { radius } => Vec3::splat(2.0 * radius),
            Self::Cylinder { radius, height } => Vec3::new(2.0 * radius, height, 2.0 * radius),
            Self::Capsule { radius, length } => {
                Vec3::new(2.0 * radius, length + 2.0 * radius, 2.0 * radius)
            }
        }
    }

    /// In cubic meters.
    pub fn volume(self) -> f32 {
        match self {
            Self::Cuboid { size } | Self::Basket { size, .. } => size.element_product(),
            Self::Sphere { radius } => 4.0 / 3.0 * PI * radius.powi(3),
            Self::Cylinder { radius, height } => PI * radius.powi(2) * height,
            Self::Capsule { radius, length } => {
                PI * radius.powi(2) * length + 4.0 / 3.0 * PI * radius.powi(3)
            }
        }
    }

    /// The radius of the smallest sphere containing the shape, whatever its orientation.
    pub fn bounding_radius(self) -> f32 {
        match self {
            Self::Cuboid { size } | Self::Basket { size, .. } => size.length() / 2.0,
            Self::Sphere { radius } => radius,
            Self::Cylinder { radius, height } => Vec2::new(radius, height / 2.0).length(),
            Self::Capsule { radius, length } => length / 2.0 + radius,
        }
    }
}

/// How thick the sides of a basket are, in meters: a box falls through what is thinner in one step.
const WICKER: f32 = 0.05;

/// A basket on its frame: its four sides and its bottom, and under it one block as low as its wheels, narrower than
/// it, for it to tip on what it runs into and not to catch.
fn basket(size: Vec3, floor: f32) -> Collider {
    let (half, sides) = (size / 2.0, size.y - floor);
    let middle = floor + sides / 2.0 - half.y;
    let side =
        |at: Vec3, size: Vec3| (at, Quat::IDENTITY, Collider::cuboid(size.x, size.y, size.z));
    let along = Vec3::new(size.x, sides, WICKER);
    let across = Vec3::new(WICKER, sides, size.z);
    Collider::compound(vec![
        side(Vec3::new(0.0, middle, half.z - WICKER / 2.0), along),
        side(Vec3::new(0.0, middle, WICKER / 2.0 - half.z), along),
        side(Vec3::new(half.x - WICKER / 2.0, middle, 0.0), across),
        side(Vec3::new(WICKER / 2.0 - half.x, middle, 0.0), across),
        side(
            Vec3::new(0.0, floor / 2.0 - half.y, 0.0),
            Vec3::new(size.x * 0.86, floor, size.z * 0.86),
        ),
    ])
}

/// Marks a prop (or a train's car) that a player holds at a distance, pulling the point it grabbed
/// towards where it aims.
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Reflect)]
#[component(immutable)]
pub struct Grabbed {
    /// The player. Unlike an entity, its id is the same on every side.
    pub by: PeerId,
    /// How far from the player's eyes the point is held, in meters.
    pub distance: f32,
    /// The point held, in the prop's frame (a car's: its [`CarPlace`](crate::train::CarPlace)).
    pub grip: Vec3,
}

/// A prop found along a line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PropHit {
    pub entity: Entity,
    pub kind: PropKind,
    /// How far along the line, in meters.
    pub distance: f32,
    /// Whether the line meets it, rather than goes by it: only then is it in front of what the line meets
    /// further on.
    pub is_met: bool,
}

impl PropHit {
    /// How far it is, if it is in front of what is further along the line.
    pub fn in_front(self) -> Option<f32> {
        self.is_met.then_some(self.distance)
    }
}

/// Finds props along lines.
#[derive(SystemParam)]
pub struct PropCaster<'w, 's> {
    arena: Res<'w, Arena>,
    props: Query<
        'w,
        's,
        (
            Entity,
            &'static PropKind,
            &'static Position,
            &'static Orientation,
            &'static Collider,
        ),
    >,
    cars: Query<'w, 's, (&'static CarPlace, &'static CarDoors)>,
}

impl PropCaster<'_, '_> {
    /// The first prop within `radius` of the line from `origin` along `direction` (a unit vector).
    /// The line doesn't go through the city, nor through a train's car: what lies in a shut car
    /// is out of reach from outside.
    pub fn cast(&self, origin: Vec3, direction: Vec3, range: f32, radius: f32) -> Option<PropHit> {
        let range = self
            .arena
            .raycast(origin, direction, range)
            .unwrap_or(range);
        let cars = self.cars.iter().map(|(place, doors)| ((), place, doors));
        let range = train::nearest(cars, origin, direction, range).map_or(range, |(_, car)| car);
        self.cast_through(origin, direction, range, radius, None)
    }

    /// How far a shot of `shooter` from `origin` along `direction` (a unit vector) goes before a prop, the
    /// city or a car stops it, up to `range`: through glass and thin walls.
    pub fn shot_length(&self, shooter: Entity, origin: Vec3, direction: Vec3, range: f32) -> f32 {
        let wall = self.arena.stops_shot(origin, direction, range);
        let range = wall.unwrap_or(range);
        let cars = self.cars.iter().map(|(place, doors)| ((), place, doors));
        let car = train::stops_shot(cars, origin, direction, range);
        let range = car.map_or(range, |(_, car)| car);
        self.cast_through(origin, direction, range, 0.0, Some(shooter))
            .map_or(range, |hit| hit.distance)
    }

    /// The first prop within `radius` of the line, through whatever wall is on its way, but `except`: the
    /// one the line starts from.
    pub fn cast_through(
        &self,
        origin: Vec3,
        direction: Vec3,
        range: f32,
        radius: f32,
        except: Option<Entity>,
    ) -> Option<PropHit> {
        self.props
            .iter()
            .filter(|(entity, ..)| Some(*entity) != except)
            .filter_map(|(entity, kind, position, orientation, collider)| {
                let reach = kind.definition().shape.bounding_radius() + radius;
                if distance_to_segment(position.0, origin, direction * range) > reach {
                    return None;
                }
                let distance = if radius > 0.0 {
                    // Only fails for unsupported shapes, and balls support all of ours.
                    contact_query::time_of_impact(
                        &Collider::sphere(radius),
                        origin,
                        Quat::IDENTITY,
                        direction,
                        collider,
                        position.0,
                        orientation.0,
                        Vec3::ZERO,
                        range,
                    )
                    .ok()
                    .flatten()?
                    .time_of_impact
                } else {
                    let (distance, _) = collider.cast_ray(
                        position.0,
                        orientation.0,
                        origin,
                        direction,
                        range,
                        true,
                    )?;
                    distance
                };
                Some(PropHit {
                    entity,
                    kind: *kind,
                    distance,
                    is_met: radius <= 0.0,
                })
            })
            .min_by(|a, b| a.distance.total_cmp(&b.distance))
    }

    /// How far the line from `origin` along `direction` (a unit vector) goes before it meets a prop
    /// or the city, up to `range`.
    pub fn line_length(&self, origin: Vec3, direction: Vec3, range: f32) -> f32 {
        let prop = self.cast(origin, direction, range, 0.0);
        prop.map(|hit| hit.distance)
            .or_else(|| self.arena.raycast(origin, direction, range))
            .unwrap_or(range)
    }

    /// The prop that a player whose eyes are at `eye` can grab or pick up, if any.
    ///
    /// The server decides with this, and clients show the player what the server would decide.
    pub fn target(&self, eye: Vec3, aim: Aim) -> Option<PropHit> {
        let direction = aim.direction();
        self.cast(eye, direction, player::REACH, 0.0)
            .or_else(|| self.cast(eye, direction, player::REACH, TARGETING_TOLERANCE))
            // Nobody picks up a car, nor drags one.
            .filter(|hit| hit.kind.vehicle().is_none())
    }
}

/// Distance between a point and the segment from `start` to `start + extent`.
fn distance_to_segment(point: Vec3, start: Vec3, extent: Vec3) -> f32 {
    let along = (point - start).dot(extent) / extent.length_squared().max(f32::MIN_POSITIVE);
    point.distance(start + extent * along.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    /// In the open, in the middle of the square.
    const EYE: Vec3 = Vec3::new(0.0, 1.5, 0.0);

    fn world_with(props: &[(PropKind, Vec3)]) -> World {
        let mut app = App::new();
        app.add_plugins(PropPlugin);
        crate::map::LoadMap(crate::map::Map::town_square()).apply(app.world_mut());
        for (kind, position) in props {
            app.world_mut()
                .spawn((*kind, Position(*position), Orientation::default()));
        }
        app.world_mut().flush();
        core::mem::take(app.world_mut())
    }

    fn target(world: &mut World, eye: Vec3, direction: Vec3) -> Option<PropKind> {
        let aim = Aim::from_direction(direction);
        world
            .run_system_once(move |caster: PropCaster| caster.target(eye, aim))
            .unwrap()
            .map(|hit| hit.kind)
    }

    #[test]
    fn definitions_are_physically_plausible() {
        for kind in PropKind::all().chain(BodyPart::all().map(PropKind::Body)) {
            let definition = kind.definition();
            let shape = definition.shape;
            assert!(definition.mass > 0.0, "{}", definition.label);
            assert!(shape.volume() > 0.0, "{}", definition.label);
            assert!(shape.bounding_radius() > 0.0, "{}", definition.label);
            assert!((0.0..=1.0).contains(&definition.restitution));
            // The bounding sphere contains the shape, whatever its orientation.
            let collider = shape.collider();
            for direction in [Vec3::X, Vec3::Y, Vec3::Z, Vec3::ONE.normalize()] {
                let start = direction * 10.0;
                let hit =
                    collider.cast_ray(Vec3::ZERO, Quat::IDENTITY, start, -direction, 20.0, true);
                let (distance, _) = hit.unwrap();
                assert!(10.0 - distance <= shape.bounding_radius() + 1e-3);
            }
        }
    }

    #[test]
    fn the_closest_prop_on_the_line_is_targeted() {
        let mut world = world_with(&[
            (PropKind::Barrel, Vec3::new(0.0, 1.5, -2.8)),
            (PropKind::Ball, Vec3::new(0.0, 1.5, -1.5)),
            (PropKind::Crate, Vec3::new(0.0, 1.5, 1.5)),
        ]);
        assert_eq!(target(&mut world, EYE, Vec3::NEG_Z), Some(PropKind::Ball));
        assert_eq!(target(&mut world, EYE, Vec3::Z), Some(PropKind::Crate));
        assert_eq!(target(&mut world, EYE, Vec3::X), None);
    }

    #[test]
    fn a_prop_beside_the_line_is_targeted_but_in_front_of_nothing() {
        let ball = Vec3::new(0.0, 1.5, -1.5);
        let mut world = world_with(&[(PropKind::Ball, ball)]);
        let in_front = |world: &mut World, eye: Vec3| {
            let aim = Aim::from_direction(Vec3::NEG_Z);
            let hit = world.run_system_once(move |caster: PropCaster| caster.target(eye, aim));
            hit.unwrap().map(|hit| hit.in_front().is_some())
        };
        let radius = PropKind::Ball.definition().shape.bounding_radius();
        assert_eq!(in_front(&mut world, EYE), Some(true));
        let beside = EYE + Vec3::X * (radius + 0.5 * TARGETING_TOLERANCE);
        assert_eq!(in_front(&mut world, beside), Some(false));
    }

    #[test]
    fn what_lies_in_a_shut_car_is_out_of_reach_from_outside() {
        // A train's car in the middle of the square, a ball on its floor by its right side.
        let ball = Vec3::new(1.0, 1.4, 0.8);
        let mut world = world_with(&[(PropKind::Ball, ball)]);
        let outside = Vec3::new(1.0, 1.5, 3.0);
        let towards = (ball - outside).normalize();
        assert_eq!(target(&mut world, outside, towards), Some(PropKind::Ball));
        world.spawn((CarPlace::default(), CarDoors::default()));
        assert_eq!(target(&mut world, outside, towards), None);
        let inside = Vec3::new(1.0, 1.5, -0.8);
        assert_eq!(
            target(&mut world, inside, (ball - inside).normalize()),
            Some(PropKind::Ball)
        );
    }

    #[test]
    fn props_out_of_reach_are_not_targeted() {
        let beyond = player::REACH + 0.5;
        let mut world = world_with(&[(PropKind::Ball, EYE + Vec3::NEG_Z * beyond)]);
        assert_eq!(target(&mut world, EYE, Vec3::NEG_Z), None);
        let within = player::REACH - 0.1;
        let mut world = world_with(&[(PropKind::Ball, EYE + Vec3::NEG_Z * within)]);
        assert_eq!(target(&mut world, EYE, Vec3::NEG_Z), Some(PropKind::Ball));
    }

    #[test]
    fn aiming_is_tolerant_unless_something_is_exactly_aimed_at() {
        let bat = PropKind::Item(ItemKind::Bat);
        // Just outside of the bat's 6 cm radius.
        let near_miss = EYE + Vec3::new(0.15, 0.0, -2.0);
        let mut world = world_with(&[(bat, near_miss)]);
        assert_eq!(target(&mut world, EYE, Vec3::NEG_Z), Some(bat));
        // A crate right behind it is what the player actually aims at.
        let mut world = world_with(&[(bat, near_miss), (PropKind::Crate, EYE + Vec3::NEG_Z * 2.6)]);
        assert_eq!(target(&mut world, EYE, Vec3::NEG_Z), Some(PropKind::Crate));
    }

    #[test]
    fn nothing_is_aimed_at_through_the_city() {
        // On either side of the edge of the eastern fountain.
        let eye = Vec3::new(21.5, 1.5, 0.0);
        let before = Vec3::new(22.2, 1.5, 0.0);
        let inside = Vec3::new(24.0, 1.5, 0.0);
        let mut world = world_with(&[(PropKind::Ball, inside)]);
        assert_eq!(target(&mut world, eye, Vec3::X), None);
        let mut world = world_with(&[(PropKind::Ball, before)]);
        assert_eq!(target(&mut world, eye, Vec3::X), Some(PropKind::Ball));
    }

    #[test]
    fn lines_end_at_the_first_prop_or_at_the_city() {
        let mut world = world_with(&[(PropKind::Crate, EYE + Vec3::X * 5.4)]);
        let mut length = |direction: Vec3, range: f32| {
            world
                .run_system_once(move |caster: PropCaster| {
                    caster.line_length(EYE, direction, range)
                })
                .unwrap()
        };
        assert!((length(Vec3::X, 50.0) - 5.0).abs() < 1e-3);
        assert!((length(Vec3::NEG_Y, 50.0) - 1.35).abs() < 1e-3);
        assert_eq!(length(Vec3::NEG_X, 8.0), 8.0);
    }

    #[test]
    fn heavy_props_block_players_and_light_ones_do_not() {
        assert_eq!(PropKind::Crate.player_contact(), PlayerContact::Pushed);
        assert_eq!(
            PropKind::HeavyCrate.player_contact(),
            PlayerContact::Blocked
        );
        let carried = ItemKind::ALL.map(PropKind::Item).into_iter();
        for kind in carried.chain(PickupKind::ALL.map(PropKind::Pickup)) {
            assert_eq!(kind.player_contact(), PlayerContact::Ignored, "{kind:?}");
        }
    }

    #[test]
    fn distances_to_segments() {
        let extent = Vec3::X * 2.0;
        assert_eq!(
            distance_to_segment(Vec3::new(1.0, 3.0, 0.0), Vec3::ZERO, extent),
            3.0
        );
        assert_eq!(distance_to_segment(Vec3::NEG_X, Vec3::ZERO, extent), 1.0);
        assert_eq!(distance_to_segment(Vec3::X * 5.0, Vec3::ZERO, extent), 3.0);
        assert_eq!(distance_to_segment(Vec3::Y, Vec3::ZERO, Vec3::ZERO), 1.0);
    }
}
