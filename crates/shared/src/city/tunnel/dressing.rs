//! What makes a station a place: rooms on its platform (a restroom, a technical room, the staff's,
//! a kiosk), bins, maps and posters on its walls, and what may be found there.
//!
//! The modules are the same everywhere ([`super::catalog`]): this furnishes each station a map
//! places, differently from one to the next, from the map's seed and where it stands. It is made of
//! parts like the modules, built after them on both sides (see [`crate::city::build`]), against the
//! back wall, in what room the module leaves there: three meters and more stay free along the
//! track. Most furniture is Kedrovy's, taken out of its fixtures.
//!
//! The dead ends are dressed too: whoever came this far camped there (see [`camp`]), and so is the sealed gate (see
//! [`mod@gate`]).

mod camp;
mod gate;
mod hall;

use super::{Course, ModuleKind, PLATFORM_HEIGHT};
use crate::city::rng::Rng;
use crate::city::{
    AmbientSound, Element, Face, Faces, FixtureKind, LampKind, Material, Module, Part, PartShape,
    turn_by,
};
use crate::doors::DoorStyle;
use crate::introduction::Site;
use crate::items::ItemKind;
use crate::map::{Map, Placement};
use crate::npc::NpcKind;
use crate::paint::Paint;
use crate::pickups::PickupKind;
use crate::pose::Pose;
use crate::props::PropKind;
use bevy::math::{Quat, Vec2, Vec3, Vec3Swizzles};
use core::f32::consts::{FRAC_PI_2, PI};
pub use hall::Line;

/// The stations' back wall, along `z` of their module.
const BACK: f32 = 8.0;
/// The middles of the bays a room may stand in, along `x`, between the benches.
const BAYS: [f32; 4] = [25.0, 39.0, 53.0, 65.2];
/// The middles of the benches, which the modules have.
const BENCHES: [f32; 4] = [18.0, 32.0, 46.0, 60.0];
/// The size of a room outside, and how thick its walls are.
const ROOM: Vec3 = Vec3::new(6.4, 2.9, 2.9);
const WALL: f32 = 0.12;
/// Where a room's front is, along `z`.
const FRONT: f32 = BACK - ROOM.z;

/// How far from the back wall the feet of who sits against it are, in meters.
const SLUMPED: f32 = 0.36;

/// What a bay may hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Room {
    Technical,
    Restroom,
    Staff,
    Kiosk,
}

/// What dresses the stations and the dead ends of `map`, in the world.
pub fn parts(map: &Map) -> Vec<Part> {
    dressed(map)
        .flat_map(|(station, dressing)| {
            dressing
                .parts
                .into_iter()
                .map(move |part| part.placed(station.pivot(), station.yaw))
        })
        .chain(crate::gate::Site::of(map).iter().flat_map(gate::festoon))
        .collect()
}

/// The props lying in the stations of `map`, for the server to spawn: now and then something in a bin
/// or on a table, and a barrel and an engine in each technical room, a battery in every other one, unless the map
/// places its own engine: those are gone then, taken up there. And what is left in its dead ends.
pub fn finds(map: &Map) -> Vec<Placement> {
    let introduction = Site::of(map).into_iter().flat_map(Site::props);
    let taken = (map.props.iter()).any(|prop| prop.kind == PropKind::Engine);
    // The government has a telephone in every other station.
    let telephones = (stations(map).step_by(2)).filter_map(|station| {
        let half = PropKind::Telephone.definition().shape.size() / 2.0;
        let foot = telephone(station.kind)? + Vec3::new(0.0, half.y + 0.02, -half.z - 0.01);
        Some((station, vec![Placement::new(PropKind::Telephone, foot, PI)]))
    });
    dressed(map)
        .map(|(station, dressing)| (station, dressing.finds))
        .chain(telephones)
        .flat_map(|(station, finds)| {
            finds.into_iter().map(move |mut find| {
                let at = find.pose.position;
                let flat = turn_by(at.xz(), station.yaw);
                find.pose.position = Vec3::new(flat.x, at.y, flat.y) + station.pivot();
                find.pose.yaw += station.yaw;
                find
            })
        })
        .filter(|find| !(taken && find.kind == PropKind::Engine))
        .chain(introduction)
        .chain(
            crate::gate::Site::of(map)
                .iter()
                .flat_map(|site| site.props()),
        )
        .collect()
}

/// A zombie left in a station: its feet, on the platform, which way it faces, and whether it sits slumped there, its
/// back to the wall, or wanders. A Crawler lies on the track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Left {
    pub kind: NpcKind,
    pub at: Pose,
    pub slumped: bool,
}

/// The kinds left in a station besides zombies, by its place along the line: none in the first, another in each of the
/// next three, for a crew to learn them one by one, then two of them.
fn strangers(index: usize) -> &'static [NpcKind] {
    use NpcKind::{Crawler, Leech, Porter};
    static LATER: [[NpcKind; 2]; 3] = [[Leech, Crawler], [Porter, Leech], [Crawler, Porter]];
    match index {
        0 => &[],
        1 => &[Crawler],
        2 => &[Leech],
        3 => &[Porter],
        _ => &LATER[index % 3],
    }
}

