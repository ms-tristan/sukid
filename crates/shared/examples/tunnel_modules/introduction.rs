//! The introduction (see `sukid_shared::introduction`), from its end to the station: a shelter,
//! the well over it, a machine room, a stair, the depot where a car hangs over its track, the
//! tunnel, a platform where an engine waits.
//!
//! Its story is in what is there: whoever lived in the shelter made robots to drive the last train out,
//! drew it for a child, then in the depot, and died before it left. The first robot buried them where
//! the light falls, went ahead, and stopped a few metres short.

use super::*;
use bevy::math::Quat;
use sukid_shared::doors::DoorStyle;
use sukid_shared::introduction::{
    BEAMS, CRADLES, DOORS, GALLERY as G, LEVERS, MACHINES as M, PLATFORM as P, SHELTER as S,
};
use sukid_shared::train::STAND;

/// How thick walls and floors are.
const THICK: f32 = 0.5;
/// The depot: from the tunnel's mouth to its end wall, its sides, its ceiling.
const DEPOT: [Vec3; 2] = [Vec3::new(64.0, 0.0, -8.6), Vec3::new(98.0, 6.9, 8.0)];
/// The well, and the machine room over it: one shaft, cut by a floor.
const WELL: [Vec3; 2] = [Vec3::new(102.0, S, -5.0), Vec3::new(111.0, -1.2, 5.0)];
/// The hole in that floor.
const HOLE: [f32; 4] = [107.5, 111.0, 1.5, 5.0];
/// The room where players wake.
const HOME: [Vec3; 2] = [Vec3::new(121.0, S, -5.0), Vec3::new(133.0, S + 3.4, 5.0)];
/// The recess of the engine's platform.
const RECESS: [Vec3; 2] = [
    Vec3::new(30.0, 0.0, -8.2),
    Vec3::new(46.0, HEIGHT, HALF_WIDTH),
];

/// What whoever lived there painted on the depot's wall: a train, someone and a robot hand in hand,
/// the sun. Read from the left, a letter a tile (see [`tile`]).
const MURAL: [&str; 20] = [
    "...................................................Y..........",
    "..........................................Y........Y........Y.",
    "...........................................Y...............Y..",
    "............................................Y..YYYYYYY..Y.....",
    "..............................................YYYYYYYYY.......",
    ".............................................YYYYOOOYYYY......",
    ".........................................YY..YYYOOOOOYYY..YY..",
    ".............................................YYOOOOOOOYY......",
    "..................HHHH.........gggg..........YYOOOOOOOYY......",
    "BBBBBBBBBBBBBB...HHSSSS........gKgK..........YYOOOOOOOYY......",
    "BWWBWWBWWBWWBBB...SSSS.........gggg........T.YYOOOOOOOYY.T....",
    "BWWBWWBWWBWWBWB....SS...........gg........TTT.YYOOOOOYY.TTT...",
    "BWWBWWBWWBWWBWB..RRRRRR.......gggggg......TTT..YYYYYYY..TTT...",
    "BBBBBBBBBBBBBBB.RRRRRRRR.....gggYYggg....TTTTT..YYYYY..TTTTT..",
    "RRRRRRRRRRRRRRR.R.RRRR.RR...gg.ggggg.g...TTTTT.........TTTTT..",
    "BBBBBBBBBBBBBBB.S.RRRR..SSggg..ggggg.g..TTTTTTT.......TTTTTTT.",
    ".KK...KK...KK.....BBBB.........gg.gg......W.............W.....",
    "KKKKKKKKKKKKKKKK..B..B.........gg.gg......W.............W.....",
    "GGGGGGGGGGGGGGGGGGKGGKGGGGGGGGGKKGKKGGGGGGWGGGGGGGGGGGGGWGGGGG",
    "GGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGG",
];
/// The same, drawn for a child.
const DRAWING: [&str; 10] = [
    "..............Y..Y..",
    "...............YY.Y.",
    "..SS....gg....YYYY..",
    "..SS....gg...YYYYYY.",
    ".RRRR..gggg...YYYY..",
    "R.RR.RRgggg....YY.Y.",
    "..BB....gg....Y.....",
    "..BB....gg..........",
    "GGGGGGGGGGGGGGGGGGGG",
    "GGGGGGGGGGGGGGGGGGGG",
];

fn tile(letter: char) -> Option<Material> {
    Some(match letter {
        'Y' => Material::MetalYellow,
        'O' => Material::PaintCream,
        'B' => Material::PaintBlue,
        'R' => Material::MetalRed,
        'W' => Material::PaintWhite,
        'S' => Material::Wood,
        'H' => Material::WoodDark,
        'g' => Material::MetalGrey,
        'K' => Material::MetalDark,
        'T' => Material::MetalGreen,
        'G' => Material::PaintGreen,
        _ => return None,
    })
}

pub(super) fn lay_out() -> Kit {
    let mut kit = Kit::new(Course::Introduction);
    line(&mut kit);
    recess(&mut kit);
    depot(&mut kit);
    hoist(&mut kit);
    gallery(&mut kit);
    stairwell(&mut kit);
    machines(&mut kit);
    well(&mut kit);
    passage(&mut kit);
    home(&mut kit);
    for (at, yaw) in LEVERS {
        kit.part(
            at + Vec3::Y * STAND.y / 2.0,
            yaw,
            PartShape::Collider {
                size: STAND,
                clip: false,
            },
        );
    }
    kit
}

impl Kit {
    /// A solid box from its least corner to its greatest.
    fn mass(&mut self, min: Vec3, max: Vec3, material: Material) {
        self.block((min + max) / 2.0, 0.0, max - min, material, true);
    }

    /// The same, only seen.
    fn shown(&mut self, min: Vec3, max: Vec3, material: Material) {
        self.block((min + max) / 2.0, 0.0, max - min, material, false);
    }

    /// A box seen tipped by `tilt`, stopping nothing.
    fn tipped(&mut self, at: Vec3, yaw: f32, tilt: Vec2, size: Vec3, material: Material) {
        self.part(
            at,
            yaw,
            PartShape::Box {
                size,
                material,
                faces: Faces::default(),
                tilt,
                solid: false,
            },
        );
    }

    /// A wall or a floor from `min` to `max`, thin along `axis` (0 to 2), without its `holes`: from
    /// and to along `x` and `z` for a floor, along the wall and up for a wall.
    fn pierced(
        &mut self,
        min: Vec3,
        max: Vec3,
        axis: usize,
        material: Material,
        holes: &[[f32; 4]],
    ) {
        self.cut(min, max, axis, (material, true), holes);
    }

    /// The same, solid or only seen.
    fn cut(
        &mut self,
        min: Vec3,
        max: Vec3,
        axis: usize,
        (material, solid): (Material, bool),
        holes: &[[f32; 4]],
    ) {
        let (u, v) = match axis {
            0 => (2, 1),
            1 => (0, 2),
            _ => (0, 1),
        };
        let cuts = |side: usize, axis: usize| -> Vec<f32> {
            let mut cuts = vec![min[axis], max[axis]];
            cuts.extend(holes.iter().flat_map(|hole| [hole[side], hole[side + 1]]));
            cuts.retain(|cut| (min[axis]..=max[axis]).contains(cut));
            cuts.sort_by(f32::total_cmp);
            cuts.dedup();
            cuts
        };
        let (along, up) = (cuts(0, u), cuts(2, v));
        for strip in along.windows(2) {
            let middle = (strip[0] + strip[1]) / 2.0;
            let mut from: Option<f32> = None;
            for cell in up.windows(2).chain([&[f32::NAN, f32::NAN][..]]) {
                let at = (cell[0] + cell[1]) / 2.0;
                let open = at.is_nan()
                    || holes
                        .iter()
                        .any(|h| (h[0]..h[1]).contains(&middle) && (h[2]..h[3]).contains(&at));
                match (from, open) {
                    (None, false) => from = Some(cell[0]),
                    (Some(start), true) => {
                        let end = if at.is_nan() { max[v] } else { cell[0] };
                        let (mut a, mut b) = (min, max);
                        (a[u], b[u], a[v], b[v]) = (strip[0], strip[1], start, end);
                        self.block((a + b) / 2.0, 0.0, b - a, material, solid);
                        from = None;
                    }
                    _ => {}
                }
            }
        }
    }

