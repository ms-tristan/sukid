//! Lays out the tunnel modules (`crates/shared/tunnels/*.ron`) and the map chaining them all
//! (`crates/shared/maps/tunnels.ron`).
//!
//! ```sh
//! cargo run -p sukid_shared --example tunnel_modules            # every module, and the map
//! cargo run -p sukid_shared --example tunnel_modules -- map     # the map alone
//! cargo run -p sukid_shared --example tunnel_modules -- introduction  # that module alone
//! ```
//!
//! It was run once to lay the modules out. Since then the map editor is their source: running this
//! again overwrites whatever the editor changed in them. Each module is a map of parts, its entry
//! portal at the origin facing `-x`, its track leaving along `+x` (see
//! `sukid_shared::city::tunnel`).

use bevy::math::{Vec2, Vec3};
use core::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
use std::path::Path;
use sukid_shared::city::tunnel::{
    self, BRANCH_OFFSET, Course, HALF_WIDTH, HEIGHT, LINING, ModuleKind, PLATFORM_EDGE,
    PLATFORM_HEIGHT, Portal, SPRING, Stretch, car,
};
use sukid_shared::city::{
    AmbientSound, Element, Face, Faces, Fixture, FixtureKind, LampKind, Material, Module,
    ParkedTrain, Part, PartShape,
};
use sukid_shared::map::Map;
use sukid_shared::pose::Pose;

#[path = "tunnel_modules/gate.rs"]
mod gate;
#[path = "tunnel_modules/introduction.rs"]
mod introduction;

/// The radius of a gentle bend, and of a junction's turnouts.
const GENTLE_RADIUS: f32 = 60.0;
/// The radius of a quarter bend: tight, a train's middle cuts inside it.
const BEND_RADIUS: f32 = 30.0;
/// The short straight shell at each end of a junction's chamber: the opening a network meets is a
/// tunnel's.
const STUB: f32 = 4.0;

fn main() {
    let only = std::env::args().nth(1);
    let only_map = only.as_deref() == Some("map");
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    if !only_map {
        // The stations with stairs to the surface were made in the editor, from the side
        // platform's.
        for &kind in ModuleKind::ALL
            .iter()
            .filter(|kind| !kind.reaches_the_surface())
            .filter(|kind| only.as_ref().is_none_or(|only| only == kind.name()))
        {
            let path = root.join("tunnels").join(format!("{}.ron", kind.name()));
            let map = module(kind).into_map();
            map.check().expect("a sound module");
            std::fs::write(&path, map.to_ron().expect("written")).expect("saved");
            println!("{}", path.display());
        }
    }
    if only.is_some() && !only_map {
        return;
    }
    let path = root.join("maps/tunnels.ron");
    let map = chain();
    std::fs::write(&path, map.to_ron().expect("written")).expect("saved");
    println!("{}", path.display());
}

/// A module, laid out.
fn module(kind: ModuleKind) -> Kit {
    use ModuleKind::*;
    let kit = match kind {
        StraightShort => straight(20.0, Style::PLAIN),
        StraightLong => {
            let mut kit = straight(40.0, Style::PLAIN);
            kit.relay_cabinet(26.0);
            kit.signal(36.0);
            kit
        }
        StraightWorn => {
            let mut kit = straight(20.0, Style::WORN);
            kit.puddles(20.0, 3);
            kit.debris(&from_origin(20.0, 0.0), 1);
            kit.sound(Vec3::new(10.0, 2.0, 0.0), AmbientSound::Drip);
            kit
        }
        StraightBrick => {
            let mut kit = straight(40.0, Style::BRICK);
            kit.sound(Vec3::new(20.0, 2.5, 0.0), AmbientSound::Draught);
            kit
        }
        GentleLeft => bend(GENTLE_RADIUS, FRAC_PI_4, Style::PLAIN),
        GentleLeftWorn => worn(bend(GENTLE_RADIUS, FRAC_PI_4, Style::WORN)),
        GentleRight => bend(GENTLE_RADIUS, -FRAC_PI_4, Style::PLAIN),
        GentleRightWorn => worn(bend(GENTLE_RADIUS, -FRAC_PI_4, Style::WORN)),
        BendLeft => bend(BEND_RADIUS, FRAC_PI_2, Style::PLAIN),
        BendLeftBrick => bend(BEND_RADIUS, FRAC_PI_2, Style::BRICK),
        BendRight => bend(BEND_RADIUS, -FRAC_PI_2, Style::PLAIN),
        BendRightBrick => bend(BEND_RADIUS, -FRAC_PI_2, Style::BRICK),
        JunctionLeft => junction(-1.0, Style::PLAIN),
        JunctionLeftWorn => junction(-1.0, Style::WORN),
        JunctionRight => junction(1.0, Style::PLAIN),
        JunctionRightWorn => junction(1.0, Style::WORN),
        DeadEndBuffer => dead_end(End::Buffer),
        DeadEndRubble => dead_end(End::Rubble),
        DeadEndBricked => dead_end(End::Bricked),
        StationSide => station(Style::TILED),
        StationAbandoned => station(Style::ABANDONED),
        Gate => gate::lay_out(),
        Introduction => introduction::lay_out(),
        StationExit | StationExitEnd => unreachable!("made in the editor: `main` skips it"),
    };
    assert_eq!(kit.course, kind.course(), "{kind:?}");
    kit
}

