//! The chamber before the sealed gate (see `sukid_shared::gate`), a tunnel's height again over the line, the hut of
//! whoever kept it beside the track, and the wall the gate shuts.
//!
//! The gate itself, its boards and its fuses are props, and its frame is drawn by the client: without them (a map of
//! modules), it is a way through a wall.

use super::*;
use sukid_shared::gate::{HUT, HUT_WALL, OPENING, WALL};

/// The chamber, from its least corner to its greatest: as high as the leaves go up.
const ROOM: [Vec3; 2] = [
    Vec3::new(STUB, 0.0, -HALF_WIDTH),
    Vec3::new(WALL[0], 7.0, 8.0),
];
const LENGTH: f32 = 26.0;

pub fn lay_out() -> Kit {
    let mut kit = Kit::new(Course::Gate);
    let [min, max] = ROOM;
    kit.bore(from_origin(STUB, 0.0), Material::ConcreteDark);
    kit.cables(&from_origin(STUB, 0.0), Style::WORN);
    kit.rail(from_origin(LENGTH, 0.0));
    let beyond = straight_from(Vec3::X * WALL[1], LENGTH - WALL[1]);
    kit.bore(beyond, Material::ConcreteDark);
    kit.cables(&beyond, Style::WORN);
    kit.exit(&beyond);
    room(&mut kit);
    hut(&mut kit);
    // Two lamps of the line, dead until the gate rises, and a floodlight on the gate then.
    let wall = straight_from(Vec3::X * min.x, max.x - min.x);
    for s in [2.4, 8.2] {
        kit.wall_lamp(&wall, s, -1.0, Style::PLAIN);
    }
    let flood = Vec3::new(11.2, max.y - 0.45, 0.0);
    floodlight(
        &mut kit,
        flood,
        0.45,
        Vec3::new(16.2, 3.1, 0.0),
        (LampKind::Sodium, 480_000.0, 14.0),
    );
    // Behind the gate, past whoever waits there: they stand out against it as it rises.
    kit.wall_lamp(&beyond, 6.4, -1.0, Style::PLAIN);
    kit.sound(Vec3::new(8.0, 5.0, 0.0), AmbientSound::Draught);
    kit.sound(Vec3::new(22.0, 2.0, 0.0), AmbientSound::Drip);
    kit
}

/// A floodlight at `at` turned to `to`, on a post that goes up or down from it by `post`: its kind, its power, how far.
fn floodlight(kit: &mut Kit, at: Vec3, post: f32, to: Vec3, lamp: (LampKind, f32, f32)) {
    let (kind, intensity, range) = lamp;
    let half = Vec3::new(0.03, post.abs() / 2.0, 0.03);
    let middle = at + Vec3::Y * post / 2.0;
    kit.shown(middle - half, middle + half, Material::MetalDark);
    let way = (to - at).normalize();
    let (yaw, tipped) = ((-way.z).atan2(way.x), Vec2::new(0.0, way.y.asin()));
    let glass = match kind {
        LampKind::Sodium => Material::Sodium,
        _ => Material::Bulb,
    };
    for (out, size, material) in [
        (0.0, Vec3::new(0.26, 0.34, 0.44), Material::MetalDark),
        (0.13, Vec3::new(0.05, 0.4, 0.5), Material::Rust),
        (0.15, Vec3::new(0.03, 0.3, 0.4), glass),
    ] {
        kit.tipped(at + way * out, yaw, tipped, size, material);
    }
    let shape = PartShape::Lamp {
        kind,
        intensity,
        range,
        flicker: false,
    };
    kit.part(at + way * 0.6, 0.0, shape);
}

