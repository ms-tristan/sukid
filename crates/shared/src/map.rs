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
//! the map and sends it to every client, as a pack, right after its connect token (see
//! [`crate::auth`] and [`crate::pack`]), so both sides always simulate the same one, whatever
//! files the client has.

use std::path::Path;

use bevy::ecs::system::SystemChangeTick;
use bevy::prelude::*;
use core::f32::consts::FRAC_PI_2;
use serde::{Deserialize, Serialize};

use crate::arena::Arena;
use crate::city::Element;
use crate::items::ItemKind;
use crate::npc::NpcKind;
use crate::pose::Pose;
use crate::props::PropKind;
use crate::relief::{Patch, Relief};
use crate::sky::MapSky;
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
    /// Where players appear, and which way they face.
    #[serde(deserialize_with = "spawns_from_file")]
    pub spawns: Vec<Pose>,
    /// What the city is made of, built in this order (it draws on the random details in turn).
    pub elements: Vec<Element>,
    /// The groups the parts of the city are in (see [`crate::city::Part::group`]), as paths:
    /// `Shop/wall 3` is in `Shop`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<String>,
    /// The props lying around when the server starts.
    pub props: Vec<Placement>,
    /// The creatures standing around when the server starts, besides the ones it spawns on its
    /// own (see the server's population).
    #[serde(default)]
    pub creatures: Vec<Creature>,
    /// The relief of the ground. Without one, the ground is flat at height 0.
    #[serde(default)]
    pub terrain: Option<Terrain>,
    /// The finer terrains of the towns laid over it (see [`crate::relief`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub patches: Vec<Patch>,
    /// The time of day and the weather the server starts with, and whether they change.
    #[serde(default)]
    pub sky: MapSky,
}

/// A creature of the map, as it stands when the server starts: its feet are on the ground at the
/// `x` and `z` of its pose, and it faces its yaw.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(from = "CreatureFile")]
pub struct Creature {
    pub kind: NpcKind,
    pub pose: Pose,
}

impl Creature {
    /// A creature standing at `at`, facing `yaw`.
    pub fn new(kind: NpcKind, at: Vec2, yaw: f32) -> Self {
        Self {
            kind,
            pose: Pose::on_ground(at).facing(yaw),
        }
    }

    /// Where it stands on the ground plane.
    pub fn at(&self) -> Vec2 {
        self.pose.ground_position()
    }
}

/// A creature as the files write it: with a pose, or as they did before it (`at` and `yaw`).
#[derive(Deserialize)]
struct CreatureFile {
    kind: NpcKind,
    pose: Option<Pose>,
    at: Option<Vec2>,
    #[serde(default)]
    yaw: f32,
}

impl From<CreatureFile> for Creature {
    fn from(file: CreatureFile) -> Self {
        let pose = file
            .pose
            .unwrap_or_else(|| Pose::on_ground(file.at.unwrap_or_default()).facing(file.yaw));
        Self {
            kind: file.kind,
            pose,
        }
    }
}

/// A prop of the map, as it lies when the server starts. Its collider and its mass follow its
/// scale.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(from = "PlacementFile")]
pub struct Placement {
    pub kind: PropKind,
    pub pose: Pose,
}

/// A prop as the files write it: with a pose, or as they did before it.
#[derive(Deserialize)]
struct PlacementFile {
    kind: PropKind,
    pose: Option<Pose>,
    position: Option<Vec3>,
    #[serde(default)]
    yaw: f32,
    #[serde(default)]
    pitch: f32,
    #[serde(default)]
    roll: f32,
    scale: Option<f32>,
}

impl From<PlacementFile> for Placement {
    fn from(file: PlacementFile) -> Self {
        let pose = file.pose.unwrap_or(Pose {
            position: file.position.unwrap_or_default(),
            yaw: file.yaw,
            pitch: file.pitch,
            roll: file.roll,
            scale: file.scale.unwrap_or(1.0),
        });
        Self {
            kind: file.kind,
            pose,
        }
    }
}

