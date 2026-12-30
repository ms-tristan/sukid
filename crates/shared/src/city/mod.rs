//! The city a map describes, at real scale (1 unit = 1 meter).
//!
//! A [`Map`] lists [`Element`]s; each element builds itself into the `CityBuilder`, which keeps
//! the colliders ([`Solid`]s) and the perches, and hands everything visible to a [`Canvas`]:
//! - the simulation uses no canvas, only the colliders (see [`crate::arena::Arena`]);
//! - the client's canvas turns shapes and models into meshes.
//!
//! The details are random but seeded by the map, and the colliders never depend on what the
//! canvas does, so every machine computes the same city from the same map.
//!
//! The default map is the town square: a square of about 120 × 86 m, with a boulevard around it
//! and four avenues lined with houses.
//!
//! On a map with a [`Terrain`](crate::terrain::Terrain), what the elements build stands on the
//! ground under it: a house, a tree or a monument is lifted to the height of the ground at its
//! foot (see [`CityBuilder::stand_on_ground_at`]). The landmarks laid out for the town square
//! (the plaza, the drop tower, the training yard) stay at the lowest ground.

mod builder;
mod elements;
mod fixture;
mod material;
pub mod rng;
mod swing;
pub mod tunnel;
mod water;

use bevy::math::{Vec2, Vec3};
use bevy::transform::components::Transform;
use serde::{Deserialize, Serialize};

use crate::doors::Doorway;
use crate::map::Map;
use crate::terrain::Hole;
use builder::CityBuilder;
pub use builder::{Solid, turn_by};
pub use elements::{
    Ambient, Awning, BENCH_RADIUS, Bench, Clip, CouncilPalace, DROP_LEDGE_TOP, DROP_TOWER_TOP,
    DropTower, Element, FOUNTAIN_RADIUS, Face, Faces, Fixture, Fountain, GENTLE_RAMP_DEGREES,
    Imported, LANTERN_RADIUS, Lantern, MAX_PARKED_CARS, MAX_PART_SIZE, Module, ParkedTrain, Part,
    PartShape, Rooftops, Row, SCALES, STALL_HALF, STEEP_RAMP_DEGREES, Stall, StandingTrain,
    TRAINING_WALL_HEIGHTS, TREE_RADIUS, TownHall, TrainingYard, Tree, box_faces, gentle_ramp,
    steep_ramp, training_wall_foot,
};
pub use fixture::{
    Emitter, FIXTURE_SCALE, FixtureGroup, FixtureKind, Hinge, Lamp, Layout, Piece, Pieces, Slope,
};
pub use material::Material;
pub use swing::{MAX_CHAIN, Swing};
pub use water::{DROWNING_DEPTH, Water};

// The town square's dimensions, which its landmarks are laid out for.
pub const SQUARE: Vec2 = Vec2::new(120.0, 86.0);
pub const BOULEVARD: f32 = 20.0;
pub const AVENUE: f32 = 24.0;
pub const AVENUE_END: f32 = 220.0;
/// Depth of the houses lining the streets.
pub const HOUSE_DEPTH: f32 = 12.0;

/// A scenery material, which the client maps to a real one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Paint {
    Stone,
    DarkStone,
    Plaster(usize),
    Wood,
    Slate,
    Tile,
    Square,
    GroundInlay,
    Road,
    Foliage,
    Water,
    Glass,
    StainedGlass,
}

/// The number of plaster colors [`Paint::Plaster`] picks from.
pub const PLASTERS: usize = 5;

/// A shape the client knows how to mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Cuboid(Vec3),
    /// A gable: a triangular prism of base `width` and height `height`, from z = 0 to z = -depth.
    Prism {
        width: f32,
        height: f32,
        depth: f32,
    },
    /// A pointed (equilateral) arch, 0.2 m thick, standing on y = 0.
    PointedArch {
        width: f32,
        height: f32,
    },
    Cone {
        radius: f32,
        height: f32,
        resolution: u32,
    },
    Cylinder {
        radius: f32,
        height: f32,
        resolution: u32,
    },
    /// A unit icosphere.
    Hill,
    /// A flat ring lying in the xy plane.
    Ring {
        inner: f32,
        outer: f32,
    },
    Torus {
        minor: f32,
        major: f32,
    },
    /// A ramp: a box `length` long (along x) and `width` wide (along z), standing on y = 0, whose
    /// top rises from `low` at -x to `high` at +x.
    Ramp {
        length: f32,
        width: f32,
        low: f32,
        high: f32,
    },
}

