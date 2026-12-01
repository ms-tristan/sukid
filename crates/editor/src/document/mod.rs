//! The map being edited: what it holds, how it changes, and how it is saved.
//!
//! Every change goes through a [`Document`], which remembers what the map was before it (undo),
//! and tells the editor what to draw again: the city (its elements, its terrain) is rebuilt as a
//! whole, which takes a moment; props, creatures and spawn points are cheap.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bevy::ecs::resource::Resource;
use bevy::math::{Vec2, Vec3};
use sukid_shared::city::Element;
use sukid_shared::map::{Creature, Map, Placement};
use sukid_shared::pack::{Asset, MapPack, PackError};
use sukid_shared::pose::Pose;
use sukid_shared::terrain::Terrain;

/// How many changes can be undone.
const HISTORY: usize = 200;

/// The shortest a row of houses can be, in meters.
pub const MIN_ROW: f32 = 4.0;

/// The smallest a block of rooftops can be on each side, in meters.
pub const MIN_BLOCK: f32 = 8.0;

/// An end of a row of houses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowEnd {
    Start,
    End,
}

/// A side of a block of rooftops: west and east are along `x`, north and south along `z`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    West,
    East,
    North,
    South,
}

/// How big something is, and whether that can be changed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Size {
    /// The game's code decides it: a tree, a barrel, a fountain.
    Fixed,
    /// How long a row of houses is, in meters.
    Length(f32),
    /// How wide (along `x`) and how deep (along `z`) a block of rooftops is, in meters.
    Area(Vec2),
    /// How many times bigger than its file an imported model is: all its sides together.
    Uniform(f32),
}

pub use sukid_shared::pose::Turns;

/// What names a thing of the map for as long as it is on it: unlike its place in a list, it
/// doesn't change when something before it is added or removed, or when a change is undone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id(u32);

impl Id {
    /// An id for a test to name something with.
    #[cfg(test)]
    pub fn test(number: u32) -> Self {
        Self(number)
    }

    /// A number for it, to tell what it names from what else is being done.
    pub fn number(self) -> u64 {
        u64::from(self.0)
    }
}

/// Something on the map that can be selected, by the [`Id`] it was given when it came to the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Selection {
    Element(Id),
    Prop(Id),
    Creature(Id),
    Spawn(Id),
}

/// The [`Id`]s of everything on the map, in the order of the map's lists.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Ids {
    elements: Vec<Id>,
    props: Vec<Id>,
    creatures: Vec<Id>,
    spawns: Vec<Id>,
    /// The next one to give.
    next: u32,
    /// Where each element is in the list, worked out when asked: a map broken into parts has
    /// thousands of them.
    places: Places,
}

/// Where each element is, by its id (see [`Ids::places`]): forgotten whenever the list changes.
#[derive(Clone, Debug, Default)]
struct Places(std::sync::OnceLock<std::collections::HashMap<Id, usize>>);

impl PartialEq for Places {
    /// What is worked out from the list isn't part of it.
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Places {}

impl Ids {
    /// Where the element named `id` is in the list.
    fn element_place(&self, id: Id) -> Option<usize> {
        let places = self.places.0.get_or_init(|| {
            self.elements
                .iter()
                .enumerate()
                .map(|(place, &id)| (id, place))
                .collect()
        });
        places.get(&id).copied()
    }

    /// The elements' list changed: their places are worked out again when asked.
    fn moved(&mut self) {
        self.places = Places::default();
    }
}

impl Ids {
    /// An id for each thing of `map`.
    fn of(map: &Map) -> Self {
        let mut ids = Self::default();
        ids.elements = (0..map.elements.len()).map(|_| ids.mint()).collect();
        ids.props = (0..map.props.len()).map(|_| ids.mint()).collect();
        ids.creatures = (0..map.creatures.len()).map(|_| ids.mint()).collect();
        ids.spawns = (0..map.spawns.len()).map(|_| ids.mint()).collect();
        ids
    }

    fn mint(&mut self) -> Id {
        self.next += 1;
        Id(self.next)
    }
}

/// A thing taken off the map by value, to put another like it on it: unlike a [`Selection`] it
/// doesn't depend on where the thing is in the lists, so it stays good after any change.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Copied {
    Element(Element),
    Prop(Placement),
    Creature(Creature),
    Spawn(Pose),
}