/// How a module is worn and dressed.
#[derive(Clone, Copy)]
struct Style {
    lining: Material,
    /// One lamp in this many is failing, flickering (0: none).
    flicker: usize,
    /// One lamp in this many is dead and dark (0: none).
    dead: usize,
    /// What the cables hang from.
    brackets: Material,
}

impl Style {
    const PLAIN: Self = Self::new(Material::Concrete, 0, 0, Material::MetalDark);
    const WORN: Self = Self::new(Material::ConcreteDark, 3, 4, Material::Rust);
    const BRICK: Self = Self::new(Material::Brick, 5, 0, Material::Rust);
    const TILED: Self = Self::new(Material::TileWhite, 0, 0, Material::MetalDark);
    const ABANDONED: Self = Self::new(Material::ConcreteDark, 3, 3, Material::Rust);

    const fn new(lining: Material, flicker: usize, dead: usize, brackets: Material) -> Self {
        Self {
            lining,
            flicker,
            dead,
            brackets,
        }
    }
}

/// The parts of a module being laid out, in its own coordinates.
struct Kit {
    course: Course,
    parts: Vec<Part>,
    /// The groups of the fixtures broken apart into it (see `Map::groups`).
    groups: Vec<String>,
    lamps: usize,
}

impl Kit {
    /// A module of `course`, its entry portal at the origin.
    fn new(course: Course) -> Self {
        let mut kit = Self {
            course,
            parts: Vec::new(),
            groups: Vec::new(),
            lamps: 0,
        };
        kit.portal(Vec3::ZERO, PI);
        kit
    }

    fn part(&mut self, at: Vec3, yaw: f32, shape: PartShape) {
        self.parts.push(Part {
            group: 0,
            at,
            yaw,
            shape,
        });
    }

    fn portal(&mut self, at: Vec3, yaw: f32) {
        self.part(at, yaw, PartShape::Portal);
    }

    /// The exit at the end of `stretch`.
    fn exit(&mut self, stretch: &Stretch) {
        let (end, yaw) = stretch.end();
        self.portal(end, yaw);
    }

    fn bore(&mut self, stretch: Stretch, lining: Material) {
        self.part(
            stretch.start,
            stretch.yaw,
            PartShape::Bore {
                length: stretch.length,
                bend: stretch.bend,
                lining,
            },
        );
    }

    fn rail(&mut self, stretch: Stretch) {
        self.part(
            stretch.start,
            stretch.yaw,
            PartShape::Rail {
                length: stretch.length,
                bend: stretch.bend,
            },
        );
    }

    /// A box of `material`, solid or not, its faces all of it.
    fn block(&mut self, at: Vec3, yaw: f32, size: Vec3, material: Material, solid: bool) {
        self.boxed(at, yaw, size, material, Faces::default(), solid);
    }

    fn boxed(
        &mut self,
        at: Vec3,
        yaw: f32,
        size: Vec3,
        material: Material,
        faces: Faces,
        solid: bool,
    ) {
        self.part(
            at,
            yaw,
            PartShape::Box {
                size,
                material,
                faces,
                tilt: Vec2::ZERO,
                solid,
            },
        );
    }

    /// A shell along `stretch`, dressed (its track apart).
    fn shell(&mut self, stretch: Stretch, style: Style) {
        self.bore(stretch, style.lining);
        self.dress(stretch, style);
    }

    /// A shell and its track along `stretch`.
    fn tube(&mut self, stretch: Stretch, style: Style) {
        self.shell(stretch, style);
        self.rail(stretch);
    }

    /// Lamps along the left wall, every 10 m or so, and cables along the right one.
    fn dress(&mut self, stretch: Stretch, style: Style) {
        let count = (stretch.length / 10.0).round().max(1.0) as usize;
        for i in 0..count {
            let s = (i as f32 + 0.5) * stretch.length / count as f32;
            self.wall_lamp(&stretch, s, -1.0, style);
        }
        self.cables(&stretch, style);
    }

    /// Three cables on brackets along the right wall of `stretch`.
    fn cables(&mut self, stretch: &Stretch, style: Style) {
        let pieces = stretch.pieces(tunnel::MAX_TURN);
        let step = stretch.length / pieces as f32;
        for i in 0..pieces {
            let (s0, s1) = (step * i as f32, step * (i + 1) as f32);
            for (k, height) in [2.1_f32, 2.35, 2.6].into_iter().enumerate() {
                let side = HALF_WIDTH - 0.12 - 0.04 * k as f32;
                let (a, b) = (
                    stretch.beside(s0, side, height),
                    stretch.beside(s1, side, height),
                );
                let material = if k == 1 {
                    Material::Rubber
                } else {
                    Material::MetalDark
                };
                let size = Vec3::new(a.distance(b), 0.07, 0.07);
                self.block((a + b) / 2.0, yaw_of(b - a), size, material, false);
            }
        }
        let brackets = (stretch.length / 2.5).floor().max(1.0) as usize;
        for i in 0..brackets {
            let s = (i as f32 + 0.5) * stretch.length / brackets as f32;
            let at = stretch.beside(s, HALF_WIDTH - 0.15, 2.35);
            let size = Vec3::new(0.05, 0.7, 0.3);
            self.block(at, stretch.yaw_at(s), size, style.brackets, false);
        }
    }