/// A model made in Blender.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Model {
    /// The index of a house variant in [`Canvas::houses`].
    House(usize),
    /// A prop or landmark, by name.
    Prop(&'static str),
    /// A model the map brings (see [`crate::pack`]), by its place among the pack's models, and
    /// the texture (by its place among the pack's textures) that covers it, if any.
    Imported { asset: u8, texture: Option<u8> },
    /// A building or a piece of street furniture of the game (see [`FixtureKind`]).
    Fixture(FixtureKind),
    /// One of a fixture's models of a part that isn't a box (see [`PartShape::Model`]).
    Part { fixture: FixtureKind, index: u16 },
}

/// What an editor shows of what the game doesn't draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mark {
    /// A wall only bodies meet (see [`Clip`]).
    Clip,
    /// A collider without a drawing: what stops bodies, props and shots around a shape.
    Solid,
    /// A flight of stairs, as bodies walk it.
    Slope,
    /// Where a tunnel module meets the next (see [`tunnel::Portal`]): its opening.
    Portal,
}

/// What kind of light a lamp gives: each has its color, in the client's atmosphere.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LampKind {
    /// The warm lanterns of the town square.
    #[default]
    Lantern,
    /// An orange sodium street lamp.
    Sodium,
    /// A bare incandescent bulb, yellow.
    Bulb,
    /// A fluorescent tube, cold and pale.
    Tube,
    /// A flame, red and orange.
    Flame,
    /// A signal or a sign, red.
    Signal,
}

impl LampKind {
    /// Every kind, in the order of their declaration.
    pub const ALL: [Self; 6] = [
        Self::Lantern,
        Self::Sodium,
        Self::Bulb,
        Self::Tube,
        Self::Flame,
        Self::Signal,
    ];
}

/// A sound a place makes on its own, looping where it is (see [`Canvas::sound`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AmbientSound {
    /// The hum of a transformer.
    Hum,
    /// The drone of boilers and pumps.
    Boiler,
    /// Water dripping in a cellar.
    Drip,
    /// The wind blowing through a tunnel.
    Draught,
    /// A radio murmuring behind a wall.
    Radio,
    /// The crackle of a fire.
    Fire,
    /// Water rushing down rapids, or a fall.
    Rapids,
    /// A samovar simmering.
    Samovar,
    /// Someone calling in Morse, on a radio.
    Call,
}

impl AmbientSound {
    /// Every one, in the order of the editor's list.
    pub const ALL: [Self; 9] = [
        Self::Hum,
        Self::Boiler,
        Self::Drip,
        Self::Draught,
        Self::Radio,
        Self::Fire,
        Self::Rapids,
        Self::Samovar,
        Self::Call,
    ];

    /// What the editor calls it.
    pub fn label(self) -> &'static str {
        match self {
            Self::Hum => "Transformer hum",
            Self::Boiler => "Boiler drone",
            Self::Drip => "Dripping water",
            Self::Draught => "Tunnel draught",
            Self::Radio => "Radio",
            Self::Fire => "Fire",
            Self::Rapids => "Rushing water",
            Self::Samovar => "Samovar",
            Self::Call => "Radio call",
        }
    }
}

/// A house variant: its facade width, and whether it's all stone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HouseKind {
    pub width: f32,
    pub stone: bool,
}