/// What was copied, and how many times it was pasted since: each paste lands a step further, so
/// that pasting again doesn't hide the last copy.
#[derive(Resource, Default, Debug)]
pub struct Clipboard {
    copied: Vec<Copied>,
    pastes: u32,
}

impl Clipboard {
    /// How far a paste lands from where the things were, in meters, along each ground axis.
    pub const STEP: f32 = 3.0;

    /// Keeps these copies, for the pastes to come.
    pub fn set(&mut self, copied: Vec<Copied>) {
        self.copied = copied;
        self.pastes = 0;
    }

    pub fn is_empty(&self) -> bool {
        self.copied.is_empty()
    }

    /// What to paste, and how far from the originals. Each call moves the next paste further.
    pub fn next_paste(&mut self) -> (&[Copied], Vec2) {
        self.pastes += 1;
        (&self.copied, Vec2::splat(Self::STEP * self.pastes as f32))
    }
}

impl Selection {
    /// Whether it is a prop: props can be lifted off the ground.
    pub fn is_prop(self) -> bool {
        matches!(self, Self::Prop(_))
    }
}

/// The map and its assets, as they were: what undo goes back to.
type Snapshot = (Map, Arc<Vec<Asset>>, Ids);

#[derive(Resource, Clone)]
/// The map being edited, with what it takes to edit it: where it is saved, what to undo, and what
/// the editor has yet to draw again.
pub struct Document {
    pub map: Map,
    /// What the map brings along (models, textures), shared with the snapshots of the history:
    /// the files are big, and an edit that doesn't touch them doesn't copy them.
    pub assets: Arc<Vec<Asset>>,
    /// Where it is saved, once it is.
    pub path: Option<PathBuf>,
    /// What names each thing of the map (see [`Id`]).
    ids: Ids,
    saved: Snapshot,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// The city (elements, terrain, seed, limits) changed since it was last drawn.
    pub city_dirty: bool,
    /// Counts the changes to the city.
    pub city_version: u64,
    /// Counts the changes to props, creatures and spawn points.
    pub objects_version: u64,
    /// What the last change was about, and when (in seconds): the same gesture isn't an undo step
    /// for every frame of it.
    gesture: Option<(u64, f64)>,
    /// How many presses of the mouse button were numbered (see [`Self::next_press`]).
    presses: u64,
    /// The boxes around the models, measured once for the assets they were measured from.
    bounds: assets::BoundsCache,
}

impl Document {
    /// A document for a map, saved at `path` if it already is.
    pub fn new(map: Map, path: Option<PathBuf>) -> Self {
        Self {
            saved: (map.clone(), Arc::default(), Ids::default()),
            ids: Ids::of(&map),
            map,
            assets: Arc::default(),
            path,
            undo: Vec::new(),
            redo: Vec::new(),
            city_dirty: true,
            city_version: 1,
            objects_version: 1,
            gesture: None,
            presses: 0,
            bounds: assets::BoundsCache::default(),
        }
    }

    /// A new map: flat ground, one place to appear.
    pub fn blank(half_extent: Vec2, with_terrain: bool) -> Self {
        let mut map = Map::empty(half_extent);
        map.elements = vec![Element::Ground];
        if with_terrain {
            map.terrain = Terrain::covering(half_extent, sukid_shared::terrain::DEFAULT_CELL).ok();
        }
        Self::new(map, None)
    }

    /// Becomes another document: what is drawn is drawn again.
    pub fn replace(&mut self, mut other: Self) {
        other.city_version = self.city_version + 1;
        other.objects_version = self.objects_version + 1;
        *self = other;
    }

    /// Opens the map file at `path`: a pack, or a plain RON map.
    pub fn open(path: &Path) -> Result<Self, PackError> {
        let MapPack { map, assets } = MapPack::load(path)?;
        let mut document = Self::new(map, Some(path.to_owned()));
        document.assets = Arc::new(assets);
        document.saved.1 = document.assets.clone();
        document.saved.2 = document.ids.clone();
        Ok(document)
    }

    /// Writes the map and its assets to `path`, which becomes the document's. The file is
    /// written beside, then moved over the old one: a crash while saving can't leave half a map.
    pub fn save(&mut self, path: &Path) -> Result<(), PackError> {
        let pack = MapPack {
            map: self.map.clone(),
            assets: self.assets.to_vec(),
        };
        // A `.ron` file stays text, as the game builds one in (the town square): it can't hold
        // assets.
        if path.extension().is_some_and(|extension| extension == "ron") {
            pack.save_ron(path)?;
        } else {
            pack.save(path)?;
        }
        self.path = Some(path.to_owned());
        self.saved = self.snapshot();
        Ok(())
    }

