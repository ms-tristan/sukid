//! What dresses the introduction's rooms, and lights them. It is seen only, but for what stands along a
//! wall where nobody has to go: the way through the level is its rooms' (see `introduction.rs`).
//!
//! Each lamp has its reason and its pool, dark between it and the next: what one has to find is lit.

use super::*;

/// Something that shines and the light it gives: how strong, how far, failing or not.
pub(super) struct Light {
    pub kind: LampKind,
    pub intensity: f32,
    pub range: f32,
    pub flicker: bool,
}

impl Light {
    pub const fn bulb(intensity: f32, range: f32) -> Self {
        Self {
            kind: LampKind::Bulb,
            intensity,
            range,
            flicker: false,
        }
    }

    pub const fn tube(intensity: f32, range: f32) -> Self {
        Self {
            kind: LampKind::Tube,
            ..Self::bulb(intensity, range)
        }
    }

    pub const fn failing(self) -> Self {
        Self {
            flicker: true,
            ..self
        }
    }
}

impl Kit {
    /// A straight bar between any two points, `size` high and wide, seen only.
    pub(super) fn bar(&mut self, from: Vec3, to: Vec3, size: Vec2, material: Material) {
        let along = to - from;
        let tilt = along.y.atan2(along.xz().length());
        let size = Vec3::new(along.length(), size.x, size.y);
        let middle = (from + to) / 2.0;
        self.tipped(middle, yaw_of(along), Vec2::new(0.0, tilt), size, material);
    }

    /// Something round along an axis, a pipe or a wheel, seen only: of eight sides, twice as many if it is wide.
    pub(super) fn pipe(&mut self, from: Vec3, to: Vec3, radius: f32, material: Material) {
        let (along, middle) = (to - from, (from + to) / 2.0);
        let turns = if radius > 0.25 { 8 } else { 4 };
        let side = (FRAC_PI_2 / turns as f32).tan();
        let (length, wide) = (along.length(), Vec2::new(2.0, 2.0 * side) * radius);
        for turn in 0..turns {
            let turn = turn as f32 * PI / turns as f32;
            if along.y.abs() > length / 2.0 {
                let size = Vec3::new(wide.x, length, wide.y);
                self.block(middle, turn, size, material, false);
            } else {
                let size = Vec3::new(length, wide.x, wide.y);
                let tilt = Vec2::new(turn, 0.0);
                self.tipped(middle, yaw_of(along), tilt, size, material);
            }
        }
    }

    /// What shines, a box of `size` at `at`, and its light, thrown `towards`.
    pub(super) fn shining(&mut self, at: Vec3, size: Vec3, towards: Vec3, light: &Light) {
        let material = match light.kind {
            LampKind::Tube => Material::Tube,
            LampKind::Signal => Material::RedLight,
            _ => Material::Bulb,
        };
        self.block(at, 0.0, size, material, false);
        self.part(
            at + towards.normalize() * 0.3,
            0.0,
            PartShape::Lamp {
                kind: light.kind,
                intensity: light.intensity,
                range: light.range,
                flicker: light.flicker,
            },
        );
    }

    /// A tube in its housing hung under `ceiling` by two rods, its light down, along `x` or across it.
    fn hung(&mut self, at: Vec3, ceiling: f32, across: bool, light: &Light) {
        let turned = |v: Vec3| if across { v.zyx() } else { v };
        let half = turned(Vec3::new(0.66, 0.05, 0.13));
        self.shown(at - half, at + half, Material::MetalDark);
        for side in [-0.5, 0.5] {
            let rod = at + turned(Vec3::X * side);
            let thin = Vec3::new(0.012, 0.0, 0.012);
            self.shown(rod - thin, rod.with_y(ceiling) + thin, Material::Iron);
        }
        let glass = turned(Vec3::new(1.2, 0.03, 0.15));
        self.shining(at - Vec3::Y * 0.065, glass, Vec3::NEG_Y, light);
    }

    /// A lamp under a wide hood at the end of its cable, from `ceiling` down to `at`.
    fn pendant(&mut self, at: Vec3, ceiling: f32, light: &Light) {
        let thin = Vec3::new(0.014, 0.0, 0.014);
        self.shown(at - thin, at.with_y(ceiling) + thin, Material::Rubber);
        for (up, half) in [(0.2, 0.09), (0.13, 0.17), (0.07, 0.25)] {
            let half = Vec3::new(half, 0.035, half);
            let at = at + Vec3::Y * up;
            self.shown(at - half, at + half, Material::MetalGreen);
        }
        self.shining(at, Vec3::new(0.13, 0.12, 0.13), Vec3::NEG_Y, light);
    }

    /// A white dial on a wall `facing` its way, its needle at `turn`.
    fn dial(&mut self, at: Vec3, facing: Vec3, size: f32, turn: f32) {
        let yaw = yaw_of(facing) + FRAC_PI_2;
        let plate = |size: f32, deep: f32| Vec3::new(size, size, deep);
        self.block(at, yaw, plate(size * 1.3, 0.03), Material::MetalDark, false);
        let face = at + facing * 0.012;
        self.block(face, yaw, plate(size, 0.02), Material::PaintCream, false);
        let needle = Vec3::new(size * 0.7, size * 0.1, 0.01);
        let at = at + facing * 0.024;
        self.tipped(at, yaw, Vec2::new(0.0, turn), needle, Material::MetalRed);
    }

