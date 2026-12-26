//! The geometry of a splat: which of the triangles drawn where a spray lands it covers, cut to its
//! square, and where its texture goes on them. Plain functions of the world's triangles.

use bevy::prelude::*;

/// How far before and after where the server saw the spray land a drawn surface is looked for, in
/// meters: what it collides with is simpler than what is drawn.
pub(super) const DEPTH: f32 = 0.6;
/// How far behind the first surface it meets a splat still paints, in meters: it wraps round
/// corners and bumps, but never reaches the far side of a wall.
pub(super) const THICKNESS: f32 = 0.15;

/// A spray landing: through `center` along `direction` (a unit vector), painting a square `size`
/// meters wide across it, turned by its own `across` axes.
#[derive(Clone, Copy, Debug)]
pub(in crate::game) struct Spray {
    pub center: Vec3,
    pub direction: Vec3,
    pub across: (Vec3, Vec3),
    pub size: f32,
}

impl Spray {
    /// A spray through `center` along `direction`, its square turned by `spin` radians round it.
    pub fn new(center: Vec3, direction: Vec3, size: f32, spin: f32) -> Self {
        let direction = direction.normalize_or(Vec3::NEG_Y);
        let (u, v) = direction.any_orthonormal_pair();
        let turn = Quat::from_axis_angle(direction, spin);
        Self {
            center,
            direction,
            across: (turn * u, turn * v),
            size,
        }
    }

    /// Where `p` is on the square (its middle is 0, its sides ±half the size) and how deep along the
    /// spray from its center.
    fn local(&self, p: Vec3) -> Vec3 {
        let d = p - self.center;
        Vec3::new(
            d.dot(self.across.0),
            d.dot(self.across.1),
            d.dot(self.direction),
        )
    }

    /// Whether a triangle may be painted at all: near enough to the square.
    fn near(&self, corners: &[Vec3; 3]) -> bool {
        let reach = Vec3::new(self.size / 2.0, self.size / 2.0, DEPTH + THICKNESS);
        let local = corners.map(|p| self.local(p));
        let (min, max) = (
            local[0].min(local[1]).min(local[2]),
            local[0].max(local[1]).max(local[2]),
        );
        min.cmple(reach).all() && max.cmpge(-reach).all()
    }
}

/// A drawn triangle in the world, and what it moves with (a bone, or nothing of its own).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Drawn<T> {
    pub corners: [Vec3; 3],
    pub with: T,
}

impl<T> Drawn<T> {
    /// Its normal, from its winding (counter-clockwise from the front).
    fn normal(&self) -> Vec3 {
        let [a, b, c] = self.corners;
        (b - a).cross(c - a).normalize_or_zero()
    }

    fn faces(&self, direction: Vec3) -> bool {
        self.normal().dot(direction) < 0.0
    }
}