    /// Whether the map or its assets differ from what is saved.
    pub fn is_dirty(&self) -> bool {
        // What is saved is the map and its assets: the ids only name things while editing.
        self.map != self.saved.0
            || !(Arc::ptr_eq(&self.assets, &self.saved.1) || self.assets == self.saved.1)
    }

    /// Why the map can't be saved or played, if it can't.
    pub fn problem(&self) -> Option<String> {
        let pack = MapPack {
            map: self.map.clone(),
            assets: self.assets.to_vec(),
        };
        pack.check().err().map(|error| error.to_string())
    }

    /// Says that the city (its elements, terrain, seed or limits) changed: it is built again.
    pub fn touch_city(&mut self) {
        self.city_dirty = true;
        self.city_version += 1;
    }

    /// Says that props, creatures or spawn points changed: they are drawn again.
    pub fn touch_objects(&mut self) {
        self.objects_version += 1;
    }

    fn touch_all(&mut self) {
        self.touch_city();
        self.touch_objects();
    }

    /// Remembers the map as it is, before a change. Calling it again for the same `gesture`
    /// within half a second (a slider being dragged, a brush being held) remembers nothing more.
    pub fn checkpoint(&mut self, gesture: u64, now: f64) {
        let same = self
            .gesture
            .is_some_and(|(last, at)| last == gesture && now - at < 0.5);
        self.gesture = Some((gesture, now));
        if !same {
            self.push_undo();
        }
    }

    /// Numbers a press of the mouse button: every drag takes a fresh one, so that two drags are
    /// never taken for one (see [`Self::checkpoint_press`]).
    pub fn next_press(&mut self) -> u64 {
        self.presses += 1;
        self.presses
    }

    /// Remembers the map as it is, before a change that goes on for as long as the mouse button is
    /// held (`press` numbers the press): one step for the whole drag, however long it takes.
    pub fn checkpoint_press(&mut self, press: u64) {
        if self.gesture.is_some_and(|(last, _)| last == press) {
            return;
        }
        self.gesture = Some((press, f64::MAX));
        self.push_undo();
    }

    /// Remembers the map as it is, as a step of its own.
    pub fn checkpoint_now(&mut self) {
        self.gesture = None;
        self.push_undo();
    }