    /// A fixture broken apart into the module, standing at `at`, turned by `yaw`, in a group of
    /// its own: its parts, in the order they were added.
    fn fixture(&mut self, kind: FixtureKind, at: Vec3, yaw: f32) -> core::ops::Range<usize> {
        let fixture = Fixture {
            kind,
            at: Vec2::new(at.x, at.z),
            yaw,
            height: at.y,
        };
        let same = self
            .groups
            .iter()
            .filter(|group| group.starts_with(kind.label()) && !group.contains('/'))
            .count();
        let name = format!("{} {}", kind.label(), same + 1);
        let start = self.parts.len();
        let parts = fixture.broken_apart(0.0, &name, &mut self.groups);
        self.parts.extend(parts);
        start..self.parts.len()
    }

    /// Whether the next lamp is dead, and whether it is failing, as the style has some.
    fn next_lamp(&mut self, style: Style) -> (bool, bool) {
        let n = self.lamps;
        self.lamps += 1;
        let dead = style.dead > 0 && n % style.dead == style.dead - 1;
        let flicker = !dead && style.flicker > 0 && n % style.flicker == style.flicker / 2;
        (dead, flicker)
    }

    /// A bulkhead lamp (see `models/metro.py`) on a wall (`side` -1 left, 1 right) of
    /// `stretch`, `s` meters along, facing the middle of the tunnel.
    fn wall_lamp(&mut self, stretch: &Stretch, s: f32, side: f32, style: Style) {
        let (dead, flicker) = self.next_lamp(style);
        let kind = if dead {
            FixtureKind::TunnelLampDead
        } else {
            FixtureKind::TunnelLamp
        };
        let at = stretch.beside(s, side * HALF_WIDTH, SPRING - 0.6);
        // The lamp faces its -z: towards the middle of the tunnel.
        let inward = tunnel::right_of(stretch.yaw_at(s)) * -side;
        let yaw = (-inward.x).atan2(-inward.z);
        for i in self.fixture(kind, at, yaw) {
            if let PartShape::Lamp {
                flicker: failing, ..
            } = &mut self.parts[i].shape
            {
                *failing = flicker;
            }
        }
    }

    /// A fluorescent tube: its housing at `housing` (along `yaw`), its glass at `glass`, the
    /// light it gives from `light`; dead or failing as the style has some.
    fn lamp(
        &mut self,
        housing: Vec3,
        glass: Vec3,
        light: Vec3,
        yaw: f32,
        style: Style,
        kind: LampKind,
    ) {
        let (dead, flicker) = self.next_lamp(style);
        let tube = kind == LampKind::Tube;
        let (size, glass_size, glow, intensity, range) = if tube {
            (
                Vec3::new(1.3, 0.12, 0.25),
                Vec3::new(1.2, 0.03, 0.17),
                Material::Tube,
                200_000.0,
                10.0,
            )
        } else {
            (
                Vec3::new(0.36, 0.22, 0.2),
                Vec3::new(0.28, 0.16, 0.03),
                Material::Bulb,
                120_000.0,
                8.0,
            )
        };
        self.block(housing, yaw, size, Material::MetalDark, false);
        let glow = if dead { Material::Glass } else { glow };
        self.block(glass, yaw, glass_size, glow, false);
        if !dead {
            self.part(
                light,
                0.0,
                PartShape::Lamp {
                    kind,
                    intensity,
                    range,
                    flicker,
                },
            );
        }
    }

    fn sound(&mut self, at: Vec3, sound: AmbientSound) {
        self.part(at, 0.0, PartShape::Sound(sound));
    }

    /// Water standing on the floor along a straight `length`, `count` puddles off the track.
    fn puddles(&mut self, length: f32, count: usize) {
        for i in 0..count {
            let x = length * (i as f32 + 0.5) / count as f32;
            let z = if i % 2 == 0 { 2.4 } else { -2.6 };
            let size = Vec3::new(1.6 + 0.3 * i as f32, 0.01, 0.9);
            let at = Vec3::new(x, 0.012, z);
            self.block(at, 0.3 * i as f32, size, Material::Water, false);
        }
    }

    /// Fallen concrete along the right wall of `stretch`: low, solid, out of a train's way.
    fn debris(&mut self, stretch: &Stretch, seed: usize) {
        let s = stretch.length * (0.3 + 0.1 * seed as f32);
        for (k, (along, side, size)) in [
            (0.0, 3.1, Vec3::new(1.2, 0.5, 0.7)),
            (0.9, 3.15, Vec3::new(0.8, 0.3, 0.6)),
            (-0.8, 3.2, Vec3::new(0.6, 0.25, 0.5)),
        ]
        .into_iter()
        .enumerate()
        {
            let at = stretch.beside(s + along, side, size.y / 2.0);
            let yaw = stretch.yaw_at(s) + 0.4 * k as f32;
            self.block(at, yaw, size, Material::ConcreteDark, true);
        }
    }

