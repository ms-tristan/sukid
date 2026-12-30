//! A network of tunnels grown from a seed out of the hand-made modules (see [`ModuleKind`]): the
//! same seed gives the same network on every machine.
//!
//! It grows as a tree from a station at the origin. Each open portal (an exit nothing is joined to
//! yet) keeps a dead end reserved for itself, so whatever happens around it, it can always be
//! closed: a module is placed only where it overlaps nothing but the module it joins and leaves
//! room for a dead end at each of its exits. When the track is long enough, every open portal gets
//! its dead end.
//!
//! The decisions are the same on every machine: headings are whole eighths of a turn, turned with
//! an exact table, positions are snapped to millimetres, arcs are sampled with `libm` (the same
//! software maths everywhere), and the randomness is [`Rng`]'s.
//!
//! No loops: the modules' lengths don't close a circuit on a grid of eighths of a turn without a
//! module of adjustable length. The network is branches only, its ends dead ends.

mod journey;
mod towns;

pub use towns::generate_under;

use std::collections::BTreeMap;
use std::sync::LazyLock;

use bevy::math::{Vec2, Vec3};
use core::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_4};

use super::{Course, HALF_WIDTH, LINING, ModuleKind, Stretch};
use crate::city::rng::Rng;
use crate::city::{Element, Module, ParkedTrain};
use crate::gate;
use crate::map::Map;
use crate::pose::Pose;
use crate::terrain::{DEFAULT_CELL, Terrain};
use crate::train::CarKind;

/// How a network is grown: what to tweak to make it bigger, more branched, or its stations
/// further apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NetworkParams {
    /// The length of track to lay, in meters, dead ends included.
    pub length: f32,
    /// How many junctions it has.
    pub junctions: usize,
    /// How many of its junctions' branches are mere spurs: a module or two, then a dead end, where
    /// someone camped (see [`super::dressing`]).
    pub spurs: usize,
    /// The length of track between one station and the next along a line, on average (each gap
    /// is a quarter shorter or longer at random).
    pub station_spacing: f32,
    /// The share of the stations, besides the first, with stairs to the surface.
    pub surface_share: f32,
    /// Nothing of the network is further than this from the origin, along `x` or `z`.
    pub half_extent: f32,
    /// Whether it begins with the introduction, behind the first station (see
    /// [`crate::introduction`]). It has a sealed gate then, on the only way to all that is further than its second
    /// station (see [`crate::gate`]), whose junction and whose camp's branch are among those counted above.
    pub introduction: bool,
}

impl NetworkParams {
    /// Those of a journey, which begins with the introduction. Its stations are too far apart to go on foot: a
    /// minute and more by train, and there and back takes most of a robot's battery.
    pub const JOURNEY: Self = Self {
        length: 5600.0,
        junctions: 7,
        spurs: 4,
        station_spacing: 1000.0,
        surface_share: 0.5,
        half_extent: 1300.0,
        introduction: true,
    };
}

impl Default for NetworkParams {
    fn default() -> Self {
        Self {
            length: 2000.0,
            junctions: 4,
            spurs: 0,
            station_spacing: 350.0,
            surface_share: 0.5,
            half_extent: 500.0,
            introduction: false,
        }
    }
}

/// A station of a network.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Station {
    /// Its module, in [`Network::modules`].
    pub module: usize,
    /// Whether stairs lead from it to the surface (its module is one with an opening).
    pub surface: bool,
    /// How far it is from the first station along the track, in meters: a measure of how far into
    /// the network it is.
    pub distance: f32,
}

/// A network of tunnels, as [`generate`] grew it.
#[derive(Clone, Debug, PartialEq)]
pub struct Network {
    pub seed: u64,
    /// Every module, in the order it was placed: the first is a station at the origin.
    pub modules: Vec<Module>,
    pub stations: Vec<Station>,
    /// The length of all its track, in meters.
    pub track: f32,
    pub junctions: usize,
    pub spurs: usize,
    /// How far from the origin its tunnels reach, along `x` and `z`.
    pub reach: Vec2,
}