/// The first surface facing the spray that its middle line meets, within [`DEPTH`] of where it
/// landed: how deep along it, and what that triangle moves with. `None` if the spray's middle meets
/// nothing drawn: then it paints nothing, rather than the air.
pub(super) fn first_surface<T: Copy>(spray: &Spray, drawn: &[Drawn<T>]) -> Option<(f32, T)> {
    let origin = spray.center - spray.direction * DEPTH;
    drawn
        .iter()
        .filter(|triangle| triangle.faces(spray.direction))
        .filter_map(|triangle| {
            let t = ray_hit(origin, spray.direction, triangle.corners)?;
            (t <= 2.0 * DEPTH).then_some((t - DEPTH, triangle.with))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

/// How far along the line from `origin` along `direction` it meets the triangle, if it does
/// (Möller–Trumbore, from either side).
fn ray_hit(origin: Vec3, direction: Vec3, [a, b, c]: [Vec3; 3]) -> Option<f32> {
    let (ab, ac) = (b - a, c - a);
    let p = direction.cross(ac);
    let determinant = ab.dot(p);
    if determinant.abs() < 1e-9 {
        return None;
    }
    let inverse = 1.0 / determinant;
    let s = origin - a;
    let u = s.dot(p) * inverse;
    let q = s.cross(ab);
    let v = direction.dot(q) * inverse;
    let t = ac.dot(q) * inverse;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t >= 0.0).then_some(t)
}

/// A corner of a painted triangle: where it is, its texture's coordinates and the surface's normal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Corner {
    pub position: Vec3,
    pub uv: Vec2,
    pub normal: Vec3,
}

/// The pieces of the triangles moving with `with` that the splat covers: facing the spray, at most
/// [`THICKNESS`] behind the surface `depth` deep along it, cut to its square, lifted `lift` meters
/// off them.
pub(super) fn covered<T: Copy + PartialEq>(
    spray: &Spray,
    drawn: &[Drawn<T>],
    depth: f32,
    with: T,
    lift: f32,
) -> Vec<[Corner; 3]> {
    let half = spray.size / 2.0;
    let mut pieces = Vec::new();
    for triangle in drawn {
        if triangle.with != with
            || !triangle.faces(spray.direction)
            || !spray.near(&triangle.corners)
        {
            continue;
        }
        let mut polygon: Vec<(Vec3, Vec3)> = triangle
            .corners
            .iter()
            .map(|&p| (p, spray.local(p)))
            .collect();
        // Cut along each side of the square: x and y each between -half and half.
        for (axis, sign) in [(0, 1.0), (0, -1.0), (1, 1.0), (1, -1.0)] {
            polygon = clipped(&polygon, |local: Vec3| half - sign * local[axis]);
            if polygon.len() < 3 {
                break;
            }
        }
        let deep = polygon.iter().map(|(_, local)| local.z);
        let (nearest, farthest) = deep.fold((f32::MAX, f32::MIN), |(a, b), z| (a.min(z), b.max(z)));
        if polygon.len() < 3 || farthest < depth - THICKNESS || nearest > depth + THICKNESS {
            continue;
        }
        let normal = triangle.normal();
        let corner = |&(position, local): &(Vec3, Vec3)| Corner {
            position: position + normal * lift,
            uv: Vec2::new(local.x / spray.size + 0.5, local.y / spray.size + 0.5),
            normal,
        };
        for k in 1..polygon.len() - 1 {
            pieces.push([
                corner(&polygon[0]),
                corner(&polygon[k]),
                corner(&polygon[k + 1]),
            ]);
        }
    }
    pieces
}

/// The part of a polygon where `inside` is positive (Sutherland–Hodgman), each corner with its
/// place on the square.
fn clipped(polygon: &[(Vec3, Vec3)], inside: impl Fn(Vec3) -> f32) -> Vec<(Vec3, Vec3)> {
    let mut out = Vec::with_capacity(polygon.len() + 1);
    for (i, &current) in polygon.iter().enumerate() {
        let next = polygon[(i + 1) % polygon.len()];
        let (a, b) = (inside(current.1), inside(next.1));
        if a >= 0.0 {
            out.push(current);
        }
        if (a >= 0.0) != (b >= 0.0) {
            let t = a / (a - b);
            out.push((current.0.lerp(next.0, t), current.1.lerp(next.1, t)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wall facing `+z` at z = 0, two triangles 4 m wide, standing on `with`.
    fn wall<T: Copy>(with: T) -> Vec<Drawn<T>> {
        let (a, b, c, d) = (
            Vec3::new(-2.0, 0.0, 0.0),
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::new(2.0, 4.0, 0.0),
            Vec3::new(-2.0, 4.0, 0.0),
        );
        vec![
            Drawn {
                corners: [a, b, c],
                with,
            },
            Drawn {
                corners: [a, c, d],
                with,
            },
        ]
    }

    #[test]
    fn a_splat_lies_on_the_drawn_surface_not_where_the_spray_was_stopped() {
        let drawn = wall(());
        // The collider stood 30 cm in front of the wall: the splat goes onto the wall.
        let spray = Spray::new(Vec3::new(0.0, 2.0, 0.3), Vec3::NEG_Z, 0.5, 0.4);
        let (depth, ()) = first_surface(&spray, &drawn).unwrap();
        assert!((depth - 0.3).abs() < 1e-4, "{depth}");
        let pieces = covered(&spray, &drawn, depth, (), 0.01);
        assert!(!pieces.is_empty());
        let area: f32 = pieces
            .iter()
            .map(|[a, b, c]| {
                (b.position - a.position)
                    .cross(c.position - a.position)
                    .length()
                    / 2.0
            })
            .sum();
        assert!((area - 0.25).abs() < 1e-3, "the whole square: {area}");
        for corner in pieces.iter().flatten() {
            assert!((corner.position.z - 0.01).abs() < 1e-4, "{corner:?}");
            assert!(
                corner.uv.cmpge(Vec2::ZERO - 1e-4).all() && corner.uv.cmple(Vec2::ONE + 1e-4).all()
            );
        }
    }

    #[test]
    fn nothing_drawn_there_nothing_painted() {
        let drawn = wall(());
        // Beside the wall, and in front of it but too far.
        let beside = Spray::new(Vec3::new(5.0, 2.0, 0.0), Vec3::NEG_Z, 0.5, 0.0);
        assert_eq!(first_surface(&beside, &drawn), None);
        let far = Spray::new(Vec3::new(0.0, 2.0, DEPTH + 0.2), Vec3::NEG_Z, 0.5, 0.0);
        assert_eq!(first_surface(&far, &drawn), None);
        // From behind, it meets the wall's back, which isn't drawn.
        let behind = Spray::new(Vec3::new(0.0, 2.0, -0.1), Vec3::Z, 0.5, 0.0);
        assert_eq!(first_surface(&behind, &drawn), None);
    }

    #[test]
    fn a_splat_on_an_edge_is_cut_there_and_paints_only_its_bone() {
        let mut drawn = wall(1);
        drawn.extend(wall(2).into_iter().map(|mut triangle| {
            triangle.corners = triangle.corners.map(|p| p + Vec3::Z * 0.05);
            triangle
        }));
        // At the wall's corner: only a quarter of the square is on it.
        let spray = Spray::new(Vec3::new(2.0, 4.0, 0.0), Vec3::NEG_Z, 0.5, 0.0);
        let (depth, bone) = first_surface(&spray, &drawn).unwrap();
        assert_eq!(bone, 2, "the nearest surface");
        let pieces = covered(&spray, &drawn, depth, bone, 0.0);
        let area: f32 = pieces
            .iter()
            .map(|[a, b, c]| {
                (b.position - a.position)
                    .cross(c.position - a.position)
                    .length()
                    / 2.0
            })
            .sum();
        assert!((area - 0.0625).abs() < 1e-3, "{area}");
        assert!(
            pieces
                .iter()
                .flatten()
                .all(|c| (c.position.z - 0.05).abs() < 1e-4)
        );
    }
}