    /// A relay cabinet against the right wall, `x` meters along a straight module.
    fn relay_cabinet(&mut self, x: f32) {
        let at = Vec3::new(x, 0.9, HALF_WIDTH - 0.3);
        self.block(
            at,
            0.0,
            Vec3::new(1.2, 1.8, 0.6),
            Material::MetalGreen,
            true,
        );
        let plate = Vec3::new(x, 1.5, HALF_WIDTH - 0.61);
        self.block(
            plate,
            0.0,
            Vec3::new(0.3, 0.2, 0.02),
            Material::PaintWhite,
            false,
        );
    }

    /// A track signal by the left wall, `x` meters along a straight module, its red lens towards
    /// the trains coming.
    fn signal(&mut self, x: f32) {
        let at = Vec3::new(x, 0.0, -HALF_WIDTH + 0.7);
        self.fixture(FixtureKind::TrackSignal, at, 0.0);
    }

    /// Track drawn along `+x` from `from` to `to` (meters along a straight module), as a rail
    /// draws it but out of boxes: what a train's front reaches past the end of its rail.
    fn track_beyond(&mut self, from: f32, to: f32) {
        let sleepers = ((to - from) / 0.8).floor() as usize;
        for i in 0..sleepers {
            let at = Vec3::new(from + 0.4 + 0.8 * i as f32, 0.04, 0.0);
            let size = Vec3::new(0.24, 0.08, 2.4);
            self.block(at, 0.0, size, Material::WoodDark, false);
        }
        for z in [-tunnel::GAUGE / 2.0, tunnel::GAUGE / 2.0] {
            let at = Vec3::new((from + to) / 2.0, 0.14, z);
            let size = Vec3::new(to - from, 0.12, 0.08);
            self.block(at, 0.0, size, Material::Iron, false);
        }
    }

    /// Steps up along `yaw` from `start` (the foot of the first, the middle of its width), and the
    /// slope bodies walk them by, as the fixtures' kit builds them (`arch.py`).
    fn stairs(&mut self, start: Vec3, yaw: f32, width: f32, steps: usize, rise: f32) {
        let run = 0.3;
        let along = tunnel::heading(yaw);
        for i in 0..steps {
            let top = (i + 1) as f32 * rise;
            let x = (i as f32 + 0.5) * run;
            let at = start + along * x + Vec3::Y * (top - rise * 0.75);
            let faces = Faces {
                bottom: Face::Hidden,
                ..Faces::default()
            };
            let size = Vec3::new(run, rise * 1.5, width);
            self.boxed(at, yaw, size, Material::Concrete, faces, false);
        }
        let length = steps as f32 * run;
        let thickness = 0.3;
        let lip = (rise / 2.0).max(rise / run * 0.42 - 0.2);
        let middle = start
            + along * (length / 2.0)
            + Vec3::Y * (steps as f32 * rise / 2.0 + lip - thickness / 2.0);
        self.part(
            middle,
            yaw,
            PartShape::Slope {
                size: Vec3::new(length, thickness, width),
                rise: steps as f32 * rise,
            },
        );
    }

    /// The module as a map: big enough to hold it, a place to appear beside its track.
    fn into_map(self) -> Map {
        let reach = self
            .parts
            .iter()
            .map(|part| {
                let (center, half, _) = part.bounds();
                Vec2::new(center.x.abs(), center.z.abs()) + Vec2::splat(half.length())
            })
            .fold(Vec2::splat(10.0), Vec2::max);
        let mut map = Map::empty(reach + Vec2::splat(5.0));
        map.spawns = vec![Pose::at(Vec3::new(2.0, 0.0, -2.0)).facing(-FRAC_PI_2)];
        map.elements = self.parts.into_iter().map(Element::Part).collect();
        map.groups = self.groups;
        map
    }
}

/// The yaw of a direction on the ground plane.
fn yaw_of(direction: Vec3) -> f32 {
    (-direction.z).atan2(direction.x)
}

fn from_origin(length: f32, bend: f32) -> Stretch {
    Stretch {
        start: Vec3::ZERO,
        yaw: 0.0,
        length,
        bend,
    }
}

/// A straight stretch of `length` from `start`, along `+x`.
fn straight_from(start: Vec3, length: f32) -> Stretch {
    Stretch {
        start,
        ..from_origin(length, 0.0)
    }
}

/// Fallen concrete, water dripping: a worn bend.
fn worn(mut kit: Kit) -> Kit {
    let rail = kit
        .parts
        .iter()
        .find_map(Part::rail)
        .expect("a bend has a rail");
    kit.debris(&rail, 2);
    kit.sound(rail.beside(rail.length / 2.0, 0.0, 2.0), AmbientSound::Drip);
    kit
}

