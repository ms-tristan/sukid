//! A station's hall as its architects wanted it: pillars and beams, a cornice hiding the lamps that
//! wash the ceiling, the colour and the name of its line on its walls, signs over the platform, a
//! red signal where the tunnels start. All of it is only drawn: bodies meet the module's walls.

use super::*;

/// The lines of the metro: each has its stone, whose colour its stations wear and whose name they
/// carry (and the client's grading of them, see its `print`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    Malachite,
    Ruby,
    Cobalt,
    Amber,
}

impl Line {
    const ALL: [Self; 4] = [Self::Malachite, Self::Ruby, Self::Cobalt, Self::Amber];

    /// The line of a station of `map`: the next station is on the next one, for each to have its own
    /// colours.
    pub fn of(map: &Map, station: &Module) -> Self {
        let nth = (stations(map).position(|one| one.at == station.at)).unwrap_or_default();
        Self::ALL[(map.seed as usize).wrapping_add(nth) % Self::ALL.len()]
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Malachite => "МАЛАХИТ",
            Self::Ruby => "РУБИН",
            Self::Cobalt => "КОБАЛЬТ",
            Self::Amber => "ЯНТАРЬ",
        }
    }

    const fn paint(self) -> Material {
        match self {
            Self::Malachite => Material::PaintGreen,
            Self::Ruby => Material::MetalRed,
            Self::Cobalt => Material::MetalBlue,
            Self::Amber => Material::MetalYellow,
        }
    }
}

/// The hall's middle and its length along `x`, the wall across the track, and its ceiling.
const MIDDLE: f32 = 40.0;
const LENGTH: f32 = 67.0;
const ACROSS: f32 = -3.5;
const CEILING: f32 = 6.5;
/// The ceiling's beams, between the lamps the modules hang there, over the pillars across the track.
const BEAMS: [f32; 9] = [10.0, 17.5, 25.0, 32.5, 40.0, 47.5, 55.0, 62.5, 70.0];
/// The pillars of the back wall, clear of the rooms' bays and of the benches.
const PILLARS: [f32; 10] = [11.0, 14.5, 21.5, 28.5, 35.5, 42.5, 49.5, 56.5, 61.7, 68.7];
/// The foot of the cornice, over the rooms and the ways out.
const CORNICE: f32 = 4.8;

/// Seven rows of five dots, a bit each, the leftmost the highest.
fn letter(letter: char) -> [u8; 7] {
    match letter {
        'А' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'Б' => [0x1F, 0x10, 0x10, 0x1E, 0x11, 0x11, 0x1E],
        'В' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'Д' => [0x06, 0x0A, 0x0A, 0x0A, 0x0A, 0x1F, 0x11],
        'И' => [0x11, 0x11, 0x13, 0x15, 0x19, 0x11, 0x11],
        'К' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'Л' => [0x07, 0x09, 0x09, 0x09, 0x09, 0x09, 0x11],
        'М' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'Н' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'О' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'Р' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Т' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'У' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x08, 0x10],
        'Х' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Ь' => [0x10, 0x10, 0x10, 0x1E, 0x11, 0x11, 0x1E],
        'Я' => [0x0F, 0x11, 0x11, 0x0F, 0x05, 0x09, 0x11],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        ':' => [0x00, 0x04, 0x04, 0x00, 0x04, 0x04, 0x00],
        _ => [0; 7],
    }
}

