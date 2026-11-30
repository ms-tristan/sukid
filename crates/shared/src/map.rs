//! The map: what the world is made of, as data an editor can open and save.
//!
//! A [`Map`] lists the elements of the city (see [`crate::city`]), where players appear, how far
//! they can go, and the props lying around when the server starts. It is written in RON
//! (`maps/*.ron` in this crate). The town square, [`Map::town_square`], is built into both
//! binaries and is the default.
//!
//! The map is a resource. [`LoadMap`] inserts it together with the [`Arena`] derived from it (the
//! colliders the simulation reads), and whenever the `Map` resource changes afterwards,
//! [`MapPlugin`] rebuilds the arena: whatever edits the map, the rules follow. The server loads
//! the map and sends it to every client with its connect token (see [`crate::auth`]), so both
//! sides always simulate the same one, whatever files the client has.

use std::path::Path;

use bevy::ecs::system::SystemChangeTick;
use bevy::prelude::*;
use core::f32::consts::FRAC_PI_2;
use serde::{Deserialize, Serialize};

use crate::arena::Arena;
use crate::city::{Element, SCALES};
use crate::items::ItemKind;
use crate::npc::NpcKind;
use crate::props::PropKind;
use crate::terrain::Terrain;

/// The town square, in RON (see [`Map::town_square`]).
pub const TOWN_SQUARE: &str = include_str!("../maps/town_square.ron");

/// A map. Every machine building the same `Map` gets the same world: its random details come from
/// [`Map::seed`].
#[derive(Resource, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Map {
    /// Seeds the random details: house variants, puddles, the horizon.
    pub seed: u64,
    /// Half the size of the playable area on the ground plane, in meters: nobody leaves it.
    pub half_extent: Vec2,
    /// Where players appear.
    pub spawns: Vec<Vec3>,
    /// What the city is made of, built in this order (it draws on the random details in turn).
    pub elements: Vec<Element>,
    /// The props lying around when the server starts.
    pub props: Vec<Placement>,
    /// The creatures standing around when the server starts, besides the ones it spawns on its
    /// own (see the server's population).
    #[serde(default)]
    pub creatures: Vec<Creature>,
    /// The relief of the ground. Without one, the ground is flat at height 0.
    #[serde(default)]
    pub terrain: Option<Terrain>,
}

/// A creature of the map, as it stands when the server starts.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Creature {
    pub kind: NpcKind,
    /// Where it stands on the ground plane: its feet are on the ground there.
    pub at: Vec2,
    /// Which way it faces, around the vertical axis, in radians.
    pub yaw: f32,
}

/// A prop of the map, as it lies when the server starts.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub kind: PropKind,
    /// Where its center is.
    pub position: Vec3,
    /// How it's turned around the vertical axis, in radians.
    pub yaw: f32,
    /// How far it is tipped forward (around its own `x` axis), in radians.
    #[serde(default)]
    pub pitch: f32,
    /// How far it is rolled sideways (around its own `z` axis), in radians.
    #[serde(default)]
    pub roll: f32,
    /// How many times bigger than its definition it is: its collider and its mass follow.
    #[serde(default = "one")]
    pub scale: f32,
}

fn one() -> f32 {
    1.0
}

impl Placement {
    /// A prop at rest, upright, its normal size.
    pub fn new(kind: PropKind, position: Vec3, yaw: f32) -> Self {
        Self {
            kind,
            position,
            yaw,
            pitch: 0.0,
            roll: 0.0,
            scale: 1.0,
        }
    }

    /// How it lies: items on their largest side, everything else upright, then turned by its
    /// own angles.
    pub fn orientation(&self) -> Quat {
        let pose = match self.kind {
            PropKind::Item(ItemKind::Bat | ItemKind::Hammer) => Quat::from_rotation_x(-FRAC_PI_2),
            PropKind::Item(ItemKind::Pistol | ItemKind::Rifle) => Quat::from_rotation_z(FRAC_PI_2),
            _ => Quat::IDENTITY,
        };
        Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, self.roll) * pose
    }
}