/// The chamber's floor, walls and ceiling.
fn room(kit: &mut Kit) {
    let [min, max] = ROOM;
    let (lining, t) = (Material::ConcreteDark, LINING);
    // Under the wall too.
    let floor = Vec3::new(WALL[1], 0.0, max.z + t);
    kit.mass(Vec3::new(min.x, -t, min.z - t), floor, tunnel::FLOOR);
    kit.mass(
        Vec3::new(min.x, max.y, min.z - t),
        Vec3::new(WALL[1], max.y + 0.4, max.z + t),
        lining,
    );
    for (from, to) in [(min.z - t, min.z), (max.z, max.z + t)] {
        kit.mass(
            Vec3::new(min.x, 0.0, from),
            Vec3::new(WALL[1], max.y, to),
            lining,
        );
    }
    // Over the mouth of the tunnel it is reached by, and beside it.
    kit.pierced(
        Vec3::new(min.x, 0.0, min.z),
        Vec3::new(min.x + t, max.y, max.z),
        0,
        lining,
        &[[-HALF_WIDTH, HALF_WIDTH, 0.0, HEIGHT]],
    );
    kit.pierced(
        Vec3::new(WALL[0], 0.0, min.z),
        Vec3::new(WALL[1], max.y, max.z),
        0,
        Material::Concrete,
        &[[-OPENING.x, OPENING.x, 0.0, OPENING.y]],
    );
    // What the gate's leaves run in, whose frame is drawn over it.
    for side in [-1.0, 1.0] {
        kit.part(
            Vec3::new(WALL[0] - 0.325, 3.4, side * 2.8),
            0.0,
            PartShape::Collider {
                size: Vec3::new(0.65, 6.8, 0.56),
                clip: false,
            },
        );
    }
    // The beams under the ceiling, and a gutter along the hut's side.
    for x in [6.2, 9.6, 13.0] {
        kit.shown(
            Vec3::new(x - 0.15, max.y - 0.35, min.z),
            Vec3::new(x + 0.15, max.y, max.z),
            Material::ConcreteDark,
        );
    }
    kit.shown(
        Vec3::new(min.x + t, 0.0, 4.02),
        Vec3::new(HUT[0].x, 0.015, 4.3),
        Material::Water,
    );
}