    /// Paint up a wall whose inside is at `min.z` or `min.x`, to `top`, a white line over it.
    fn dado(&mut self, min: Vec3, max: Vec3, top: f32, paint: Material) {
        self.shown(min, max.with_y(top), paint);
        let line = max.with_y(top + 0.04);
        self.shown(min.with_y(top), line, Material::PaintWhite);
    }

    /// Bits of what fell, on the floor around `at`, within `reach`.
    fn crumbs(&mut self, at: Vec3, reach: Vec2, count: usize, material: Material) {
        for i in 0..count {
            // Two turns that never meet: scattered, and the same each time.
            let (u, v) = ((i as f32 * 0.618).fract(), (i as f32 * 0.755 + 0.2).fract());
            let size = Vec3::new(0.24, 0.13, 0.17) * (0.35 + 0.65 * (i as f32 * 0.37).fract());
            let on = Vec3::new((u - 0.5) * reach.x, size.y * 0.35, (v - 0.5) * reach.y);
            let tilt = Vec2::new(0.35 * u, 0.3 * v);
            self.tipped(at + on, 2.3 * i as f32, tilt, size, material);
        }
    }
}

/// The shelter: four cradles each under its lamp, what kept them alive between them, and in the dark by
/// the wall what the robots were made of.
pub(super) fn shelter(kit: &mut Kit) {
    let [min, max] = HOME;
    // A row of lamps over the cradles' heads, one of them failing: behind who gets up, whose eyes come as
    // high as they hang.
    for (i, cradle) in CRADLES.into_iter().enumerate() {
        let light = Light::tube(230_000.0, 8.0);
        let light = if i == 2 { light.failing() } else { light };
        let at = Vec3::new(cradle.x + 0.7, S + 2.85, cradle.z);
        kit.hung(at, max.y, false, &light);
    }
    for x in [124.0, 127.0, 130.0] {
        kit.mass(
            Vec3::new(x - 0.16, max.y - 0.28, min.z),
            Vec3::new(x + 0.16, max.y, max.z),
            Material::Concrete,
        );
    }
    // The air they were given: a duct from the machines to over the first robot's cradle.
    let duct = Vec3::new(min.x, S + 2.8, 4.45);
    kit.pipe(duct, duct.with_x(max.x), 0.22, Material::MetalGrey);
    for x in [122.6, 125.6, 128.6, 131.6] {
        let ring = duct.with_x(x);
        kit.pipe(ring, ring + Vec3::X * 0.09, 0.245, Material::MetalDark);
        kit.shown(
            ring - Vec3::Z * 0.02,
            ring.with_y(max.y) + Vec3::new(0.04, 0.0, 0.02),
            Material::Iron,
        );
    }
    for (y, material) in [(S + 3.05, Material::Rust), (S + 2.85, Material::MetalGrey)] {
        let from = Vec3::new(min.x, y, min.z + 0.12);
        kit.pipe(from, from.with_x(max.x), 0.055, material);
    }
    // Painted to under the window, as such places are.
    let (paint, top) = (Material::PaintGreen, S + 0.83);
    let door = [2.5, 3.8];
    for (a, b) in [
        (
            Vec3::new(min.x, S, min.z),
            Vec3::new(min.x + 0.01, S, door[0]),
        ),
        (
            Vec3::new(min.x, S, door[1]),
            Vec3::new(min.x + 0.01, S, max.z),
        ),
        (
            Vec3::new(max.x - 0.01, S, min.z),
            Vec3::new(max.x, S, max.z),
        ),
        (
            Vec3::new(min.x, S, max.z - 0.01),
            Vec3::new(max.x, S, max.z),
        ),
        (
            Vec3::new(min.x, S, min.z),
            Vec3::new(123.0, S, min.z + 0.01),
        ),
        (
            Vec3::new(129.4, S, min.z),
            Vec3::new(max.x, S, min.z + 0.01),
        ),
    ] {
        kit.dado(a, b, top, paint);
    }
    for (i, z) in [-2.4_f32, 0.0, 2.4].into_iter().enumerate() {
        apparatus(kit, Vec3::new(max.x, S, z), i);
    }
    spares(kit, Vec3::new(127.9, S, max.z));
    // Left on over the first robot's cradle, clamped to the shelves: a workman's lamp.
    let lamp = Vec3::new(127.7, S + 1.75, max.z - 0.35);
    kit.bar(
        lamp,
        lamp + Vec3::new(0.25, -0.1, 0.0),
        Vec2::splat(0.03),
        Material::Iron,
    );
    kit.shining(
        lamp,
        Vec3::new(0.1, 0.13, 0.1),
        Vec3::new(-1.0, -0.8, -0.1),
        &Light::bulb(90_000.0, 5.0),
    );
}