    /// The four walls around a room, out of it, each with its holes (see [`Self::pierced`]): west,
    /// east (`x`), then north and south (`z`), none where there is no material.
    fn walls(&mut self, [min, max]: [Vec3; 2], sides: [(Option<Material>, &[[f32; 4]]); 4]) {
        let (t, out) = (THICK, Vec3::new(0.0, 0.0, THICK));
        let boxes = [
            (
                Vec3::new(min.x - t, min.y, min.z) - out,
                Vec3::new(min.x, max.y, max.z) + out,
                0,
            ),
            (
                Vec3::new(max.x, min.y, min.z) - out,
                Vec3::new(max.x + t, max.y, max.z) + out,
                0,
            ),
            (
                Vec3::new(min.x, min.y, min.z - t),
                Vec3::new(max.x, max.y, min.z),
                2,
            ),
            (
                Vec3::new(min.x, min.y, max.z),
                Vec3::new(max.x, max.y, max.z + t),
                2,
            ),
        ];
        for ((a, b, axis), (material, holes)) in boxes.into_iter().zip(sides) {
            if let Some(material) = material {
                self.pierced(a, b, axis, material, holes);
            }
        }
    }

    /// The floor and the ceiling of a room, out of it.
    fn slabs(&mut self, [min, max]: [Vec3; 2], floor: Material, ceiling: Material) {
        let out = Vec3::new(THICK, 0.0, THICK);
        self.mass(min - out - Vec3::Y * 0.4, max.with_y(min.y) + out, floor);
        self.mass(min.with_y(max.y) - out, max + out + Vec3::Y * 0.4, ceiling);
    }

    /// A picture in tiles of `size` on a wall facing `+z`, from its top left corner.
    fn picture(&mut self, corner: Vec3, size: f32, rows: &[&str]) {
        for (row, tiles) in rows.iter().enumerate() {
            let tiles: Vec<char> = tiles.chars().collect();
            let mut from = 0;
            while from < tiles.len() {
                let run = tiles[from..]
                    .iter()
                    .take_while(|&&t| t == tiles[from])
                    .count();
                if let Some(material) = tile(tiles[from]) {
                    let min = corner + Vec3::new(from as f32, -(row as f32 + 1.0), 0.0) * size;
                    let max = min + Vec3::new(run as f32 * size, size, 0.02);
                    self.shown(min, max, material);
                }
                from += run;
            }
        }
    }

    /// A tube on a ceiling, along `x` or across it, lighting `range` meters around, failing or not.
    fn tube_light(&mut self, at: Vec3, across: bool, range: f32, flicker: bool) {
        let yaw = if across { FRAC_PI_2 } else { 0.0 };
        let (housing, glass) = (Vec3::new(1.3, 0.12, 0.25), Vec3::new(1.2, 0.03, 0.17));
        self.block(
            at - Vec3::Y * 0.06,
            yaw,
            housing,
            Material::MetalDark,
            false,
        );
        self.block(at - Vec3::Y * 0.13, yaw, glass, Material::Tube, false);
        self.part(
            at - Vec3::Y * 0.5,
            0.0,
            PartShape::Lamp {
                kind: LampKind::Tube,
                intensity: 2_600.0 * range * range,
                range,
                flicker,
            },
        );
    }

    /// A bulb hanging from `from` down to `at`, bare, giving `intensity`.
    fn bulb(&mut self, from: Vec3, at: Vec3, intensity: f32, range: f32) {
        self.shown(
            at.with_y(at.y + 0.1) - Vec3::new(0.012, 0.0, 0.012),
            from + Vec3::new(0.012, 0.0, 0.012),
            Material::Rubber,
        );
        self.block(at, 0.0, Vec3::new(0.11, 0.16, 0.11), Material::Bulb, false);
        self.part(
            at - Vec3::Y * 0.2,
            0.0,
            PartShape::Lamp {
                kind: LampKind::Bulb,
                intensity,
                range,
                flicker: false,
            },
        );
    }

    /// A yellow conduit through `points`: it leads from a lever to what it moves.
    fn conduit(&mut self, points: &[Vec3]) {
        for leg in points.windows(2) {
            let (min, max) = (leg[0].min(leg[1]), leg[0].max(leg[1]));
            let half = Vec3::splat(0.045);
            self.shown(min - half, max + half, Material::MetalYellow);
        }
    }

    /// A guard rail along `x` from `from` to `to`.
    fn guard(&mut self, from: Vec3, to: Vec3) {
        let size = Vec3::new(to.x - from.x, 1.05, 0.06);
        self.part(
            (from + to) / 2.0 + Vec3::Y * 0.525,
            0.0,
            PartShape::Collider { size, clip: true },
        );
        for y in [0.55, 1.05] {
            self.shown(
                from + Vec3::new(0.0, y - 0.03, -0.03),
                to + Vec3::new(0.0, y + 0.03, 0.03),
                Material::MetalYellow,
            );
        }
        let posts = (size.x / 1.5).ceil() as usize;
        for i in 0..=posts {
            let at = from + Vec3::X * size.x * i as f32 / posts as f32;
            self.shown(
                at - Vec3::new(0.03, 0.0, 0.03),
                at + Vec3::new(0.03, 1.05, 0.03),
                Material::MetalYellow,
            );
        }
    }
}

/// The tunnel from the station to the depot, and its track to the buffer under the car.
fn line(kit: &mut Kit) {
    kit.shell(from_origin(RECESS[0].x, 0.0), Style::BRICK);
    kit.shell(
        straight_from(Vec3::X * RECESS[1].x, DEPOT[0].x - RECESS[1].x),
        Style::WORN,
    );
    // A train stopped at its end has its front at the buffer.
    let (end, stop) = (90.0, 91.0);
    kit.rail(from_origin(end, 0.0));
    kit.track_beyond(end, stop);
    kit.fixture(FixtureKind::BufferStop, Vec3::X * (stop + 0.23), 0.0);
    kit.signal(22.0);
    kit.debris(&straight_from(Vec3::X * 46.0, 18.0), 1);
    kit.sound(Vec3::new(55.0, 2.0, 0.0), AmbientSound::Drip);
    kit.sound(Vec3::new(15.0, 2.5, 0.0), AmbientSound::Draught);
}