/// A straight module, `length` meters long.
fn straight(length: f32, style: Style) -> Kit {
    let mut kit = Kit::new(Course::Straight);
    let stretch = from_origin(length, 0.0);
    kit.tube(stretch, style);
    kit.exit(&stretch);
    kit
}

/// A bend of `radius` turning by `turn` (to the left when positive).
fn bend(radius: f32, turn: f32, style: Style) -> Kit {
    let course = match (radius == BEND_RADIUS, turn > 0.0) {
        (false, true) => Course::GentleLeft,
        (false, false) => Course::GentleRight,
        (true, true) => Course::BendLeft,
        (true, false) => Course::BendRight,
    };
    let mut kit = Kit::new(course);
    let stretch = from_origin(radius * turn.abs(), turn);
    kit.tube(stretch, style);
    kit.exit(&stretch);
    kit
}

/// A junction: the main line straight on, a branch leaving it on `side` (-1 left, 1 right, along
/// `z`) by two opposite turnouts, then beside it, [`BRANCH_OFFSET`] meters aside. They part in a
/// chamber wide enough for both, between short shells at the portals.
fn junction(side: f32, style: Style) -> Kit {
    let course = if side < 0.0 {
        Course::JunctionLeft
    } else {
        Course::JunctionRight
    };
    let mut kit = Kit::new(course);
    let offset = BRANCH_OFFSET * side;
    // The turnouts: each turns by `turn`, together they move the branch `offset` aside.
    let turn = (1.0 - BRANCH_OFFSET / (2.0 * GENTLE_RADIUS)).acos();
    let switch = STUB + 2.0;
    let apart = switch + 2.0 * GENTLE_RADIUS * turn.sin();
    let length = (apart + STUB + 6.0).ceil();
    let chamber = (STUB, length - STUB);
    // The main line first: a network follows it straight on.
    kit.rail(from_origin(switch, 0.0));
    kit.rail(straight_from(Vec3::X * switch, length - switch));
    // Turning towards `-z` is turning left: a positive bend.
    let first = Stretch {
        start: Vec3::X * switch,
        yaw: 0.0,
        length: GENTLE_RADIUS * turn,
        bend: -side * turn,
    };
    let (bent, yaw) = first.end();
    let second = Stretch {
        start: bent,
        yaw,
        length: GENTLE_RADIUS * turn,
        bend: side * turn,
    };
    let (beside, _) = second.end();
    let branch = straight_from(beside, length - beside.x);
    for rail in [first, second, branch] {
        kit.rail(rail);
    }
    // The shells at the portals, and the chamber between them.
    kit.shell(from_origin(STUB, 0.0), style);
    let main_out = straight_from(Vec3::X * chamber.1, STUB);
    let branch_out = straight_from(Vec3::new(chamber.1, 0.0, offset), STUB);
    kit.shell(main_out, style);
    kit.shell(branch_out, style);
    kit.exit(&main_out);
    kit.exit(&branch_out);
    let long = chamber.1 - chamber.0;
    let middle_x = (chamber.0 + chamber.1) / 2.0;
    let lining = style.lining;
    // Floor and ceiling, from the main line's outer wall to the branch's.
    let near = -side * (HALF_WIDTH + LINING);
    let far = offset + side * (HALF_WIDTH + LINING);
    let (z_mid, wide) = ((near + far) / 2.0, (far - near).abs());
    let slab = Vec3::new(long, LINING, wide);
    let floor = Vec3::new(middle_x, -LINING / 2.0, z_mid);
    kit.block(floor, 0.0, slab, tunnel::FLOOR, true);
    let ceiling = Vec3::new(middle_x, HEIGHT + LINING / 2.0, z_mid);
    kit.block(ceiling, 0.0, slab, lining, true);
    // The side walls, their insides where each line's shell has its wall.
    let wall = Vec3::new(long, HEIGHT, LINING);
    for z in [
        -side * (HALF_WIDTH + LINING / 2.0),
        offset + side * (HALF_WIDTH + LINING / 2.0),
    ] {
        kit.block(
            Vec3::new(middle_x, HEIGHT / 2.0, z),
            0.0,
            wall,
            lining,
            true,
        );
    }
    // The headwalls: beside the entry's shell, and between the two exits' shells.
    let headwall = |from: f32, to: f32, x: f32| {
        (
            Vec3::new(x, HEIGHT / 2.0, (from + to) / 2.0),
            Vec3::new(LINING, HEIGHT, (to - from).abs()),
        )
    };
    let (at, size) = headwall(
        side * (HALF_WIDTH + LINING),
        offset + side * HALF_WIDTH,
        chamber.0 + LINING / 2.0,
    );
    kit.block(at, 0.0, size, lining, true);
    let (at, size) = headwall(
        side * (HALF_WIDTH + LINING),
        offset - side * (HALF_WIDTH + LINING),
        chamber.1 - LINING / 2.0,
    );
    kit.block(at, 0.0, size, lining, true);
    // Columns between the lines, where they are far enough apart for a train on each.
    let branch_rails = [first, second, branch];
    let aside_at = |x: f32| {
        branch_rails
            .iter()
            .flat_map(|rail| (0..=40).map(move |i| rail.point(rail.length * i as f32 / 40.0)))
            .min_by(|a, b| (a.x - x).abs().total_cmp(&(b.x - x).abs()))
            .map_or(0.0, |p| p.z.abs())
    };
    let column = Vec3::new(0.6, HEIGHT, 0.6);
    let mut x = chamber.0 + 3.0;
    while x < chamber.1 - 2.0 {
        if aside_at(x - 1.5).min(aside_at(x + 1.5)) >= BRANCH_OFFSET - 1.0 {
            let at = Vec3::new(x, HEIGHT / 2.0, offset / 2.0);
            kit.block(at, 0.0, column, lining, true);
        }
        x += 6.0;
    }
    // Lamps on both side walls of the chamber, as if each line ran on through it.
    let main_wall = straight_from(Vec3::X * chamber.0, long);
    let branch_wall = straight_from(Vec3::new(chamber.0, 0.0, offset), long);
    for (line, wall_side) in [(main_wall, -side), (branch_wall, side)] {
        for i in 0..5 {
            let s = (i as f32 + 0.5) * long / 5.0;
            kit.wall_lamp(&line, s, wall_side, style);
        }
    }
    if style.dead > 0 {
        kit.puddles(length, 4);
        kit.sound(Vec3::new(middle_x, 2.0, offset / 2.0), AmbientSound::Drip);
    }
    kit
}