/// The keeper's hut: planks on a brick footing under a tin roof, its doorway towards the gate, its window on the track.
fn hut(kit: &mut Kit) {
    let [min, max] = HUT;
    let t = HUT_WALL;
    let (door, window) = ([4.9, 6.3, 0.0, 2.15], [8.4, 11.2, 1.0, 1.95]);
    // Its walls, painted within up to one's elbow.
    let west = (
        Vec3::new(min.x, 0.0, min.z),
        Vec3::new(min.x + t, max.y, max.z),
    );
    kit.mass(west.0, west.1, Material::Planks);
    kit.pierced(
        Vec3::new(max.x - t, 0.0, min.z),
        max,
        0,
        Material::Planks,
        &[door],
    );
    let front = (min, Vec3::new(max.x, max.y, min.z + t));
    kit.pierced(front.0, front.1, 2, Material::Planks, &[window]);
    let dado = 1.05;
    let skin = 0.012;
    kit.shown(
        Vec3::new(min.x + t, 0.0, min.z + t),
        Vec3::new(min.x + t + skin, dado, max.z),
        Material::PaintGreen,
    );
    for (from, to) in [
        (min.x + t, window[0]),
        (window[0], window[1]),
        (window[1], max.x - t),
    ] {
        let top = if from == window[0] { window[2] } else { dado };
        kit.shown(
            Vec3::new(from, 0.0, min.z + t),
            Vec3::new(to, top, min.z + t + skin),
            Material::PaintGreen,
        );
    }
    kit.shown(
        Vec3::new(min.x + t, 0.0, max.z - skin),
        Vec3::new(max.x - t, max.y, max.z),
        Material::Whitewash,
    );
    kit.shown(
        Vec3::new(min.x + t, 0.0, min.z + t),
        Vec3::new(max.x - t, skin, max.z),
        Material::Linoleum,
    );
    // The footing, which the planks stand on, clear of the doorway.
    let out = 0.05;
    kit.shown(
        Vec3::new(min.x - out, 0.0, min.z - out),
        Vec3::new(max.x + out, 0.32, min.z),
        Material::Brick,
    );
    kit.shown(
        Vec3::new(min.x - out, 0.0, min.z - out),
        Vec3::new(min.x, 0.32, max.z),
        Material::Brick,
    );
    kit.shown(
        Vec3::new(max.x, 0.0, door[1] + 0.09),
        Vec3::new(max.x + out, 0.32, max.z),
        Material::Brick,
    );
    // The roof: tin, over the walls.
    kit.mass(
        Vec3::new(min.x - 0.25, max.y, min.z - 0.3),
        Vec3::new(max.x + 0.35, max.y + 0.07, max.z),
        Material::Corrugated,
    );
    kit.shown(
        Vec3::new(min.x - 0.27, max.y - 0.1, min.z - 0.34),
        Vec3::new(max.x + 0.37, max.y + 0.09, min.z - 0.3),
        Material::Rust,
    );
    // The doorway's frame, and the window's, its panes apart.
    let jamb = 0.09;
    for z in [door[0] - jamb, door[1]] {
        kit.shown(
            Vec3::new(max.x - t - 0.02, 0.0, z),
            Vec3::new(max.x + 0.03, door[3], z + jamb),
            Material::PaintGreen,
        );
    }
    kit.shown(
        Vec3::new(max.x - t - 0.02, door[3], door[0] - jamb),
        Vec3::new(max.x + 0.03, door[3] + jamb, door[1] + jamb),
        Material::PaintGreen,
    );
    let middle = min.z + t / 2.0;
    let mullions = 2;
    let step = (window[1] - window[0]) / (mullions + 1) as f32;
    for i in 0..=mullions + 1 {
        let x = window[0] + step * i as f32;
        kit.shown(
            Vec3::new(x - 0.035, window[2], middle - 0.05),
            Vec3::new(x + 0.035, window[3], middle + 0.05),
            Material::PaintGreen,
        );
    }
    for y in [window[2], window[3]] {
        kit.shown(
            Vec3::new(window[0] - 0.07, y - 0.035, min.z - 0.03),
            Vec3::new(window[1] + 0.07, y + 0.035, middle + 0.08),
            Material::PaintGreen,
        );
    }
    for i in 0..=mullions {
        let from = window[0] + step * i as f32 + 0.035;
        let size = Vec3::new(step - 0.07, window[3] - window[2] - 0.07, 0.02);
        let at = Vec3::new(from + size.x / 2.0, (window[2] + window[3]) / 2.0, middle);
        kit.block(at, 0.0, size, Material::GlassClear, true);
    }
    // Its bulb, over the table, and the lamp over its door, which lights the gate's boards.
    let hook = Vec3::new(10.4, max.y, 6.2);
    kit.bulb(hook, hook.with_y(2.12), 150_000.0, 8.0);
    let over = Vec3::new(max.x, 2.38, (door[0] + door[1]) / 2.0);
    kit.fixture(FixtureKind::TunnelLamp, over, -FRAC_PI_2);
    // On its roof, the light its keeper kept on the gate: without the hut's fuse, the gate goes back to the dark.
    floodlight(
        kit,
        Vec3::new(max.x - 0.05, max.y + 0.42, min.z + 0.12),
        -0.38,
        Vec3::new(16.2, 1.9, 0.0),
        (LampKind::Bulb, 420_000.0, 11.0),
    );
    // The conduit from the board in the hut to those by the gate, along the wall behind them.
    let (y, z) = (2.95, max.z - 0.08);
    kit.conduit(&[
        Vec3::new(min.x + 0.4, max.y, z),
        Vec3::new(min.x + 0.4, y, z),
        Vec3::new(WALL[0] - 0.08, y, z),
        Vec3::new(WALL[0] - 0.08, y, 3.7),
    ]);
    for z in [3.7, 4.65, 5.6] {
        kit.conduit(&[
            Vec3::new(WALL[0] - 0.08, 2.0, z),
            Vec3::new(WALL[0] - 0.08, y, z),
        ]);
    }
    kit.conduit(&[
        Vec3::new(WALL[0] - 0.08, y, 3.7),
        Vec3::new(WALL[0] - 0.08, y, 3.1),
    ]);
}