/// The platform where the first robot stopped, the engine beside it, under the only lamp.
fn recess(kit: &mut Kit) {
    let [min, max] = RECESS;
    let shell = [
        -HALF_WIDTH - LINING,
        HALF_WIDTH + LINING,
        0.0,
        HEIGHT + LINING,
    ];
    let brick = Some(Material::Brick);
    kit.walls(
        [min + Vec3::X * THICK, max - Vec3::X * THICK],
        [
            (brick, &[shell]),
            (brick, &[shell]),
            (brick, &[]),
            (brick, &[]),
        ],
    );
    kit.mass(
        min + Vec3::new(0.0, -0.4, -THICK),
        max.with_y(0.0) + Vec3::Z * THICK,
        tunnel::FLOOR,
    );
    kit.mass(
        min.with_y(max.y) - Vec3::Z * THICK,
        max + Vec3::new(0.0, 0.4, THICK),
        Material::Concrete,
    );
    let (near, far) = (min.x + THICK, max.x);
    let top = Faces {
        top: Face::Painted(Material::Stone),
        ..Faces::default()
    };
    let deep = -PLATFORM_EDGE - min.z;
    kit.boxed(
        Vec3::new((near + far) / 2.0, P / 2.0, min.z + deep / 2.0),
        0.0,
        Vec3::new(far - near, P, deep),
        Material::Concrete,
        top,
        true,
    );
    let edge = Vec3::new(near, P, -PLATFORM_EDGE - 0.35);
    kit.shown(
        edge,
        Vec3::new(far, P + 0.01, -PLATFORM_EDGE - 0.05),
        Material::PaintWhite,
    );
    // Up from the track by a long ramp: a player alone can't haul an engine up steps.
    let (length, foot) = (8.0, 0.02);
    let (rise, side, tall) = (P + foot, (-HALF_WIDTH, -PLATFORM_EDGE), P + 0.2);
    let middle = Vec3::new(far + length / 2.0, P - rise / 2.0, (side.0 + side.1) / 2.0);
    let (width, tilt) = (side.1 - side.0, -(rise / length).atan());
    kit.part(
        middle - Vec3::Y * tall / 2.0,
        0.0,
        PartShape::Slope {
            size: Vec3::new(length, tall, width),
            rise: -rise,
        },
    );
    let along = Quat::from_rotation_z(tilt);
    let lies = |kit: &mut Kit, on: Vec3, size: Vec3, material| {
        let at = middle + along * (on + Vec3::Y * size.y / 2.0);
        kit.tipped(at, 0.0, Vec2::new(0.0, tilt), size, material);
    };
    let long = length.hypot(rise);
    lies(
        kit,
        Vec3::Y * -tall,
        Vec3::new(long, tall, width),
        Material::Concrete,
    );
    // Dragged up it, then along the platform: the engine's trail.
    for side in [-0.3, 0.3] {
        lies(
            kit,
            Vec3::new(0.0, 0.0, side),
            Vec3::new(long - 0.4, 0.008, 0.14),
            Material::Soot,
        );
        for (k, x) in [44.6, 42.3, 40.0, 37.9].into_iter().enumerate() {
            let at = Vec3::new(x, P + 0.004, middle.z - 0.1 * k as f32 + side);
            let size = Vec3::new(1.7, 0.008, 0.14);
            kit.block(at, -0.06, size, Material::Soot, false);
        }
    }
    let over = Vec3::new(36.4, HEIGHT, -3.4);
    kit.bulb(over, over - Vec3::Y * 1.3, 560_000.0, 13.0);
    // A bench, a locker, a clock stopped with the trains.
    let wall = min.z;
    kit.mass(
        Vec3::new(38.8, P + 0.42, wall + 0.1),
        Vec3::new(41.2, P + 0.5, wall + 0.6),
        Material::Wood,
    );
    for x in [39.0, 40.8] {
        kit.mass(
            Vec3::new(x, P, wall + 0.12),
            Vec3::new(x + 0.14, P + 0.42, wall + 0.55),
            Material::Concrete,
        );
    }
    kit.mass(
        Vec3::new(31.8, P, wall),
        Vec3::new(33.4, P + 1.9, wall + 0.5),
        Material::MetalBlue,
    );
    for x in [32.3, 32.85] {
        kit.shown(
            Vec3::new(x, P + 0.1, wall + 0.5),
            Vec3::new(x + 0.03, P + 1.8, wall + 0.515),
            Material::MetalDark,
        );
    }
    let clock = Vec3::new(36.5, P + 2.7, wall + 0.04);
    kit.block(
        clock,
        0.0,
        Vec3::new(0.7, 0.7, 0.08),
        Material::MetalDark,
        false,
    );
    kit.block(
        clock + Vec3::Z * 0.045,
        0.0,
        Vec3::new(0.6, 0.6, 0.02),
        Material::PaintWhite,
        false,
    );
    kit.tipped(
        clock + Vec3::new(0.06, 0.06, 0.06),
        0.0,
        Vec2::new(0.0, 0.8),
        Vec3::new(0.22, 0.03, 0.01),
        Material::MetalDark,
    );
    kit.tipped(
        clock + Vec3::new(-0.09, 0.04, 0.06),
        0.0,
        Vec2::new(0.0, 2.6),
        Vec3::new(0.28, 0.02, 0.01),
        Material::MetalDark,
    );
}

