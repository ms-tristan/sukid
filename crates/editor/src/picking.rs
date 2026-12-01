//! What the mouse points at: the ground under it, and what stands there.

use bevy::math::{Quat, Vec2, Vec3, Vec3Swizzles};
use bevy::prelude::Ray3d;
use sukid_shared::city::{Element, turn_by};
use sukid_shared::terrain::Terrain;

use crate::document::{Document, Selection};
use crate::footprint;

/// How far the mouse can point, in meters.
const FAR: f32 = 3_000.0;

/// Where the ray meets the ground: the terrain, or the flat ground at height 0.
pub fn ground_hit(terrain: Option<&Terrain>, ray: Ray3d) -> Option<Vec3> {
    let height = |p: Vec3| terrain.map_or(0.0, |t| t.height_at(p.xz()));
    let at = |t: f32| ray.origin + *ray.direction * t;
    if ray.origin.y < height(ray.origin) {
        return None;
    }
    let step = terrain.map_or(FAR, |t| (t.cell() * 0.5).clamp(0.5, 2.0));
    let (mut before, mut t) = (0.0, 0.0);
    while t <= FAR {
        let p = at(t);
        if p.y <= height(p) {
            // Somewhere between the last two samples: closer and closer.
            let (mut low, mut high) = (before, t);
            for _ in 0..24 {
                let middle = (low + high) / 2.0;
                let p = at(middle);
                if p.y <= height(p) {
                    high = middle;
                } else {
                    low = middle;
                }
            }
            let hit = at(high);
            return Some(hit.with_y(height(hit)));
        }
        before = t;
        t += step;
    }
    None
}

/// The distance along the ray at which it enters a sphere.
fn sphere_hit(ray: Ray3d, center: Vec3, radius: f32) -> Option<f32> {
    let to_center = center - ray.origin;
    let along = to_center.dot(*ray.direction);
    let closest = to_center.length_squared() - along * along;
    let inside = radius * radius - closest;
    if inside < 0.0 {
        return None;
    }
    let t = along - inside.sqrt();
    (t >= 0.0 || along >= 0.0).then_some(t.max(0.0))
}

/// Where the ray enters and leaves a box around `center`, `half` its size along its sides, turned
/// by `yaw` around the vertical axis: the distances along the ray.
fn box_hit(ray: Ray3d, center: Vec3, half: Vec3, yaw: f32) -> Option<(f32, f32)> {
    let unturn = Quat::from_rotation_y(-yaw);
    let origin = unturn * (ray.origin - center);
    let direction = unturn * *ray.direction;
    let (mut enter, mut leave) = (f32::NEG_INFINITY, f32::INFINITY);
    for axis in 0..3 {
        let (o, d, h) = (origin[axis], direction[axis], half[axis]);
        if d.abs() < 1e-9 {
            if o.abs() > h {
                return None;
            }
            continue;
        }
        let (a, b) = ((-h - o) / d, (h - o) / d);
        enter = enter.max(a.min(b));
        leave = leave.min(a.max(b));
    }
    (leave >= enter.max(0.0)).then_some((enter.max(0.0), leave))
}

/// The box around an element that is picked in space, as [`box_hit`] takes it, and whether the
/// game draws it: the parts of the map, and its fixtures.
fn element_box(document: &Document, element: &Element) -> Option<(Vec3, Vec3, f32, bool)> {
    match element {
        Element::Part(part) => {
            let (center, half, yaw) = part.bounds();
            Some((center, half, yaw, part.shape.is_drawn()))
        }
        Element::Fixture(fixture) => {
            let layout = fixture.kind.layout();
            let middle = (layout.min + layout.max) / 2.0;
            let flat = fixture.at + turn_by(middle.xz(), fixture.yaw);
            let base = document.ground(fixture.at) + fixture.height;
            let center = Vec3::new(flat.x, base + middle.y, flat.y);
            Some((center, (layout.max - layout.min) / 2.0, fixture.yaw, true))
        }
        _ => None,
    }
}

