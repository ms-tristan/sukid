//! Several things at once: what multi-select does to the document.
//!
//! Each operation takes the selected things as a slice and does to every one of them what the
//! single-item operation of [`super::items`] does to one, so the two never disagree.

use bevy::math::{Quat, Vec2, Vec3, Vec3Swizzles};

use super::items::{rotate_element, translate_element};
use super::{Copied, Document, Selection, Turns};
use crate::footprint;

impl Document {
    /// Everything that has a place on the map, which is everything but the landmarks.
    pub fn everything(&self) -> Vec<Selection> {
        let map = &self.map;
        (0..map.elements.len())
            .map(Selection::Element)
            .chain((0..map.props.len()).map(Selection::Prop))
            .chain((0..map.creatures.len()).map(Selection::Creature))
            .chain((0..map.spawns.len()).map(Selection::Spawn))
            .filter(|&item| self.position(item).is_some())
            .collect()
    }

    /// The middle of some things, at ground level. `None` if none of them has a place.
    pub fn centroid(&self, items: &[Selection]) -> Option<Vec3> {
        let places: Vec<Vec3> = items
            .iter()
            .filter_map(|&item| self.position(item))
            .collect();
        (!places.is_empty()).then(|| places.iter().sum::<Vec3>() / places.len() as f32)
    }

    /// A sphere around some things: its middle, and its radius in meters (at least what is
    /// needed to see the biggest of them whole). `None` if none of them has a place.
    pub fn bounds(&self, items: &[Selection]) -> Option<(Vec3, f32)> {
        let middle = self.centroid(items)?;
        let radius = items
            .iter()
            .filter_map(|&item| {
                let at = self.position(item)?;
                let reach = self
                    .footprint(item)
                    .map_or(0.0, |footprint| footprint.radius());
                Some(at.distance(middle) + reach)
            })
            .fold(0.0, f32::max);
        Some((middle, radius))
    }

    /// Moves all of them on the ground plane.
    pub fn translate_many(&mut self, items: &[Selection], by: Vec2) {
        for &item in items {
            self.translate(item, by);
        }
    }

    /// Lifts the props among them by `dy` meters, never below the ground. Returns how many moved.
    pub fn lift_many(&mut self, items: &[Selection], dy: f32) -> usize {
        let mut moved = 0;
        for &item in items {
            let Selection::Prop(i) = item else {
                continue;
            };
            let Some(prop) = self.map.props.get(i) else {
                continue;
            };
            let at = prop.position.xz();
            let y = (prop.position.y + dy).max(self.ground(at));
            self.set_height(item, y);
            moved += 1;
        }
        moved
    }

    /// Turns what can turn among them by `angle` radians round the point `about` of the ground
    /// plane: everything with a yaw turns and moves, spawn points only move, and the rows of houses
    /// (laid out along the axes) stay. Returns how many moved.
    pub fn rotate_many(&mut self, items: &[Selection], about: Vec2, angle: f32) -> usize {
        let turn = Quat::from_rotation_y(angle);
        let orbit = |p: Vec2| {
            let offset = turn * Vec3::new(p.x - about.x, 0.0, p.y - about.y);
            about + Vec2::new(offset.x, offset.z)
        };
        let mut moved = 0;
        let mut elements = false;
        for &item in items {
            match item {
                Selection::Prop(i) => {
                    let Some(prop) = self.map.props.get(i).copied() else {
                        continue;
                    };
                    let from = prop.position.xz();
                    let above = prop.position.y - self.ground(from);
                    let to = orbit(from);
                    self.map.props[i].position = Vec3::new(to.x, self.ground(to) + above, to.y);
                    self.map.props[i].yaw += angle;
                }
                Selection::Creature(i) => {
                    let Some(creature) = self.map.creatures.get_mut(i) else {
                        continue;
                    };
                    creature.at = orbit(creature.at);
                    creature.yaw += angle;
                }
                Selection::Spawn(i) => {
                    let Some(&spawn) = self.map.spawns.get(i) else {
                        continue;
                    };
                    let to = orbit(Vec2::new(spawn.x, spawn.z));
                    self.map.spawns[i] = Vec3::new(to.x, self.ground(to), to.y);
                }
                Selection::Element(i) => {
                    // The rows of houses stay along the axes: only what has a free yaw turns.
                    if self.turns(item) != Some(Turns::Free) {
                        continue;
                    }
                    let Some(element) = self.map.elements.get_mut(i) else {
                        continue;
                    };
                    let Some(before) = footprint::of(element).map(|f| f.center()) else {
                        continue;
                    };
                    // It turns on the spot, which may move its middle; then its middle goes
                    // where it orbits to.
                    rotate_element(element, angle);
                    let after = footprint::of(element).map_or(before, |f| f.center());
                    translate_element(element, orbit(before) - after);
                    elements = true;
                }
            }
            moved += 1;
        }
        if elements {
            self.touch_city();
        }
        if moved > 0 {
            self.touch_objects();
        }
        moved
    }