/// A cabinet against the wall between two cradles: dials, a screen, what it feeds them by.
fn apparatus(kit: &mut Kit, foot: Vec3, index: usize) {
    let (deep, wide, high) = (0.62, 0.86, 2.0);
    let front = foot - Vec3::X * deep;
    kit.mass(
        front + Vec3::new(0.0, 0.08, -wide / 2.0),
        foot + Vec3::new(0.0, high, wide / 2.0),
        Material::MetalGrey,
    );
    kit.shown(
        front + Vec3::new(0.05, 0.0, -wide / 2.0 + 0.04),
        foot + Vec3::new(0.0, 0.08, wide / 2.0 - 0.04),
        Material::MetalDark,
    );
    // Its face: a dark plate, a screen in the middle one, dials in the others, rows of lamps and keys.
    let plate = |kit: &mut Kit, low: f32, up: f32, half: f32, out: f32, material| {
        kit.shown(
            front + Vec3::new(-out, low, -half),
            front + Vec3::new(0.0, up, half),
            material,
        );
    };
    plate(kit, 1.0, 1.85, 0.36, 0.015, Material::MetalDark);
    plate(kit, 0.2, 0.86, 0.36, 0.012, Material::MetalBlue);
    for y in [0.32, 0.42, 0.52] {
        plate(kit, y, y + 0.035, 0.27, 0.02, Material::Soot);
    }
    if index == 1 {
        plate(kit, 1.36, 1.76, 0.29, 0.03, Material::Screen);
        for z in [-0.17, 0.0, 0.17] {
            let trace = front + Vec3::new(-0.035, 1.56 + 0.4 * z * z, z);
            kit.block(
                trace,
                0.0,
                Vec3::new(0.01, 0.02, 0.15),
                Material::Soot,
                false,
            );
        }
    } else {
        for (z, turn) in [(-0.19, 0.6), (0.19, 2.2)] {
            let at = front + Vec3::new(-0.03, 1.6, z);
            kit.dial(at, Vec3::NEG_X, 0.22, turn + index as f32);
        }
    }
    for k in 0..5 {
        let key = front + Vec3::new(-0.025, 1.17, -0.24 + 0.12 * k as f32);
        let material = match (k + index) % 3 {
            0 => Material::Screen,
            1 => Material::PaintCream,
            _ => Material::MetalRed,
        };
        kit.block(key, 0.0, Vec3::new(0.03, 0.05, 0.05), material, false);
    }
    // Up to the tray over the heads, and across to the cradles on both sides.
    for z in [-0.25, 0.0, 0.25] {
        let up = foot + Vec3::new(-0.3, high, z);
        kit.pipe(up, up.with_y(HOME[1].y - 0.3), 0.035, Material::Rubber);
    }
    for side in [-1.0, 1.0] {
        let from = foot + Vec3::new(-0.45, 0.7, side * wide / 2.0);
        let (low, to) = (
            foot + Vec3::new(-0.5, 0.36, side * 0.62),
            foot + Vec3::new(-0.55, 0.5, side * 0.78),
        );
        kit.bar(from, low, Vec2::splat(0.05), Material::Rubber);
        kit.bar(low, to, Vec2::splat(0.05), Material::Rubber);
    }
}

/// Shelves against the wall at `corner` (their foot, on the left as one faces them): heads, arms, a trunk
/// that never had any.
fn spares(kit: &mut Kit, corner: Vec3) {
    let (wide, deep, high) = (2.1, 0.5, 2.05);
    let least = corner - Vec3::Z * deep;
    for x in [0.0, wide / 2.0 - 0.02, wide - 0.05] {
        for z in [0.0, deep - 0.05] {
            let post = least + Vec3::new(x, 0.0, z);
            kit.shown(
                post,
                post + Vec3::new(0.05, high, 0.05),
                Material::MetalDark,
            );
        }
    }
    let shelves = [0.12, 0.72, 1.32, high];
    for y in shelves {
        kit.mass(
            least + Vec3::Y * y,
            corner + Vec3::new(wide, y + 0.04, 0.0),
            Material::MetalGrey,
        );
    }
    let on = |shelf: usize, x: f32| least + Vec3::new(x, shelves[shelf] + 0.04, deep / 2.0);
    // Heads, looking out; one was dropped.
    for (x, yaw) in [(0.28, 0.2_f32), (0.66, -0.35), (1.4, 0.1)] {
        let head = on(2, x) + Vec3::Y * 0.14;
        kit.block(head, yaw, Vec3::splat(0.27), Material::MetalGrey, false);
        let out = Quat::from_rotation_y(yaw) * Vec3::NEG_Z;
        let visor = head + out * 0.13 + Vec3::Y * 0.03;
        kit.block(
            visor,
            yaw,
            Vec3::new(0.21, 0.07, 0.03),
            Material::Soot,
            false,
        );
        let neck = head - Vec3::Y * 0.12;
        kit.block(
            neck,
            yaw,
            Vec3::new(0.12, 0.05, 0.12),
            Material::Rubber,
            false,
        );
    }
    // A trunk, its ribs open on what drives it, its shoulders bare.
    let trunk = on(1, 0.52) + Vec3::Y * 0.26;
    kit.block(
        trunk,
        0.0,
        Vec3::new(0.46, 0.44, 0.26),
        Material::MetalBlue,
        false,
    );
    kit.block(
        trunk - Vec3::Z * 0.12,
        0.0,
        Vec3::new(0.26, 0.24, 0.04),
        Material::Soot,
        false,
    );
    for y in [-0.06, 0.0, 0.06] {
        let wire = trunk + Vec3::new(0.0, y, -0.145);
        kit.block(
            wire,
            0.0,
            Vec3::new(0.24, 0.02, 0.01),
            Material::Brass,
            false,
        );
    }
    for side in [-0.28, 0.28] {
        let shoulder = trunk + Vec3::new(side, 0.12, 0.0);
        let end = Vec3::X * 0.06;
        kit.pipe(shoulder - end, shoulder + end, 0.08, Material::Iron);
    }
    // Arms laid across, crates of what is left.
    for (k, x) in [1.2_f32, 1.42, 1.66].into_iter().enumerate() {
        let from = on(1, x) + Vec3::new(0.0, 0.06, -0.2);
        let to = from + Vec3::new(0.08, 0.02 * k as f32, 0.4);
        kit.bar(from, to, Vec2::splat(0.1), Material::MetalGrey);
        kit.bar(
            from - Vec3::Z * 0.12,
            from,
            Vec2::splat(0.07),
            Material::Rubber,
        );
    }
    for (shelf, x, size, material) in [
        (0, 0.4, Vec3::new(0.6, 0.34, 0.4), Material::Wood),
        (0, 1.1, Vec3::new(0.5, 0.26, 0.4), Material::MetalGreen),
        (0, 1.7, Vec3::new(0.5, 0.42, 0.4), Material::Wood),
        (2, 1.8, Vec3::new(0.34, 0.2, 0.34), Material::MetalRed),
        (3, 0.5, Vec3::new(0.7, 0.3, 0.42), Material::Paper),
        (3, 1.4, Vec3::new(0.5, 0.22, 0.4), Material::MetalGreen),
    ] {
        let at = on(shelf, x) + Vec3::Y * size.y / 2.0;
        kit.block(at, 0.12 * x, size, material, false);
    }
}