/// What draws the city. Every call gives a world transform.
pub trait Canvas {
    /// The house variants available.
    fn houses(&self) -> &[HouseKind] {
        &[]
    }
    /// `outlined`: inked and casting shadows if big enough; otherwise flat (ground, water, haze).
    fn shape(&mut self, _paint: Paint, _shape: Shape, _transform: Transform, _outlined: bool) {}
    fn model(&mut self, _model: Model, _transform: Transform) {}
    /// A lamp of some kind (its color), as bright as `intensity` (a street lamp gives 350,000) and
    /// lighting what is within `range` meters.
    fn light(&mut self, _transform: Transform, _intensity: f32, _range: f32, _kind: LampKind) {}
    /// A failing lamp, whose light comes and goes. It is a lamp
    /// like the others for a canvas that doesn't tell them apart.
    fn flickering_light(
        &mut self,
        transform: Transform,
        intensity: f32,
        range: f32,
        kind: LampKind,
    ) {
        self.light(transform, intensity, range, kind);
    }
    /// The middle of something that shines, a bulb or a flame: a lamp's light comes from in front
    /// of it, for the wall behind to be lit, but its glow is seen there.
    fn glow(&mut self, _at: Vec3, _of: Material) {}
    /// A sound looping at `at`, heard around it.
    fn sound(&mut self, _at: Vec3, _sound: AmbientSound) {}
    /// A face of a part, of `material`, through its four `corners` (counter-clockwise seen from
    /// its front), in the world.
    fn quad(&mut self, _material: Material, _corners: [Vec3; 4]) {}
    /// Whether what is drawn from now on is underground (a tunnel module): the sun and the sky
    /// hardly light it, whatever is around it.
    fn underground(&mut self, _below: bool) {}
    /// What the game doesn't draw and an editor shows: a box of `size`, placed by `transform`.
    fn mark(&mut self, _mark: Mark, _transform: Transform, _size: Vec3) {}
    /// Water flowing (see [`Water`]): its surface, drawn moving.
    fn water(&mut self, _water: &Water) {}
    /// The `index`th pane of glass of the city (see [`crate::glass`]), drawn on its own: its
    /// faces, each of a material, counter-clockwise from outside, in the world.
    fn pane(&mut self, _index: usize, _faces: &[(Material, [Vec3; 4])]) {}
    /// A swing (see [`Swing`]), drawn moving.
    fn swing(&mut self, _swing: &Swing) {}
    /// A grid of the relief of the ground, drawn where the flat ground is (see
    /// [`Element::Ground`]), but over its holes.
    fn terrain(&mut self, _grid: &crate::relief::Grid) {}
}

/// Draws nothing: for the colliders alone.
struct NoCanvas;

impl Canvas for NoCanvas {}

/// What a map's city is made of, besides its looks.
pub struct Frame {
    pub solids: Vec<Solid>,
    /// Walls only bodies meet (players and creatures): props and shots go through them.
    pub clips: Vec<Solid>,
    /// Where birds can land: high edges and rims of the city.
    pub perches: Vec<Vec3>,
    /// The doors of the city, closed, in the order its elements list them.
    pub doors: Vec<Doorway>,
    /// The waters that flow, and drown whoever goes into them.
    pub waters: Vec<Water>,
    /// The panes of glass, which break (see [`crate::glass`]).
    pub panes: Vec<crate::glass::Pane>,
    /// The paths trains follow (see [`tunnel`]).
    pub rails: Vec<tunnel::Stretch>,
    /// Where tunnel modules meet.
    pub portals: Vec<tunnel::Portal>,
    /// Where the map stands trains, and how many cars each has (see [`crate::train`]).
    pub trains: Vec<ParkedTrain>,
    /// The middles of the stations' platforms, where trains stop.
    pub stops: Vec<Vec3>,
}

/// Where the ground of `map` is open (see [`PartShape::Opening`]), in the world: over its tunnel
/// modules' stairs, and its own openings.
pub fn openings(map: &Map) -> Vec<Hole> {
    parts(map)
        .filter_map(|part| match part.shape {
            PartShape::Opening { size } => Some(Hole {
                center: part.at,
                half: size / 2.0,
                yaw: part.yaw,
            }),
            _ => None,
        })
        .collect()
}

/// The great rooms of `map` above the ground (see [`PartShape::Interior`]), in the world.
pub fn halls(map: &Map) -> Vec<crate::hall::Hall> {
    parts(map)
        .filter_map(|part| match part.shape {
            PartShape::Interior { size, gap } => Some(crate::hall::Hall {
                room: Hole {
                    center: part.at,
                    half: size / 2.0,
                    yaw: part.yaw,
                },
                gap,
            }),
            _ => None,
        })
        .collect()
}

/// The parts of `map`, its tunnel modules' included, in the world and in the order they are built.
fn parts(map: &Map) -> impl Iterator<Item = Part> {
    map.elements.iter().flat_map(|element| match element {
        Element::Module(module) => module
            .kind
            .parts()
            .map(|part| part.placed(module.pivot(), module.yaw))
            .collect(),
        Element::Part(part) => vec![*part],
        _ => Vec::new(),
    })
}

