//! What the mouse points at: the ground under it, and what stands there.

use bevy::math::{Vec2, Vec3, Vec3Swizzles};
use bevy::prelude::Ray3d;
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

/// What the ray points at: first the small things (props, creatures, spawn points), the closest
/// one; otherwise the smallest element whose footprint is under the ground hit.
pub fn pick(document: &Document, ray: Ray3d, ground: Option<Vec3>) -> Option<Selection> {
    let map = &document.map;
    let mut best: Option<(f32, Selection)> = None;
    let mut consider = |t: Option<f32>, selection: Selection| {
        if let Some(t) = t
            && best.is_none_or(|(nearest, _)| t < nearest)
        {
            best = Some((t, selection));
        }
    };
    for (i, prop) in map.props.iter().enumerate() {
        let radius = prop.kind.definition().shape.bounding_radius().max(0.35);
        consider(sphere_hit(ray, prop.position, radius), Selection::Prop(i));
    }
    for (i, creature) in map.creatures.iter().enumerate() {
        let feet = Vec3::new(creature.at.x, document.ground(creature.at), creature.at.y);
        consider(
            sphere_hit(ray, feet + Vec3::Y * 0.5, 0.8),
            Selection::Creature(i),
        );
    }
    for (i, spawn) in map.spawns.iter().enumerate() {
        consider(sphere_hit(ray, *spawn + Vec3::Y, 0.9), Selection::Spawn(i));
    }
    if let Some((_, selection)) = best {
        return Some(selection);
    }
    let point = ground?.xz();
    map.elements
        .iter()
        .enumerate()
        .filter_map(|(i, element)| Some((i, footprint::of(element)?)))
        .filter(|(_, footprint)| footprint.distance(point) <= 0.0)
        .min_by(|(_, a), (_, b)| a.area().total_cmp(&b.area()))
        .map(|(i, _)| Selection::Element(i))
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
        assert!(!picked.contains(&Selection::Prop(1)), "{picked:?}");
        // The ground has no place, so it is never in a box, however big.
        assert!(!picked.contains(&Selection::Element(0)));
        let all = inside_box(&document, &project, Vec2::splat(-1e4), Vec2::splat(1e4));
        assert_eq!(all.len(), 5, "{all:?}");
        // Behind the camera: nothing.
        assert!(inside_box(&document, &|_| None, Vec2::splat(-1e4), Vec2::splat(1e4)).is_empty());
    }

    #[test]
    fn the_smallest_element_under_the_mouse_is_picked() {
        let mut document = Document::blank(Vec2::splat(100.0), false);
        let block = document.add_element(Element::Rooftops(sukid_shared::city::Rooftops {
            x0: -50.0,
            x1: 50.0,
            z0: -50.0,
            z1: 50.0,
        }));
        let tree = document.add_element(Element::Tree(Tree {
            at: Vec2::new(10.0, 10.0),
            yaw: 0.0,
            scale: 1.0,
        }));
        let ray = down(10.0, 10.0);
        assert_eq!(pick(&document, ray, ground_hit(None, ray)), Some(tree));
        let ray = down(20.0, 0.0);
        assert_eq!(pick(&document, ray, ground_hit(None, ray)), Some(block));
    }
}