/// A cradle whose top's middle is `at`, its head along `yaw`, lit or not.
pub(super) fn cradle(kit: &mut Kit, at: Vec3, yaw: f32, lit: bool) {
    let turned = |v: Vec3| at + Quat::from_rotation_y(yaw) * v;
    let block = |kit: &mut Kit, on: [f32; 3], size: [f32; 3], material| {
        kit.block(
            turned(Vec3::from(on)),
            yaw,
            Vec3::from(size),
            material,
            false,
        );
    };
    // What one stands and lies on is two boxes; what is seen is finer.
    for (middle, size) in [
        (Vec3::Y * -0.275, Vec3::new(2.2, 0.55, 1.1)),
        (Vec3::new(1.25, 0.2, 0.0), Vec3::new(0.35, 1.5, 0.9)),
    ] {
        kit.part(
            turned(middle),
            yaw,
            PartShape::Collider { size, clip: false },
        );
    }
    let (hull, dark) = (Material::MetalGrey, Material::MetalDark);
    block(kit, [0.05, -0.49, 0.0], [1.9, 0.12, 0.84], dark);
    block(kit, [0.0, -0.26, 0.0], [2.2, 0.34, 1.06], hull);
    block(kit, [0.0, -0.05, 0.0], [2.14, 0.1, 0.9], dark);
    for side in [-1.0_f32, 1.0] {
        // Its rims, flared, and the ribs under them.
        kit.tipped(
            turned(Vec3::new(0.0, 0.0, 0.5 * side)),
            yaw,
            Vec2::new(0.42 * side, 0.0),
            Vec3::new(2.2, 0.2, 0.07),
            Material::PaintCream,
        );
        for k in 0..4 {
            let x = -0.78 + 0.5 * k as f32;
            block(kit, [x, -0.27, 0.535 * side], [0.3, 0.2, 0.02], dark);
        }
    }
    // The pads one lies on, and one for the head.
    for x in [-0.8, -0.34, 0.12] {
        block(kit, [x, -0.02, 0.0], [0.43, 0.06, 0.74], Material::Leather);
    }
    block(kit, [0.62, 0.0, 0.0], [0.42, 0.07, 0.6], Material::Leather);
    // The head: a column, a hood leaning over who lies there, the screen in it, its hoses.
    block(kit, [1.27, 0.2, 0.0], [0.3, 1.5, 0.84], hull);
    block(kit, [1.11, 0.2, 0.0], [0.06, 1.3, 0.62], dark);
    kit.tipped(
        turned(Vec3::new(1.08, 0.95, 0.0)),
        yaw,
        Vec2::new(0.0, 0.3),
        Vec3::new(0.5, 0.06, 0.84),
        Material::PaintCream,
    );
    let glow = if lit {
        Material::Screen
    } else {
        Material::Soot
    };
    block(kit, [1.07, 0.6, 0.0], [0.03, 0.26, 0.46], glow);
    for k in 0..4 {
        let z = -0.18 + 0.12 * k as f32;
        block(kit, [1.075, 0.37, z], [0.03, 0.04, 0.05], glow);
    }
    for side in [-0.34, 0.34] {
        let (from, to) = (
            turned(Vec3::new(1.12, 0.28, side)),
            turned(Vec3::new(0.86, 0.02, side)),
        );
        kit.bar(from, to, Vec2::splat(0.06), Material::Rubber);
    }
    if lit {
        let cable = turned(Vec3::new(1.27, 0.9, 0.25));
        let up = cable.with_y(HOME[1].y - 0.2);
        kit.pipe(cable, up, 0.045, Material::Rubber);
    }
}

