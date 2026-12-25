//! The shell of a tunnel: its standard profile swept along a [`Stretch`]. The same pieces give
//! what is drawn and what collides, so the walls players bump into are the walls they see.
//!
//! The profile (see [`super::HALF_WIDTH`] and the constants beside it) is a flat floor, two
//! upright walls, two chamfers and a flat ceiling. Bodies only meet upright boxes (see
//! [`crate::arena::Arena`]), so the colliders are the floor, the walls and the ceiling, each a box
//! per straight piece of the stretch: the chamfers are out of reach above heads, and drawn only.

use bevy::math::{Vec2, Vec3};

use super::stretch::{Stretch, heading};
use super::{CHAMFER, HALF_WIDTH, HEIGHT, LINING, SPRING};
use crate::city::Material;

/// The largest turn of one straight piece of a bent shell, in radians: smooth enough to look
/// round, and the boxes of the pieces stray at most a few centimeters from the curve.
pub const MAX_TURN: f32 = 5.0 * core::f32::consts::PI / 180.0;

/// What the floor of a tunnel is made of.
pub const FLOOR: Material = Material::ConcreteDark;

/// A box of the shell, in the world: its middle, its size along its own sides, and its yaw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    pub center: Vec3,
    pub size: Vec3,
    pub yaw: f32,
}

/// The shell of a stretch of tunnel: the faces drawn, and the boxes that collide.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shell {
    pub faces: Vec<(Material, [Vec3; 4])>,
    pub blocks: Vec<Block>,
}

/// The inside of the profile, from the foot of the left wall round to the foot of the right one:
/// `(side, up)`, `side` to the right of the path.
pub const PROFILE: [Vec2; 6] = [
    Vec2::new(-HALF_WIDTH, 0.0),
    Vec2::new(-HALF_WIDTH, SPRING),
    Vec2::new(-HALF_WIDTH + CHAMFER, HEIGHT),
    Vec2::new(HALF_WIDTH - CHAMFER, HEIGHT),
    Vec2::new(HALF_WIDTH, SPRING),
    Vec2::new(HALF_WIDTH, 0.0),
];

/// The outside of the shell facing each point of [`PROFILE`] across the lining: the end of a
/// shell is drawn between the two, a ring around its opening.
fn outline() -> [Vec2; 6] {
    let (w, h) = (HALF_WIDTH + LINING, HEIGHT + LINING);
    [
        Vec2::new(-w, -LINING),
        Vec2::new(-w, SPRING),
        Vec2::new(-w, h),
        Vec2::new(w, h),
        Vec2::new(w, SPRING),
        Vec2::new(w, -LINING),
    ]
}

/// The yaw of a direction on the ground plane.
fn yaw_of(direction: Vec3) -> f32 {
    (-direction.z).atan2(direction.x)
}

/// The quad `corners` turned so that its front (counter-clockwise) faces along `front`.
pub(super) fn facing(corners: [Vec3; 4], front: Vec3) -> [Vec3; 4] {
    let [a, b, c, d] = corners;
    if (b - a).cross(c - a).dot(front) >= 0.0 {
        corners
    } else {
        [d, c, b, a]
    }
}

/// The shell of `stretch`, its walls and ceiling of `lining`.
pub fn shell(stretch: &Stretch, lining: Material) -> Shell {
    let mut shell = Shell::default();
    let pieces = stretch.pieces(MAX_TURN);
    let step = stretch.length / pieces as f32;
    let outer = outline();
    let at = |s: f32, p: Vec2| stretch.beside(s, p.x, p.y);
    let axis = |s: f32| stretch.beside(s, 0.0, HEIGHT / 2.0);
    for i in 0..pieces {
        let (s0, s1) = (step * i as f32, step * (i + 1) as f32);
        let middle = axis((s0 + s1) / 2.0);
        // The inside: the floor and every side of the profile, facing the middle of the tunnel.
        for pair in PROFILE.windows(2) {
            let quad = [
                at(s0, pair[0]),
                at(s1, pair[0]),
                at(s1, pair[1]),
                at(s0, pair[1]),
            ];
            let mid = quad.iter().copied().sum::<Vec3>() / 4.0;
            shell.faces.push((lining, facing(quad, middle - mid)));
        }
        let floor = [
            at(s0, PROFILE[0]),
            at(s1, PROFILE[0]),
            at(s1, PROFILE[5]),
            at(s0, PROFILE[5]),
        ];
        shell.faces.push((FLOOR, facing(floor, Vec3::Y)));
        // The outside, seen from beyond the tunnel (an editor, a cut in the ground).
        for pair in outer[..4].windows(2).chain(outer[2..].windows(2)) {
            let quad = [
                at(s0, pair[0]),
                at(s1, pair[0]),
                at(s1, pair[1]),
                at(s0, pair[1]),
            ];
            let mid = quad.iter().copied().sum::<Vec3>() / 4.0;
            shell
                .faces
                .push((Material::Concrete, facing(quad, mid - middle)));
        }
        shell
            .blocks
            .extend(blocks(stretch, s0, s1, i == 0, i + 1 == pieces));
    }
    // The ends: a ring around the opening, seen from outside the shell.
    for (s, out) in [
        (0.0, -heading(stretch.yaw)),
        (stretch.length, heading(stretch.yaw + stretch.bend)),
    ] {
        for k in 0..PROFILE.len() {
            let next = (k + 1) % PROFILE.len();
            let quad = [
                at(s, PROFILE[k]),
                at(s, PROFILE[next]),
                at(s, outer[next]),
                at(s, outer[k]),
            ];
            shell.faces.push((Material::Concrete, facing(quad, out)));
        }
    }
    shell.faces.extend(ribs(stretch, lining));
    shell
}