/// The zombies left in the stations of `map`, but those under its towns, which have their own, and those at its gate.
pub fn left(map: &Map) -> Vec<Left> {
    // A town by itself is a surface with no other in it.
    let is_a_town = map.terrain.is_some() && map.patches.is_empty();
    let is_under_a_town =
        |station: &Module| is_a_town || (map.patches.iter()).any(|town| town.covers(station.at));
    // The stations come first, as they are along the line.
    dressed(map)
        .filter(|(module, _)| module.kind.course() == Course::Station && !is_under_a_town(module))
        .enumerate()
        .flat_map(|(index, (station, dressing))| {
            let last = dressing.left.len().saturating_sub(1);
            (dressing.left.into_iter().enumerate()).map(move |(place, (x, slumped))| {
                // In the place of the last ones, who sit slumped.
                let kind = (strangers(index).get(last - place).copied()).unwrap_or(NpcKind::Zombie);
                let (across, up) = match kind {
                    NpcKind::Crawler => (0.0, 0.0),
                    _ => (BACK - SLUMPED, PLATFORM_HEIGHT),
                };
                let flat = turn_by(Vec2::new(x, across), station.yaw);
                Left {
                    kind,
                    at: Pose::at(Vec3::new(flat.x, up, flat.y) + station.pivot())
                        .facing(station.yaw),
                    slumped,
                }
            })
        })
        .chain(crate::gate::Site::of(map).into_iter().flat_map(|site| {
            site.slumped().map(|at| Left {
                kind: NpcKind::Zombie,
                at,
                slumped: true,
            })
        }))
        .collect()
}