/// The passage: its ribs, and the ceiling that came down with the pipe, seen against the lamp beyond.
pub(super) fn passage(kit: &mut Kit, [min, max]: [Vec3; 2]) {
    for x in [112.6, 114.4, 118.4, 120.2] {
        for (z, out) in [(min.z, 0.14), (max.z, -0.14)] {
            let (a, b) = (
                Vec3::new(x - 0.13, S, z),
                Vec3::new(x + 0.13, max.y, z + out),
            );
            kit.shown(a.min(b), a.max(b), Material::Concrete);
        }
        kit.shown(
            Vec3::new(x - 0.13, max.y - 0.16, min.z),
            Vec3::new(x + 0.13, max.y, max.z),
            Material::Concrete,
        );
    }
    // Where it fell from, slabs still hanging by their iron, props someone put under them.
    kit.shown(
        Vec3::new(115.9, max.y - 0.01, -1.3),
        Vec3::new(117.5, max.y + 0.01, 1.2),
        Material::Soot,
    );
    for (at, yaw, tilt, size, material) in [
        (
            [116.7, 2.02, -0.95],
            0.15,
            [0.3, -0.18],
            [1.1, 0.3, 1.0],
            Material::Concrete,
        ),
        (
            [116.9, 2.2, 0.15],
            -0.2,
            [-0.12, 0.3],
            [1.2, 0.26, 1.15],
            Material::ConcreteDark,
        ),
        (
            [116.6, 1.95, 1.02],
            0.4,
            [-0.42, 0.12],
            [1.0, 0.32, 0.8],
            Material::Concrete,
        ),
        (
            [116.4, 2.42, -0.3],
            0.7,
            [0.2, 0.35],
            [0.9, 0.24, 0.8],
            Material::Rock,
        ),
        (
            [117.15, 1.72, -0.35],
            1.1,
            [0.5, 0.2],
            [0.4, 0.2, 0.34],
            Material::Rock,
        ),
        (
            [116.35, 1.74, 0.42],
            0.3,
            [0.2, 0.6],
            [0.36, 0.22, 0.4],
            Material::Rock,
        ),
        (
            [116.9, 1.7, 0.75],
            2.0,
            [0.1, 0.3],
            [0.3, 0.16, 0.26],
            Material::ConcreteDark,
        ),
    ] {
        let at = Vec3::new(at[0], S + at[1], at[2]);
        kit.tipped(at, yaw, Vec2::from(tilt), Vec3::from(size), material);
    }
    for z in [-1.0, 1.05] {
        let joint = Vec3::new(116.75, S + 1.285, z);
        kit.pipe(joint, joint + Vec3::Z * 0.12, 0.4, Material::Iron);
    }
    for (from, to) in [
        ([117.5, 2.5, -0.9], [117.35, 1.75, -0.7]),
        ([117.4, 2.55, -0.2], [117.6, 1.95, 0.0]),
        ([117.3, 2.5, 0.8], [117.55, 1.85, 0.65]),
        ([116.0, 2.5, 0.5], [115.8, 1.8, 0.3]),
    ] {
        let [from, to] = [from, to].map(|p| Vec3::from(p) + Vec3::Y * S);
        kit.bar(from, to, Vec2::splat(0.025), Material::Rust);
    }
    for (z, lean) in [(-1.22, 0.12), (1.2, -0.1)] {
        kit.bar(
            Vec3::new(117.55 + lean, S, z),
            Vec3::new(117.45, max.y - 0.05, z),
            Vec2::splat(0.15),
            Material::WoodDark,
        );
    }
    for z in [-1.2, 1.2] {
        let at = Vec3::new(116.8, S, z);
        kit.crumbs(at, Vec2::new(3.4, 0.5), 11, Material::Concrete);
    }
    // Before it a lamp that is failing, a steady one after: the way goes under, to the light.
    let ceiling = max.y;
    let near = Vec3::new(119.3, ceiling, 0.0);
    kit.tube_light(near, true, 7.0, true);
    kit.tube_light(Vec3::new(113.5, ceiling, 0.0), true, 8.5, false);
}

/// The well: its brick bays, and the lamps that show its ledges, one after the other.
pub(super) fn well(kit: &mut Kit) {
    let [min, max] = WELL;
    let under = M - 0.3;
    for z in [min.z, max.z] {
        let out = if z < 0.0 { 0.16 } else { -0.16 };
        for x in [104.7, 107.3, 110.6] {
            let (a, b) = (Vec3::new(x, S, z), Vec3::new(x + 0.4, under, z + out));
            kit.shown(a.min(b), a.max(b), Material::BrickWhite);
        }
        for y in [under - 0.42, -9.35] {
            let (a, b) = (
                Vec3::new(min.x, y, z),
                Vec3::new(max.x, y + 0.3, z + out * 1.2),
            );
            kit.shown(a.min(b), a.max(b), Material::Concrete);
        }
    }
    // Let down through the hole on its cables, a lamp from the works: it falls on the grave.
    kit.hung(
        Vec3::new(110.1, M + 0.75, 3.9),
        max.y,
        true,
        &Light::tube(430_000.0, 13.0),
    );
    // Over the way in and what one climbs from, then over the second ledge: lamps that were always there.
    for (y, z) in [(-9.6, 2.7), (-6.85, -2.4)] {
        let at = Vec3::new(max.x, y, z);
        kit.fixture(FixtureKind::TunnelLamp, at, FRAC_PI_2);
    }
    for (z, radius, material) in [
        (4.72, 0.13, Material::Rust),
        (4.36, 0.1, Material::MetalGrey),
    ] {
        let foot = Vec3::new(min.x + 0.2, S, z);
        kit.pipe(foot, foot.with_y(under), radius, material);
    }
    let duct = Vec3::new(108.0, -7.9, 3.6);
    for z in [2.7, 3.6, 4.5] {
        let seam = duct.with_z(z) - Vec3::X * 0.012;
        kit.block(
            seam,
            0.0,
            Vec3::new(0.03, 1.02, 0.05),
            Material::MetalDark,
            false,
        );
    }
}

/// Where the fan is, in the machine room's east wall: the middle of its hole, half as wide as it.
pub(super) const FAN: Vec3 = Vec3::new(WELL[1].x, -3.5, -2.2);
pub(super) const FAN_HALF: f32 = 1.4;