/// How deep a rib stands out of the lining, and half its width along the tunnel.
const RIB: f32 = 0.16;
const HALF_RIB: f32 = 0.24;

/// The arches that hold the lining, five meters or so apart, halfway between the lamps the modules
/// hang every ten: a bare shell says nothing of how fast one goes. Drawn only, thinner than what
/// the wall lamps and the cables stand out by.
fn ribs(stretch: &Stretch, lining: Material) -> Vec<(Material, [Vec3; 4])> {
    let material = match lining {
        Material::ConcreteDark => Material::Concrete,
        _ => Material::ConcreteDark,
    };
    let count = 2 * (stretch.length / 10.0).round() as usize;
    let apart = stretch.length / count.max(1) as f32;
    // The profile moved in by the rib's depth, the slanted sides along their own normal.
    let slant = RIB * (core::f32::consts::FRAC_PI_8).tan();
    let inner = PROFILE.map(|p| match (p.y == 0.0, p.y == HEIGHT) {
        (true, _) => Vec2::new(p.x - RIB * p.x.signum(), 0.0),
        (_, true) => Vec2::new(p.x - slant * p.x.signum(), HEIGHT - RIB),
        _ => Vec2::new(p.x - RIB * p.x.signum(), p.y - slant),
    });
    let mut faces = Vec::new();
    for i in 0..count {
        let middle = apart * (i as f32 + 0.5);
        let (s0, s1) = (middle - HALF_RIB, middle + HALF_RIB);
        let at = |s: f32, p: Vec2| stretch.beside(s, p.x, p.y);
        let axis = stretch.beside(middle, 0.0, HEIGHT / 2.0);
        let ahead = heading(stretch.yaw_at(middle));
        for k in 0..PROFILE.len() - 1 {
            let (a, b) = (inner[k], inner[k + 1]);
            let front = [at(s0, a), at(s1, a), at(s1, b), at(s0, b)];
            let mid = front.iter().copied().sum::<Vec3>() / 4.0;
            faces.push((material, facing(front, axis - mid)));
            for (s, out) in [(s0, -ahead), (s1, ahead)] {
                let side = [at(s, a), at(s, b), at(s, PROFILE[k + 1]), at(s, PROFILE[k])];
                faces.push((material, facing(side, out)));
            }
        }
    }
    faces
}