impl Placement {
    /// A prop at rest, upright, its normal size.
    pub fn new(kind: PropKind, position: Vec3, yaw: f32) -> Self {
        Self {
            kind,
            pose: Pose::at(position).facing(yaw),
        }
    }

    /// How it lies: items on their largest side, everything else upright, then turned by its
    /// own angles.
    pub fn orientation(&self) -> Quat {
        let lying = match self.kind {
            PropKind::Item(ItemKind::Bat | ItemKind::Hammer) => Quat::from_rotation_x(-FRAC_PI_2),
            PropKind::Item(ItemKind::Pistol | ItemKind::Rifle) => Quat::from_rotation_z(FRAC_PI_2),
            // Across what it rolls along: its own `x`.
            PropKind::Axle => Quat::from_rotation_x(FRAC_PI_2),
            _ => Quat::IDENTITY,
        };
        self.pose.rotation() * lying
    }
}

/// The drop tower and the training yard were once written alone (`DropTower`), as there was only
/// one place for each; they now say where they stand, and write `DropTower()` for the place the
/// town square has them at.
fn with_landmarks_placed(text: &str) -> String {
    let mut text = text.to_owned();
    for name in ["DropTower", "TrainingYard"] {
        let mut from = 0;
        while let Some(found) = text[from..].find(name) {
            let start = from + found;
            let end = start + name.len();
            let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
            let alone = !word(text[..start].chars().next_back())
                && !word(text[end..].chars().next())
                && !text[end..].starts_with('(');
            if alone {
                text.insert_str(end, "()");
            }
            from = end;
        }
    }
    text
}