impl Dressing {
    pub(super) fn hall(&mut self, kind: ModuleKind, line: Line) {
        self.beams();
        for (wall, inwards) in [(ACROSS, 1.0), (BACK, -1.0)] {
            self.cornice(wall, inwards);
        }
        self.across_the_track(line);
        self.behind_the_platform(kind, line);
        self.edge();
        if !self.worn {
            // Along the middle of the platform, polished: it mirrors the lamps and who comes.
            let runner = Vec3::new(MIDDLE, PLATFORM_HEIGHT + 0.003, 3.6);
            self.boxed(runner, Vec3::new(60.0, 0.006, 2.0), Material::Marble);
            for side in [-1.0, 1.0] {
                let band = runner + Vec3::Z * side * 1.06;
                self.boxed(band, Vec3::new(60.0, 0.006, 0.12), line.paint());
            }
        }
        for x in [25.0, 55.0] {
            self.hanging_sign(Vec3::new(x, 4.3, 3.4), line);
        }
        for (x, facing) in [(7.7, 1.0), (72.3, -1.0)] {
            self.signal(Vec3::new(x, 3.6, ACROSS + 0.35), facing);
        }
        for (x, facing) in [(6.6, 1.0), (73.4, -1.0)] {
            self.interval_clock(Vec3::new(x, 5.6, 0.6), facing);
        }
        // The module's own board, blank until the station has a name.
        for board in kind.parts() {
            let PartShape::Box { size, material, .. } = board.shape else {
                continue;
            };
            if material == Material::PaintBlue && size.xy() == Vec2::new(6.0, 0.8) {
                let front = board.at - Vec3::Z * (size.z / 2.0 + 0.01);
                self.boxed(front, Vec3::new(6.04, 0.84, 0.02), line.paint());
                let name = front - Vec3::Z * 0.02;
                self.written(name, 0.09, -1.0, line.name(), Material::Whitewash);
            }
        }
    }

    fn beams(&mut self) {
        let deep = BACK - ACROSS;
        for x in BEAMS {
            let at = Vec3::new(x, CEILING - 0.17, (BACK + ACROSS) / 2.0);
            self.boxed(at, Vec3::new(0.5, 0.34, deep), Material::Whitewash);
            for (wall, inwards) in [(ACROSS, 1.0), (BACK, -1.0)] {
                let bracket = Vec3::new(x, CEILING - 0.52, wall + inwards * 0.3);
                self.boxed(bracket, Vec3::new(0.38, 0.38, 0.6), Material::Whitewash);
            }
        }
    }

    /// The ledge along a `wall`, whose lip hides tubes lighting the ceiling.
    fn cornice(&mut self, wall: f32, inwards: f32) {
        let at = |x: f32, up: f32, out: f32| Vec3::new(x, CORNICE + up, wall + inwards * out);
        self.boxed(
            at(MIDDLE, 0.12, 0.17),
            Vec3::new(LENGTH, 0.24, 0.34),
            Material::Whitewash,
        );
        self.boxed(
            at(MIDDLE, 0.3, 0.32),
            Vec3::new(LENGTH, 0.14, 0.04),
            Material::Whitewash,
        );
        self.boxed(
            at(MIDDLE, -0.03, 0.1),
            Vec3::new(LENGTH, 0.06, 0.2),
            Material::Brass,
        );
        for (x, next) in BEAMS.into_iter().zip(BEAMS.into_iter().skip(1)) {
            // An abandoned station's have mostly died.
            if self.worn && self.rng.chance(0.55) {
                continue;
            }
            let middle = (x + next) / 2.0;
            let tube = at(middle, 0.27, 0.12);
            self.boxed(tube, Vec3::new(5.6, 0.05, 0.05), Material::Sodium);
            let flicker = self.rng.chance(if self.worn { 0.7 } else { 0.06 });
            let lamp = PartShape::Lamp {
                kind: LampKind::Sodium,
                intensity: 170_000.0,
                range: 6.5,
                flicker,
            };
            self.part(at(middle, 0.62, 0.3), 0.0, lamp);
        }
    }