    /// Rests the props among them on the ground below them. Returns how many moved.
    pub fn drop_many(&mut self, items: &[Selection]) -> usize {
        let mut moved = 0;
        for &item in items {
            let Selection::Prop(i) = item else {
                continue;
            };
            let Some(prop) = self.map.props.get(i).copied() else {
                continue;
            };
            let at = prop.position.xz();
            let y = self.ground(at) + super::rest_height(prop.kind, prop.yaw);
            if (prop.position.y - y).abs() > 1e-3 {
                self.set_height(item, y);
                moved += 1;
            }
        }
        moved
    }

    /// Takes all of them off the map (but never the last place to appear). Returns how many went.
    pub fn remove_many(&mut self, items: &[Selection]) -> usize {
        // From the last to the first, so that a removal doesn't move what is left to remove.
        let mut items = items.to_vec();
        items.sort_by_key(|&item| core::cmp::Reverse(item));
        items.dedup();
        items.into_iter().filter(|&item| self.remove(item)).count()
    }

    /// What the things are made of, to paste them later: what there is only one of is left out.
    pub fn copy_many(&self, items: &[Selection]) -> Vec<Copied> {
        items
            .iter()
            .filter_map(|&item| self.copy_of(item))
            .collect()
    }

    /// Puts copies on the map, all moved by `aside` together. Returns them.
    pub fn paste_many(&mut self, copied: &[Copied], aside: Vec2) -> Vec<Selection> {
        let pasted: Vec<Selection> = copied.iter().map(|&one| self.paste_one(one)).collect();
        self.translate_many(&pasted, aside);
        pasted
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sukid_shared::city::{Element, Tree};
    use sukid_shared::npc::NpcKind;
    use sukid_shared::props::PropKind;

    fn document() -> Document {
        Document::blank(Vec2::splat(100.0), true)
    }

    #[test]
    fn the_middle_and_the_reach_of_a_group() {
        let mut doc = document();
        let a = doc.add_prop(PropKind::Crate, Vec2::new(10.0, 0.0), 0.0);
        let b = doc.add_prop(PropKind::Crate, Vec2::new(30.0, 0.0), 0.0);
        let middle = doc.centroid(&[a, b]).unwrap();
        assert!((middle.x - 20.0).abs() < 1e-4 && middle.z.abs() < 1e-4);
        let (_, radius) = doc.bounds(&[a, b]).unwrap();
        assert!((radius - 10.0).abs() < 1e-4, "{radius}");
        // A landmark has no place, so a group of only that has no middle.
        assert_eq!(doc.centroid(&[Selection::Element(0)]), None);
    }

    #[test]
    fn a_group_moves_together() {
        let mut doc = document();
        let prop = doc.add_prop(PropKind::Crate, Vec2::new(1.0, 1.0), 0.0);
        let tree = doc.add_element(Element::Tree(Tree {
            at: Vec2::new(5.0, 5.0),
            yaw: 0.0,
            scale: 1.0,
        }));
        let cat = doc.add_creature(NpcKind::Cat, Vec2::new(8.0, 8.0), 0.0);
        doc.translate_many(&[prop, tree, cat], Vec2::new(2.0, -3.0));
        assert_eq!(doc.map.props[0].position.xz_pair(), (3.0, -2.0));
        assert_eq!(doc.map.creatures[0].at, Vec2::new(10.0, 5.0));
        let Element::Tree(moved) = doc.map.elements[1] else {
            unreachable!()
        };
        assert_eq!(moved.at, Vec2::new(7.0, 2.0));
    }

    #[test]
    fn a_group_turns_round_a_point_and_each_thing_turns_with_it() {
        let mut doc = document();
        let a = doc.add_prop(PropKind::Crate, Vec2::new(10.0, 0.0), 0.0);
        let b = doc.add_prop(PropKind::Crate, Vec2::new(20.0, 0.0), 0.0);
        let tree = doc.add_element(Element::Tree(Tree {
            at: Vec2::new(15.0, 5.0),
            yaw: 0.0,
            scale: 1.0,
        }));
        let moved = doc.rotate_many(&[a, b, tree], Vec2::new(15.0, 0.0), core::f32::consts::PI);
        assert_eq!(moved, 3);
        // The tree swung to the other side of the point, and turned with it.
        let Element::Tree(tree) = doc.map.elements[1] else {
            unreachable!()
        };
        assert!(
            tree.at.distance(Vec2::new(15.0, -5.0)) < 1e-3,
            "{}",
            tree.at
        );
        assert!((tree.yaw - core::f32::consts::PI).abs() < 1e-5);
        let (first, second) = (doc.map.props[0], doc.map.props[1]);
        assert!((first.position.x - 20.0).abs() < 1e-3 && first.position.z.abs() < 1e-3);
        assert!((second.position.x - 10.0).abs() < 1e-3);
        assert!((first.yaw - core::f32::consts::PI).abs() < 1e-5);
    }

    #[test]
    fn props_of_a_group_are_lifted_and_dropped_together() {
        let mut doc = document();
        let a = doc.add_prop(PropKind::Crate, Vec2::new(1.0, 1.0), 0.0);
        let b = doc.add_prop(PropKind::Barrel, Vec2::new(5.0, 1.0), 0.0);
        let before = (doc.map.props[0].position.y, doc.map.props[1].position.y);
        assert_eq!(doc.lift_many(&[a, b], 2.0), 2);
        assert!((doc.map.props[0].position.y - before.0 - 2.0).abs() < 1e-4);
        assert_eq!(doc.drop_many(&[a, b]), 2);
        assert!((doc.map.props[1].position.y - before.1).abs() < 1e-4);
        // Never under the ground.
        doc.lift_many(&[a], -50.0);
        assert!(doc.map.props[0].position.y >= 0.0);
    }

    #[test]
    fn removing_a_group_keeps_what_is_left_in_order() {
        let mut doc = document();
        for i in 0..5 {
            doc.add_prop(PropKind::Crate, Vec2::new(i as f32 * 10.0, 0.0), 0.0);
        }
        let removed = doc.remove_many(&[
            Selection::Prop(3),
            Selection::Prop(0),
            Selection::Prop(3),
            Selection::Prop(2),
        ]);
        assert_eq!(removed, 3);
        let left: Vec<f32> = doc.map.props.iter().map(|p| p.position.x).collect();
        assert_eq!(left, [10.0, 40.0]);
    }

    #[test]
    fn the_last_place_to_appear_survives_a_group_delete() {
        let mut doc = document();
        doc.add_spawn(Vec2::new(10.0, 10.0));
        let all = [Selection::Spawn(0), Selection::Spawn(1)];
        assert_eq!(doc.remove_many(&all), 1);
        assert_eq!(doc.map.spawns.len(), 1);
    }

    #[test]
    fn duplicating_a_group_copies_what_can_be_copied() {
        let mut doc = document();
        let prop = doc.add_prop(PropKind::Crate, Vec2::ZERO, 0.0);
        let copied = doc.copy_many(&[prop, Selection::Element(0), prop]);
        // The ground can't be copied; the prop can, twice.
        assert_eq!(copied.len(), 2);
        let pasted = doc.paste_many(&copied, Vec2::new(3.0, 0.0));
        assert_eq!(pasted.len(), 2);
        assert_eq!(doc.map.props.len(), 3);
        assert_eq!(doc.map.props[1].position.x, 3.0);
        // Copies are made of what they were, so they survive what happens to the original.
        doc.remove_many(&[prop]);
        assert_eq!(doc.paste_many(&copied, Vec2::ZERO).len(), 2);
    }

    /// The `x` and `z` of a position, to compare whole numbers.
    trait XzPair {
        fn xz_pair(self) -> (f32, f32);
    }

    impl XzPair for Vec3 {
        fn xz_pair(self) -> (f32, f32) {
            (
                (self.x * 10.0).round() / 10.0,
                (self.z * 10.0).round() / 10.0,
            )
        }
    }
}