/// Builds the city of `map` onto `canvas`, and returns what it is made of.
pub fn build(map: &Map, canvas: &mut dyn Canvas) -> Frame {
    let mut builder = CityBuilder::new(canvas, map.seed, map.relief());
    builder.holes = openings(map);
    builder.laid = (map.elements.iter())
        .flat_map(|element| match element {
            Element::Module(module) => module.rails(),
            Element::Part(part) => part.rail().into_iter().collect(),
            _ => Vec::new(),
        })
        .collect();
    let dressing = tunnel::dressing::parts(map);
    let all: Vec<Part> = parts(map).chain(dressing.iter().copied()).collect();
    builder.panes = crate::glass::panes(&all);
    for element in &map.elements {
        element.build(&mut builder);
    }
    builder.underground(true);
    for part in dressing {
        Element::Part(part).build(&mut builder);
    }
    builder.underground(false);
    Frame {
        solids: builder.solids,
        clips: builder.clips,
        perches: builder.perches,
        doors: builder.doors,
        waters: builder.waters,
        panes: builder.panes,
        rails: builder.rails,
        portals: builder.portals,
        trains: builder.trains,
        stops: builder.stops,
    }
}

/// What the city of `map` is made of, without drawing it.
pub fn frame(map: &Map) -> Frame {
    build(map, &mut NoCanvas)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A canvas with house variants, like the client's.
    struct WithHouses(Vec<HouseKind>, usize);

    impl Canvas for WithHouses {
        fn houses(&self) -> &[HouseKind] {
            &self.0
        }
        fn model(&mut self, _model: Model, _transform: Transform) {
            self.1 += 1;
        }
    }

    #[test]
    fn the_colliders_do_not_depend_on_the_canvas() {
        let houses = [7.0, 8.5, 10.0]
            .into_iter()
            .flat_map(|width| [false, true].map(|stone| HouseKind { width, stone }))
            .collect();
        let map = Map::town_square();
        let mut canvas = WithHouses(houses, 0);
        assert_eq!(build(&map, &mut canvas).solids, frame(&map).solids);
        assert!(canvas.1 > 200, "only {} models", canvas.1);
    }

    /// A solid moved `dx` meters along `x`.
    fn moved(solid: Solid, dx: f32) -> Solid {
        solid.moved(Vec3::new(dx, 0.0, 0.0))
    }

    /// A solid moved by `by` on the ground plane.
    fn moved_in_plane(solid: Solid, by: Vec2) -> Solid {
        solid.moved(Vec3::new(by.x, 0.0, by.y))
    }

    #[test]
    fn a_monument_stands_where_its_element_says_along_x_too() {
        let frame_at = |x: f32| {
            let mut map = Map::empty(Vec2::splat(400.0));
            map.elements = vec![
                Element::TownHall(TownHall {
                    at: Vec2::new(x, -63.0),
                    yaw: 0.0,
                    scale: 1.0,
                    height: 0.0,
                }),
                Element::CouncilPalace(CouncilPalace {
                    at: Vec2::new(x, -240.0),
                    yaw: 0.0,
                    scale: 1.0,
                    height: 0.0,
                }),
            ];
            frame(&map)
        };
        let (home, away) = (frame_at(0.0), frame_at(75.0));
        assert!(home.solids.len() > 20);
        assert_eq!(home.solids.len(), away.solids.len());
        // Every collider and perch is the same, 75 m along: the whole monument moved.
        let close = |a: Vec3, b: Vec3| a.distance(b) < 1e-3;
        for (a, b) in home.solids.iter().zip(&away.solids) {
            let expected = moved(*a, 75.0);
            assert_eq!(
                core::mem::discriminant(&expected),
                core::mem::discriminant(b)
            );
            let (want, got) = (format!("{expected:?}"), format!("{b:?}"));
            // The same numbers, to float noise: compare what is printed to the centimeter.
            let round = |text: &str| {
                text.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
                    .filter_map(|n| n.parse::<f32>().ok())
                    .map(|n| (n * 100.0).round() as i64)
                    .collect::<Vec<_>>()
            };
            assert_eq!(round(&want), round(&got), "{a:?}");
        }
        for (a, b) in home.perches.iter().zip(&away.perches) {
            assert!(close(*a + Vec3::X * 75.0, *b), "{a} {b}");
        }
        // And what stands on `x` 0 is unchanged by the existence of the shift.
        assert_eq!(frame_at(0.0).solids, home.solids);
    }

    #[test]
    fn a_turned_monument_has_its_colliders_turned_around_its_middle() {
        let frame_with = |yaw: f32| {
            let mut map = Map::empty(Vec2::splat(400.0));
            map.elements = vec![Element::CouncilPalace(CouncilPalace {
                at: Vec2::new(10.0, -240.0),
                yaw,
                scale: 1.0,
                height: 0.0,
            })];
            frame(&map)
        };
        let straight = frame_with(0.0);
        let middle = Vec2::new(10.0, -240.0 - CouncilPalace::DEPTH / 2.0);
        // Any angle works, not only quarters.
        for yaw in [core::f32::consts::FRAC_PI_2, 0.6, -2.0, 3.0] {
            let turned = frame_with(yaw);
            assert_eq!(turned.solids.len(), straight.solids.len());
            let near = |want: Vec2, got: Vec2| assert!(want.distance(got) < 1e-3, "{want} {got}");
            let around = |p: Vec2| middle + turn_by(p - middle, yaw);
            for (a, b) in straight.solids.iter().zip(&turned.solids) {
                match (a, b) {
                    (
                        Solid::Block {
                            center: a,
                            size: sa,
                            yaw: ya,
                        },
                        Solid::Block {
                            center: b,
                            size: sb,
                            yaw: yb,
                        },
                    ) => {
                        near(around(Vec2::new(a.x, a.z)), Vec2::new(b.x, b.z));
                        assert_eq!((a.y, sa), (b.y, sb));
                        assert!((yb - ya - yaw).abs() < 1e-5);
                    }
                    (
                        Solid::Box {
                            center: a,
                            half: ha,
                            yaw: ya,
                            ..
                        },
                        Solid::Box {
                            center: b,
                            half: hb,
                            yaw: yb,
                            ..
                        },
                    ) => {
                        near(around(*a), *b);
                        assert_eq!(ha, hb);
                        assert!((yb - ya - yaw).abs() < 1e-5);
                    }
                    (Solid::Cylinder { center: a, .. }, Solid::Cylinder { center: b, .. }) => {
                        near(around(*a), *b);
                    }
                    _ => panic!("{a:?} became {b:?}"),
                }
            }
        }
    }

    #[test]
    fn an_imported_model_is_solid_where_it_stands_and_turns_with_its_yaw() {
        let frame_with = |yaw: f32| {
            let mut map = Map::empty(Vec2::splat(100.0));
            let mut model = Imported::new(
                0,
                Vec2::new(20.0, 10.0),
                Vec3::new(-1.0, 0.0, -2.0),
                Vec3::new(3.0, 5.0, 2.0),
            );
            model.yaw = yaw;
            model.scale = 2.0;
            map.elements = vec![Element::Imported(model)];
            frame(&map)
        };
        let solids = frame_with(0.0).solids;
        let [Solid::Block { center, size, yaw }] = solids[..] else {
            panic!("one box for one model: {solids:?}")
        };
        // Twice the size of the box in the file, and its middle twice as far from the origin.
        assert_eq!(size, Vec3::new(8.0, 10.0, 8.0));
        assert_eq!(center, Vec3::new(22.0, 5.0, 10.0));
        assert_eq!(yaw, 0.0);
        // A quarter turn swings the middle of the box round the origin of the model.
        let turned = frame_with(core::f32::consts::FRAC_PI_2).solids;
        let [Solid::Block { center, yaw, .. }] = turned[..] else {
            panic!()
        };
        assert!(
            (center - Vec3::new(20.0, 5.0, 8.0)).length() < 1e-4,
            "{center}"
        );
        assert!((yaw - core::f32::consts::FRAC_PI_2).abs() < 1e-6);
    }

    #[test]
    fn a_scaled_element_has_its_colliders_scaled_around_its_middle() {
        let frame_with = |scale: f32| {
            let mut map = Map::empty(Vec2::splat(400.0));
            map.elements = vec![
                Element::CouncilPalace(CouncilPalace {
                    at: Vec2::new(10.0, -240.0),
                    yaw: 0.0,
                    scale,
                    height: 0.0,
                }),
                Element::Tree(Tree {
                    at: Vec2::new(5.0, 5.0),
                    yaw: 0.0,
                    scale,
                    height: 0.0,
                }),
            ];
            frame(&map)
        };
        let (small, big) = (frame_with(1.0).solids, frame_with(2.0).solids);
        assert_eq!(small.len(), big.len());
        let middle = Vec3::new(10.0, 0.0, -240.0 - CouncilPalace::DEPTH / 2.0);
        for (a, b) in small.iter().zip(&big) {
            match (a, b) {
                (
                    Solid::Block {
                        center: a,
                        size: sa,
                        ..
                    },
                    Solid::Block {
                        center: b,
                        size: sb,
                        ..
                    },
                ) => {
                    assert!((*sb - *sa * 2.0).length() < 1e-3);
                    assert!(
                        (*b - (middle + (*a - middle) * 2.0)).length() < 1e-3,
                        "{a} {b}"
                    );
                }
                (Solid::Cylinder { radius: a, .. }, Solid::Cylinder { radius: b, .. }) => {
                    assert!((b - a * 2.0).abs() < 1e-4);
                }
                (Solid::Box { half: a, .. }, Solid::Box { half: b, .. }) => {
                    assert!((*b - *a * 2.0).length() < 1e-4);
                }
                _ => panic!("{a:?} became {b:?}"),
            }
        }
    }

    #[test]
    fn the_drop_tower_and_the_training_yard_move_with_their_element() {
        let frame_with = |tower: Vec2, yard: Vec2| {
            let mut map = Map::empty(Vec2::splat(400.0));
            map.elements = vec![
                Element::DropTower(DropTower {
                    at: tower,
                    height: 0.0,
                }),
                Element::TrainingYard(TrainingYard {
                    at: yard,
                    height: 0.0,
                }),
            ];
            frame(&map)
        };
        let home = frame_with(DropTower::default().at, TrainingYard::default().at);
        let by = Vec2::new(12.0, -7.0);
        let away = frame_with(
            DropTower::default().at + by,
            TrainingYard::default().at + by,
        );
        assert!(home.solids.len() > 50);
        assert_eq!(home.solids.len(), away.solids.len());
        for (a, b) in home.solids.iter().zip(&away.solids) {
            let moved_by = |dx: f32, dz: f32| moved_in_plane(*a, Vec2::new(dx, dz));
            assert_eq!(moved_by(by.x, by.y), *b);
        }
        for (a, b) in home.perches.iter().zip(&away.perches) {
            assert!((*a + Vec3::new(by.x, 0.0, by.y)).distance(*b) < 1e-3);
        }
    }

    #[test]
    fn a_floating_element_is_solid_from_where_it_floats() {
        let frame_with = |height: f32| {
            let mut map = Map::empty(Vec2::splat(100.0));
            map.elements = vec![
                Element::Tree(Tree {
                    at: Vec2::new(5.0, 5.0),
                    yaw: 0.0,
                    scale: 1.0,
                    height,
                }),
                Element::CouncilPalace(CouncilPalace {
                    at: Vec2::new(0.0, -60.0),
                    yaw: 0.0,
                    scale: 1.0,
                    height,
                }),
            ];
            frame(&map)
        };
        let (grounded, floating) = (frame_with(0.0), frame_with(30.0));
        assert_eq!(grounded.solids.len(), floating.solids.len());
        let [Solid::Cylinder { float: on, .. }, ..] = grounded.solids[..] else {
            panic!("a tree first")
        };
        let [Solid::Cylinder { float, base, .. }, ..] = floating.solids[..] else {
            panic!("a tree first")
        };
        // Nothing under it stops anyone: it is solid from 30 m up.
        assert_eq!((on, float, base), (0.0, 30.0, 30.0));
        // What a building is made of goes up with it, perches included.
        for (a, b) in grounded.solids.iter().zip(&floating.solids).skip(1) {
            assert_eq!(a.moved(Vec3::Y * 30.0), *b);
        }
        for (a, b) in grounded.perches.iter().zip(&floating.perches) {
            assert!((*a + Vec3::Y * 30.0).distance(*b) < 1e-3);
        }
    }

    #[test]
    fn the_town_square_keeps_its_monuments_in_the_middle() {
        let map = Map::town_square();
        assert!(map.elements.contains(&Element::TownHall(TownHall {
            at: Vec2::new(0.0, -63.0),
            yaw: 0.0,
            scale: 1.0,
            height: 0.0,
        })));
        assert!(
            map.elements
                .contains(&Element::CouncilPalace(CouncilPalace {
                    at: Vec2::new(0.0, -240.0),
                    yaw: 0.0,
                    scale: 1.0,
                    height: 0.0,
                }))
        );
    }

    /// A canvas keeping what the rules don't: lamps and sounds.
    #[derive(Default)]
    struct Recorder {
        lamps: Vec<(Vec3, f32, f32, LampKind)>,
        sounds: Vec<(Vec3, AmbientSound)>,
    }

    impl Canvas for Recorder {
        fn light(&mut self, t: Transform, intensity: f32, range: f32, kind: LampKind) {
            self.lamps.push((t.translation, intensity, range, kind));
        }
        fn sound(&mut self, at: Vec3, sound: AmbientSound) {
            self.sounds.push((at, sound));
        }
    }

    /// The numbers of what is printed, to the millimeter.
    fn rounded(value: &impl core::fmt::Debug) -> Vec<i64> {
        format!("{value:?}")
            .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == 'e'))
            .filter_map(|n| n.parse::<f32>().ok())
            .map(|n| (n * 1000.0).round() as i64)
            .collect()
    }

    /// Whether two lists hold the same things, in the same order, to the millimeter or so.
    fn same<T: core::fmt::Debug>(a: &[T], b: &[T]) -> Result<(), String> {
        if a.len() != b.len() {
            return Err(format!("{} against {}", a.len(), b.len()));
        }
        for (a, b) in a.iter().zip(b) {
            let close = rounded(a)
                .into_iter()
                .zip(rounded(b))
                .all(|(a, b)| (a - b).abs() <= 2);
            if !close || rounded(a).len() != rounded(b).len() {
                return Err(format!("{a:?} against {b:?}"));
            }
        }
        Ok(())
    }

    #[test]
    fn a_fixture_broken_apart_is_the_same_fixture() {
        for &kind in FixtureKind::ALL {
            let fixture = Fixture {
                kind,
                at: Vec2::new(3.0, -4.0),
                yaw: 0.7,
                height: 0.5,
            };
            let mut whole = Map::empty(Vec2::splat(400.0));
            whole.elements = vec![Element::Fixture(fixture)];
            let mut apart = Map::empty(Vec2::splat(400.0));
            let parts = fixture.broken_apart(0.0, kind.label(), &mut apart.groups);
            apart.elements = parts.into_iter().map(Element::Part).collect();
            let (mut a, mut b) = (Recorder::default(), Recorder::default());
            let (whole_frame, apart_frame) = (build(&whole, &mut a), build(&apart, &mut b));
            // In any order: the city's colliders are one shape.
            let sorted = |solids: &[Solid]| {
                let mut solids = solids.to_vec();
                solids.sort_by_key(rounded);
                solids
            };
            let checks = [
                (
                    "solids",
                    same(&sorted(&whole_frame.solids), &sorted(&apart_frame.solids)),
                ),
                ("clips", same(&whole_frame.clips, &apart_frame.clips)),
                ("perches", same(&whole_frame.perches, &apart_frame.perches)),
                ("doors", same(&whole_frame.doors, &apart_frame.doors)),
                ("lamps", same(&a.lamps, &b.lamps)),
                ("sounds", same(&a.sounds, &b.sounds)),
            ];
            for (what, check) in checks {
                if let Err(error) = check {
                    panic!("{kind:?}, {what}: {error}");
                }
            }
            assert_eq!(apart.groups[0], kind.label(), "the fixture is a group");
        }
    }

    #[test]
    fn there_are_perches_all_over_the_city() {
        let perches = frame(&Map::town_square()).perches;
        assert!(perches.len() > 50, "{} perches", perches.len());
        assert!(
            perches
                .iter()
                .all(|perch| perch.is_finite() && perch.y > 0.5)
        );
        let spread = perches
            .iter()
            .map(|perch| Vec2::new(perch.x, perch.z).length())
            .fold(0.0_f32, f32::max);
        assert!(spread > 60.0, "all within {spread} m");
    }
}