/// How a dead end is closed.
#[derive(Clone, Copy, PartialEq)]
enum End {
    /// A buffer stop before a plain headwall.
    Buffer,
    /// The tunnel caved in.
    Rubble,
    /// Bricked up, long ago.
    Bricked,
}

/// A dead end, 20 m: its track ends where a train's front stops, before what closes it.
fn dead_end(end: End) -> Kit {
    let style = match end {
        End::Buffer => Style::PLAIN,
        End::Rubble => Style::WORN,
        End::Bricked => Style::BRICK,
    };
    let length = 20.0;
    let mut kit = Kit::new(Course::DeadEnd);
    kit.shell(from_origin(length, 0.0), style);
    // A train stopped at the end of the track has its front its overhang further on.
    let overhang = (car::LENGTH - car::BOGIES) / 2.0;
    let stop = match end {
        End::Buffer => 17.0,
        End::Rubble => 13.0,
        End::Bricked => 16.0,
    };
    let rail_end = stop - overhang - 0.3;
    kit.rail(from_origin(rail_end, 0.0));
    // The track goes on to the stop, drawn only: no train runs further than the rail.
    kit.track_beyond(rail_end, stop);
    // The headwall closing the shell, inside its end.
    let closing = match end {
        End::Bricked => Material::BrickWhite,
        _ => style.lining,
    };
    let wall = Vec3::new(HALF_WIDTH * 2.0, HEIGHT, LINING * 2.0);
    let wall_at = Vec3::new(length - LINING, HEIGHT / 2.0, 0.0);
    kit.block(wall_at, FRAC_PI_2, wall, closing, true);
    match end {
        End::Buffer => {
            // Its pad's face at the stop.
            let at = Vec3::new(stop + 0.23, 0.0, 0.0);
            kit.fixture(FixtureKind::BufferStop, at, 0.0);
        }
        End::Rubble => {
            // Slabs and rock heaped to the ceiling, too high to step onto.
            let heap = [
                (stop + 0.4, 0.0, Vec3::new(1.2, 0.3, 6.6), 0.0),
                (stop + 1.3, 0.5, Vec3::new(1.6, 0.6, 5.8), 0.15),
                (stop + 2.6, 1.6, Vec3::new(2.4, 1.8, 6.8), -0.1),
                (stop + 4.2, 3.2, Vec3::new(2.4, 2.0, 6.8), 0.08),
                (stop + 5.6, 2.0, Vec3::new(1.6, 4.0, 6.8), 0.0),
            ];
            // Collided as plain boxes, drawn as broken slabs tipped every way inside them.
            let pieces = [Material::ConcreteDark, Material::Concrete, Material::Rock];
            for (k, (x, bottom, size, yaw)) in heap.into_iter().enumerate() {
                let at = Vec3::new(x, bottom + size.y / 2.0, 0.0);
                kit.part(at, yaw, PartShape::Collider { size, clip: false });
                for (j, side) in [-1.0_f32, 1.0].into_iter().enumerate() {
                    let slab = Vec3::new(size.x * 0.9, size.y * 0.8, size.z * 0.48);
                    let tilt = Vec2::new(0.12 * side, if (k + j) % 2 == 0 { 0.1 } else { -0.08 });
                    let at = at + Vec3::new(0.0, 0.0, side * size.z * 0.24);
                    let material = pieces[(k + j) % pieces.len()];
                    kit.part(
                        at,
                        yaw,
                        PartShape::Box {
                            size: slab,
                            material,
                            faces: Faces::default(),
                            tilt,
                            solid: false,
                        },
                    );
                }
            }
            let slab = Vec3::new(0.9, 0.4, 0.7);
            kit.block(
                Vec3::new(stop - 0.6, 0.2, -2.7),
                0.6,
                slab,
                Material::ConcreteDark,
                true,
            );
            kit.sound(Vec3::new(stop, 1.5, 0.0), AmbientSound::Drip);
        }
        End::Bricked => {
            // The track went on under the wall: a bricked-up line.
            let sleepers = Vec3::new(2.0, 0.2, 2.6);
            kit.block(
                Vec3::new(stop + 1.0, 0.1, 0.0),
                0.0,
                sleepers,
                Material::WoodDark,
                false,
            );
            let block = Vec3::new(0.3, 0.8, 2.6);
            kit.block(
                Vec3::new(stop + 0.3, 0.4, 0.0),
                0.0,
                block,
                Material::Rust,
                true,
            );
            kit.sound(Vec3::new(stop, 2.0, 0.0), AmbientSound::Draught);
        }
    }
    kit
}