fn dressed(map: &Map) -> impl Iterator<Item = (Module, Dressing)> {
    let seed = |module: &Module| (map.seed ^ place(module)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let stations = stations(map).enumerate().map(move |(index, station)| {
        let line = Line::of(map, &station);
        let mut dressing = Dressing::of(station.kind, line, seed(&station));
        // Every other station has a battery left, the first one to begin with.
        if index % 2 == 1 {
            (dressing.finds).retain(|find| find.kind != PropKind::Battery);
        }
        (station, dressing)
    });
    let gates = crate::gate::Site::of(map).map(|site| site.camp());
    let dead_ends = modules(map, Course::DeadEnd)
        .map(move |end| (end, Dressing::of_a_dead_end(seed(&end), gates == Some(end))));
    let gate = modules(map, Course::Gate).map(move |gate| (gate, Dressing::of_a_gate(seed(&gate))));
    stations.chain(dead_ends).chain(gate)
}

fn stations(map: &Map) -> impl Iterator<Item = Module> {
    modules(map, Course::Station)
}

fn modules(map: &Map, course: Course) -> impl Iterator<Item = Module> {
    map.elements
        .iter()
        .filter_map(move |element| match element {
            Element::Module(module) if module.kind.course() == course => Some(*module),
            _ => None,
        })
}

/// A number for where a module stands, rather than its place in the list, which an editor changes.
fn place(station: &Module) -> u64 {
    let at = (station.at * 10.0).round().as_ivec2();
    (at.x as u32 as u64) << 32 | u64::from(at.y as u32)
}

/// What dresses a station or a dead end, in its module's coordinates.
struct Dressing {
    rng: Rng,
    /// Abandoned: its lamps fail, its bins lie about.
    worn: bool,
    parts: Vec<Part>,
    finds: Vec<Placement>,
    /// Where zombies were left along the back wall, and whether each sits slumped.
    left: Vec<(f32, bool)>,
}

impl Dressing {
    /// Dresses a station of `kind`, on `line`.
    fn of(kind: ModuleKind, line: Line, seed: u64) -> Self {
        let mut dressing = Self::bare(kind == ModuleKind::StationAbandoned, seed);
        let bays = BAYS.into_iter().filter(|&x| {
            let half = Vec3::new(ROOM.x / 2.0 + 0.3, ROOM.y, ROOM.z);
            is_free(kind, Vec3::new(x, PLATFORM_HEIGHT, BACK), half)
        });
        dressing.rooms(bays.collect());
        dressing.walls(kind);
        dressing.hall(kind, line);
        dressing.leave(kind);
        dressing
    }

    /// Leaves a few zombies against the back wall, where nothing stands: most of them slumped.
    fn leave(&mut self, kind: ModuleKind) {
        let is_free = |x: f32| {
            let foot = Vec3::new(x, PLATFORM_HEIGHT, BACK);
            let low = Vec3::new(x - 0.5, PLATFORM_HEIGHT + 0.1, BACK - 1.1);
            let high = Vec3::new(x + 0.5, PLATFORM_HEIGHT + 1.2, BACK - 0.1);
            is_free(kind, foot, Vec3::new(0.5, 1.2, 1.1))
                && (self.parts.iter()).all(|part| {
                    let (a, b) = around(core::slice::from_ref(part));
                    !(a.cmplt(high).all() && b.cmpgt(low).all())
                })
        };
        let telephone = telephone(kind).map_or(f32::MAX, |foot| foot.x);
        let along = (0..116).map(|i| 12.0 + 0.5 * i as f32);
        let mut places: Vec<f32> = along
            .filter(|&x| (x - telephone).abs() > 1.0 && is_free(x))
            .collect();
        let count = 3 + self.rng.pick(4);
        for i in 0..count {
            if places.is_empty() {
                break;
            }
            let x = places[self.rng.pick(places.len())];
            places.retain(|other| (other - x).abs() > 1.4);
            self.left.push((x, i >= count / 3));
        }
    }

    fn bare(worn: bool, seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        // The first numbers of seeds close together are close too.
        rng.unit();
        Self {
            rng,
            worn,
            parts: Vec::new(),
            finds: Vec::new(),
            left: Vec::new(),
        }
    }

    /// Fills the `bays` with rooms. One is technical in every station: it is what a train stops there for.
    fn rooms(&mut self, mut bays: Vec<f32>) {
        let mut rooms = vec![Room::Restroom, Room::Staff, Room::Kiosk, Room::Technical];
        let mut must = true;
        while !bays.is_empty() && !rooms.is_empty() {
            let bay = bays.remove(self.rng.pick(bays.len()));
            let room = rooms.remove(match must {
                true => rooms.len() - 1,
                false => self.rng.pick(rooms.len()),
            });
            // Some bays stay empty.
            if !must && self.rng.chance(0.3) {
                self.soda_machine(bay);
                continue;
            }
            must = false;
            match room {
                Room::Technical => self.technical(bay),
                Room::Restroom => self.restroom(bay),
                Room::Staff => self.staff(bay),
                Room::Kiosk => self.kiosk(bay),
            }
        }
    }

    /// What stands and hangs around the benches, where the module leaves room.
    fn walls(&mut self, kind: ModuleKind) {
        for x in BENCHES {
            let side = self.side();
            let bin = Vec3::new(x + 1.45 * side, PLATFORM_HEIGHT, BACK - 0.36);
            if self.rng.chance(0.65) && is_free(kind, bin, Vec3::new(0.3, 1.0, 0.4)) {
                self.bin(bin);
            }
            // Over the bench.
            let hung = Vec3::new(x, PLATFORM_HEIGHT + 1.9, BACK);
            if !is_free(kind, hung - Vec3::Y * 0.7, Vec3::new(1.2, 1.4, 0.1)) {
                continue;
            }
            match self.rng.pick(6) {
                0 => self.line_map(hung),
                1 => self.clock(hung + Vec3::Y * 0.7),
                2 | 3 => {
                    for dx in [-0.6, 0.6] {
                        self.poster(hung + Vec3::X * dx, 0.0);
                    }
                }
                4 => self.poster(hung, 0.0),
                _ => {}
            }
            let cabinet = Vec3::new(x - 1.7 * side, PLATFORM_HEIGHT + 1.1, BACK);
            if self.rng.chance(0.3)
                && is_free(kind, cabinet - Vec3::Y * 0.4, Vec3::new(0.4, 0.8, 0.2))
            {
                self.fire_cabinet(cabinet);
            }
        }
    }

    /// -1 or 1.
    fn side(&mut self) -> f32 {
        if self.rng.chance(0.5) { 1.0 } else { -1.0 }
    }

    fn one_of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.rng.pick(all.len())]
    }

    fn part(&mut self, at: Vec3, yaw: f32, shape: PartShape) {
        self.parts.push(Part {
            group: 0,
            at,
            yaw,
            shape,
        });
    }

    fn painted(&mut self, at: Vec3, size: Vec3, material: Material, faces: Faces, solid: bool) {
        let shape = PartShape::Box {
            size,
            material,
            faces,
            tilt: Vec2::ZERO,
            solid,
        };
        self.part(at, 0.0, shape);
    }

    /// A box drawn, that nothing meets.
    fn boxed(&mut self, at: Vec3, size: Vec3, material: Material) {
        self.painted(at, size, material, Faces::default(), false);
    }

    /// A box that stops bodies.
    fn block(&mut self, at: Vec3, size: Vec3, material: Material) {
        self.painted(at, size, material, Faces::default(), true);
    }

    /// The parts of `group` of a fixture, standing at `at` (the middle of its foot), its front
    /// turned from `+z` by `yaw`.
    fn furniture(&mut self, kind: FixtureKind, group: &str, at: Vec3, yaw: f32) {
        let pieces = kind.pieces();
        let Some(index) = pieces.groups.iter().position(|name| name == group) else {
            bevy::log::error!("{} has no {group}", kind.name());
            return;
        };
        let parts: Vec<&Part> = (pieces.parts.iter())
            .filter(|part| usize::from(part.group) == index + 1)
            .collect();
        // Turned back as it was modelled, its front towards `+z`.
        let turned = parts.first().map_or(0.0, |part| part.yaw);
        let straight: Vec<Part> = (parts.iter())
            .map(|part| part.placed(Vec3::ZERO, -turned))
            .collect();
        let (low, high) = around(&straight);
        let foot = ((low + high) / 2.0).with_y(low.y);
        self.parts.extend(straight.into_iter().map(|part| {
            Part {
                group: 0,
                at: part.at - foot,
                ..part
            }
            .placed(at, yaw)
        }));
    }

    /// A whole fixture standing at `at`, turned by `yaw`, without the snow it has in the street.
    fn fixture(&mut self, kind: FixtureKind, at: Vec3, yaw: f32) {
        let snow = |part: &&Part| {
            let PartShape::Box { material, .. } = part.shape else {
                return false;
            };
            material == Material::Snow
        };
        let pieces = kind.pieces().parts.iter().filter(|part| !snow(part));
        self.parts.extend(pieces.map(|part| Part {
            group: 0,
            ..part.placed(at, yaw)
        }));
    }

    fn find(&mut self, kind: PropKind, foot: Vec3, yaw: f32) {
        let up = Vec3::Y * (kind.definition().shape.size().y / 2.0 + 0.02);
        self.finds.push(Placement::new(kind, foot + up, yaw));
    }

    /// The shell of a room whose middle is at `x`: its walls, painted `outside` and `inside`, its
    /// roof, its `floor`, `door` hung in its front, the hinge at `hinge` from the middle, and a
    /// window in it from `window.0` to `window.1`.
    fn shell(
        &mut self,
        x: f32,
        (outside, inside, floor): (Material, Material, Material),
        (door, hinge): (DoorStyle, f32),
        window: Option<(f32, f32)>,
    ) {
        let base = Vec3::new(x, PLATFORM_HEIGHT, 0.0);
        let half = ROOM.x / 2.0;
        let faces = Faces {
            south: Face::Painted(inside),
            ..Faces::default()
        };
        // The front, around its door and its window.
        let leaf = door.size();
        let mut from = -half;
        let mut openings = vec![(hinge - 0.008, hinge + leaf.x + 0.008, 0.0, leaf.y + 0.008)];
        openings.extend(window.map(|(a, b)| (a, b, 1.0, 2.2)));
        openings.sort_by(|a, b| a.0.total_cmp(&b.0));
        let middle = FRONT + WALL / 2.0;
        for (a, b, low, high) in openings.into_iter().chain([(half, half, 0.0, ROOM.y)]) {
            for (x0, x1, y0, y1) in [
                (from, a, 0.0, ROOM.y),
                (a, b, 0.0, low),
                (a, b, high, ROOM.y),
            ] {
                if x1 - x0 > 0.01 && y1 - y0 > 0.01 {
                    let at = base + Vec3::new((x0 + x1) / 2.0, (y0 + y1) / 2.0, middle);
                    let size = Vec3::new(x1 - x0, y1 - y0, WALL);
                    self.painted(at, size, outside, faces, true);
                }
            }
            from = b;
        }
        if let Some((a, b)) = window {
            let at = base + Vec3::new((a + b) / 2.0, 1.6, middle);
            self.boxed(at, Vec3::new(b - a, 1.2, 0.02), Material::GlassClear);
        }
        let hung = PartShape::Door {
            style: door,
            locked: false,
            reverse: false,
        };
        self.part(base + Vec3::new(hinge, 0.0, middle), 0.0, hung);
        let deep = ROOM.z - WALL;
        let inner = (FRONT + WALL + BACK) / 2.0;
        for side in [-1.0, 1.0] {
            let faces = match side < 0.0 {
                true => Faces {
                    east: Face::Painted(inside),
                    ..Faces::default()
                },
                false => Faces {
                    west: Face::Painted(inside),
                    ..Faces::default()
                },
            };
            let at = base + Vec3::new(side * (half - WALL / 2.0), ROOM.y / 2.0, inner);
            self.painted(at, Vec3::new(WALL, ROOM.y, deep), outside, faces, true);
        }
        let roof = base + Vec3::new(0.0, ROOM.y + 0.05, FRONT + ROOM.z / 2.0 - 0.05);
        let faces = Faces {
            bottom: Face::Painted(Material::Whitewash),
            ..Faces::default()
        };
        let size = Vec3::new(ROOM.x + 0.1, 0.1, ROOM.z + 0.1);
        self.painted(roof, size, Material::ConcreteDark, faces, true);
        let (wide, thin) = (ROOM.x - 2.0 * WALL, 0.012);
        let faces = Vec3::new(wide, thin, deep);
        self.boxed(base + Vec3::new(0.0, thin / 2.0, inner), faces, floor);
        // The back wall is the station's: lined as the others.
        let lining = base + Vec3::new(0.0, ROOM.y / 2.0, BACK - 0.01);
        self.boxed(lining, Vec3::new(wide, ROOM.y, 0.02), inside);
    }

    /// The light of a room, under its ceiling, `dx` from its middle.
    fn ceiling_lamp(&mut self, x: f32, kind: LampKind) {
        let at = Vec3::new(x, PLATFORM_HEIGHT + ROOM.y - 0.08, BACK - ROOM.z / 2.0);
        let (glow, size) = match kind {
            LampKind::Tube => (Material::Tube, Vec3::new(1.2, 0.04, 0.12)),
            _ => (Material::Bulb, Vec3::new(0.14, 0.14, 0.14)),
        };
        self.boxed(at, Vec3::new(size.x + 0.1, 0.06, 0.2), Material::MetalGrey);
        self.boxed(at - Vec3::Y * (0.03 + size.y / 2.0), size, glow);
        let flicker = self.rng.chance(if self.worn { 0.8 } else { 0.2 });
        let lamp = PartShape::Lamp {
            kind,
            intensity: 90_000.0,
            range: 5.0,
            flicker,
        };
        self.part(at - Vec3::Y * 0.35, 0.0, lamp);
    }

    /// What a room shows outside: the plate over its door (whose middle is `door` from the room's), a
    /// stripe of `color`, a lamp beside it, and posters on its sides, and on its front if it is
    /// `blank` there.
    fn outside(&mut self, x: f32, door: f32, color: Material, blank: bool) {
        let up = Vec3::Y * PLATFORM_HEIGHT;
        let plate = up + Vec3::new(x + door, 2.76, FRONT - 0.02);
        self.boxed(plate, Vec3::new(0.9, 0.2, 0.03), Material::PaintWhite);
        self.boxed(plate - Vec3::Z * 0.01, Vec3::new(0.7, 0.08, 0.03), color);
        let lamp = up + Vec3::new(x + door - 1.05 * door.signum(), 2.3, FRONT);
        let dead = self.worn && self.rng.chance(0.5);
        let kind = match dead {
            true => FixtureKind::TunnelLampDead,
            false => FixtureKind::TunnelLamp,
        };
        self.fixture(kind, lamp, 0.0);
        if blank && self.rng.chance(0.7) {
            let at = up + Vec3::new(x - door * 0.4, 1.7, FRONT);
            match self.rng.pick(3) {
                0 => self.line_map(at),
                1 => self.poster(at, 0.0),
                _ => {
                    self.poster(at - Vec3::X * 0.6, 0.0);
                    self.poster(at + Vec3::X * 0.6, 0.0);
                }
            }
        }
        for side in [-1.0, 1.0] {
            if self.rng.chance(0.5) {
                let at = up + Vec3::new(x + side * ROOM.x / 2.0, 1.7, FRONT + ROOM.z / 2.0);
                self.poster(at, -side * FRAC_PI_2);
            }
        }
    }

    /// What keeps the station running: humming cabinets, pipes, spares, an engine, a battery, a horn, and a
    /// barrel for what blocks the track.
    fn technical(&mut self, x: f32) {
        let side = self.side();
        let door = DoorStyle::Garage;
        let wide = door.size().x;
        let hinge = side * 1.9 - wide / 2.0;
        let outside = self.one_of(&[
            Material::Brick,
            Material::ConcreteDark,
            Material::PaintGreen,
        ]);
        let looks = (outside, Material::Concrete, Material::ConcreteDark);
        self.shell(x, looks, (door, hinge), None);
        self.outside(x, side * 1.9, Material::MetalYellow, true);
        self.ceiling_lamp(x, LampKind::Bulb);
        let floor = Vec3::new(x, PLATFORM_HEIGHT, 0.0);
        // Before the door, for it to come out straight.
        let engine = floor + Vec3::new(side * 1.9, 0.0, BACK - 1.1);
        self.find(PropKind::Engine, engine, FRAC_PI_2);
        let battery = floor + Vec3::new(side * 1.1, 0.0, BACK - 1.15);
        self.find(PropKind::Battery, battery, FRAC_PI_2);
        let horn = floor + Vec3::new(side * 2.74, 0.0, BACK - 1.0);
        self.find(PropKind::Horn, horn, FRAC_PI_2);
        let barrel = floor + Vec3::new(side * 0.35, 0.0, FRONT + 0.6);
        self.find(PropKind::Barrel, barrel, 0.0);
        // Cabinets along the back wall, their lights on.
        let cabinets = 2 + self.rng.pick(2);
        for i in 0..cabinets {
            let at = floor + Vec3::new(side * (0.1 - 0.95 * i as f32), 1.0, BACK - 0.3);
            let paint = self.one_of(&[Material::MetalGreen, Material::MetalGrey]);
            self.block(at, Vec3::new(0.9, 2.0, 0.5), paint);
            let face = at - Vec3::Z * 0.26;
            self.boxed(face, Vec3::new(0.02, 1.8, 0.02), Material::MetalDark);
            for (j, glow) in [Material::RedLight, Material::Bulb].into_iter().enumerate() {
                let light = face + Vec3::new(0.15 + 0.12 * j as f32, 0.7, 0.0);
                self.boxed(light, Vec3::splat(0.05), glow);
            }
            let sign = face + Vec3::new(-0.2, 0.6, 0.0);
            self.boxed(sign, Vec3::new(0.2, 0.2, 0.02), Material::MetalYellow);
        }
        // Pipes under the ceiling.
        for (i, material) in [Material::Rust, Material::MetalGrey]
            .into_iter()
            .enumerate()
        {
            let at = floor + Vec3::new(0.0, 2.5, BACK - 0.15 - 0.2 * i as f32);
            self.boxed(at, Vec3::new(ROOM.x - 0.3, 0.12, 0.12), material);
        }
        let shelf = floor + Vec3::new(-side * 2.6, 0.0, FRONT + 0.9);
        let group = self.one_of(&["crate stack 1", "crate stack 6", "crate stack 4"]);
        self.furniture(FixtureKind::Shop, group, shelf, side * FRAC_PI_2);
        if self.rng.chance(0.5) {
            // Who works here has a table and a chair of its own.
            let table = floor + Vec3::new(-side * 0.9, 0.0, FRONT + 0.55);
            self.furniture(FixtureKind::BoilerHouse, "booth/table", table, 0.0);
            let chair = table + Vec3::new(0.2, 0.0, 0.65);
            self.furniture(FixtureKind::BoilerHouse, "booth/chair", chair, PI);
        }
        self.part(
            floor + Vec3::new(-side, 1.5, BACK - 1.0),
            0.0,
            PartShape::Sound(AmbientSound::Hum),
        );
    }

    /// Two cabins, two basins under their mirrors.
    fn restroom(&mut self, x: f32) {
        let side = self.side();
        let door = DoorStyle::Entrance;
        let hinge = -side * 2.2 - door.size().x / 2.0;
        let outside = self.one_of(&[
            Material::TileWhite,
            Material::PaintBlue,
            Material::PaintCream,
        ]);
        let looks = (outside, Material::TileWhite, Material::TileFloor);
        self.shell(x, looks, (door, hinge), None);
        self.outside(x, -side * 2.2, Material::PaintBlue, true);
        self.ceiling_lamp(x, LampKind::Tube);
        let at = |dx: f32, y: f32, z: f32| Vec3::new(x + side * dx, PLATFORM_HEIGHT + y, z);
        let paint = self.one_of(&[
            Material::PaintGreen,
            Material::PaintBrown,
            Material::PaintBlue,
        ]);
        for i in 0..2 {
            // From the far wall.
            let middle = 2.38 - 1.4 * i as f32;
            let partition = at(middle - 0.7, 1.1, BACK - 0.75);
            self.block(partition, Vec3::new(0.05, 1.9, 1.5), paint);
            let bowl = Vec3::new(0.4, 0.42, 0.55);
            self.block(at(middle, 0.21, BACK - 0.6), bowl, Material::PaintWhite);
            let seat = Vec3::new(0.42, 0.03, 0.5);
            self.boxed(at(middle, 0.435, BACK - 0.62), seat, Material::WoodDark);
            let tank = Vec3::new(0.42, 0.4, 0.2);
            self.block(at(middle, 0.7, BACK - 0.12), tank, Material::PaintWhite);
            let paper = at(middle - 0.62, 0.75, BACK - 0.7);
            if self.rng.chance(0.25) {
                // Out of order.
                let boards = at(middle, 0.9, BACK - 1.48);
                self.block(boards, Vec3::new(1.3, 0.25, 0.04), Material::Planks);
                self.block(
                    boards + Vec3::Y * 0.6,
                    Vec3::new(1.3, 0.25, 0.04),
                    Material::Planks,
                );
            } else if self.rng.chance(0.6) {
                self.boxed(paper, Vec3::new(0.12, 0.12, 0.12), Material::Paper);
            }
        }
        for dx in [-0.35, -1.25] {
            self.furniture(
                FixtureKind::PanelBlock,
                "grandmother/sink",
                at(dx, 0.0, BACK - 0.33),
                PI,
            );
            let mirror = at(dx, 1.65, BACK - 0.04);
            let frame = Vec3::new(0.56, 0.76, 0.02);
            self.boxed(mirror + Vec3::Z * 0.02, frame, Material::MetalDark);
            self.boxed(mirror, Vec3::new(0.5, 0.7, 0.015), Material::Glass);
        }
        let puddle = at(-0.8, 0.02, BACK - 1.6);
        self.boxed(puddle, Vec3::new(1.1, 0.01, 0.7), Material::Water);
        self.part(
            at(-0.8, 1.0, BACK - 0.6),
            0.0,
            PartShape::Sound(AmbientSound::Drip),
        );
    }

    /// Where the staff waited for the next train: a table at the window, a bunk, a radio left on.
    fn staff(&mut self, x: f32) {
        let side = self.side();
        let door = DoorStyle::Flat;
        let hinge = side * 2.3 - door.size().x / 2.0;
        let outside = self.one_of(&[Material::PaintGreen, Material::PaintCream, Material::Planks]);
        let inside = self.one_of(&[
            Material::WallpaperA,
            Material::WallpaperB,
            Material::PaintCream,
        ]);
        let looks = (outside, inside, Material::Linoleum);
        self.shell(
            x,
            looks,
            (door, hinge),
            Some((-side * 0.4 - 0.9, -side * 0.4 + 0.9)),
        );
        self.outside(x, side * 2.3, Material::MetalRed, false);
        self.ceiling_lamp(x, LampKind::Bulb);
        let at = |dx: f32, y: f32, z: f32| Vec3::new(x + side * dx, PLATFORM_HEIGHT + y, z);
        let table = at(-0.4, 0.0, FRONT + 0.6);
        self.furniture(FixtureKind::BoilerHouse, "booth/table", table, 0.0);
        let chair = at(-0.3, 0.0, FRONT + 1.3);
        self.furniture(FixtureKind::BoilerHouse, "booth/chair", chair, PI);
        let bed = at(-2.5, 0.0, BACK - 1.35);
        match self.rng.pick(3) {
            0 => self.furniture(FixtureKind::PanelBlock, "hunter/bed", bed, 0.0),
            1 => self.furniture(
                FixtureKind::PanelBlock,
                "grandmother/sofa",
                bed,
                side * FRAC_PI_2,
            ),
            _ => self.furniture(FixtureKind::Garages, "shelter/bunk 1", bed, 0.0),
        }
        let by_the_wall = [
            (FixtureKind::MilitiaPost, "wardrobe"),
            (FixtureKind::PanelBlock, "grandmother/fridge"),
            (FixtureKind::PanelBlock, "grandmother/stove"),
            (FixtureKind::PanelBlock, "grandmother/ficus"),
            (FixtureKind::PanelBlock, "grandmother/tv"),
        ];
        let first = self.rng.pick(by_the_wall.len());
        let then = first + 1 + self.rng.pick(by_the_wall.len() - 1);
        for (dx, i) in [(0.6, first), (-0.65, then)] {
            let (kind, group) = by_the_wall[i % by_the_wall.len()];
            self.furniture(kind, group, at(dx, 0.0, BACK - 0.45), PI);
        }
        let radiator = at(1.9, 0.1, BACK - 0.12);
        self.furniture(
            FixtureKind::PanelBlock,
            "stairwell/radiator 1",
            radiator,
            PI,
        );
        // The radio, on the table.
        let radio = at(-0.9, 0.96, FRONT + 0.5);
        self.boxed(radio, Vec3::new(0.34, 0.2, 0.16), Material::WoodDark);
        self.boxed(
            radio + Vec3::new(0.05, 0.0, 0.085),
            Vec3::new(0.16, 0.12, 0.01),
            Material::Fabric,
        );
        self.part(radio, 0.0, PartShape::Sound(AmbientSound::Radio));
        if self.rng.chance(0.5) {
            let kit = PropKind::Pickup(PickupKind::FirstAid);
            self.find(kit, at(0.1, 0.88, FRONT + 0.6), 0.3);
        }
    }

    /// A newspaper kiosk, and what was delivered to it last.
    fn kiosk(&mut self, x: f32) {
        let foot = Vec3::new(x, PLATFORM_HEIGHT, BACK - 1.4);
        self.fixture(FixtureKind::Kiosk, foot, PI);
        // Left on for whoever buys the papers: a tube inside, and a neon under its eaves.
        let tube = foot + Vec3::new(0.0, 2.36, 0.0);
        self.boxed(tube, Vec3::new(1.6, 0.05, 0.08), Material::Tube);
        self.lamp(tube - Vec3::Y * 0.4, LampKind::Tube, 60_000.0, 3.5);
        for side in [-1.0, 1.0] {
            let along = foot + Vec3::new(side * 1.45, 2.64, 0.0);
            self.boxed(along, Vec3::new(0.04, 0.05, 2.46), Material::Tube);
        }
        let front = foot + Vec3::new(0.0, 2.64, -1.23);
        self.boxed(front, Vec3::new(2.9, 0.05, 0.04), Material::Tube);
        let glow = front - Vec3::new(0.0, 0.25, 0.35);
        self.lamp(glow, LampKind::Sodium, 110_000.0, 5.0);
        let side = self.side();
        let crates = foot + Vec3::new(side * 2.1, 0.0, 0.7);
        let group = self.one_of(&["crate stack 1", "crate stack 5", "crate stack 2"]);
        self.furniture(FixtureKind::Shop, group, crates, PI);
    }

    /// A machine that sold soda water by the glass, still lit.
    fn soda_machine(&mut self, x: f32) {
        let foot = Vec3::new(x, PLATFORM_HEIGHT, BACK - 0.36);
        let body = Vec3::new(0.95, 1.9, 0.7);
        self.block(foot + Vec3::Y * 0.95, body, Material::MetalGrey);
        let at = |dx: f32, up: f32, out: f32| foot + Vec3::new(dx, up, -0.35 - out);
        self.boxed(
            at(0.0, 1.98, -0.05),
            Vec3::new(1.0, 0.16, 0.72),
            Material::MetalRed,
        );
        self.boxed(
            at(0.0, 0.12, 0.01),
            Vec3::new(0.97, 0.24, 0.04),
            Material::MetalDark,
        );
        self.boxed(
            at(0.0, 1.6, 0.01),
            Vec3::new(0.83, 0.46, 0.03),
            Material::Screen,
        );
        self.written(at(0.0, 1.62, 0.03), 0.034, -1.0, "ВОДА", Material::MetalRed);
        // Where the glass stands, the coins' slot and the buttons.
        self.boxed(
            at(-0.18, 0.95, 0.01),
            Vec3::new(0.36, 0.44, 0.03),
            Material::Soot,
        );
        self.boxed(
            at(-0.18, 0.76, 0.05),
            Vec3::new(0.4, 0.03, 0.12),
            Material::Brass,
        );
        self.boxed(
            at(-0.18, 0.83, 0.05),
            Vec3::new(0.07, 0.11, 0.07),
            Material::GlassClear,
        );
        self.boxed(
            at(0.25, 1.05, 0.01),
            Vec3::new(0.24, 0.3, 0.03),
            Material::Brass,
        );
        for (i, glow) in [Material::RedLight, Material::Bulb].into_iter().enumerate() {
            let button = at(0.2 + 0.1 * i as f32, 1.12, 0.03);
            self.boxed(button, Vec3::new(0.05, 0.05, 0.02), glow);
        }
        self.lamp(at(0.0, 1.5, 0.45), LampKind::Bulb, 70_000.0, 4.0);
        let hum = PartShape::Sound(AmbientSound::Hum);
        self.part(foot + Vec3::Y, 0.0, hum);
    }

    fn lamp(&mut self, at: Vec3, kind: LampKind, intensity: f32, range: f32) {
        let flicker = self.rng.chance(if self.worn { 0.6 } else { 0.1 });
        let lamp = PartShape::Lamp {
            kind,
            intensity,
            range,
            flicker,
        };
        self.part(at, 0.0, lamp);
    }

    /// An open bin, litter in it, and sometimes something someone threw away too soon.
    fn bin(&mut self, foot: Vec3) {
        const WIDE: f32 = 0.56;
        const HIGH: f32 = 0.75;
        const THICK: f32 = 0.04;
        let paints: &[Material] = match self.worn {
            true => &[Material::Rust, Material::MetalDark],
            false => &[
                Material::MetalGreen,
                Material::MetalBlue,
                Material::MetalGrey,
            ],
        };
        let paint = self.one_of(paints);
        let middle = foot + Vec3::Y * HIGH / 2.0;
        for (dx, dz) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
            let at = middle + Vec3::new(dx, 0.0, dz) * (WIDE - THICK) / 2.0;
            let along = |here: f32| if here == 0.0 { WIDE } else { THICK };
            self.block(at, Vec3::new(along(dx), HIGH, along(dz)), paint);
        }
        // Full up to here: high enough to reach what lies on top over the rim.
        let litter = self.rng.range(0.42, 0.58);
        let size = Vec3::new(WIDE - 2.0 * THICK, litter, WIDE - 2.0 * THICK);
        self.block(foot + Vec3::Y * litter / 2.0, size, Material::Soot);
        for _ in 0..4 {
            let spot = Vec3::new(
                self.rng.range(-0.14, 0.14),
                0.0,
                self.rng.range(-0.14, 0.14),
            );
            let size = Vec3::new(self.rng.range(0.06, 0.16), 0.05, self.rng.range(0.06, 0.16));
            let paper = self.one_of(&[Material::Paper, Material::MetalRed, Material::Planks]);
            self.boxed(foot + spot + Vec3::Y * (litter + 0.02), size, paper);
        }
        // And what missed it.
        if self.rng.chance(0.6) {
            let spot = Vec3::new(self.rng.range(-0.6, 0.6), 0.015, -self.rng.range(0.45, 0.8));
            self.boxed(foot + spot, Vec3::new(0.21, 0.01, 0.3), Material::Paper);
        }
        if self.rng.chance(0.3) {
            let color = self.one_of(&Paint::ALL);
            let found = self.one_of(&[
                PropKind::Pickup(PickupKind::Ammo),
                PropKind::Item(ItemKind::Spray(color)),
                PropKind::Item(ItemKind::Spray(color)),
                PropKind::Pickup(PickupKind::FirstAid),
            ]);
            self.find(found, foot + Vec3::Y * (litter + 0.05), 0.0);
        }
    }

    /// The map of the lines, as they were: `at` the wall, its middle.
    fn line_map(&mut self, at: Vec3) {
        let board = at - Vec3::Z * 0.03;
        self.boxed(board, Vec3::new(1.9, 1.1, 0.04), Material::MetalDark);
        self.boxed(
            board - Vec3::Z * 0.015,
            Vec3::new(1.8, 1.0, 0.04),
            Material::PaintCream,
        );
        let face = board - Vec3::Z * 0.035;
        for line in [
            Material::MetalRed,
            Material::MetalBlue,
            Material::PaintGreen,
        ] {
            let y = self.rng.range(-0.35, 0.35);
            let x = self.rng.range(-0.6, 0.6);
            let across = Vec3::new(1.5, 0.035, 0.01);
            self.boxed(face + Vec3::Y * y, across, line);
            let down = Vec3::new(0.035, 0.8, 0.01);
            self.boxed(face + Vec3::X * x, down, line);
            let stop = Vec3::new(0.09, 0.09, 0.015);
            self.boxed(face + Vec3::new(x, y, 0.0), stop, Material::PaintWhite);
        }
    }

    /// A poster gone pale, its middle at `at` on a wall, facing `-z` turned by `yaw`.
    fn poster(&mut self, at: Vec3, yaw: f32) {
        let paper = self.one_of(&[Material::Paper, Material::PaintCream, Material::Whitewash]);
        let ink = self.one_of(&[
            Material::MetalRed,
            Material::PaintBlue,
            Material::PaintGreen,
            Material::PaintBrown,
        ]);
        let tilt = Vec2::new(0.0, self.rng.range(-0.05, 0.05));
        let picture = self.rng.range(-0.05, 0.15);
        for (up, out, size, material) in [
            (0.0, 0.01, Vec2::new(0.7, 1.0), paper),
            (picture, 0.018, Vec2::new(0.56, 0.5), ink),
            (-0.3, 0.018, Vec2::new(0.5, 0.04), Material::MetalDark),
            (-0.4, 0.018, Vec2::new(0.35, 0.04), Material::MetalDark),
        ] {
            let sheet = PartShape::Box {
                size: size.extend(0.01),
                material,
                faces: Faces::default(),
                tilt,
                solid: false,
            };
            let off = Quat::from_rotation_y(yaw) * Vec3::new(0.0, up, -out);
            self.part(at + off, yaw, sheet);
        }
    }

    /// A clock stopped long ago, at an hour of its own.
    fn clock(&mut self, at: Vec3) {
        self.boxed(
            at - Vec3::Z * 0.05,
            Vec3::new(0.6, 0.6, 0.1),
            Material::MetalDark,
        );
        self.boxed(
            at - Vec3::Z * 0.1,
            Vec3::new(0.52, 0.52, 0.02),
            Material::PaintWhite,
        );
        for (length, wide) in [(0.14, 0.035), (0.22, 0.02)] {
            let angle = self.rng.range(0.0, 2.0 * PI);
            let out = Vec3::new(-angle.sin(), angle.cos(), 0.0);
            let hand = PartShape::Box {
                size: Vec3::new(wide, length, 0.01),
                material: Material::Soot,
                faces: Faces::default(),
                tilt: Vec2::new(0.0, angle),
                solid: false,
            };
            self.part(at - Vec3::Z * 0.115 + out * length / 2.0, 0.0, hand);
        }
    }

    fn fire_cabinet(&mut self, at: Vec3) {
        self.block(
            at - Vec3::Z * 0.1,
            Vec3::new(0.55, 0.7, 0.2),
            Material::MetalRed,
        );
        let pane = Vec3::new(0.35, 0.35, 0.015);
        self.boxed(at + Vec3::new(0.0, 0.08, -0.21), pane, Material::Glass);
    }
}