    /// Puts the map as it is on the undo history, and forgets what was undone.
    fn push_undo(&mut self) {
        self.undo.push(self.snapshot());
        if self.undo.len() > HISTORY {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Whether there is a change to undo.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether there is an undone change to do again.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Goes back to the map as it was before the last change. Returns whether there was one.
    pub fn undo(&mut self) -> bool {
        let Some(before) = self.undo.pop() else {
            return false;
        };
        let now = self.snapshot();
        self.restore(before);
        self.redo.push(now);
        self.gesture = None;
        self.touch_all();
        true
    }

    /// Does again the change that was undone last. Returns whether there was one.
    pub fn redo(&mut self) -> bool {
        let Some(after) = self.redo.pop() else {
            return false;
        };
        let now = self.snapshot();
        self.restore(after);
        self.undo.push(now);
        self.gesture = None;
        self.touch_all();
        true
    }

    /// The map and the assets as they are.
    fn snapshot(&self) -> Snapshot {
        (self.map.clone(), self.assets.clone(), self.ids.clone())
    }

    fn restore(&mut self, (map, assets, ids): Snapshot) {
        self.map = map;
        self.assets = assets;
        self.ids = ids;
    }

    /// The height of the ground at `p`.
    pub fn ground(&self, p: Vec2) -> f32 {
        self.map.terrain.as_ref().map_or(0.0, |t| t.height_at(p))
    }

    /// The point of the ground at `p` on the ground plane, in the world.
    pub fn on_ground(&self, p: Vec2) -> Vec3 {
        Vec3::new(p.x, self.ground(p), p.y)
    }
}

mod assets;
mod group;
mod identity;
mod items;
mod parts;
mod thing;

pub use assets::{MAX_TEXTURE_SIDE, check_png, describe_bounds};

pub use items::{element_label, rest_height};
pub use parts::parent_group;

#[cfg(test)]
mod tests {
    use super::*;
    use sukid_shared::npc::NpcKind;
    use sukid_shared::props::PropKind;

    fn document() -> Document {
        Document::blank(Vec2::splat(100.0), true)
    }

    #[test]
    fn each_paste_lands_a_step_further() {
        let mut clipboard = Clipboard::default();
        assert!(clipboard.is_empty());
        clipboard.set(vec![Copied::Spawn(Pose::default())]);
        let first = clipboard.next_paste().1;
        let second = clipboard.next_paste().1;
        assert_eq!(second, first * 2.0);
        assert!(first.x > 0.0, "a paste never lands on the original");
        // Copying again starts over.
        clipboard.set(vec![Copied::Spawn(Pose::at(Vec3::ONE))]);
        assert_eq!(clipboard.next_paste().1, first);
    }

    #[test]
    fn two_drags_are_two_undo_steps() {
        let mut doc = document();
        let (first, second) = (doc.next_press(), doc.next_press());
        doc.checkpoint_press(first);
        doc.checkpoint_press(first);
        doc.checkpoint_press(second);
        assert_eq!(doc.undo.len(), 2);
    }

    #[test]
    fn a_blank_map_is_a_valid_map() {
        let doc = document();
        assert_eq!(doc.problem(), None);
        assert!(doc.map.terrain.is_some());
        assert_eq!(doc.map.elements, vec![Element::Ground]);
        assert!(!doc.is_dirty());
    }

    #[test]
    fn changes_can_be_undone_and_redone() {
        let mut doc = document();
        doc.checkpoint_now();
        doc.add_prop(PropKind::Crate, Vec2::new(5.0, 5.0), 0.0);
        assert!(doc.is_dirty());
        assert!(doc.undo());
        assert!(doc.map.props.is_empty() && !doc.is_dirty());
        assert!(doc.redo());
        assert_eq!(doc.map.props.len(), 1);
        assert!(!doc.undo() || !doc.undo());
    }

    #[test]
    fn one_gesture_is_one_step() {
        let mut doc = document();
        for frame in 0..30 {
            doc.checkpoint(7, f64::from(frame) / 60.0);
            doc.map.seed += 1;
        }
        assert_eq!(doc.undo.len(), 1);
        // Another gesture, or the same one a while later, is a new step.
        doc.checkpoint(8, 1.0);
        doc.checkpoint(8, 5.0);
        assert_eq!(doc.undo.len(), 3);
    }

    #[test]
    fn a_long_drag_is_one_step_even_with_pauses() {
        let mut doc = document();
        doc.checkpoint_press(5);
        doc.map.seed += 1;
        // The mouse stays still for a while, then moves on.
        doc.checkpoint_press(5);
        doc.map.seed += 1;
        assert_eq!(doc.undo.len(), 1);
        doc.checkpoint_press(6);
        assert_eq!(doc.undo.len(), 2);
        // Undoing the second drag goes back to where the first one left the map, and the first one
        // is undone in one go.
        assert!(doc.undo());
        assert_eq!(doc.map.seed, 2);
        assert!(doc.undo());
        assert_eq!(doc.map.seed, 0);
    }

    #[test]
    fn a_saved_map_opens_again_the_same() {
        let mut doc = document();
        doc.add_prop(PropKind::Barrel, Vec2::new(3.0, 4.0), 0.5);
        doc.add_creature(NpcKind::Cat, Vec2::new(-3.0, 4.0), 1.0);
        let path = std::env::temp_dir().join(format!("sukid-editor-{}.ron", std::process::id()));
        doc.save(&path).unwrap();
        assert!(!doc.is_dirty());
        let again = Document::open(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(again.map, doc.map);
        assert_eq!(again.path.as_deref(), Some(path.as_path()));
    }

    /// Kedrovy holds what the town square doesn't: fixtures, clips, sounds, a climate, a terrain
    /// and its own textures. The editor must give back all of it.
    #[test]
    fn kedrovy_opens_and_saves_again_the_same() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../shared/maps/kedrovy.sukmap");
        let mut doc = Document::open(&source).unwrap();
        assert!(!doc.assets.is_empty());
        let path = std::env::temp_dir().join(format!("sukid-editor-{}.sukmap", std::process::id()));
        doc.save(&path).unwrap();
        let again = Document::open(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(again.map, doc.map);
        assert_eq!(again.assets, doc.assets);
    }
}