/// The depot: its walls, its lamps, the picture on its wall, what is worked on there.
fn depot(kit: &mut Kit) {
    let [min, max] = DEPOT;
    let (wall, dado) = (Some(Material::ConcreteWarm), Material::PaintGreen);
    let shell = [
        -HALF_WIDTH - LINING,
        HALF_WIDTH + LINING,
        0.0,
        HEIGHT + LINING,
    ];
    let stairs = [-7.62, -6.45, 0.0, 2.44];
    let lair = [DOORS[1].z - 0.01, DOORS[1].z + 1.16, 0.0, 2.44];
    kit.walls(
        DEPOT,
        [
            (wall, &[shell]),
            (wall, &[stairs, lair]),
            (wall, &[]),
            (wall, &[]),
        ],
    );
    kit.slabs(DEPOT, Material::ConcreteDark, Material::Concrete);
    // Painted up to the shoulder, as every workshop was, with a line over it.
    for (z, out) in [(min.z, 0.01), (max.z, -0.01)] {
        let (a, b) = (Vec3::new(min.x, 0.0, z), Vec3::new(max.x, 1.15, z + out));
        kit.shown(a.min(b), a.max(b), dado);
        let (a, b) = (
            Vec3::new(min.x, 1.15, z),
            Vec3::new(max.x, 1.2, z + 1.5 * out),
        );
        kit.shown(a.min(b), a.max(b), Material::PaintWhite);
    }
    kit.shown(
        Vec3::new(66.2, 1.62, min.z),
        Vec3::new(79.0, 5.78, min.z + 0.02),
        Material::PaintCream,
    );
    kit.picture(Vec3::new(66.4, 5.7, min.z + 0.02), 0.2, &MURAL);
    let frame = Material::Wood;
    for (a, b) in [
        ((66.1, 5.78), (79.1, 5.88)),
        ((66.1, 1.52), (79.1, 1.62)),
        ((66.1, 1.52), (66.2, 5.88)),
        ((79.0, 1.52), (79.1, 5.88)),
    ] {
        kit.shown(
            Vec3::new(a.0, a.1, min.z),
            Vec3::new(b.0, b.1, min.z + 0.05),
            frame,
        );
    }
    for (x, z, flicker) in [
        (69.0, -5.0, false),
        (76.0, -5.0, false),
        (83.5, -5.6, false),
        (91.0, -4.6, true),
        (68.0, 5.0, false),
        (84.0, 5.4, false),
    ] {
        kit.tube_light(Vec3::new(x, max.y, z), false, 16.0, flicker);
    }
    // Pilasters, and the pipes along the wall.
    for i in 0..5 {
        let x = 65.0 + 7.6 * i as f32;
        kit.mass(
            Vec3::new(x, 0.0, max.z - 0.3),
            Vec3::new(x + 0.6, max.y, max.z),
            Material::Concrete,
        );
    }
    for (y, material) in [(5.9, Material::Rust), (6.25, Material::MetalGrey)] {
        kit.shown(
            Vec3::new(min.x, y, max.z - 0.5),
            Vec3::new(max.x, y + 0.2, max.z - 0.3),
            material,
        );
    }
    // The bench and the container one climbs by.
    let bench = [Vec3::new(86.4, 0.0, -6.0), Vec3::new(88.4, 1.2, -4.3)];
    kit.mass(bench[0].with_y(1.05), bench[1], Material::Wood);
    kit.mass(
        bench[0] + Vec3::new(0.1, 0.0, 0.1),
        bench[1].with_y(1.05) - Vec3::new(0.1, 0.0, 0.1),
        Material::MetalGreen,
    );
    for x in [86.9, 87.55] {
        kit.shown(
            Vec3::new(x, 0.3, -4.41),
            Vec3::new(x + 0.5, 0.85, -4.38),
            Material::MetalDark,
        );
    }
    let container = [Vec3::new(82.4, 0.0, -4.5), Vec3::new(85.6, 2.55, -2.7)];
    kit.mass(container[0], container[1], Material::Corrugated);
    for x in [82.4, 85.48] {
        for z in [-4.5, -2.82] {
            kit.shown(
                Vec3::new(x - 0.02, 0.0, z - 0.02),
                Vec3::new(x + 0.14, 2.57, z + 0.14),
                Material::MetalRed,
            );
        }
    }
    // Wheels off a bogie, on their axle, by the wall; a rack of tools; a board of keys.
    for x in [68.0, 69.6] {
        for turn in 0..4 {
            let tilt = Vec2::new(0.0, turn as f32 * FRAC_PI_4 / 2.0);
            kit.tipped(
                Vec3::new(x, 0.47, -5.9),
                FRAC_PI_2,
                tilt,
                Vec3::new(0.82, 0.82, 0.13),
                Material::Iron,
            );
        }
        kit.part(
            Vec3::new(x, 0.47, -5.9),
            0.0,
            PartShape::Collider {
                size: Vec3::new(0.14, 0.94, 0.94),
                clip: false,
            },
        );
    }
    kit.shown(
        Vec3::new(67.8, 0.4, -5.97),
        Vec3::new(69.8, 0.54, -5.83),
        Material::Rust,
    );
    let rack = Vec3::new(74.0, 0.0, 7.0);
    for shelf in 0..4 {
        let y = 0.25 + 0.6 * shelf as f32;
        kit.mass(
            rack + Vec3::Y * y,
            rack + Vec3::new(4.4, y + 0.06, 0.7),
            Material::Planks,
        );
        for k in 0..5 {
            let size = Vec3::new(
                0.35 + 0.08 * ((k + shelf) % 3) as f32,
                0.2 + 0.07 * ((k * 2 + shelf) % 4) as f32,
                0.4,
            );
            let colours = [
                Material::MetalRed,
                Material::MetalGrey,
                Material::Wood,
                Material::MetalBlue,
                Material::Rust,
            ];
            let at = rack + Vec3::new(0.45 + 0.87 * k as f32, y + 0.06 + size.y / 2.0, 0.35);
            kit.block(
                at,
                0.1 * k as f32,
                size,
                colours[(k + 2 * shelf) % 5],
                false,
            );
        }
    }
    for x in [0.0, 4.34] {
        kit.mass(
            rack + Vec3::X * x,
            rack + Vec3::new(x + 0.06, 2.4, 0.7),
            Material::MetalDark,
        );
    }
    for k in 0..7 {
        let at = Vec3::new(
            90.6 + 0.42 * k as f32,
            1.75 + 0.08 * (k % 2) as f32,
            min.z + 0.05,
        );
        kit.tipped(
            at,
            0.0,
            Vec2::new(0.0, 1.2 + 0.15 * (k % 3) as f32),
            Vec3::new(0.5, 0.07, 0.03),
            Material::Iron,
        );
    }
    // Where the zombies wait: a store, dark, its walls scratched.
    let store = [Vec3::new(98.5, 0.0, 1.2), Vec3::new(101.6, 3.0, 7.0)];
    let brick = Some(Material::BrickWhite);
    kit.walls(
        store,
        [(None, &[]), (brick, &[]), (brick, &[]), (brick, &[])],
    );
    kit.mass(
        Vec3::new(98.0, -0.4, 0.7),
        Vec3::new(102.1, 0.0, 7.5),
        Material::ConcreteDark,
    );
    kit.mass(
        Vec3::new(98.5, 3.0, 0.7),
        Vec3::new(102.1, 3.4, 7.5),
        Material::Concrete,
    );
    kit.part(
        DOORS[1],
        -FRAC_PI_2,
        PartShape::Door {
            style: DoorStyle::Entrance,
            locked: true,
            reverse: false,
        },
    );
    // Nailed over: they give way with it. Beside it, what they were kept with.
    kit.tipped(
        Vec3::new(97.96, 2.62, 3.98),
        FRAC_PI_2,
        Vec2::new(0.0, 0.05),
        Vec3::new(2.0, 0.22, 0.05),
        Material::Planks,
    );
    kit.part(
        Vec3::new(98.25, 0.0, -7.6),
        -FRAC_PI_2,
        PartShape::Door {
            style: DoorStyle::Entrance,
            locked: false,
            reverse: false,
        },
    );
    kit.sound(Vec3::new(72.0, 4.0, 5.0), AmbientSound::Hum);
}

/// The beams, their trolleys, and the winch in its cabin.
fn hoist(kit: &mut Kit) {
    let top = DEPOT[1].y;
    for z in [-1.0, 1.0] {
        kit.shown(
            Vec3::new(66.0, BEAMS, z - 0.13),
            Vec3::new(92.0, BEAMS + 0.06, z + 0.13),
            Material::MetalYellow,
        );
        kit.shown(
            Vec3::new(66.0, BEAMS, z - 0.03),
            Vec3::new(92.0, top, z + 0.03),
            Material::MetalYellow,
        );
    }
    for x in [70.5, 85.5] {
        kit.shown(
            Vec3::new(x - 0.4, BEAMS - 0.18, -1.35),
            Vec3::new(x + 0.4, BEAMS, 1.35),
            Material::Iron,
        );
    }
    let lever = LEVERS[1].0;
    // The drum in the cabin, its cable out along the beams, the conduit from the lever to it.
    let drum = Vec3::new(89.6, G + 0.75, 5.6);
    for turn in 0..4 {
        let tilt = Vec2::new(turn as f32 * FRAC_PI_4 / 2.0, 0.0);
        kit.tipped(
            drum,
            FRAC_PI_2,
            tilt,
            Vec3::new(1.2, 0.78, 0.78),
            Material::Iron,
        );
    }
    for z in [-0.68, 0.68] {
        kit.mass(
            drum + Vec3::new(-0.5, -0.75, z - 0.06),
            drum + Vec3::new(0.5, 0.45, z + 0.06),
            Material::MetalYellow,
        );
    }
    kit.shown(
        Vec3::new(89.58, G + 1.1, 5.58),
        Vec3::new(89.62, BEAMS + 0.1, 5.62),
        Material::MetalDark,
    );
    kit.shown(
        Vec3::new(89.58, BEAMS + 0.06, 1.0),
        Vec3::new(89.62, BEAMS + 0.1, 5.62),
        Material::MetalDark,
    );
    kit.conduit(&[
        lever + Vec3::new(0.25, 0.05, 0.0),
        lever + Vec3::new(1.0, 0.05, 0.0),
        lever + Vec3::new(1.0, 0.05, 1.0),
        lever + Vec3::new(1.0, 0.7, 1.0),
    ]);
}