/// A station with no way up: a hall between short shells, its platform on the right of the
/// track, stairs down to the track at both ends.
fn station(style: Style) -> Kit {
    let mut kit = Kit::new(Course::Station);
    let length = 2.0 * STATION_MIDDLE;
    kit.rail(from_origin(length, 0.0));
    let ends = (6.0, length - 6.0);
    kit.shell(from_origin(ends.0, 0.0), style);
    let out = straight_from(Vec3::X * ends.1, length - ends.1);
    kit.shell(out, style);
    kit.exit(&out);
    let hall = ends.1 - ends.0;
    let mid = (ends.0 + ends.1) / 2.0;
    let high = 6.5;
    let back = 8.0;
    let (left, right) = (-HALF_WIDTH - LINING, back + LINING);
    let walls = match style.dead {
        0 => Material::TileWhite,
        _ => Material::ConcreteDark,
    };
    let slab = Vec3::new(hall, LINING, right - left);
    let z_mid = (left + right) / 2.0;
    kit.block(
        Vec3::new(mid, -LINING / 2.0, z_mid),
        0.0,
        slab,
        tunnel::FLOOR,
        true,
    );
    kit.block(
        Vec3::new(mid, high + LINING / 2.0, z_mid),
        0.0,
        slab,
        style.lining,
        true,
    );
    let wall = Vec3::new(hall, high, LINING);
    for z in [-HALF_WIDTH - LINING / 2.0, back + LINING / 2.0] {
        kit.block(Vec3::new(mid, high / 2.0, z), 0.0, wall, walls, true);
    }
    // The headwalls around the shells: beside them, and over them.
    for x in [ends.0 + LINING / 2.0, ends.1 - LINING / 2.0] {
        let beside = (HALF_WIDTH + LINING, back);
        let at = Vec3::new(x, high / 2.0, (beside.0 + beside.1) / 2.0);
        let size = Vec3::new(LINING, high, beside.1 - beside.0);
        kit.block(at, 0.0, size, walls, true);
        let over = (HEIGHT + LINING, high);
        let across = (-HALF_WIDTH, HALF_WIDTH + LINING);
        let at = Vec3::new(x, (over.0 + over.1) / 2.0, (across.0 + across.1) / 2.0);
        let size = Vec3::new(LINING, over.1 - over.0, across.1 - across.0);
        kit.block(at, 0.0, size, walls, true);
    }
    // The platform, level with a car's floor, its edge a car's width and a gap from the track.
    let platform = (ends.0 + 4.0, ends.1 - 4.0);
    let deep = back - PLATFORM_EDGE;
    let along = platform.1 - platform.0;
    let top = Faces {
        top: Face::Painted(Material::Stone),
        ..Faces::default()
    };
    let at = Vec3::new(mid, PLATFORM_HEIGHT / 2.0, PLATFORM_EDGE + deep / 2.0);
    let size = Vec3::new(along, PLATFORM_HEIGHT, deep);
    kit.boxed(at, 0.0, size, Material::Concrete, top, true);
    let line = Vec3::new(mid, PLATFORM_HEIGHT + 0.005, PLATFORM_EDGE + 0.2);
    kit.block(
        line,
        0.0,
        Vec3::new(along, 0.01, 0.3),
        Material::PaintWhite,
        false,
    );
    // Stairs down to the track at both ends, against the back wall.
    let steps = 8;
    let rise = PLATFORM_HEIGHT / steps as f32;
    let run = 0.3 * steps as f32;
    let stair_z = back - 0.8;
    kit.stairs(
        Vec3::new(platform.0 - run, 0.0, stair_z),
        0.0,
        1.2,
        steps,
        rise,
    );
    kit.stairs(
        Vec3::new(platform.1 + run, 0.0, stair_z),
        PI,
        1.2,
        steps,
        rise,
    );
    // Tubes along the ceiling over the platform, bulkheads on the far wall.
    for i in 0..8 {
        let x = platform.0 + (i as f32 + 0.5) * along / 8.0;
        let z = PLATFORM_EDGE + deep / 2.0;
        let (housing, glass) = (Vec3::new(x, high - 0.06, z), Vec3::new(x, high - 0.13, z));
        let light = Vec3::new(x, high - 0.8, z);
        kit.lamp(housing, glass, light, 0.0, style, LampKind::Tube);
    }
    for i in 0..4 {
        let x = ends.0 + (i as f32 + 0.5) * hall / 4.0;
        kit.wall_lamp(&straight_from(Vec3::X * (x - 1.0), 2.0), 1.0, -1.0, style);
    }
    // Benches against the back wall.
    for i in 0..4 {
        let x = platform.0 + 8.0 + i as f32 * 14.0;
        let seat = Vec3::new(x, PLATFORM_HEIGHT + 0.45, back - 0.35);
        kit.block(seat, 0.0, Vec3::new(2.0, 0.08, 0.45), Material::Wood, true);
        for dx in [-0.8, 0.8] {
            let foot = Vec3::new(x + dx, PLATFORM_HEIGHT + 0.2, back - 0.35);
            kit.block(
                foot,
                0.0,
                Vec3::new(0.12, 0.4, 0.4),
                Material::Concrete,
                true,
            );
        }
    }
    // The station's name board, its letters long gone.
    let board = Vec3::new(mid, 3.6, back - 0.03);
    kit.block(
        board,
        0.0,
        Vec3::new(6.0, 0.8, 0.05),
        Material::PaintBlue,
        false,
    );
    if style.dead > 0 {
        // Abandoned: rubble on the platform, water on the track bed.
        for (k, x) in [20.0_f32, 41.0, 58.0].into_iter().enumerate() {
            let size = Vec3::new(1.4 - 0.3 * k as f32, 0.45, 0.9);
            let at = Vec3::new(
                x,
                PLATFORM_HEIGHT + size.y / 2.0,
                back - 1.2 - 0.4 * k as f32,
            );
            kit.block(at, 0.3 * k as f32, size, Material::ConcreteDark, true);
        }
        kit.puddles(length, 5);
        kit.sound(Vec3::new(mid, 2.0, 0.0), AmbientSound::Drip);
    } else {
        kit.sound(Vec3::new(mid, 3.0, 0.0), AmbientSound::Draught);
    }
    kit
}