/// The fan, wide as a car, its blades still, and the duct behind it: the lamp at its end throws them
/// across the room.
pub(super) fn fan(kit: &mut Kit) {
    let (half, deep) = (FAN_HALF, 3.0);
    let (near, far) = (FAN.x, FAN.x + THICK + deep);
    let (low, high) = (FAN.y - half, FAN.y + half);
    // The duct, out of the wall.
    for side in [-1.0_f32, 1.0] {
        let (a, b) = (half * side, (half + 0.12) * side);
        kit.mass(
            Vec3::new(near + THICK, low - 0.12, FAN.z + a.min(b)),
            Vec3::new(far, high + 0.12, FAN.z + a.max(b)),
            Material::MetalGrey,
        );
        kit.mass(
            Vec3::new(near + THICK, FAN.y + a.min(b), FAN.z - half),
            Vec3::new(far, FAN.y + a.max(b), FAN.z + half),
            Material::MetalGrey,
        );
        // Its frame, on the wall.
        let (a, b) = (half * side, (half + 0.2) * side);
        kit.shown(
            Vec3::new(near - 0.12, low - 0.2, FAN.z + a.min(b)),
            Vec3::new(near + 0.02, high + 0.2, FAN.z + a.max(b)),
            Material::MetalDark,
        );
        kit.shown(
            Vec3::new(near - 0.12, FAN.y + a.min(b), FAN.z - half),
            Vec3::new(near + 0.02, FAN.y + a.max(b), FAN.z + half),
            Material::MetalDark,
        );
    }
    let end = Vec3::new(far, FAN.y, FAN.z);
    kit.mass(
        end - Vec3::new(0.0, half + 0.12, half + 0.12),
        end + Vec3::new(0.12, half + 0.12, half + 0.12),
        Material::Soot,
    );
    kit.shining(
        end - Vec3::X * 0.06,
        Vec3::new(0.05, 0.12, 1.3),
        Vec3::NEG_X,
        &Light::tube(420_000.0, 13.0),
    );
    // Four blades, a hub, the motor's strut: solid, and square to the room, for their shadows.
    let hub = FAN + Vec3::X * 0.24;
    for across in [Vec3::Y, Vec3::Z] {
        let arm = Vec3::splat(0.02) + across * (half - 0.06) + (Vec3::ONE - across - Vec3::X) * 0.2;
        let size = arm * 2.0;
        kit.part(hub, 0.0, PartShape::Collider { size, clip: false });
        for side in [-1.0, 1.0] {
            let blade = hub + across * side * (half * 0.5 + 0.06);
            let pitch = 0.5 * side;
            let (size, tilt) = if across == Vec3::Y {
                (Vec3::new(0.46, half * 0.98, 0.03), Vec2::ZERO)
            } else {
                (Vec3::new(half * 0.98, 0.46, 0.03), Vec2::new(pitch, 0.0))
            };
            // Each is pitched about its own length: turned about the axis up for the upright ones.
            let yaw = FRAC_PI_2 + if across == Vec3::Y { pitch } else { 0.0 };
            kit.tipped(blade, yaw, tilt, size, Material::MetalDark);
        }
    }
    kit.pipe(
        hub - Vec3::X * 0.2,
        hub + Vec3::X * 0.12,
        0.2,
        Material::MetalRed,
    );
    for y in [-0.95, 0.95] {
        kit.shown(
            Vec3::new(near + 0.05, FAN.y + y - 0.03, FAN.z - half),
            Vec3::new(near + 0.09, FAN.y + y + 0.03, FAN.z + half),
            Material::Iron,
        );
    }
    // Nobody crawls in there.
    kit.part(
        FAN + Vec3::X * 0.1,
        0.0,
        PartShape::Collider {
            size: Vec3::new(0.2, 2.0 * half, 2.0 * half),
            clip: true,
        },
    );
}

/// What the machines were fed by, and what watched over them.
pub(super) fn machines(kit: &mut Kit) {
    let [min, max] = WELL;
    // The generator's own: its fins, its pulley, its exhaust.
    for k in 0..7 {
        let z = 0.62 + 0.32 * k as f32;
        kit.shown(
            Vec3::new(102.14, M + 1.5, z),
            Vec3::new(103.36, M + 1.62, z + 0.08),
            Material::MetalDark,
        );
    }
    let pulley = Vec3::new(103.44, M + 0.55, 2.55);
    kit.pipe(pulley, pulley + Vec3::X * 0.14, 0.32, Material::Iron);
    let exhaust = Vec3::new(102.45, M + 1.5, 1.55);
    kit.pipe(exhaust, exhaust.with_y(max.y), 0.12, Material::Rust);
    for (z, turn) in [(0.9, 0.4), (1.5, 2.6), (2.1, 2.9)] {
        kit.dial(Vec3::new(103.475, M + 1.0, z), Vec3::X, 0.2, turn);
    }
    // The board on the far wall: its switches all down but one.
    let board = Vec3::new(104.7, M + 0.7, max.z);
    kit.shown(
        board - Vec3::Z * 0.22,
        board + Vec3::new(2.0, 1.5, 0.0),
        Material::MetalGrey,
    );
    kit.shown(
        board + Vec3::new(0.08, 0.1, -0.235),
        board + Vec3::new(1.92, 1.4, -0.22),
        Material::MetalDark,
    );
    for k in 0..6 {
        let at = board + Vec3::new(0.28 + 0.29 * k as f32, 0.42, -0.25);
        kit.block(
            at,
            0.0,
            Vec3::new(0.16, 0.3, 0.03),
            Material::PaintCream,
            false,
        );
        let down = if k == 4 { 0.07 } else { -0.07 };
        let lever = at + Vec3::new(0.0, down, -0.03);
        kit.block(
            lever,
            0.0,
            Vec3::new(0.05, 0.12, 0.06),
            Material::MetalRed,
            false,
        );
    }
    for (x, turn) in [(0.4, 2.7), (1.0, 2.9), (1.6, 1.1)] {
        kit.dial(board + Vec3::new(x, 1.02, -0.245), Vec3::NEG_Z, 0.3, turn);
    }
    // Trays and pipes under the ceiling, to the board and to the fan.
    for (z, material) in [
        (3.9, Material::Rust),
        (4.2, Material::MetalGrey),
        (4.5, Material::Rust),
    ] {
        let from = Vec3::new(min.x, max.y - 0.25, z);
        kit.pipe(from, from.with_x(max.x), 0.09, material);
    }
    kit.shown(
        Vec3::new(105.4, max.y - 0.32, -0.6),
        Vec3::new(105.8, max.y - 0.26, max.z),
        Material::MetalDark,
    );
    kit.tube_light(Vec3::new(104.6, max.y, 2.0), true, 8.0, false);
}