/// The part or fixture the ray meets first. A drawn one inside an undrawn one (a swing inside
/// the box that stops bodies around it) wins over it: the undrawn one is taken where nothing
/// drawn is inside it.
fn first_in_space(document: &Document, ray: Ray3d) -> Option<Selection> {
    let hits: Vec<(f32, f32, Selection, bool)> = document
        .elements()
        .filter_map(|(selection, element)| {
            let (center, half, yaw, drawn) = element_box(document, element)?;
            let (enter, leave) = box_hit(ray, center, half, yaw)?;
            Some((enter, leave, selection, drawn))
        })
        .collect();
    let nearest = hits.iter().min_by(|a, b| a.0.total_cmp(&b.0))?;
    if nearest.3 {
        return Some(nearest.2);
    }
    hits.iter()
        .filter(|hit| hit.3 && hit.0 <= nearest.1)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(Some(nearest.2), |hit| Some(hit.2))
}

/// What the ray points at: first the small things (props, creatures, spawn points), the closest
/// one; then the parts and the fixtures it meets in space; otherwise the smallest element whose
/// footprint is under the ground hit.
pub fn pick(document: &Document, ray: Ray3d, ground: Option<Vec3>) -> Option<Selection> {
    let mut best: Option<(f32, Selection)> = None;
    let mut consider = |t: Option<f32>, selection: Selection| {
        if let Some(t) = t
            && best.is_none_or(|(nearest, _)| t < nearest)
        {
            best = Some((t, selection));
        }
    };
    for (id, prop) in document.props() {
        let radius = prop.kind.definition().shape.bounding_radius().max(0.35) * prop.pose.scale;
        consider(sphere_hit(ray, prop.pose.position, radius), id);
    }
    for (id, creature) in document.creatures() {
        let feet = document.on_ground(creature.at());
        consider(sphere_hit(ray, feet + Vec3::Y * 0.5, 0.8), id);
    }
    for (id, spawn) in document.spawns() {
        consider(sphere_hit(ray, spawn.position + Vec3::Y, 0.9), id);
    }
    if let Some((_, selection)) = best {
        return Some(selection);
    }
    if let Some(selection) = first_in_space(document, ray) {
        return Some(selection);
    }
    let point = ground?.xz();
    document
        .elements()
        // Parts are only taken where the ray meets them: under a floor are the rooms below.
        .filter(|(_, element)| !matches!(element, Element::Part(_)))
        .filter_map(|(id, element)| Some((id, footprint::of(element)?)))
        .filter(|(_, footprint)| footprint.distance(point) <= 0.0)
        .min_by(|(_, a), (_, b)| a.area().total_cmp(&b.area()))
        .map(|(id, _)| id)
}