/// The gallery over the track's far side, reached through the car alone since its stairs fell, and the
/// hoist's cabin on it.
fn gallery(kit: &mut Kit) {
    let (min, max) = (Vec3::new(80.0, G - 0.3, 2.65), Vec3::new(98.0, G, 8.0));
    kit.mass(min, max, Material::Concrete);
    kit.shown(
        min - Vec3::Z * 0.02,
        Vec3::new(max.x, G + 0.01, min.z + 0.12),
        Material::MetalYellow,
    );
    for x in [80.2, 86.0, 92.0, 97.2] {
        kit.mass(
            Vec3::new(x, 0.0, 2.8),
            Vec3::new(x + 0.4, G - 0.3, 3.2),
            Material::Concrete,
        );
    }
    kit.guard(Vec3::new(80.0, G, 2.75), Vec3::new(82.9, G, 2.75));
    kit.guard(Vec3::new(85.1, G, 2.75), Vec3::new(98.0, G, 2.75));
    // The fallen flight, against the gallery's end.
    for step in 0..5 {
        let at = Vec3::new(
            78.4 - 0.5 * step as f32,
            0.25 + 0.12 * (step % 2) as f32,
            5.0 + 0.4 * (step % 3) as f32,
        );
        kit.tipped(
            at,
            0.5 * step as f32,
            Vec2::new(0.2, 0.35),
            Vec3::new(1.2, 0.16, 0.5),
            Material::Concrete,
        );
    }
    kit.part(
        Vec3::new(77.4, 0.35, 5.4),
        0.2,
        PartShape::Collider {
            size: Vec3::new(3.0, 0.7, 1.6),
            clip: false,
        },
    );
    // The cabin: glazed towards the car, its door on the side one comes from.
    let cabin = [Vec3::new(86.6, G, 3.1), Vec3::new(91.0, G + 2.6, 6.8)];
    let (t, paint) = (0.12, Material::MetalBlue);
    let window = [87.1, 90.5, G + 1.0, G + 2.15];
    kit.pierced(
        cabin[0] - Vec3::Z * t,
        Vec3::new(cabin[1].x, cabin[1].y, cabin[0].z),
        2,
        paint,
        &[window],
    );
    let pane = Vec3::new(
        (window[0] + window[1]) / 2.0,
        (window[2] + window[3]) / 2.0,
        cabin[0].z - t / 2.0,
    );
    kit.block(
        pane,
        0.0,
        Vec3::new(window[1] - window[0], window[3] - window[2], 0.03),
        Material::GlassClear,
        true,
    );
    let way_in = [4.6, 5.9, G, G + 2.2];
    kit.pierced(
        cabin[0] - Vec3::new(t, 0.0, t),
        Vec3::new(cabin[0].x, cabin[1].y, cabin[1].z),
        0,
        paint,
        &[way_in],
    );
    kit.mass(
        Vec3::new(cabin[1].x, G, cabin[0].z - t),
        cabin[1] + Vec3::X * t,
        paint,
    );
    kit.mass(
        Vec3::new(cabin[0].x - t, G, cabin[1].z),
        cabin[1] + Vec3::new(t, 0.0, t),
        paint,
    );
    kit.mass(
        cabin[0].with_y(cabin[1].y) - Vec3::new(t, 0.0, t),
        cabin[1] + Vec3::new(t, 0.1, t),
        Material::MetalDark,
    );
    let bulb = Vec3::new(88.2, cabin[1].y, 4.6);
    kit.bulb(bulb, bulb - Vec3::Y * 0.35, 150_000.0, 6.0);
    // A desk at the back of the gallery: someone kept a radio on there.
    kit.mass(
        Vec3::new(89.9, G + 0.74, 6.95),
        Vec3::new(92.8, G + 0.8, 7.7),
        Material::Wood,
    );
    for x in [90.0, 92.6] {
        kit.mass(
            Vec3::new(x, G, 7.0),
            Vec3::new(x + 0.1, G + 0.74, 7.65),
            Material::MetalDark,
        );
    }
}

/// From the machine room up to the depot.
fn stairwell(kit: &mut Kit) {
    let (min, max) = (Vec3::new(98.5, M, -8.6), Vec3::new(111.0, 3.0, -5.5));
    let wall = Some(Material::Concrete);
    let door = [DOORS[0].x, DOORS[0].x + 1.27, M, M + 2.31];
    kit.walls(
        [min, max],
        [(None, &[]), (wall, &[]), (wall, &[]), (wall, &[door])],
    );
    // Under the depot's end wall.
    kit.mass(
        Vec3::new(98.0, M - 0.4, -9.1),
        Vec3::new(98.5, 0.0, -5.0),
        Material::Concrete,
    );
    kit.slabs([min, max], Material::ConcreteDark, Material::Concrete);
    let steps = 34;
    kit.stairs(
        Vec3::new(109.4, M, -7.05),
        PI,
        3.1,
        steps,
        -M / steps as f32,
    );
    kit.mass(
        Vec3::new(98.0, -0.3, -8.6),
        Vec3::new(99.2, 0.0, -5.5),
        Material::Concrete,
    );
    kit.part(
        DOORS[0],
        0.0,
        PartShape::Door {
            style: DoorStyle::Blast,
            locked: true,
            reverse: true,
        },
    );
    // Warm up there: it falls on the steps as the door opens.
    kit.bulb(
        Vec3::new(100.6, 3.0, -7.0),
        Vec3::new(100.6, 2.2, -7.0),
        220_000.0,
        10.0,
    );
    kit.bulb(
        Vec3::new(108.0, 3.0, -7.0),
        Vec3::new(108.0, -2.6, -7.0),
        160_000.0,
        8.0,
    );
    for i in 0..3 {
        let at = Vec3::new(107.0 - 2.6 * i as f32, -2.9 + 1.5 * i as f32, min.z + 0.03);
        kit.block(at, 0.0, Vec3::new(0.7, 0.9, 0.04), Material::Paper, false);
        let ink = [
            Material::MetalRed,
            Material::PaintBlue,
            Material::PaintGreen,
        ][i];
        kit.block(
            at + Vec3::new(0.0, 0.12, 0.025),
            0.0,
            Vec3::new(0.5, 0.45, 0.01),
            ink,
            false,
        );
    }
}