impl Network {
    /// The network as a map: its modules at height 0 under a snowfield [`SURFACE`] meters up,
    /// which the stations' stairs come up onto, players appearing in front of the first one's
    /// entrance, a train of [`FIRST_TRAIN`] cars waiting at its platform.
    pub fn map(&self) -> Map {
        let half_extent = self.reach + Vec2::splat(MARGIN);
        let mut map = Map::empty(half_extent);
        map.seed = self.seed;
        map.terrain = Terrain::covering(half_extent, DEFAULT_CELL)
            .ok()
            .map(|mut terrain| {
                for column in 0..terrain.columns() {
                    for row in 0..terrain.rows() {
                        terrain.set_node(column, row, SURFACE);
                    }
                }
                terrain
            });
        map.elements = vec![Element::Ground];
        map.elements
            .extend(self.modules.iter().copied().map(Element::Module));
        // The introduction brings its own train there.
        let waiting = (self.modules.first())
            .filter(|_| (self.modules.iter()).all(|m| m.kind != ModuleKind::Introduction));
        map.elements.extend(waiting.and_then(waiting_at));
        // On the snow, in front of the first station's entrance, facing it.
        let entrance = crate::city::openings(&map)
            .first()
            .map_or(Vec3::ZERO, |hole| {
                hole.along(hole.half.x + 10.0).with_y(SURFACE)
            });
        let facing = crate::city::openings(&map)
            .first()
            .map_or(0.0, |hole| hole.yaw + core::f32::consts::PI);
        map.spawns = vec![Pose::at(entrance).facing(facing)];
        map.sky.frozen = true;
        map.sky.permanent_snow = true;
        map
    }
}

/// How high the surface is over the tunnels' floors: as high as the stations' stairs rise.
pub const SURFACE: f32 = 8.0;

/// How many cars the train waiting in the first station has.
const FIRST_TRAIN: u8 = 2;

/// A train of [`FIRST_TRAIN`] cars waiting at the middle of `station`'s platform, between its
/// portals: where trains stop.
fn waiting_at(station: &Module) -> Option<Element> {
    let [entry, exit] = station.portals()[..] else {
        return None;
    };
    let middle = (entry.at + exit.at) / 2.0;
    Some(Element::Train(ParkedTrain {
        at: Vec2::new(middle.x, middle.z),
        height: middle.y,
        cars: FIRST_TRAIN,
        kind: CarKind::Metro,
        dead: false,
    }))
}
/// The open ground left around the tunnels, to the map's limits.
const MARGIN: f32 = 40.0;
/// The radius of a shell around its track: the circles a module's footprint is made of.
const RADIUS: f32 = HALF_WIDTH + LINING;
/// How far apart the circles of a footprint are along a track.
const STEP: f32 = 2.0;
/// How many networks to try before keeping the longest: one that boxes itself in early is grown
/// again from another seed derived from the first.
const ATTEMPTS: u64 = 8;

/// Grows a network from `seed`.
pub fn generate(seed: u64, params: &NetworkParams) -> Network {
    let mut best: Option<Network> = None;
    for attempt in 0..ATTEMPTS {
        let network = Growth::new(seed, attempt, params).grow();
        let done = network.track >= 0.9 * params.length
            && network.junctions >= params.junctions
            && network.stations.len() >= 2
            // And somewhere to go beyond its gate.
            && (!params.introduction
                || (network.stations.len() >= 4 && gate::find(&network.modules).is_some()));
        if done {
            return network;
        }
        if best.as_ref().is_none_or(|best| network.track > best.track) {
            best = Some(network);
        }
    }
    // `ATTEMPTS` is not 0: there is a best.
    best.unwrap_or_else(|| Growth::new(seed, 0, params).grow())
}

/// The cosine and sine of each eighth of a turn, exactly as the decisions use them.
const COS: [f32; 8] = [
    1.0,
    FRAC_1_SQRT_2,
    0.0,
    -FRAC_1_SQRT_2,
    -1.0,
    -FRAC_1_SQRT_2,
    0.0,
    FRAC_1_SQRT_2,
];
const SIN: [f32; 8] = [
    0.0,
    FRAC_1_SQRT_2,
    1.0,
    FRAC_1_SQRT_2,
    0.0,
    -FRAC_1_SQRT_2,
    -1.0,
    -FRAC_1_SQRT_2,
];

/// A point of a module (`x`, `z`) turned by `octant` eighths of a turn and moved to `at`, as
/// [`crate::city::turn_by`] turns.
fn place(local: Vec2, at: Vec2, octant: u8) -> Vec2 {
    let (cos, sin) = (COS[octant as usize], SIN[octant as usize]);
    at + Vec2::new(
        local.x * cos + local.y * sin,
        -local.x * sin + local.y * cos,
    )
}

/// To the millimetre, so that what is decided doesn't carry the rounding of what came before.
fn snapped(p: Vec2) -> Vec2 {
    (p * 1000.0).round() / 1000.0
}