    /// The wall one sees from the platform: pillars, between them panels of the line's colour, and
    /// the station's name.
    fn across_the_track(&mut self, line: Line) {
        for x in BEAMS {
            let shaft = Vec3::new(x, CORNICE / 2.0, ACROSS + 0.08);
            self.boxed(shaft, Vec3::new(0.7, CORNICE, 0.16), Material::Marble);
            let foot = Vec3::new(x, 0.2, ACROSS + 0.12);
            self.boxed(foot, Vec3::new(0.86, 0.4, 0.24), Material::ConcreteDark);
            let head = Vec3::new(x, CORNICE - 0.2, ACROSS + 0.12);
            self.boxed(head, Vec3::new(0.86, 0.22, 0.24), Material::Marble);
        }
        for (i, x) in BEAMS.into_iter().skip(1).enumerate() {
            let middle = Vec3::new(x - 3.75, 1.85, ACROSS);
            let gone = self.worn && self.rng.chance(0.4);
            if !gone {
                let panel = Vec3::new(5.9, 1.7, 0.03);
                self.boxed(middle + Vec3::Z * 0.015, panel, line.paint());
            }
            for up in [-0.9, 0.9] {
                let trim = middle + Vec3::new(0.0, up, 0.025);
                self.boxed(trim, Vec3::new(5.9, 0.07, 0.05), Material::Brass);
            }
            if i % 3 == 1 {
                let name = Vec3::new(middle.x, 4.12, ACROSS + 0.03);
                self.written(name, 0.1, 1.0, line.name(), Material::Bulb);
            }
        }
    }

    /// The back wall: pillars, and a wainscot of the line's colour where the wall is bare.
    fn behind_the_platform(&mut self, kind: ModuleKind, line: Line) {
        let up = Vec3::Y * PLATFORM_HEIGHT;
        let high = CORNICE - PLATFORM_HEIGHT;
        for x in PILLARS {
            let foot = Vec3::new(x, 0.0, BACK) + up;
            if is_free(kind, foot, Vec3::new(0.3, high, 0.12)) {
                let shaft = foot + Vec3::new(0.0, high / 2.0, -0.06);
                self.boxed(shaft, Vec3::new(0.46, high, 0.12), Material::Marble);
                let head = foot + Vec3::new(0.0, high - 0.2, -0.09);
                self.boxed(head, Vec3::new(0.6, 0.22, 0.18), Material::Marble);
            }
        }
        for (a, b) in PILLARS.into_iter().zip(PILLARS.into_iter().skip(1)) {
            let (middle, wide) = ((a + b) / 2.0, b - a - 0.46);
            let foot = Vec3::new(middle, 0.0, BACK) + up;
            if !is_free(kind, foot, Vec3::new(wide / 2.0, 1.2, 0.02)) {
                continue;
            }
            let panel = foot + Vec3::new(0.0, 0.55, -0.006);
            self.boxed(panel, Vec3::new(wide, 1.1, 0.012), line.paint());
            let trim = foot + Vec3::new(0.0, 1.12, -0.02);
            self.boxed(trim, Vec3::new(wide, 0.05, 0.04), Material::Brass);
        }
    }

    /// The platform's edge: a nosing, and a line nobody should cross.
    fn edge(&mut self) {
        let nosing = Vec3::new(MIDDLE, PLATFORM_HEIGHT - 0.07, 1.63);
        self.boxed(nosing, Vec3::new(60.0, 0.13, 0.06), Material::MetalDark);
        let line = Vec3::new(MIDDLE, PLATFORM_HEIGHT + 0.005, 2.3);
        self.boxed(line, Vec3::new(60.0, 0.01, 0.14), Material::MetalYellow);
    }

    /// The station's name lit from behind, hung over the platform for who comes along it.
    fn hanging_sign(&mut self, at: Vec3, line: Line) {
        // Turned across the platform: its faces look along `x`.
        self.boxed(at, Vec3::new(0.16, 0.56, 2.9), Material::MetalDark);
        for z in [-1.2, 1.2] {
            let rod = Vec3::new(at.x, (at.y + CEILING) / 2.0, at.z + z);
            let long = CEILING - at.y;
            self.boxed(rod, Vec3::new(0.03, long, 0.03), Material::MetalDark);
        }
        for side in [-1.0, 1.0] {
            if self.worn && self.rng.chance(0.5) {
                continue;
            }
            let face = at + Vec3::X * side * 0.085;
            self.boxed(face, Vec3::new(0.01, 0.46, 2.8), Material::Screen);
            let band = face + Vec3::new(side * 0.006, -0.19, 0.0);
            self.boxed(band, Vec3::new(0.01, 0.07, 2.8), line.paint());
            let name = face + Vec3::new(side * 0.01, 0.045, 0.0);
            self.written_along_z(name, 0.043, -side, line.name(), Material::Soot);
        }
    }