/// The modules of the map's line, each joined to the last one's way on, in an order that never
/// brings the line back onto itself; dead ends close the junctions' branches, and the line.
const CHAIN: &[ModuleKind] = {
    use ModuleKind::*;
    &[
        StraightShort,
        StraightLong,
        GentleLeft,
        GentleRight,
        StationSide,
        StraightWorn,
        Gate,
        BendLeft,
        BendRight,
        JunctionLeft,
        StraightBrick,
        JunctionRight,
        GentleLeftWorn,
        GentleRightWorn,
        BendLeftBrick,
        BendRightBrick,
        JunctionLeftWorn,
        StationAbandoned,
        StationExit,
        StationExitEnd,
        JunctionRightWorn,
        DeadEndBricked,
    ]
};

/// How far along a station its platform's middle is (see [`station`]).
const STATION_MIDDLE: f32 = 40.0;

/// The dead ends closing the junctions' branches, in turn.
const BRANCH_ENDS: &[ModuleKind] = &[
    ModuleKind::DeadEndBuffer,
    ModuleKind::DeadEndRubble,
    ModuleKind::DeadEndBuffer,
    ModuleKind::DeadEndRubble,
];

/// Every module at least once, on flat ground: the walk-through of the tests, and a map to look
/// at them.
fn chain() -> Map {
    let mut elements = Vec::new();
    let mut next = Portal {
        at: Vec3::ZERO,
        yaw: 0.0,
    };
    let mut branch_ends = BRANCH_ENDS.iter().copied();
    let mut trains = Vec::new();
    for &kind in CHAIN {
        let module = Module::joined_to(kind, next);
        let portals = module.portals();
        elements.push(Element::Module(module));
        // A train of two cars standing at the side platform, to walk in.
        if kind == ModuleKind::StationSide {
            let middle = module.pivot() + tunnel::heading(module.yaw) * STATION_MIDDLE;
            trains.push(Element::Train(ParkedTrain {
                at: Vec2::new(middle.x, middle.z),
                height: middle.y,
                cars: 2,
                kind: sukid_shared::train::CarKind::Metro,
                dead: false,
            }));
        }
        if let Some(branch) = portals.get(2) {
            let end = branch_ends.next().unwrap_or(ModuleKind::DeadEndBuffer);
            elements.push(Element::Module(Module::joined_to(end, *branch)));
        }
        if let Some(exit) = portals.get(1) {
            next = *exit;
        }
    }
    elements.extend(trains);
    let mut map = Map::empty(Vec2::splat(50.0));
    map.seed = 1935;
    map.elements = elements;
    let reach = sukid_shared::city::frame(&map)
        .portals
        .iter()
        .map(|portal| Vec2::new(portal.at.x.abs(), portal.at.z.abs()))
        .fold(Vec2::splat(40.0), Vec2::max);
    map.half_extent = reach + Vec2::splat(60.0);
    map.spawns = vec![Pose::at(Vec3::new(2.0, 0.0, -2.0)).facing(-FRAC_PI_2)];
    map.sky.frozen = true;
    map
}