/// Where a stretch is `s` meters along, on the ground plane (`x`, `z`), as [`Stretch::point`]
/// with the same maths on every machine.
fn point(stretch: &Stretch, s: f32) -> Vec2 {
    let start = Vec2::new(stretch.start.x, stretch.start.z);
    if stretch.is_straight() {
        let (sin, cos) = libm::sincosf(stretch.yaw);
        return start + Vec2::new(cos, -sin) * s;
    }
    let radius = stretch.length / stretch.bend;
    let (sin0, cos0) = libm::sincosf(stretch.yaw);
    let (sin, cos) = libm::sincosf(stretch.yaw + stretch.bend * s / stretch.length);
    start + Vec2::new(sin - sin0, cos - cos0) * radius
}

/// What the network needs to know of a module, in its own coordinates.
struct Shape {
    /// The middles of the circles of [`RADIUS`] covering it.
    circles: Vec<Vec2>,
    /// Its exits: where (`x`, `z`), the eighths of a turn they face, the track from the entry.
    exits: Vec<(Vec2, u8, f32)>,
    /// The length of all its track.
    track: f32,
}

fn shape(kind: ModuleKind) -> &'static Shape {
    static SHAPES: LazyLock<Vec<Shape>> =
        LazyLock::new(|| ModuleKind::ALL.iter().map(|&kind| measure(kind)).collect());
    &SHAPES[kind as usize]
}

fn measure(kind: ModuleKind) -> Shape {
    let rails = kind.rails();
    let mut circles = Vec::new();
    // Its shells and its track.
    for stretch in kind.parts().filter_map(|part| part.stretch()) {
        let pieces = (stretch.length / STEP).ceil().max(1.0) as usize;
        for i in 0..=pieces {
            circles.push(point(&stretch, stretch.length * i as f32 / pieces as f32));
        }
    }
    // A chamber (a station's hall, a junction's) is built of blocks, wider than a shell: its
    // whole box, in rows close enough that no gap between them is wider than a shell's radius.
    if matches!(
        kind.course(),
        Course::Station
            | Course::JunctionLeft
            | Course::JunctionRight
            | Course::Gate
            | Course::Introduction
    ) {
        let (min, max) = kind.extent();
        let across = (max.z - min.z - 2.0 * RADIUS).max(0.0);
        let rows = (across / (RADIUS + 0.5)).ceil() as usize;
        let along = ((max.x - min.x) / STEP).ceil() as usize;
        for row in 0..=rows {
            let z = min.z + RADIUS + across * row as f32 / rows.max(1) as f32;
            for i in 0..=along {
                let x = min.x + (max.x - min.x) * i as f32 / along.max(1) as f32;
                circles.push(Vec2::new(x, z));
            }
        }
    }
    let exits = kind
        .portals()
        .iter()
        // The first is its entry.
        .skip(1)
        .map(|portal| {
            let octant = (portal.yaw / FRAC_PI_4).round() as i32;
            let track = track_to(&rails, Vec3::ZERO, portal.at).unwrap_or(portal.at.length());
            (
                Vec2::new(portal.at.x, portal.at.z),
                octant.rem_euclid(8) as u8,
                track,
            )
        })
        .collect();
    Shape {
        circles,
        exits,
        track: rails.iter().map(|rail| rail.length).sum(),
    }
}

/// The length of the track from `from` to `to`, following the rails.
fn track_to(rails: &[Stretch], from: Vec3, to: Vec3) -> Option<f32> {
    if from.distance(to) < 0.01 {
        return Some(0.0);
    }
    rails
        .iter()
        .filter(|rail| rail.start.distance(from) < 0.01)
        .find_map(|rail| Some(rail.length + track_to(rails, rail.end().0, to)?))
}

/// An exit nothing is joined to yet.
#[derive(Clone)]
struct Open {
    at: Vec2,
    octant: u8,
    /// The module it belongs to, which what is joined to it may touch.
    owner: u32,
    /// The dead end reserved for it.
    cap: (ModuleKind, u32),
    /// The track from the first station to here.
    distance: f32,
    /// The track since the last station, and how much more there must be before the next.
    since_station: f32,
    next_station: f32,
    /// On a spur, how many modules it still has before its dead end.
    spur: Option<usize>,
}

/// The circles of everything placed and reserved, by cell of the ground, each with its owner.
#[derive(Clone, Default)]
struct Ground(BTreeMap<(i32, i32), Vec<(Vec2, u32)>>);