/// The way up to the depot: a hand rail, the pipes that go with it.
pub(super) fn stairwell(kit: &mut Kit) {
    let (foot, top) = (Vec3::new(109.4, M, -8.52), Vec3::new(99.2, 0.0, -8.52));
    let up = |height: f32| (foot + Vec3::Y * height, top + Vec3::Y * height);
    let (from, to) = up(0.95);
    kit.bar(from, to, Vec2::splat(0.06), Material::Wood);
    for k in 0..6 {
        let at = from.lerp(to, 0.08 + 0.168 * k as f32);
        kit.shown(
            at - Vec3::new(0.02, 0.05, 0.08),
            at + Vec3::new(0.02, 0.0, 0.0),
            Material::Iron,
        );
    }
    let (from, to) = up(2.75);
    kit.bar(from, to, Vec2::splat(0.12), Material::Rust);
    let aside = Vec3::Y * -0.2;
    kit.bar(
        from + aside,
        to + aside,
        Vec2::splat(0.08),
        Material::MetalGrey,
    );
}

/// The depot, lit by what is worked on: the picture, the car, the bench; the rest is dark, and over one
/// door it is red.
pub(super) fn depot(kit: &mut Kit) {
    let [min, max] = DEPOT;
    for i in 0..5 {
        let x = 65.0 + 7.6 * i as f32;
        // Ribs across, from pilaster to pilaster; none over the picture.
        kit.mass(
            Vec3::new(x, max.y - 0.36, min.z),
            Vec3::new(x + 0.6, max.y, max.z),
            Material::Concrete,
        );
        if !(66.0..80.0).contains(&(x + 0.6)) {
            kit.mass(
                Vec3::new(x, 0.0, min.z),
                Vec3::new(x + 0.6, max.y, min.z + 0.3),
                Material::Concrete,
            );
        }
    }
    // Along the top of the picture, lamps as over a painting.
    for x in [68.4, 72.6, 76.8] {
        let hood = Vec3::new(x, 6.2, min.z + 0.95);
        kit.bar(
            Vec3::new(x, 6.05, min.z),
            hood + Vec3::Y * 0.12,
            Vec2::splat(0.04),
            Material::Iron,
        );
        kit.tipped(
            hood + Vec3::Y * 0.09,
            0.0,
            Vec2::new(0.5, 0.0),
            Vec3::new(0.9, 0.05, 0.3),
            Material::MetalGreen,
        );
        kit.shining(
            hood,
            Vec3::new(0.7, 0.07, 0.09),
            Vec3::new(0.0, -1.0, -0.42),
            &Light::bulb(260_000.0, 8.0),
        );
    }
    // Over the car, the bench, the way in, the gallery.
    let cold = Light::tube(600_000.0, 13.0);
    for (x, y, z) in [
        (75.6, 6.1, -3.0),
        (81.6, 6.1, -2.6),
        (76.4, 6.1, 4.6),
        (94.0, 6.1, -3.6),
    ] {
        kit.hung(Vec3::new(x, y, z), max.y, false, &cold);
    }
    kit.pendant(
        Vec3::new(87.4, 3.7, -5.1),
        max.y,
        &Light::bulb(420_000.0, 11.0),
    );
    // Where one lands on the gallery, and over the desk at its end.
    let landing = Vec3::new(83.2, 6.1, 5.0);
    kit.hung(landing, max.y, false, &Light::tube(260_000.0, 9.0));
    let desk = Vec3::new(92.2, G + 1.9, 6.6);
    kit.pendant(desk, max.y, &Light::bulb(90_000.0, 5.0));
    let mouth = Vec3::new(65.7, max.y - 0.36, 5.4);
    kit.pendant(mouth - Vec3::Y * 1.6, max.y, &Light::bulb(300_000.0, 10.0));
    // By the way up, over the tools and the crate one climbs from.
    let lamp = Vec3::new(92.0, 3.3, min.z);
    kit.fixture(FixtureKind::TunnelLamp, lamp, PI);
    // Red over what is shut in.
    let red = Vec3::new(max.x - 0.09, 2.95, DOORS[1].z + 0.58);
    kit.shown(
        red - Vec3::new(0.0, 0.13, 0.17),
        red + Vec3::new(0.09, 0.13, 0.17),
        Material::MetalDark,
    );
    kit.shining(
        red - Vec3::X * 0.05,
        Vec3::new(0.12, 0.16, 0.2),
        Vec3::new(-1.0, -0.7, 0.0),
        &Light {
            kind: LampKind::Signal,
            ..Light::bulb(80_000.0, 5.0)
        },
    );
    // Before the cross painted by that door, a plain lamp under the gallery: red light wouldn't show it.
    kit.tube_light(Vec3::new(95.6, G - 0.3, 5.7), true, 8.0, false);
    for (k, (x, z)) in [(82.0, 7.2), (82.0, 6.6), (82.1, 6.9), (82.05, 7.2)]
        .into_iter()
        .enumerate()
    {
        let y = 0.12 + 0.24 * if k < 2 { 0.0 } else { k as f32 - 1.0 };
        kit.block(
            Vec3::new(x + 1.4, y, z),
            0.03 * k as f32,
            Vec3::new(2.8, 0.22, 0.5),
            Material::WoodDark,
            false,
        );
    }
    kit.part(
        Vec3::new(83.4, 0.45, 6.95),
        0.0,
        PartShape::Collider {
            size: Vec3::new(2.8, 0.9, 1.1),
            clip: false,
        },
    );
    // Lockers, one left open; the track's edges, worn.
    for k in 0..5 {
        let x = 81.4 + 0.72 * k as f32;
        kit.mass(
            Vec3::new(x, 0.1, min.z),
            Vec3::new(x + 0.7, 2.1, min.z + 0.5),
            Material::MetalBlue,
        );
        kit.shown(
            Vec3::new(x + 0.03, 0.0, min.z),
            Vec3::new(x + 0.67, 0.1, min.z + 0.44),
            Material::MetalDark,
        );
        for y in [1.68, 1.76, 1.84] {
            kit.shown(
                Vec3::new(x + 0.18, y, min.z + 0.5),
                Vec3::new(x + 0.52, y + 0.03, min.z + 0.508),
                Material::MetalDark,
            );
        }
        kit.shown(
            Vec3::new(x + 0.58, 1.0, min.z + 0.5),
            Vec3::new(x + 0.61, 1.16, min.z + 0.53),
            Material::Iron,
        );
    }
    for side in [-1.95, 1.95] {
        for k in 0..9 {
            // Worn away where one walks.
            if (k * 5) % 7 == 3 {
                continue;
            }
            let x = 66.5 + 2.7 * k as f32;
            kit.shown(
                Vec3::new(x, 0.0, side - 0.06),
                Vec3::new(x + 2.2, 0.006, side + 0.06),
                Material::PaintWhite,
            );
        }
    }
}