/// Everything whose place is inside a rectangle of the screen. `project` says where a point of the
/// world is on screen. Landmarks have no place and are never picked.
pub fn inside_box(
    document: &Document,
    project: &dyn Fn(Vec3) -> Option<Vec2>,
    min: Vec2,
    max: Vec2,
) -> Vec<Selection> {
    document
        .everything()
        .into_iter()
        .filter(|&selection| {
            document
                .position(selection)
                .and_then(project)
                .is_some_and(|on_screen| on_screen.cmpge(min).all() && on_screen.cmple(max).all())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::Dir3;

    /// A ray from `origin` towards `target`.
    pub fn ray_towards(origin: Vec3, target: Vec3) -> Option<Ray3d> {
        Some(Ray3d::new(origin, Dir3::new(target - origin).ok()?))
    }

    use sukid_shared::city::{Element, Tree};
    use sukid_shared::props::PropKind;

    fn down(x: f32, z: f32) -> Ray3d {
        Ray3d::new(Vec3::new(x, 50.0, z), Dir3::NEG_Y)
    }

    #[test]
    fn rays_meet_the_flat_ground_and_the_relief() {
        let hit = ground_hit(
            None,
            ray_towards(Vec3::new(0.0, 10.0, 0.0), Vec3::new(10.0, 0.0, 0.0)).unwrap(),
        );
        let hit = hit.unwrap();
        assert!((hit.x - 10.0).abs() < 1e-2 && hit.y.abs() < 1e-4, "{hit}");

        let mut terrain = Terrain::covering(Vec2::splat(40.0), 4.0).unwrap();
        terrain.set_node(10, 10, 5.0);
        let at = terrain.node_position(10, 10);
        let hit = ground_hit(Some(&terrain), down(at.x, at.y)).unwrap();
        assert!((hit.y - 5.0).abs() < 1e-2, "{hit}");
        // Looking up, or from under the ground, there's nothing.
        assert_eq!(ground_hit(None, Ray3d::new(Vec3::Y, Dir3::Y)), None);
        assert_eq!(
            ground_hit(
                Some(&terrain),
                Ray3d::new(Vec3::new(at.x, -1.0, at.y), Dir3::NEG_Y)
            ),
            None
        );
    }

    #[test]
    fn a_sloped_ground_is_hit_where_it_is() {
        let mut terrain = Terrain::covering(Vec2::splat(40.0), 4.0).unwrap();
        for row in 0..terrain.rows() {
            for column in 0..terrain.columns() {
                let x = terrain.node_position(column, row).x;
                terrain.set_node(column, row, (x + 40.0) * 0.1);
            }
        }
        // From the side and above, towards a point of the slope.
        let target = Vec3::new(10.0, terrain.height_at(Vec2::new(10.0, 0.0)), 0.0);
        let ray = ray_towards(Vec3::new(-30.0, 30.0, 0.0), target).unwrap();
        let hit = ground_hit(Some(&terrain), ray).unwrap();
        assert!(hit.distance(target) < 0.05, "{hit} vs {target}");
    }

    #[test]
    fn small_things_win_over_the_ground_under_them() {
        let mut document = Document::blank(Vec2::splat(50.0), false);
        let tree = document.add_element(Element::Tree(Tree {
            at: Vec2::new(5.0, 5.0),
            yaw: 0.0,
            scale: 1.0,
            height: 0.0,
        }));
        let crate_ = document.add_prop(PropKind::Crate, Vec2::new(5.0, 5.0), 0.0);
        let ray = down(5.0, 5.0);
        let ground = ground_hit(None, ray);
        assert_eq!(pick(&document, ray, ground), Some(crate_));
        document.remove(crate_);
        assert_eq!(pick(&document, ray, ground), Some(tree));
        // Nothing where nothing stands.
        let ray = down(30.0, 30.0);
        assert_eq!(pick(&document, ray, ground_hit(None, ray)), None);
    }

    #[test]
    fn a_box_takes_what_is_inside_it_on_screen() {
        let mut document = Document::blank(Vec2::splat(100.0), false);
        let near = document.add_prop(PropKind::Crate, Vec2::new(5.0, 5.0), 0.0);
        let also = document.add_creature(sukid_shared::npc::NpcKind::Cat, Vec2::new(8.0, 2.0), 0.0);
        document.add_prop(PropKind::Crate, Vec2::new(60.0, 60.0), 0.0);
        let tree = document.add_element(Element::Tree(Tree {
            at: Vec2::new(6.0, 8.0),
            yaw: 0.0,
            scale: 1.0,
            height: 0.0,
        }));
        // A view from above: the screen is the ground plane, in decimeters.
        let project = |p: Vec3| Some(Vec2::new(p.x, p.z) * 10.0);
        let picked = inside_box(
            &document,
            &project,
            Vec2::new(0.0, 0.0),
            Vec2::new(100.0, 100.0),
        );
        assert!(picked.contains(&near) && picked.contains(&also) && picked.contains(&tree));
        let other = document.props().nth(1).unwrap().0;
        assert!(!picked.contains(&other), "{picked:?}");
        // The ground has no place, so it is never in a box, however big.
        let ground = document.elements().next().unwrap().0;
        assert!(!picked.contains(&ground));
        let all = inside_box(&document, &project, Vec2::splat(-1e4), Vec2::splat(1e4));
        assert_eq!(all.len(), 5, "{all:?}");
        // Behind the camera: nothing.
        assert!(inside_box(&document, &|_| None, Vec2::splat(-1e4), Vec2::splat(1e4)).is_empty());
    }

    #[test]
    fn rays_meet_turned_boxes_where_they_are() {
        let ray = Ray3d::new(Vec3::new(0.0, 1.0, 10.0), Dir3::NEG_Z);
        // A box 2 m deep along z: met 1 m before its middle, left 1 m after.
        let (enter, leave) = box_hit(ray, Vec3::Y, Vec3::new(0.5, 0.5, 1.0), 0.0).unwrap();
        assert!((enter - 9.0).abs() < 1e-5 && (leave - 11.0).abs() < 1e-5);
        // Turned a quarter, its depth is along x: the ray goes through 1 m of it.
        let (enter, leave) = box_hit(
            ray,
            Vec3::Y,
            Vec3::new(0.5, 0.5, 1.0),
            core::f32::consts::FRAC_PI_2,
        )
        .unwrap();
        assert!((enter - 9.5).abs() < 1e-4 && (leave - 10.5).abs() < 1e-4);
        assert_eq!(
            box_hit(ray, Vec3::new(5.0, 1.0, 0.0), Vec3::splat(0.5), 0.0),
            None
        );
        // Behind the ray: nothing.
        assert_eq!(
            box_hit(ray, Vec3::new(0.0, 1.0, 20.0), Vec3::splat(0.5), 0.0),
            None
        );
    }

    #[test]
    fn parts_are_picked_in_space_and_what_is_drawn_wins_inside_a_collider() {
        use sukid_shared::city::{Material, Part, PartShape};
        let mut document = Document::blank(Vec2::splat(50.0), false);
        let part = |at: Vec3, shape: PartShape| {
            Element::Part(Part {
                group: 0,
                at,
                yaw: 0.0,
                shape,
            })
        };
        let hull = document.add_element(part(
            Vec3::new(-10.0, 1.5, 0.0),
            PartShape::Collider {
                size: Vec3::new(4.0, 3.0, 4.0),
                clip: false,
            },
        ));
        let seat = document.add_element(part(
            Vec3::new(-10.0, 0.6, 0.0),
            PartShape::Box {
                size: Vec3::new(0.6, 0.1, 0.3),
                material: Material::Planks,
                faces: Default::default(),
                tilt: bevy::math::Vec2::ZERO,
                solid: false,
            },
        ));
        // A floor above, and a box under it: a ray from above meets the floor first.
        let floor = document.add_element(part(
            Vec3::new(20.0, 3.0, 0.0),
            PartShape::Box {
                size: Vec3::new(6.0, 0.2, 6.0),
                material: Material::Concrete,
                faces: Default::default(),
                tilt: bevy::math::Vec2::ZERO,
                solid: true,
            },
        ));
        document.add_element(part(
            Vec3::new(20.0, 0.5, 0.0),
            PartShape::Box {
                size: Vec3::ONE,
                material: Material::Concrete,
                faces: Default::default(),
                tilt: bevy::math::Vec2::ZERO,
                solid: true,
            },
        ));
        let towards =
            |target: Vec3| ray_towards(target + Vec3::new(0.0, 2.0, 8.0), target).unwrap();
        assert_eq!(
            pick(&document, towards(Vec3::new(-10.0, 0.6, 0.0)), None),
            Some(seat)
        );
        assert_eq!(
            pick(&document, towards(Vec3::new(-8.5, 2.5, 0.0)), None),
            Some(hull)
        );
        assert_eq!(pick(&document, down(20.0, 0.0), None), Some(floor));
    }

    #[test]
    fn the_smallest_element_under_the_mouse_is_picked() {
        let mut document = Document::blank(Vec2::splat(100.0), false);
        let block = document.add_element(Element::Rooftops(sukid_shared::city::Rooftops {
            x0: -50.0,
            x1: 50.0,
            z0: -50.0,
            z1: 50.0,
            height: 0.0,
        }));
        let tree = document.add_element(Element::Tree(Tree {
            at: Vec2::new(10.0, 10.0),
            yaw: 0.0,
            scale: 1.0,
            height: 0.0,
        }));
        let ray = down(10.0, 10.0);
        assert_eq!(pick(&document, ray, ground_hit(None, ray)), Some(tree));
        let ray = down(20.0, 0.0);
        assert_eq!(pick(&document, ray, ground_hit(None, ray)), Some(block));
    }
}