/// The boxes of the piece of shell from `s0` to `s1`: both walls, the floor and the ceiling.
/// Where it meets the next piece, a wall is made longer by what its thickness needs to close the
/// corner the turn opens; at the ends of the shell, nothing reaches past it (but the thickness of
/// a bent piece, by a few centimeters).
fn blocks(stretch: &Stretch, s0: f32, s1: f32, first: bool, last: bool) -> [Block; 4] {
    let turn = (stretch.yaw_at(s1) - stretch.yaw_at(s0)).abs();
    let corner = LINING * (turn / 2.0).tan() + 0.01;
    let (before, after) = (
        if first { 0.0 } else { corner },
        if last { 0.0 } else { corner },
    );
    let tall = HEIGHT + 2.0 * LINING;
    let wall = |side: f32| {
        let a = stretch.beside(s0, side * HALF_WIDTH, 0.0);
        let b = stretch.beside(s1, side * HALF_WIDTH, 0.0);
        let along = (b - a).normalize_or(heading(stretch.yaw_at(s0)));
        // Away from the middle of the tunnel.
        let out = Vec3::new(-along.z, 0.0, along.x) * side;
        let middle = (a + b) / 2.0 + along * (after - before) / 2.0 + out * LINING / 2.0;
        Block {
            center: middle + Vec3::Y * (HEIGHT / 2.0),
            size: Vec3::new(a.distance(b) + before + after, tall, LINING),
            yaw: yaw_of(along),
        }
    };
    // Floor and ceiling: as long as the outer side of the piece, whose corners they cover, and
    // as wide as the shell and the bulge of the curve between its ends.
    let (a, b) = (stretch.point(s0), stretch.point(s1));
    let along = (b - a).normalize_or(heading(stretch.yaw_at(s0)));
    let reach = HALF_WIDTH + LINING;
    let (length, bulge) = match stretch.radius() {
        Some(radius) => {
            let r = radius.abs();
            (
                2.0 * (r + reach) * (turn / 2.0).sin(),
                r * (1.0 - (turn / 2.0).cos()),
            )
        }
        None => (a.distance(b), 0.0),
    };
    // At an end of a bent shell, square to the end instead, flush with it, and longer by what
    // reaches the next piece's outer corner: a slab along the chord would cut past the end by
    // its width and the turn.
    let (center, yaw, length) = match (first, last, stretch.is_straight()) {
        (true, false, false) => {
            let along = heading(stretch.yaw_at(s0));
            let long = a.distance(b) + 2.0 * reach * turn.tan() + 0.05;
            (a + along * long / 2.0, yaw_of(along), long)
        }
        (false, true, false) => {
            let along = heading(stretch.yaw_at(s1));
            let long = a.distance(b) + 2.0 * reach * turn.tan() + 0.05;
            (b - along * long / 2.0, yaw_of(along), long)
        }
        _ => ((a + b) / 2.0, yaw_of(along), length),
    };
    let slab = |y: f32| Block {
        center: center + Vec3::Y * y,
        size: Vec3::new(length, LINING, 2.0 * (reach + bulge)),
        yaw,
    };
    [
        wall(-1.0),
        wall(1.0),
        slab(-LINING / 2.0),
        slab(HEIGHT + LINING / 2.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f32::consts::FRAC_PI_2;

    fn bend(radius: f32, turn: f32) -> Stretch {
        Stretch {
            start: Vec3::ZERO,
            yaw: 0.0,
            length: radius * turn.abs(),
            bend: turn,
        }
    }

    #[test]
    fn a_straight_shell_is_one_piece_of_four_boxes() {
        let straight = Stretch {
            start: Vec3::ZERO,
            yaw: 0.0,
            length: 20.0,
            bend: 0.0,
        };
        let shell = shell(&straight, Material::Concrete);
        assert_eq!(shell.blocks.len(), 4);
        let walls = &shell.blocks[..2];
        for (wall, side) in walls.iter().zip([-1.0, 1.0]) {
            assert!((wall.size.x - 20.0).abs() < 1e-4);
            // Its inside face is on the profile.
            let inside = wall.center.z - side * LINING / 2.0;
            assert!((inside - side * HALF_WIDTH).abs() < 1e-4, "{wall:?}");
        }
    }

    #[test]
    fn every_face_of_the_inside_looks_into_the_tunnel() {
        let stretch = bend(30.0, FRAC_PI_2);
        let shell = shell(&stretch, Material::TileWhite);
        let inside: Vec<_> = shell
            .faces
            .iter()
            .filter(|(m, _)| *m == Material::TileWhite)
            .collect();
        assert_eq!(inside.len(), 5 * stretch.pieces(MAX_TURN));
        for (_, [a, b, c, d]) in inside {
            let normal = (*b - *a).cross(*c - *a);
            let mid = (*a + *b + *c + *d) / 4.0;
            // The nearest point of the axis, roughly: the middle of the profile there.
            let s = (0..=200)
                .map(|i| stretch.length * i as f32 / 200.0)
                .min_by(|x, y| {
                    let dx = stretch.point(*x).with_y(0.0).distance(mid.with_y(0.0));
                    let dy = stretch.point(*y).with_y(0.0).distance(mid.with_y(0.0));
                    dx.total_cmp(&dy)
                })
                .unwrap();
            let axis = stretch.beside(s, 0.0, HEIGHT / 2.0);
            assert!(normal.dot(axis - mid) > 0.0, "a face at {mid} looks away");
        }
    }

    #[test]
    fn the_walls_of_a_bend_follow_its_curve_without_a_gap() {
        for turn in [FRAC_PI_2, -FRAC_PI_2, FRAC_PI_2 / 2.0] {
            let stretch = bend(30.0, turn);
            let shell = shell(&stretch, Material::Concrete);
            let pieces = stretch.pieces(MAX_TURN);
            // Every point a little behind both walls' insides, all along, is in a wall box (the
            // insides are the chords of the curve, a few centimeters off it).
            for side in [-1.0_f32, 1.0] {
                // From 5 cm in: at the very ends, a box is square to its chord, not to the path,
                // a few millimeters off it, where the next module's wall goes on.
                for i in 0..=400 {
                    let s = 0.05 + (stretch.length - 0.1) * i as f32 / 400.0;
                    let p = stretch.beside(s, side * (HALF_WIDTH + 0.06), 1.0);
                    let inside_a_wall = shell.blocks.iter().any(|block| {
                        let local = crate::city::turn_by(
                            Vec2::new(p.x - block.center.x, p.z - block.center.z),
                            -block.yaw,
                        );
                        local.x.abs() <= block.size.x / 2.0 + 1e-3
                            && local.y.abs() <= block.size.z / 2.0 + 1e-3
                            && block.size.y > 1.0
                            && block.size.z <= LINING + 1e-3
                    });
                    assert!(
                        inside_a_wall,
                        "a gap at {s} m on side {side} ({pieces} pieces)"
                    );
                }
            }
        }
    }
}