/// Why a map can't be used.
#[derive(Debug, thiserror::Error)]
pub enum MapError {
    #[error("can't read the map: {0}")]
    Io(#[from] std::io::Error),
    #[error("the map is not valid RON: {0}")]
    Syntax(#[from] ron::error::SpannedError),
    #[error("the map can't be written: {0}")]
    Write(#[from] ron::Error),
    #[error("the map has no spawn point")]
    NoSpawn,
    #[error("the map's limits must be positive")]
    NoRoom,
    #[error("the map has a value that isn't a finite number")]
    NotFinite,
    #[error("an imported model of the map has a size or a scale the game can't use")]
    BadModel,
}

impl Map {
    /// The town square (see [`crate::city`]). It is built into the binary, and the tests check
    /// it: the server, which must not panic, reads [`TOWN_SQUARE`] with [`Map::from_ron`] instead.
    pub fn town_square() -> Self {
        Self::from_ron(TOWN_SQUARE).expect("the built-in map is valid")
    }

    /// Open, flat ground `half_extent` around the origin, where players appear: a new map.
    pub fn empty(half_extent: Vec2) -> Self {
        Self {
            seed: 0,
            half_extent,
            spawns: vec![Vec3::ZERO],
            elements: Vec::new(),
            props: Vec::new(),
            creatures: Vec::new(),
            terrain: None,
        }
    }

    /// Reads a map file.
    pub fn load(path: &Path) -> Result<Self, MapError> {
        Self::from_ron(&std::fs::read_to_string(path)?)
    }

    pub fn from_ron(text: &str) -> Result<Self, MapError> {
        let map: Self = ron::from_str(text)?;
        map.check()?;
        Ok(map)
    }

    /// The map in RON, as its files are written.
    pub fn to_ron(&self) -> Result<String, MapError> {
        let config = ron::ser::PrettyConfig::new()
            .struct_names(false)
            // One element or prop per line.
            .depth_limit(2)
            .extensions(ron::extensions::Extensions::UNWRAP_VARIANT_NEWTYPES);
        Ok(ron::ser::to_string_pretty(self, config)?)
    }

    /// Refuses what the rules can't simulate. Anything else is a valid map, even an empty one.
    pub fn check(&self) -> Result<(), MapError> {
        if self.spawns.is_empty() {
            return Err(MapError::NoSpawn);
        }
        if !self.half_extent.cmpgt(Vec2::ZERO).all() {
            return Err(MapError::NoRoom);
        }
        let finite = self.half_extent.is_finite()
            && self.spawns.iter().all(|spawn| spawn.is_finite())
            && self.props.iter().all(|p| {
                p.position.is_finite()
                    && p.yaw.is_finite()
                    && p.pitch.is_finite()
                    && p.roll.is_finite()
                    && SCALES.contains(&p.scale)
            })
            && self
                .creatures
                .iter()
                .all(|c| c.at.is_finite() && c.yaw.is_finite());
        if !finite {
            return Err(MapError::NotFinite);
        }
        for element in &self.elements {
            if let Element::Imported(model) = element {
                let sound = model.at.is_finite()
                    && model.yaw.is_finite()
                    && model.min.is_finite()
                    && model.max.is_finite()
                    && model.min.cmple(model.max).all()
                    && SCALES.contains(&model.scale);
                if !sound {
                    return Err(MapError::BadModel);
                }
            }
        }
        Ok(())
    }
}

/// Makes `map` the world's map: inserts it, and the [`Arena`] built from it, at once.
pub struct LoadMap(pub Map);

impl Command for LoadMap {
    type Out = ();

    fn apply(self, world: &mut World) {
        world.insert_resource(Arena::new(&self.0));
        world.insert_resource(self.0);
    }
}

/// Keeps the [`Arena`] in step with the [`Map`] resource.
pub struct MapPlugin;

impl Plugin for MapPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PreUpdate,
            rebuild_arena.run_if(resource_exists_and_changed::<Map>),
        );
    }
}