/// The machine room: a fan that stopped, and the lever, seen behind bars, reached by a hole that a crate
/// fills.
fn machines(kit: &mut Kit) {
    let [min, max] = WELL;
    let (west, east, wall) = (min.x, max.x, Material::Concrete);
    // Above the machine room's floor, then under it: brick, older.
    let passage = [-1.5, 1.5, S, S + 2.6];
    for (bottom, top, material, holes) in [
        (M - 0.3, max.y, wall, &[][..]),
        (S, M - 0.3, Material::Brick, &[passage][..]),
    ] {
        let room = [Vec3::new(west, bottom, min.z), Vec3::new(east, top, max.z)];
        // The stairwell's wall is the machine room's.
        let north = (bottom < M - 1.0).then_some(material);
        kit.walls(
            room,
            [
                (Some(material), &[]),
                (Some(material), holes),
                (north, &[]),
                (Some(material), &[]),
            ],
        );
    }
    kit.mass(
        Vec3::new(west - THICK, max.y, min.z),
        max + Vec3::new(THICK, 0.4, THICK),
        wall,
    );
    kit.mass(
        Vec3::new(98.0, M - 0.4, -5.5),
        Vec3::new(west, 3.0, -5.0),
        wall,
    );
    kit.pierced(
        Vec3::new(west, M - 0.3, min.z),
        Vec3::new(east, M, max.z),
        1,
        Material::ConcreteDark,
        &[HOLE],
    );
    for (a, b) in [
        ((HOLE[0] - 0.1, HOLE[2] - 0.1), (HOLE[0], HOLE[3])),
        ((HOLE[0] - 0.1, HOLE[2] - 0.1), (HOLE[1], HOLE[2])),
    ] {
        kit.shown(
            Vec3::new(a.0, M, a.1),
            Vec3::new(b.0, M + 0.012, b.1),
            Material::MetalYellow,
        );
    }
    // The cell, deeper than an arm is long.
    let lever = LEVERS[0].0;
    let (x, z) = (105.0, -0.7);
    let look = [102.8, 104.4, M + 1.15, M + 2.1];
    kit.pierced(
        Vec3::new(west, M, z - 0.25),
        Vec3::new(x + 0.25, max.y, z),
        2,
        Material::BrickWhite,
        &[look],
    );
    let crawl = [-3.95, -2.85, M, M + 1.0];
    kit.pierced(
        Vec3::new(x, M, min.z),
        Vec3::new(x + 0.25, max.y, z - 0.25),
        0,
        Material::BrickWhite,
        &[crawl],
    );
    for i in 0..6 {
        let at = look[0] + (i as f32 + 0.5) * (look[1] - look[0]) / 6.0;
        kit.mass(
            Vec3::new(at - 0.025, look[2], z - 0.15),
            Vec3::new(at + 0.025, look[3], z - 0.1),
            Material::Iron,
        );
    }
    let lamp = Vec3::new(103.4, max.y, -3.6);
    kit.bulb(lamp, lamp - Vec3::Y * 1.7, 260_000.0, 7.0);
    let high = M + 3.5;
    kit.conduit(&[
        lever + Vec3::new(-0.2, 0.05, 0.0),
        Vec3::new(west + 0.06, M + 0.05, lever.z),
        Vec3::new(west + 0.06, high, lever.z),
        Vec3::new(west + 0.06, high, min.z + 0.06),
        Vec3::new(DOORS[0].x - 0.25, high, min.z + 0.06),
        Vec3::new(DOORS[0].x - 0.25, M + 2.0, min.z + 0.06),
    ]);
    let junction = Vec3::new(DOORS[0].x - 0.25, M + 1.9, min.z + 0.1);
    kit.block(
        junction,
        0.0,
        Vec3::new(0.3, 0.42, 0.2),
        Material::MetalYellow,
        false,
    );
    kit.block(
        junction + Vec3::new(0.0, 0.06, 0.11),
        0.0,
        Vec3::new(0.09, 0.09, 0.03),
        Material::RedLight,
        false,
    );
    kit.part(
        junction + Vec3::Z * 0.4,
        0.0,
        PartShape::Lamp {
            kind: LampKind::Bulb,
            intensity: 40_000.0,
            range: 4.0,
            flicker: false,
        },
    );
    // The fan, wide as a car, its blades still; the duct behind it is black.
    let fan = Vec3::new(east - 0.02, -3.5, -2.2);
    kit.block(fan, 0.0, Vec3::new(0.04, 2.9, 2.9), Material::Soot, false);
    for (offset, size) in [
        (Vec3::Y * 1.5, Vec3::new(0.3, 0.2, 3.2)),
        (Vec3::Y * -1.5, Vec3::new(0.3, 0.2, 3.2)),
        (Vec3::Z * 1.5, Vec3::new(0.3, 3.2, 0.2)),
        (Vec3::Z * -1.5, Vec3::new(0.3, 3.2, 0.2)),
    ] {
        kit.block(fan + offset, 0.0, size, Material::MetalGrey, false);
    }
    for blade in 0..6 {
        let turn = blade as f32 * PI / 3.0 + 0.2;
        let out = Vec3::new(-0.12, turn.sin(), turn.cos()) * Vec3::new(1.0, 0.75, 0.75);
        kit.tipped(
            fan + out,
            FRAC_PI_2,
            Vec2::new(0.35, -turn),
            Vec3::new(1.15, 0.42, 0.04),
            Material::MetalDark,
        );
    }
    kit.block(
        fan - Vec3::X * 0.16,
        0.0,
        Vec3::new(0.3, 0.4, 0.4),
        Material::MetalRed,
        false,
    );
    // Generators, long cold.
    kit.mass(
        Vec3::new(102.1, M, 0.4),
        Vec3::new(103.4, M + 1.5, 2.8),
        Material::MetalGreen,
    );
    kit.shown(
        Vec3::new(103.4, M + 0.35, 0.7),
        Vec3::new(103.46, M + 1.2, 2.5),
        Material::MetalDark,
    );
    for z in [0.9, 1.5, 2.1] {
        kit.block(
            Vec3::new(103.48, M + 1.0, z),
            0.0,
            Vec3::new(0.03, 0.2, 0.2),
            Material::PaintWhite,
            false,
        );
    }
    kit.shown(
        Vec3::new(102.3, M + 1.5, 1.4),
        Vec3::new(102.6, max.y, 1.7),
        Material::Rust,
    );
    kit.tube_light(Vec3::new(107.0, max.y, 0.6), true, 11.0, true);
    kit.sound(fan - Vec3::X, AmbientSound::Draught);
}