impl Ground {
    /// Cells as wide as two circles: a circle can only touch those of its cell and the next.
    const CELL: f32 = 2.0 * RADIUS;

    fn cell(p: Vec2) -> (i32, i32) {
        let c = (p / Self::CELL).floor();
        (c.x as i32, c.y as i32)
    }

    fn add(&mut self, circles: &[Vec2], owner: u32) {
        for &p in circles {
            self.0.entry(Self::cell(p)).or_default().push((p, owner));
        }
    }

    fn remove(&mut self, circles: &[Vec2], owner: u32) {
        for &p in circles {
            if let Some(cell) = self.0.get_mut(&Self::cell(p)) {
                cell.retain(|&(_, o)| o != owner);
            }
        }
    }

    /// Whether `circles` overlap nothing but what `except` owns.
    fn clear(&self, circles: &[Vec2], except: u32) -> bool {
        circles.iter().all(|&p| {
            let (x, z) = Self::cell(p);
            (x - 1..=x + 1).all(|cx| {
                (z - 1..=z + 1).all(|cz| {
                    self.0
                        .get(&(cx, cz))
                        .is_none_or(|cell| cell.iter().all(|&(q, o)| o == except || apart(p, q)))
                })
            })
        })
    }
}

/// Whether two circles don't overlap.
fn apart(a: Vec2, b: Vec2) -> bool {
    a.distance_squared(b) >= (2.0 * RADIUS) * (2.0 * RADIUS) - 1e-3
}

/// The modules of a course, in a fixed order.
fn variants(course: Course) -> impl Iterator<Item = ModuleKind> {
    ModuleKind::ALL
        .iter()
        .copied()
        .filter(move |kind| kind.course() == course)
}

/// The courses a line goes on with, and how often, but for stations and junctions.
const ON: [(Course, u32); 5] = [
    (Course::Straight, 5),
    (Course::GentleLeft, 2),
    (Course::GentleRight, 2),
    (Course::BendLeft, 1),
    (Course::BendRight, 1),
];

#[derive(Clone)]
struct Growth<'a> {
    params: &'a NetworkParams,
    rng: Rng,
    ground: Ground,
    next_id: u32,
    open: Vec<Open>,
    network: Network,
}

impl<'a> Growth<'a> {
    fn new(seed: u64, attempt: u64, params: &'a NetworkParams) -> Self {
        let mut rng = Rng::new(seed.wrapping_add(attempt.wrapping_mul(0x9E37_79B9_7F4A_7C15)));
        // The first numbers of seeds close together are close too.
        rng.unit();
        Self {
            params,
            rng,
            ground: Ground::default(),
            next_id: 0,
            open: Vec::new(),
            network: Network {
                seed,
                modules: Vec::new(),
                stations: Vec::new(),
                track: 0.0,
                junctions: 0,
                spurs: 0,
                reach: Vec2::ZERO,
            },
        }
    }

    fn grow(mut self) -> Network {
        let first = self.pick(Course::Station, true);
        let start = Open {
            at: Vec2::ZERO,
            octant: 0,
            owner: u32::MAX,
            cap: (ModuleKind::DeadEndBuffer, u32::MAX),
            distance: 0.0,
            since_station: 0.0,
            next_station: 0.0,
            spur: None,
        };
        // The first station, and a dead end reserved behind it: its entry is open too, unless the
        // introduction leads to it.
        if let Some(id) = self.place(first, &start) {
            let behind = (Vec2::ZERO, 4, 0.0);
            let entry = Open {
                octant: 4,
                owner: id,
                ..start
            };
            let led_to =
                self.params.introduction && self.place(ModuleKind::Introduction, &entry).is_some();
            if !led_to && let Some(cap) = self.reserve(&[behind], id) {
                let opens = self.opens(&[behind], cap, id, &start, true);
                self.open.extend(opens);
            }
        }
        while self.network.track < self.params.length && !self.open.is_empty() {
            let index = self.rng.pick(self.open.len());
            let open = self.open.remove(index);
            self.extend(open);
        }
        while let Some(open) = self.open.pop() {
            self.close(&open);
        }
        self.network
    }

    /// Joins a module to `open`, or its dead end if nothing else fits.
    fn extend(&mut self, open: Open) {
        if open.spur == Some(0) {
            return self.close(&open);
        }
        let is_far = open.spur.is_none() && open.since_station >= open.next_station;
        if is_far && self.awaits_gate() {
            let before = self.clone();
            if self.gate(&open).is_some() {
                return;
            }
            // Further on, then.
            *self = before;
        }
        let (cap, cap_id) = open.cap;
        let cap_circles = self.circles(cap, open.at, open.octant);
        self.ground.remove(&cap_circles, cap_id);
        for course in self.wishes(&open) {
            let kind = self.pick(course, false);
            if self.place(kind, &open).is_some() {
                return;
            }
        }
        self.ground.add(&cap_circles, cap_id);
        self.close(&open);
    }

