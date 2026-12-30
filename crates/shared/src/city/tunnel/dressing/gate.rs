//! What is at the sealed gate besides what the server moves there (see [`crate::gate`]): the furniture of its keeper's
//! hut, and the string of bulbs whoever camped down the side tunnel hung from the line to their camp.

use super::*;
use crate::gate;

/// How far under its hooks the wire of the bulbs hangs, halfway between them, in meters.
const SAG: f32 = 0.24;

impl Dressing {
    /// The hut, its things against the back wall: from the gate, one sees through its door to the board.
    pub(super) fn of_a_gate(seed: u64) -> Self {
        let mut dressing = Self::bare(true, seed);
        let [min, max] = gate::HUT;
        let at = |x: f32, out: f32| Vec3::new(min.x + x, 0.0, max.z - out);
        dressing.furniture(
            FixtureKind::Garages,
            "shelter/bunk 1",
            at(1.5, 0.55),
            FRAC_PI_2,
        );
        dressing.furniture(FixtureKind::BoilerHouse, "booth/table", at(3.7, 0.5), 0.0);
        dressing.furniture(FixtureKind::BoilerHouse, "booth/chair", at(3.6, 1.15), 0.0);
        dressing.furniture(FixtureKind::MilitiaPost, "wardrobe", at(5.3, 0.4), PI);
        let radiator = Vec3::new(min.x + 2.8, 0.1, min.z + 0.24);
        dressing.furniture(
            FixtureKind::PanelBlock,
            "stairwell/radiator 1",
            radiator,
            0.0,
        );
        // Its book, open where the last train was written down, and a glass of tea.
        let top = Vec3::Y * 0.86;
        for (dx, tilt) in [(-0.11, 0.04), (0.11, -0.04)] {
            let shape = PartShape::Box {
                size: Vec3::new(0.21, 0.012, 0.3),
                material: Material::Paper,
                faces: Faces::default(),
                tilt: Vec2::new(0.0, tilt),
                solid: false,
            };
            dressing.part(at(3.6 + dx, 0.62) + top + Vec3::Y * 0.014, 0.0, shape);
        }
        let glass = at(4.05, 0.45) + top + Vec3::Y * 0.05;
        dressing.boxed(glass, Vec3::new(0.06, 0.1, 0.06), Material::Glass);
        dressing
    }
}

/// The string of bulbs, in the world: a wire from hook to hook, a bulb at each and between them.
pub(super) fn festoon(site: &gate::Site) -> Vec<Part> {
    let part = |at: Vec3, yaw: f32, size: Vec3, tilt: f32, material: Material| Part {
        group: 0,
        at,
        yaw,
        shape: PartShape::Box {
            size,
            material,
            faces: Faces::default(),
            tilt: Vec2::new(0.0, tilt),
            solid: false,
        },
    };
    let (hooks, yaw) = (site.festoon(), site.yaw());
    let mut parts = Vec::new();
    let mut bulb = |at: Vec3| {
        let socket = Vec3::new(0.05, 0.08, 0.05);
        parts.push(part(
            at - Vec3::Y * 0.05,
            yaw,
            socket,
            0.0,
            Material::Rubber,
        ));
        let glass = Vec3::new(0.075, 0.1, 0.075);
        parts.push(part(at - Vec3::Y * 0.14, yaw, glass, 0.0, Material::Bulb));
    };
    let sagging = |a: Vec3, b: Vec3| (a + b) / 2.0 - Vec3::Y * SAG;
    hooks.iter().for_each(|&hook| bulb(hook));
    (hooks.windows(2)).for_each(|span| bulb(sagging(span[0], span[1])));
    for &hook in &hooks {
        // Off the ceiling, on a bit of wire.
        let up = super::super::HEIGHT - hook.y + site.floor();
        let wire = Vec3::new(0.014, up, 0.014);
        parts.push(part(
            hook + Vec3::Y * up / 2.0,
            yaw,
            wire,
            0.0,
            Material::Rubber,
        ));
        parts.push(Part {
            group: 0,
            at: hook - Vec3::Y * 0.32,
            yaw,
            shape: PartShape::Lamp {
                kind: LampKind::Bulb,
                intensity: 45_000.0,
                range: 5.5,
                flicker: false,
            },
        });
    }
    for span in hooks.windows(2) {
        let low = sagging(span[0], span[1]);
        for (a, b) in [(span[0], low), (low, span[1])] {
            let along = b - a;
            let slope = along.y.atan2(along.xz().length());
            let wire = Vec3::new(along.length(), 0.018, 0.018);
            parts.push(part((a + b) / 2.0, yaw, wire, slope, Material::Rubber));
        }
    }
    parts
}