/// The well: ledges up its walls, and the grave where the light falls.
fn well(kit: &mut Kit) {
    let [min, max] = WELL;
    let out = Vec3::new(THICK, 0.0, THICK);
    kit.mass(
        min - out - Vec3::Y * 0.4,
        max.with_y(S) + out,
        Material::ConcreteDark,
    );
    let (concrete, duct) = (Material::Concrete, Material::MetalGrey);
    // The first one, the old foundation, down to the floor; a beam; a duct.
    for (from, to, material) in [
        (
            Vec3::new(102.0, S, -5.0),
            Vec3::new(104.5, -9.0, 1.5),
            concrete,
        ),
        (
            Vec3::new(108.0, -9.8, -5.0),
            Vec3::new(111.0, -8.6, 0.0),
            concrete,
        ),
        (
            Vec3::new(108.0, -8.4, 2.2),
            Vec3::new(111.0, -7.4, 5.0),
            duct,
        ),
    ] {
        kit.mass(from, to, material);
    }
    // Their edges, worn to the iron: what hands hold.
    kit.shown(
        Vec3::new(104.49, -9.1, -5.0),
        Vec3::new(104.53, -8.99, 1.5),
        Material::Iron,
    );
    kit.shown(
        Vec3::new(107.97, -8.7, -5.0),
        Vec3::new(108.01, -8.59, 0.0),
        Material::Iron,
    );
    kit.shown(
        Vec3::new(108.0, -7.5, 2.17),
        Vec3::new(111.0, -7.39, 2.21),
        Material::Iron,
    );
    // The grave: earth, stones around it, two planks, a helmet, a lantern still lit.
    let grave = Vec3::new(106.1, S, -3.2);
    for (at, yaw, size) in [
        (Vec3::new(0.0, 0.1, 0.0), 0.0, Vec3::new(0.95, 0.2, 2.1)),
        (Vec3::new(0.0, 0.22, 0.05), 0.05, Vec3::new(0.7, 0.14, 1.7)),
        (
            Vec3::new(0.02, 0.31, 0.1),
            -0.04,
            Vec3::new(0.45, 0.08, 1.2),
        ),
    ] {
        kit.block(grave + at, yaw, size, Material::Bark, false);
    }
    for i in 0..14 {
        let turn = i as f32 / 14.0 * 2.0 * PI;
        let at = grave + Vec3::new(turn.cos() * 0.66, 0.09, turn.sin() * 1.28);
        let size = Vec3::new(0.24, 0.18, 0.2) * (1.0 + 0.25 * (i % 3) as f32);
        kit.block(at, 1.3 * i as f32, size, Material::Rock, false);
    }
    let head = grave - Vec3::Z * 1.25;
    kit.shown(
        head + Vec3::new(-0.05, 0.0, -0.03),
        head + Vec3::new(0.05, 1.25, 0.03),
        Material::Planks,
    );
    kit.shown(
        head + Vec3::new(-0.36, 0.78, -0.02),
        head + Vec3::new(0.36, 0.9, 0.05),
        Material::Planks,
    );
    for (y, size) in [(1.27, 0.34), (1.33, 0.28), (1.39, 0.18)] {
        kit.block(
            head + Vec3::Y * y,
            0.2,
            Vec3::new(size, 0.07, size),
            Material::MetalYellow,
            false,
        );
    }
    let lantern = head + Vec3::new(0.55, 0.0, 0.35);
    kit.shown(
        lantern - Vec3::new(0.09, 0.0, 0.09),
        lantern + Vec3::new(0.09, 0.06, 0.09),
        Material::Iron,
    );
    kit.block(
        lantern + Vec3::Y * 0.17,
        0.0,
        Vec3::new(0.11, 0.2, 0.11),
        Material::Bulb,
        false,
    );
    kit.block(
        lantern + Vec3::Y * 0.3,
        0.0,
        Vec3::new(0.17, 0.05, 0.17),
        Material::Iron,
        false,
    );
    kit.part(
        lantern + Vec3::new(0.0, 0.5, 0.3),
        0.0,
        PartShape::Lamp {
            kind: LampKind::Bulb,
            intensity: 130_000.0,
            range: 6.0,
            flicker: false,
        },
    );
    // A shovel, left against the wall.
    kit.tipped(
        Vec3::new(107.6, S + 0.75, -4.75),
        0.0,
        Vec2::new(0.16, 0.05),
        Vec3::new(0.05, 1.5, 0.05),
        Material::Wood,
    );
    kit.tipped(
        Vec3::new(107.63, S + 0.14, -4.6),
        0.0,
        Vec2::new(0.16, 0.05),
        Vec3::new(0.26, 0.32, 0.03),
        Material::Iron,
    );
    // From the hole over it.
    let hole = Vec3::new(109.2, M - 0.3, 3.2);
    kit.part(
        hole - Vec3::Y * 0.6,
        0.0,
        PartShape::Lamp {
            kind: LampKind::Tube,
            intensity: 420_000.0,
            range: 12.0,
            flicker: false,
        },
    );
    // Pipes up the corner, a ladder that lost its rungs.
    for (z, material) in [(4.75, Material::Rust), (4.4, Material::MetalGrey)] {
        kit.shown(
            Vec3::new(102.05, S, z - 0.1),
            Vec3::new(102.3, M - 0.3, z + 0.1),
            material,
        );
    }
    for z in [3.0, 3.5] {
        kit.shown(
            Vec3::new(102.02, S + 2.8, z - 0.03),
            Vec3::new(102.1, M - 0.3, z + 0.03),
            Material::Iron,
        );
    }
    for y in [S + 6.2, S + 6.6] {
        kit.shown(
            Vec3::new(102.04, y, 3.0),
            Vec3::new(102.09, y + 0.05, 3.5),
            Material::Iron,
        );
    }
    kit.sound(Vec3::new(104.0, S + 1.0, 2.0), AmbientSound::Drip);
}

/// From the shelter's window to the well, a pipe fallen across it.
fn passage(kit: &mut Kit) {
    let room = [Vec3::new(111.5, S, -1.5), Vec3::new(120.5, S + 2.6, 1.5)];
    let wall = Some(Material::ConcreteDark);
    kit.walls(room, [(None, &[]), (None, &[]), (wall, &[]), (wall, &[])]);
    kit.mass(
        room[0] - Vec3::new(0.0, 0.4, THICK),
        room[1].with_y(S) + Vec3::Z * THICK,
        Material::ConcreteDark,
    );
    kit.mass(
        room[0].with_y(room[1].y) - Vec3::Z * THICK,
        room[1] + Vec3::new(0.0, 0.4, THICK),
        Material::Concrete,
    );
    // The pipe, and what it brought down with it.
    let (low, high) = (S + 0.95, S + 1.62);
    for turn in 0..3 {
        let tilt = Vec2::new(turn as f32 * FRAC_PI_4 / 1.5, 0.0);
        kit.tipped(
            Vec3::new(116.75, (low + high) / 2.0, 0.0),
            FRAC_PI_2,
            tilt,
            Vec3::new(3.0, 0.52, 0.52),
            Material::Rust,
        );
    }
    kit.part(
        Vec3::new(116.75, (low + room[1].y) / 2.0, 0.0),
        0.0,
        PartShape::Collider {
            size: Vec3::new(0.7, room[1].y - low, 3.0),
            clip: false,
        },
    );
    for (k, (z, y, size)) in [
        (-1.0, 1.95, Vec3::new(0.9, 0.7, 1.1)),
        (0.1, 2.05, Vec3::new(0.8, 0.8, 1.2)),
        (1.05, 1.9, Vec3::new(1.0, 0.7, 1.0)),
    ]
    .into_iter()
    .enumerate()
    {
        let tilt = Vec2::new(0.2 - 0.18 * k as f32, 0.15 * k as f32 - 0.1);
        kit.tipped(
            Vec3::new(116.75, S + y, z),
            0.2 * k as f32,
            tilt,
            size,
            Material::Concrete,
        );
    }
    // Pipes and cables along it.
    for (y, z, material) in [
        (2.2, 1.35, Material::Rust),
        (1.95, 1.38, Material::MetalGrey),
        (2.3, -1.4, Material::Rubber),
        (2.18, -1.42, Material::MetalDark),
    ] {
        kit.shown(
            Vec3::new(room[0].x, S + y, z - 0.07),
            Vec3::new(room[1].x, S + y + 0.12, z + 0.07),
            material,
        );
    }
    kit.sound(Vec3::new(115.4, S + 1.0, 0.5), AmbientSound::Drip);
    kit.tube_light(Vec3::new(119.2, room[1].y, 0.0), true, 9.0, false);
    kit.tube_light(Vec3::new(113.0, room[1].y, 0.0), true, 8.0, true);
}