    /// Whether it still has no gate, and needs one: until then, all that leaves its line are spurs, for nothing but
    /// them to be reached without opening it.
    fn awaits_gate(&self) -> bool {
        let is_one = |module: &Module| module.kind == ModuleKind::Gate;
        self.params.introduction && !self.network.modules.iter().any(is_one)
    }

    /// Lays the gate at `open`, with all that feeds it (see [`gate::COURSES`]), if all of it fits.
    fn gate(&mut self, open: &Open) -> Option<()> {
        let spurs = self.network.spurs;
        self.join(ModuleKind::StationSide, open)?;
        let out = self.open.pop()?;
        self.join(ModuleKind::StraightLong, &out)?;
        let out = self.open.pop()?;
        self.join(ModuleKind::JunctionLeft, &out)?;
        let (camp, out) = (self.open.pop()?, self.open.pop()?);
        self.join(ModuleKind::StraightShort, &out)?;
        let out = self.open.pop()?;
        self.join(ModuleKind::Gate, &out)?;
        self.join(ModuleKind::DeadEndBricked, &camp)?;
        self.network.spurs = spurs + 1;
        Some(())
    }

    /// Joins `kind` to `open`, in place of the dead end reserved for it.
    fn join(&mut self, kind: ModuleKind, open: &Open) -> Option<u32> {
        let (cap, id) = open.cap;
        let circles = self.circles(cap, open.at, open.octant);
        self.ground.remove(&circles, id);
        self.place(kind, open)
    }

    /// What to join to `open`, in order of preference.
    fn wishes(&mut self, open: &Open) -> Vec<Course> {
        let mut wishes = Vec::new();
        let is_a_line = open.spur.is_none();
        let awaits_gate = self.awaits_gate();
        if is_a_line && open.since_station >= open.next_station && !awaits_gate {
            wishes.push(Course::Station);
        }
        let left = match awaits_gate {
            // The last of its spurs is the gate's.
            true => (self.params.spurs).saturating_sub(self.network.spurs + 1),
            false => self.params.junctions.saturating_sub(self.network.junctions),
        };
        // Within the first half of the length, so that one that doesn't fit has room to come later.
        let modules_left = ((self.params.length / 2.0 - self.network.track) / 40.0).max(1.0);
        if is_a_line && left > 0 && self.rng.chance(left as f32 / modules_left) {
            let side = [Course::JunctionLeft, Course::JunctionRight];
            wishes.push(side[self.rng.pick(2)]);
        }
        let mut on = ON.to_vec();
        while !on.is_empty() {
            let total: u32 = on.iter().map(|(_, weight)| weight).sum();
            let mut roll = (self.rng.unit() * total as f32) as u32;
            let index = on
                .iter()
                .position(|&(_, weight)| {
                    let here = roll < weight;
                    roll = roll.saturating_sub(weight);
                    here
                })
                .unwrap_or(on.len() - 1);
            wishes.push(on.remove(index).0);
        }
        wishes
    }

    /// A module of `course`; a station with stairs to the surface if it is the `first`, and as
    /// often as the parameters say otherwise.
    fn pick(&mut self, course: Course, first: bool) -> ModuleKind {
        let surface =
            course == Course::Station && (first || self.rng.chance(self.params.surface_share));
        let kinds: Vec<_> = variants(course)
            .filter(|kind| kind.reaches_the_surface() == surface)
            .collect();
        kinds[self.rng.pick(kinds.len())]
    }

    fn circles(&self, kind: ModuleKind, at: Vec2, octant: u8) -> Vec<Vec2> {
        shape(kind)
            .circles
            .iter()
            .map(|&p| place(p, at, octant))
            .collect()
    }

    fn inside(&self, circles: &[Vec2]) -> bool {
        let limit = self.params.half_extent - RADIUS;
        circles
            .iter()
            .all(|p| p.x.abs() <= limit && p.y.abs() <= limit)
    }