/// Where something may stand on the platform of a station of `kind`, `half.x` meters to each side,
/// `half.y` high and `half.z` deep, against its back wall between a bench and a room, if there is room:
/// in its module's coordinates.
pub(super) fn free_spot(kind: ModuleKind, half: Vec3) -> Option<Vec3> {
    (BENCHES.into_iter())
        .map(|bench| Vec3::new(bench - 2.7, PLATFORM_HEIGHT, BACK))
        .find(|&foot| is_free(kind, foot, half))
}

/// Where the telephone stands in a station of `kind`, against its back wall: past a bench, on the other side than
/// [`free_spot`], short of the next room.
fn telephone(kind: ModuleKind) -> Option<Vec3> {
    let size = PropKind::Telephone.definition().shape.size();
    (BENCHES[..3].iter())
        .map(|bench| Vec3::new(bench + 2.65, PLATFORM_HEIGHT, BACK))
        .find(|&foot| is_free(kind, foot, Vec3::new(size.x / 2.0, size.y, size.z)))
}

/// The least and greatest corners around `parts`, whichever way each is turned.
fn around(parts: &[Part]) -> (Vec3, Vec3) {
    parts
        .iter()
        .map(|part| {
            let (center, half, yaw) = part.bounds();
            let turned = Quat::from_rotation_y(yaw);
            let half = (turned * Vec3::X * half.x).abs()
                + (turned * Vec3::Z * half.z).abs()
                + Vec3::Y * half.y;
            (center - half, center + half)
        })
        .fold((Vec3::MAX, Vec3::MIN), |(low, high), (a, b)| {
            (low.min(a), high.max(b))
        })
}

/// Whether the module `kind` leaves free the box standing at `foot` against its back wall (`x` its
/// middle), `size.x` meters to each side, `size.y` high and `size.z` deep.
fn is_free(kind: ModuleKind, foot: Vec3, size: Vec3) -> bool {
    let low = Vec3::new(foot.x - size.x, foot.y + 0.02, BACK - size.z);
    let high = Vec3::new(foot.x + size.x, foot.y + size.y, BACK - 0.01);
    // The back wall itself must be there: no passage.
    let mut wall = false;
    for part in kind.parts() {
        let (a, b) = around(core::slice::from_ref(part));
        if a.cmplt(high).all() && b.cmpgt(low).all() {
            return false;
        }
        wall |= matches!(part.shape, PartShape::Box { solid: true, .. })
            && (a.z - BACK).abs() < 0.01
            && a.x <= low.x
            && b.x >= high.x
            && a.y <= low.y
            && b.y >= high.y;
    }
    wall
}

#[cfg(test)]
mod tests;