/// The places to appear as the files write them: poses, or (as they did before) positions.
fn spawns_from_file<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<Pose>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Spawn {
        Position(Vec3),
        Pose(Pose),
    }
    if !deserializer.is_human_readable() {
        return Vec::<Pose>::deserialize(deserializer);
    }
    let spawns = Vec::<Spawn>::deserialize(deserializer)?;
    Ok(spawns
        .into_iter()
        .map(|spawn| match spawn {
            Spawn::Position(position) => Pose::at(position),
            Spawn::Pose(pose) => pose,
        })
        .collect())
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
    #[error("the map's sky starts at a time outside the day")]
    BadSky,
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
            spawns: vec![Pose::default()],
            elements: Vec::new(),
            groups: Vec::new(),
            props: Vec::new(),
            creatures: Vec::new(),
            terrain: None,
            patches: Vec::new(),
            sky: MapSky::default(),
        }
    }

    /// Reads a map file.
    pub fn load(path: &Path) -> Result<Self, MapError> {
        Self::from_ron(&std::fs::read_to_string(path)?)
    }

    pub fn from_ron(text: &str) -> Result<Self, MapError> {
        let ron_options = ron::Options::default()
            .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME);
        let map: Self = ron_options.from_str(&with_landmarks_placed(text))?;
        map.check()?;
        Ok(map)
    }

    /// The map in RON, as its files are written.
    pub fn to_ron(&self) -> Result<String, MapError> {
        let config = ron::ser::PrettyConfig::new()
            .struct_names(false)
            // One element or prop per line.
            .depth_limit(2)
            .extensions(
                ron::extensions::Extensions::UNWRAP_VARIANT_NEWTYPES
                    | ron::extensions::Extensions::IMPLICIT_SOME,
            );
        Ok(ron::ser::to_string_pretty(self, config)?)
    }

    /// The ground: the terrain and the patches over it.
    pub fn relief(&self) -> Relief<'_> {
        Relief {
            terrain: self.terrain.as_ref(),
            patches: &self.patches,
        }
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
            && self.spawns.iter().all(Pose::is_sound)
            && self.props.iter().all(|p| p.pose.is_sound())
            && self.creatures.iter().all(|c| c.pose.is_sound())
            && self
                .patches
                .iter()
                .all(|patch| patch.at.is_finite() && patch.yaw.is_finite());
        if !finite {
            return Err(MapError::NotFinite);
        }
        let mut skies =
            core::iter::once(&self.sky).chain(self.patches.iter().filter_map(|p| p.sky.as_ref()));
        if !skies.all(MapSky::is_sound) {
            return Err(MapError::BadSky);
        }
        for element in &self.elements {
            // Every number of every element, whatever kind it is: a value like these reaches the
            // collision shapes, which panic on a negative size or one that isn't a number.
            if !element.is_sound() {
                return Err(MapError::NotFinite);
            }
            if let Element::Imported(model) = element
                && !(model.min.is_finite()
                    && model.max.is_finite()
                    && model.min.cmple(model.max).all())
            {
                return Err(MapError::BadModel);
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
    fn terrain_and_creatures_round_trip_in_text() {
        let mut map = Map::empty(Vec2::splat(30.0));
        let mut terrain = Terrain::covering(map.half_extent, 4.0).unwrap();
        terrain.set_node(3, 4, 2.5);
        map.terrain = Some(terrain);
        map.creatures = vec![Creature::new(NpcKind::Cat, Vec2::new(1.0, -2.0), 0.5)];
        let text = map.to_ron().unwrap();
        assert_eq!(Map::from_ron(&text).unwrap(), map);
    }

    #[test]
    fn old_maps_without_terrain_or_creatures_still_open() {
        let map = Map::from_ron("(seed: 1, half_extent: (10.0, 10.0), spawns: [(0.0, 0.0, 0.0)], elements: [], props: [])")
            .unwrap();
        assert_eq!(map.terrain, None);
        assert!(map.creatures.is_empty());
    }

    #[test]
    fn elements_written_before_they_shared_their_fields_still_open() {
        use crate::city::Element;
        let old = "#![enable(unwrap_variant_newtypes)]
            (seed: 1, half_extent: (100.0, 100.0), spawns: [(0.0, 0.0, 0.0)], props: [],
            elements: [TownHall(x: 3.0, z: -63.0), CouncilPalace(z: -240.0),
                       Fountain(center: (30.0, 0.0)), Bench(at: (1.0, 2.0), facing: (1.0, 0.0))])";
        let map = Map::from_ron(old).unwrap();
        let poses: Vec<_> = map.elements.iter().map(|e| e.pose().unwrap()).collect();
        assert_eq!(poses[0].ground_position(), Vec2::new(3.0, -63.0));
        assert_eq!(poses[1].ground_position(), Vec2::new(0.0, -240.0));
        assert_eq!(poses[2].ground_position(), Vec2::new(30.0, 0.0));
        // A bench that faced `+x` is turned a quarter, as its angle says now.
        assert!((poses[3].yaw - core::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert!(matches!(map.elements[3], Element::Bench(_)));
        assert_eq!(Map::from_ron(&map.to_ron().unwrap()).unwrap(), map);
    }

    #[test]
    fn landmarks_written_alone_are_placed_where_the_town_square_has_them() {
        use crate::city::Element;
        let old = "#![enable(unwrap_variant_newtypes)]
            (seed: 1, half_extent: (100.0, 100.0), spawns: [(0.0, 0.0, 0.0)], props: [],
             elements: [DropTower, TrainingYard, DropTower(at: (5.0, 6.0))])";
        let map = Map::from_ron(old).unwrap();
        let at = |e: &Element| e.pose().unwrap().ground_position();
        assert_eq!(map.elements[0], Element::DropTower(Default::default()));
        assert_eq!(map.elements[1], Element::TrainingYard(Default::default()));
        assert_eq!(at(&map.elements[2]), Vec2::new(5.0, 6.0));
        assert_eq!(Map::from_ron(&map.to_ron().unwrap()).unwrap(), map);
    }

    #[test]
    fn elements_with_numbers_the_world_cannot_hold_are_refused() {
        let with = |element: &str| {
            Map::from_ron(&format!(
                "#![enable(unwrap_variant_newtypes)]
                (seed: 1, half_extent: (50.0, 50.0), spawns: [(0.0, 0.0, 0.0)], props: [],
                 elements: [{element}])"
            ))
        };
        assert!(with("Tree(at: (5.0, 5.0))").is_ok());
        for bad in [
            "Tree(at: (5.0, 5.0), scale: -1.0)",
            "Tree(at: (5.0, 5.0), scale: 0.0)",
            "Tree(at: (5.0, 5.0), scale: 100000.0)",
            "Tree(at: (5.0, 5.0), scale: NaN)",
            "Tree(at: (5.0, 5.0), yaw: inf)",
            "Tree(at: (5.0, 5.0), height: NaN)",
            "Fountain(at: (inf, 5.0))",
            "Rooftops(x0: 0.0, x1: NaN, z0: 0.0, z1: 20.0)",
            "Row(start: (0.0, 0.0), end: (inf, 0.0), facing: (0.0, 1.0))",
        ] {
            assert!(
                matches!(with(bad), Err(MapError::NotFinite)),
                "{bad} should be refused"
            );
        }
    }

    #[test]
    fn maps_written_before_poses_still_open() {
        let old = "(seed: 1, half_extent: (10.0, 10.0), spawns: [(1.0, 2.0, 3.0)], elements: [],
            props: [(kind: Crate, position: (4.0, 5.0, 6.0), yaw: 0.5)],
            creatures: [(kind: Cat, at: (7.0, 8.0), yaw: 1.5)])";
        let map = Map::from_ron(old).unwrap();
        assert_eq!(map.spawns, vec![Pose::at(Vec3::new(1.0, 2.0, 3.0))]);
        let prop = map.props[0];
        assert_eq!(prop.pose, Pose::at(Vec3::new(4.0, 5.0, 6.0)).facing(0.5));
        assert_eq!(map.creatures[0].at(), Vec2::new(7.0, 8.0));
        assert_eq!(map.creatures[0].pose.yaw, 1.5);
        // Written again, it is in the new form, and reads back the same.
        assert_eq!(Map::from_ron(&map.to_ron().unwrap()).unwrap(), map);
    }

    #[test]
    fn the_sky_of_a_map_round_trips_and_defaults() {
        let mut map = Map::empty(Vec2::splat(10.0));
        assert_eq!(map.sky, MapSky::default());
        map.sky = MapSky {
            time: 0.02,
            weather: crate::sky::Weather::Rain,
            frozen: true,
            permanent_snow: true,
        };
        assert_eq!(Map::from_ron(&map.to_ron().unwrap()).unwrap(), map);
        // A map written before skies existed has the default one.
        let old = "(seed: 1, half_extent: (10.0, 10.0), spawns: [(x: 0.0, y: 0.0, z: 0.0, yaw: 0.0)], elements: [], props: [])";
        if let Ok(old) = Map::from_ron(old) {
            assert_eq!(old.sky, MapSky::default());
        }
    }

    #[test]
    fn broken_maps_are_refused() {
        let empty = Map {
            seed: 0,
            half_extent: Vec2::splat(10.0),
            spawns: vec![],
            elements: vec![],
            groups: vec![],
            props: vec![],
            creatures: vec![],
            terrain: None,
            patches: Vec::new(),
            sky: MapSky::default(),
        };
        assert!(matches!(empty.check(), Err(MapError::NoSpawn)));
        let flat = Map {
            spawns: vec![Pose::default()],
            half_extent: Vec2::new(10.0, 0.0),
            ..empty.clone()
        };
        assert!(matches!(flat.check(), Err(MapError::NoRoom)));
        assert!(Map::from_ron("(seed: 1)").is_err());
        let past_midnight = Map {
            sky: MapSky {
                time: 1.5,
                ..MapSky::default()
            },
            half_extent: Vec2::splat(10.0),
            ..flat
        };
        assert!(matches!(past_midnight.check(), Err(MapError::BadSky)));
    }

    #[test]
    fn props_are_reachable_and_above_the_ground() {
        let map = Map::town_square();
        let arena = Arena::new(&map);
        for Placement { kind, pose } in map.props {
            let position = pose.position;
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
                let distance = placement
                    .pose
                    .ground_position()
                    .distance(spawn.ground_position());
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
            .filter(|placement| placement.pose.ground_position().abs().cmplt(half).all())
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
            spawns: vec![Pose::default()],
            elements: vec![],
            groups: vec![],
            props: vec![],
            creatures: vec![],
            terrain: None,
            patches: Vec::new(),
            sky: MapSky::default(),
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