    /// Places `kind` at `open` if it fits with a dead end reserved at each exit, opens them, and
    /// says what owns it. The first station has no module behind it.
    fn place(&mut self, kind: ModuleKind, open: &Open) -> Option<u32> {
        let circles = self.circles(kind, open.at, open.octant);
        if !self.inside(&circles) || !self.ground.clear(&circles, open.owner) {
            return None;
        }
        let exits: Vec<_> = shape(kind)
            .exits
            .iter()
            .map(|&(at, octant, track)| {
                let at = snapped(place(at, open.at, open.octant));
                (at, (octant + open.octant) % 8, track)
            })
            .collect();
        let id = self.next_id;
        self.next_id += 1;
        // Reserved against the module too: a dead end never reaches back into it, but its
        // neighbour's might.
        self.ground.add(&circles, id);
        let Some(caps) = self.reserve(&exits, id) else {
            self.ground.remove(&circles, id);
            return None;
        };
        let opens = self.opens(&exits, caps, id, open, kind.course() == Course::Station);
        self.commit(kind, open, &circles);
        self.open.extend(opens);
        Some(id)
    }

    /// Reserves a dead end at each of `exits` (of module `owner`), if they all fit.
    fn reserve(&mut self, exits: &[(Vec2, u8, f32)], owner: u32) -> Option<Vec<(ModuleKind, u32)>> {
        let mut caps = Vec::new();
        let mut reserved: Vec<(Vec<Vec2>, u32)> = Vec::new();
        for &(at, octant, _) in exits {
            let kind = self.pick(Course::DeadEnd, false);
            let circles = self.circles(kind, at, octant);
            if !self.inside(&circles) || !self.ground.clear(&circles, owner) {
                for (circles, id) in &reserved {
                    self.ground.remove(circles, *id);
                }
                return None;
            }
            let id = self.next_id;
            self.next_id += 1;
            self.ground.add(&circles, id);
            reserved.push((circles, id));
            caps.push((kind, id));
        }
        Some(caps)
    }

    /// The open exits of a module just placed at `from`.
    fn opens(
        &mut self,
        exits: &[(Vec2, u8, f32)],
        caps: Vec<(ModuleKind, u32)>,
        owner: u32,
        from: &Open,
        station: bool,
    ) -> Vec<Open> {
        let mut opens = Vec::new();
        for (i, (&(at, octant, track), cap)) in exits.iter().zip(caps).enumerate() {
            // After a station, and on a junction's branch (else the lines out of a junction would
            // all reach their stations together).
            let next_station = match station || i > 0 {
                true => self.params.station_spacing * self.rng.range(0.75, 1.25),
                false => from.next_station,
            };
            let since_station = match station {
                true => track,
                false => from.since_station + track,
            };
            let spur = match i {
                0 => from.spur.map(|left| left.saturating_sub(1)),
                _ => self.spur(),
            };
            opens.push(Open {
                at,
                octant,
                owner,
                cap,
                distance: from.distance + track,
                since_station,
                next_station,
                spur,
            });
        }
        opens
    }

    /// How many modules the branch of a junction being placed has, if it is one of the spurs.
    fn spur(&mut self) -> Option<usize> {
        let left = self.params.spurs.saturating_sub(self.network.spurs);
        let junctions = self.params.junctions.saturating_sub(self.network.junctions);
        let chance = left as f32 / junctions.max(1) as f32;
        if left == 0 || !(self.awaits_gate() || self.rng.chance(chance)) {
            return None;
        }
        self.network.spurs += 1;
        Some(1 + self.rng.pick(2))
    }

    /// Records a module placed at `open`.
    fn commit(&mut self, kind: ModuleKind, open: &Open, circles: &[Vec2]) {
        let reach = circles.iter().fold(Vec2::ZERO, |reach, p| {
            reach.max(p.abs() + Vec2::splat(RADIUS))
        });
        let network = &mut self.network;
        network.reach = network.reach.max(reach);
        network.track += shape(kind).track;
        match kind.course() {
            Course::Station => {
                network.stations.push(Station {
                    module: network.modules.len(),
                    surface: kind.reaches_the_surface(),
                    distance: open.distance,
                });
            }
            Course::JunctionLeft | Course::JunctionRight => network.junctions += 1,
            _ => {}
        }
        network.modules.push(Module {
            kind,
            at: open.at,
            height: 0.0,
            yaw: open.octant as f32 * FRAC_PI_4,
        });
    }

    /// Closes `open` with the dead end reserved for it.
    fn close(&mut self, open: &Open) {
        let (kind, _) = open.cap;
        let circles = self.circles(kind, open.at, open.octant);
        self.commit(kind, open, &circles);
    }
}

#[cfg(test)]
mod tests;