/// The tunnel: a lamp over each of the robot's marks, and one failing over what bars the line.
pub(super) fn tunnel(kit: &mut Kit) {
    for (x, failing) in [(60.4, false), (50.4, false), (12.6, true)] {
        kit.tube_light(Vec3::new(x, HEIGHT, -0.8), false, 8.0, failing);
    }
}

/// The platform: a line's own tiles and posters, two cases nobody came back for.
pub(super) fn platform(kit: &mut Kit) {
    let [min, max] = RECESS;
    let (near, far, wall) = (min.x + THICK, max.x - THICK, min.z);
    // Tiles to the shoulder, a green line over them, where the locker and the clock leave them.
    kit.shown(
        Vec3::new(near, P, wall),
        Vec3::new(far, P + 1.7, wall + 0.012),
        Material::TileWhite,
    );
    kit.shown(
        Vec3::new(near, P + 1.7, wall),
        Vec3::new(far, P + 1.8, wall + 0.03),
        Material::PaintGreen,
    );
    for x in [34.2, 38.0, 41.8, 45.0] {
        kit.shown(
            Vec3::new(x, P, wall),
            Vec3::new(x + 0.45, max.y, wall + 0.14),
            Material::Brick,
        );
        kit.shown(
            Vec3::new(x - 0.04, max.y - 0.3, wall),
            Vec3::new(x + 0.49, max.y, wall + 0.24),
            Material::Concrete,
        );
    }
    // Posters: a train under a sun, a hand held up. No words, but a scrap where they were.
    for (x, ink, shapes) in [
        (
            39.4,
            Material::PaintBlue,
            [
                ([0.0, 0.2], [0.34, 0.34], Material::MetalYellow),
                ([0.0, -0.22], [0.66, 0.2], Material::MetalRed),
            ],
        ),
        (
            43.2,
            Material::MetalRed,
            [
                ([0.0, 0.05], [0.24, 0.5], Material::PaintCream),
                ([0.0, -0.3], [0.5, 0.12], Material::PaintCream),
            ],
        ),
    ] {
        let at = Vec3::new(x + 0.4, P + 2.55, wall + 0.02);
        kit.block(at, 0.0, Vec3::new(0.95, 1.2, 0.02), Material::Paper, false);
        let sheet = at + Vec3::new(0.0, 0.06, 0.012);
        kit.block(sheet, 0.0, Vec3::new(0.84, 0.96, 0.01), ink, false);
        for (on, size, material) in shapes {
            let at = sheet + Vec3::new(on[0], on[1], 0.01);
            kit.block(at, 0.0, Vec3::new(size[0], size[1], 0.01), material, false);
        }
    }
    for (x, size, yaw, material) in [
        (42.0, Vec3::new(0.62, 0.42, 0.2), 0.15, Material::Leather),
        (
            42.55,
            Vec3::new(0.46, 0.34, 0.18),
            -0.3,
            Material::FabricGreen,
        ),
    ] {
        let at = Vec3::new(x, P + size.y / 2.0, wall + 0.45);
        kit.block(at, yaw, size, material, true);
        kit.block(
            at + Vec3::Y * (size.y / 2.0 + 0.02),
            yaw,
            Vec3::new(0.16, 0.04, 0.04),
            Material::MetalDark,
            false,
        );
    }
}