/// Where players wake, and where whoever made them lived.
fn home(kit: &mut Kit) {
    let [min, max] = HOME;
    let window = [-1.1, 1.1, S + 0.95, S + 2.5];
    let wall = Some(Material::Whitewash);
    kit.walls(HOME, [(None, &[]), (wall, &[]), (wall, &[]), (wall, &[])]);
    // Seen with its window, but solid whole: it is cut as the glass breaks (see `glass`).
    let (from, to) = (
        Vec3::new(min.x - THICK, min.y, min.z - THICK),
        Vec3::new(min.x, max.y, max.z + THICK),
    );
    kit.cut(from, to, 0, (Material::Whitewash, false), &[window]);
    kit.part(
        (from + to) / 2.0,
        0.0,
        PartShape::Collider {
            size: to - from,
            clip: false,
        },
    );
    kit.slabs(HOME, Material::Linoleum, Material::Concrete);
    let pane = Vec3::new(min.x - THICK / 2.0, (window[2] + window[3]) / 2.0, 0.0);
    kit.block(
        pane,
        0.0,
        Vec3::new(0.04, window[3] - window[2], window[1] - window[0]),
        Material::GlassClear,
        true,
    );
    for (a, b) in [
        (
            (window[0] - 0.08, window[2] - 0.08),
            (window[1] + 0.08, window[2]),
        ),
        (
            (window[0] - 0.08, window[3]),
            (window[1] + 0.08, window[3] + 0.08),
        ),
        ((window[0] - 0.08, window[2]), (window[0], window[3])),
        ((window[1], window[2]), (window[1] + 0.08, window[3])),
    ] {
        kit.shown(
            Vec3::new(min.x, a.1, a.0),
            Vec3::new(min.x + 0.05, b.1, b.0),
            Material::Wood,
        );
    }
    // The way in, shut for good.
    kit.part(
        Vec3::new(min.x + 0.05, S, 2.6),
        -FRAC_PI_2,
        PartShape::Door {
            style: DoorStyle::Entrance,
            locked: true,
            reverse: false,
        },
    );
    // Beside the way out, dead ahead of who wakes: so that they see what they are.
    kit.fixture(FixtureKind::Mirror, Vec3::new(min.x, S, 1.87), FRAC_PI_2);
    // The cradles, each its lamp and its cable; the first robot's, by the wall, is dark.
    for cradle in CRADLES {
        cradle_at(kit, cradle, 0.0, true);
    }
    cradle_at(kit, Vec3::new(126.0, S + 0.55, 4.2), PI, false);
    kit.shown(
        Vec3::new(132.5, max.y - 0.35, -4.4),
        Vec3::new(132.9, max.y - 0.1, 4.4),
        Material::MetalDark,
    );
    // A bench by the window, the lamp over it.
    kit.mass(
        Vec3::new(min.x, S + 0.8, -4.4),
        Vec3::new(min.x + 0.95, S + 0.88, -1.4),
        Material::Wood,
    );
    for z in [-4.35, -1.6] {
        kit.mass(
            Vec3::new(min.x + 0.05, S, z),
            Vec3::new(min.x + 0.85, S + 0.8, z + 0.12),
            Material::Planks,
        );
    }
    let lamp = Vec3::new(min.x + 0.7, max.y, -2.2);
    kit.bulb(lamp, lamp - Vec3::Y * 1.2, 200_000.0, 7.0);
    for k in 0..6 {
        let at = Vec3::new(
            min.x + 0.03,
            S + 1.5 + 0.06 * (k % 3) as f32,
            -4.2 + 0.38 * k as f32,
        );
        kit.tipped(
            at,
            FRAC_PI_2,
            Vec2::new(0.0, 1.35 + 0.1 * (k % 2) as f32),
            Vec3::new(0.42, 0.06, 0.03),
            Material::Iron,
        );
    }
    // A robot's hand and head on it, unfinished.
    kit.block(
        Vec3::new(121.5, S + 1.02, -4.1),
        0.4,
        Vec3::new(0.3, 0.28, 0.3),
        Material::MetalGrey,
        false,
    );
    for z in [-0.07, 0.07] {
        let eye =
            Vec3::new(121.5, S + 1.04, -4.1) + Quat::from_rotation_y(0.4) * Vec3::new(0.15, 0.0, z);
        kit.block(
            eye,
            0.4,
            Vec3::new(0.02, 0.05, 0.05),
            Material::MetalDark,
            false,
        );
    }
    // The bed, papered around as a room is, and what was seen from it.
    let paper = Vec3::new(123.0, S, min.z);
    kit.shown(
        paper,
        Vec3::new(129.4, S + 2.5, min.z + 0.015),
        Material::WallpaperA,
    );
    kit.shown(
        paper + Vec3::Y * 2.5,
        Vec3::new(129.4, S + 2.56, min.z + 0.04),
        Material::Wood,
    );
    kit.mass(
        Vec3::new(125.0, S, -4.95),
        Vec3::new(127.3, S + 0.42, -4.0),
        Material::WoodDark,
    );
    kit.shown(
        Vec3::new(125.05, S + 0.42, -4.93),
        Vec3::new(126.9, S + 0.55, -4.02),
        Material::FabricGreen,
    );
    kit.shown(
        Vec3::new(126.75, S + 0.42, -4.8),
        Vec3::new(127.2, S + 0.6, -4.15),
        Material::Fabric,
    );
    let drawing = Vec3::new(125.5, S + 1.95, min.z + 0.025);
    kit.block(
        drawing + Vec3::new(0.5, -0.25, 0.0),
        0.0,
        Vec3::new(1.12, 0.62, 0.015),
        Material::Paper,
        false,
    );
    kit.picture(drawing + Vec3::Z * 0.01, 0.05, &DRAWING);
    kit.bulb(
        Vec3::new(126.0, max.y, -3.9),
        Vec3::new(126.0, S + 2.4, -3.9),
        110_000.0,
        5.0,
    );
    // Days, by fives.
    for i in 0..38 {
        let (five, day) = (i / 5, i % 5);
        let corner = Vec3::new(
            127.9 + 0.32 * (five % 4) as f32,
            S + 1.5 - 0.3 * (five / 4) as f32,
            min.z + 0.03,
        );
        if day < 4 {
            kit.block(
                corner + Vec3::X * 0.05 * day as f32,
                0.0,
                Vec3::new(0.014, 0.17, 0.01),
                Material::Soot,
                false,
            );
        } else {
            kit.tipped(
                corner + Vec3::X * 0.075,
                0.0,
                Vec2::new(0.0, 0.5),
                Vec3::new(0.25, 0.014, 0.01),
                Material::Soot,
            );
        }
    }
    // A table and its lamp, a rug under the chair that faces the cradles.
    kit.mass(
        Vec3::new(123.3, S + 0.7, -4.95),
        Vec3::new(124.6, S + 0.76, -4.2),
        Material::Wood,
    );
    for x in [123.35, 124.45] {
        kit.mass(
            Vec3::new(x, S, -4.9),
            Vec3::new(x + 0.1, S + 0.7, -4.25),
            Material::Wood,
        );
    }
    kit.shown(
        Vec3::new(126.2, S, -1.4),
        Vec3::new(129.4, S + 0.012, 1.4),
        Material::Carpet,
    );
    kit.tube_light(Vec3::new(129.8, max.y, 0.0), true, 10.0, false);
}

/// A cradle whose top's middle is `at`, its head along `yaw`, lit or not.
fn cradle_at(kit: &mut Kit, at: Vec3, yaw: f32, lit: bool) {
    let turned = |v: Vec3| at + Quat::from_rotation_y(yaw) * v;
    let base = Vec3::new(2.2, 0.55, 1.1);
    kit.block(
        turned(-Vec3::Y * base.y / 2.0),
        yaw,
        base,
        Material::MetalGrey,
        true,
    );
    kit.block(
        turned(Vec3::Y * 0.005),
        yaw,
        Vec3::new(1.9, 0.012, 0.8),
        Material::Leather,
        false,
    );
    for z in [-0.5, 0.5] {
        kit.block(
            turned(Vec3::new(0.0, 0.04, z)),
            yaw,
            Vec3::new(2.2, 0.1, 0.08),
            Material::MetalYellow,
            false,
        );
    }
    let head = turned(Vec3::new(1.25, 0.2, 0.0));
    kit.block(
        head,
        yaw,
        Vec3::new(0.35, 1.5, 0.9),
        Material::MetalDark,
        true,
    );
    let glow = if lit {
        Material::Screen
    } else {
        Material::Soot
    };
    kit.block(
        turned(Vec3::new(1.06, 0.62, 0.0)),
        yaw,
        Vec3::new(0.03, 0.26, 0.5),
        glow,
        false,
    );
    let cable = turned(Vec3::new(1.25, 0.95, 0.3));
    if lit {
        kit.shown(
            cable - Vec3::new(0.04, 0.0, 0.04),
            Vec3::new(cable.x + 0.04, HOME[1].y - 0.1, cable.z + 0.04),
            Material::Rubber,
        );
    }
}