/// Builds the arena again when the map changed after it (an editor edited it, or the map was
/// inserted on its own).
fn rebuild_arena(
    mut commands: Commands,
    map: Res<Map>,
    arena: Option<Res<Arena>>,
    ticks: SystemChangeTick,
) {
    let stale = arena.is_none_or(|arena| {
        map.last_changed()
            .is_newer_than(arena.last_changed(), ticks.this_run())
    });
    if stale {
        commands.insert_resource(Arena::new(&map));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_town_square_is_valid_and_round_trips() {
        let map = Map::town_square();
        assert!(map.elements.len() > 100, "{} elements", map.elements.len());
        assert_eq!(Map::from_ron(&map.to_ron().unwrap()).unwrap(), map);
    }

    #[test]
    fn terrain_and_creatures_round_trip_in_text_and_on_the_wire() {
        let mut map = Map::empty(Vec2::splat(30.0));
        let mut terrain = Terrain::covering(map.half_extent, 4.0).unwrap();
        terrain.set_node(3, 4, 2.5);
        map.terrain = Some(terrain);
        map.creatures = vec![Creature {
            kind: NpcKind::Cat,
            at: Vec2::new(1.0, -2.0),
            yaw: 0.5,
        }];
        let text = map.to_ron().unwrap();
        assert_eq!(Map::from_ron(&text).unwrap(), map);
        let wire = postcard::to_allocvec(&map).unwrap();
        assert_eq!(postcard::from_bytes::<Map>(&wire).unwrap(), map);
    }

    #[test]
    fn old_maps_without_terrain_or_creatures_still_open() {
        let map = Map::from_ron("(seed: 1, half_extent: (10.0, 10.0), spawns: [(0.0, 0.0, 0.0)], elements: [], props: [])")
            .unwrap();
        assert_eq!(map.terrain, None);
        assert!(map.creatures.is_empty());
    }

    #[test]
    fn the_fullest_map_fits_in_a_token_response() {
        // The town square, on the biggest terrain a map may have, every sample different.
        let mut map = Map::town_square();
        let mut terrain = Terrain::covering(map.half_extent, 1.0).unwrap();
        for row in 0..terrain.rows() {
            for column in 0..terrain.columns() {
                terrain.set_node(
                    column,
                    row,
                    ((row * 31 + column * 17) % 4_000) as f32 / 100.0,
                );
            }
        }
        map.terrain = Some(terrain);
        let wire = postcard::to_allocvec(&map).unwrap();
        assert!(
            wire.len() < crate::auth::MAX_RESPONSE_LEN - 4_096,
            "{} bytes",
            wire.len()
        );
    }

    #[test]
    fn broken_maps_are_refused() {
        let empty = Map {
            seed: 0,
            half_extent: Vec2::splat(10.0),
            spawns: vec![],
            elements: vec![],
            props: vec![],
            creatures: vec![],
            terrain: None,
        };
        assert!(matches!(empty.check(), Err(MapError::NoSpawn)));
        let flat = Map {
            spawns: vec![Vec3::ZERO],
            half_extent: Vec2::new(10.0, 0.0),
            ..empty.clone()
        };
        assert!(matches!(flat.check(), Err(MapError::NoRoom)));
        assert!(Map::from_ron("(seed: 1)").is_err());
    }

    #[test]
    fn props_are_reachable_and_above_the_ground() {
        let map = Map::town_square();
        let arena = Arena::new(&map);
        for Placement { kind, position, .. } in map.props {
            // Where a player can stand, nothing of the city is in the way.
            let feet = position.with_y(arena.ground(position));
            assert_eq!(arena.clamp(feet), feet, "{kind:?} at {position}");
            assert!(position.y > feet.y, "{kind:?} at {position}");
        }
    }

    #[test]
    fn players_do_not_appear_inside_props() {
        let map = Map::town_square();
        for spawn in &map.spawns {
            for placement in &map.props {
                let distance = placement.position.xz().distance(spawn.xz());
                let radius = placement.kind.definition().shape.bounding_radius();
                assert!(
                    distance > radius + 2.0 * crate::player::RADIUS,
                    "{placement:?}"
                );
            }
        }
    }

    #[test]
    fn every_prop_can_be_tested_on_the_square() {
        let map = Map::town_square();
        let half = crate::city::SQUARE / 2.0;
        let on_square: Vec<_> = map
            .props
            .iter()
            .filter(|placement| placement.position.xz().abs().cmplt(half).all())
            .collect();
        for kind in PropKind::all() {
            let placed = on_square.iter().any(|placement| placement.kind == kind);
            assert!(placed, "{kind:?}");
        }
        let items = on_square
            .iter()
            .filter(|placement| placement.kind.item().is_some());
        assert!(items.count() > crate::inventory::SLOT_COUNT);
    }

    #[test]
    fn editing_the_map_rebuilds_the_arena() {
        let mut app = App::new();
        app.add_plugins(MapPlugin);
        let empty = Map {
            seed: 0,
            half_extent: Vec2::splat(10.0),
            spawns: vec![Vec3::ZERO],
            elements: vec![],
            props: vec![],
            creatures: vec![],
            terrain: None,
        };
        LoadMap(empty).apply(app.world_mut());
        app.update();
        let at = Vec3::new(30.0, 0.0, 0.0);
        assert_eq!(
            app.world().resource::<Arena>().clamp(at).x,
            10.0 - crate::player::RADIUS
        );
        app.world_mut().resource_mut::<Map>().half_extent = Vec2::splat(50.0);
        app.update();
        assert_eq!(app.world().resource::<Arena>().clamp(at), at);
    }
}