    /// A signal at the mouth of a tunnel, red for a train that will not come.
    fn signal(&mut self, at: Vec3, facing: f32) {
        self.boxed(at, Vec3::new(0.16, 0.74, 0.3), Material::MetalDark);
        let bracket = at - Vec3::Z * 0.24;
        self.boxed(bracket, Vec3::new(0.06, 0.06, 0.2), Material::MetalDark);
        let front = at + Vec3::X * facing * 0.09;
        for (up, lens) in [
            (0.2, Material::RedLight),
            (0.0, Material::Soot),
            (-0.2, Material::Soot),
        ] {
            self.boxed(front + Vec3::Y * up, Vec3::new(0.03, 0.13, 0.13), lens);
            let hood = front + Vec3::new(facing * 0.07, up + 0.09, 0.0);
            self.boxed(hood, Vec3::new(0.16, 0.02, 0.17), Material::MetalDark);
        }
        let lamp = PartShape::Lamp {
            kind: LampKind::Signal,
            intensity: 130_000.0,
            range: 9.0,
            flicker: false,
        };
        self.part(front + Vec3::new(facing * 0.3, 0.2, 0.0), 0.0, lamp);
    }

    /// How long ago the last train left, over the tunnel it left by: the clock has no more digits.
    fn interval_clock(&mut self, at: Vec3, facing: f32) {
        self.boxed(at, Vec3::new(0.14, 0.86, 2.3), Material::MetalDark);
        let face = at + Vec3::X * facing * 0.075;
        self.boxed(face, Vec3::new(0.01, 0.74, 2.18), Material::Soot);
        let digits = face + Vec3::X * facing * 0.01;
        self.written_along_z(digits, 0.07, -facing, "99:59", Material::RedLight);
    }

    /// `text` in dots `dot` wide, raised on a wall facing `facing` along `z`, its middle at `at`.
    pub(super) fn written(
        &mut self,
        at: Vec3,
        dot: f32,
        facing: f32,
        text: &str,
        material: Material,
    ) {
        for (run, up, long) in self.dots(text) {
            let place = at + Vec3::new(facing * run * dot, up * dot, 0.0);
            let size = Vec3::new(long * dot, dot, 0.06);
            self.boxed(place, size, material);
        }
    }

    /// The same on a wall along `z`, read towards `way`.
    fn written_along_z(&mut self, at: Vec3, dot: f32, way: f32, text: &str, material: Material) {
        for (run, up, long) in self.dots(text) {
            let place = at + Vec3::new(0.0, up * dot, way * run * dot);
            let size = Vec3::new(0.006, dot, long * dot);
            self.boxed(place, size, material);
        }
    }

    /// The runs of dots that write `text` around its middle: where each one's middle is, across and
    /// up, and how long it is. An abandoned station has lost letters.
    fn dots(&mut self, text: &str) -> Vec<(f32, f32, f32)> {
        let half = (text.chars().count() as f32 * 6.0 - 1.0) / 2.0;
        let mut runs = Vec::new();
        for (i, one) in text.chars().enumerate() {
            if self.worn && self.rng.chance(0.3) {
                continue;
            }
            let left = i as f32 * 6.0 - half;
            for (row, bits) in letter(one).into_iter().enumerate() {
                let mut column = 0;
                while column < 5 {
                    let long = (column..5).take_while(|c| bits >> (4 - c) & 1 == 1).count();
                    if long > 0 {
                        let middle = left + column as f32 + long as f32 / 2.0;
                        runs.push((middle, 3.0 - row as f32, long as f32));
                    }
                    column += long + 1;
                }
            }
        }
        runs
    }
}
