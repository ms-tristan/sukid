//! The parts of a map (see [`Part`]): fixtures broken apart, each wall, door or lamp on its own,
//! and the groups they are in, to select a whole flat or a whole building at once.

use bevy::math::Vec2;
use sukid_shared::city::{Element, Part};

use super::identity::Slot;
use super::{Document, Selection};

/// The group a group is in: `Shop` for `Shop/wall 3`, none for `Shop`.
pub fn parent_group(path: &str) -> Option<&str> {
    path.rsplit_once('/').map(|(parent, _)| parent)
}

impl Document {
    /// The part, if the selection is one still on the map.
    pub fn part(&self, selection: Selection) -> Option<Part> {
        match self.element(selection)? {
            Element::Part(part) => Some(*part),
            _ => None,
        }
    }

    /// Makes the selected part what `part` says, if a world can be made of it. Returns whether
    /// it changed.
    pub fn set_part(&mut self, selection: Selection, part: Part) -> bool {
        let Some(Slot::Element(i)) = self.slot(selection) else {
            return false;
        };
        let changed = matches!(self.map.elements[i], Element::Part(old) if old != part);
        if changed && part.is_sound() {
            self.map.elements[i] = Element::Part(part);
            self.touch_city();
            return true;
        }
        false
    }

    /// The group a part is in, as a path (`Shop/wall 3`), if it is in one.
    pub fn group_of(&self, selection: Selection) -> Option<&str> {
        let group = self.part(selection)?.group;
        let index = usize::from(group).checked_sub(1)?;
        self.map.groups.get(index).map(String::as_str)
    }

    /// Every part in the group `path`, or in a group under it.
    pub fn members(&self, path: &str) -> Vec<Selection> {
        let inside: Vec<bool> = self
            .map
            .groups
            .iter()
            .map(|group| {
                group == path
                    || group
                        .strip_prefix(path)
                        .is_some_and(|rest| rest.starts_with('/'))
            })
            .collect();
        self.elements()
            .filter_map(|(selection, element)| match element {
                Element::Part(part) => {
                    let index = usize::from(part.group).checked_sub(1)?;
                    inside
                        .get(index)
                        .copied()
                        .unwrap_or(false)
                        .then_some(selection)
                }
                _ => None,
            })
            .collect()
    }

    /// What selecting the group of `items` selects (G): the innermost group the selected parts
    /// share, or the group above it if all of it is selected already. Its path and its parts;
    /// `None` if they aren't all parts in a group, or if the whole fixture is selected.
    pub fn widened(&self, items: &[Selection]) -> Option<(String, Vec<Selection>)> {
        let paths: Vec<&str> = items
            .iter()
            .map(|&item| self.group_of(item))
            .collect::<Option<_>>()?;
        let mut common: Vec<&str> = paths.first()?.split('/').collect();
        for path in &paths[1..] {
            let shared = common
                .iter()
                .zip(path.split('/'))
                .take_while(|(a, b)| **a == *b)
                .count();
            common.truncate(shared);
        }
        if common.is_empty() {
            return None;
        }
        let mut path = common.join("/");
        let selected: std::collections::HashSet<Selection> = items.iter().copied().collect();
        loop {
            let members = self.members(&path);
            let all_selected =
                members.len() == selected.len() && members.iter().all(|m| selected.contains(m));
            if !all_selected {
                return Some((path, members));
            }
            path = parent_group(&path)?.to_owned();
        }
    }

    /// The lowest a thing can be put at `at`: the ground, but for parts, which stand anywhere (a
    /// shelter is dug under the ground).
    pub fn lowest(&self, selection: Selection, at: Vec2) -> f32 {
        if self.part(selection).is_some() {
            f32::MIN
        } else {
            self.ground(at)
        }
    }

    /// Breaks a fixture apart: its parts take its place in the city's list, in a group named
    /// after it. Returns them; nothing if it isn't a fixture.
    pub fn break_apart(&mut self, selection: Selection) -> Vec<Selection> {
        let (Some(Slot::Element(i)), Some(Element::Fixture(fixture))) =
            (self.slot(selection), self.element(selection).copied())
        else {
            return Vec::new();
        };
        let label = fixture.kind.label();
        // The first of its kind takes its name; the next ones are numbered after the others.
        let taken = self
            .map
            .groups
            .iter()
            .filter(|group| !group.contains('/'))
            .filter_map(|group| match group.strip_prefix(label)? {
                "" => Some(1),
                rest => rest.strip_prefix(' ')?.parse::<usize>().ok(),
            })
            .max();
        let name = match taken {
            None => label.to_owned(),
            Some(highest) => format!("{label} {}", highest + 1),
        };
        let ground = self.ground(fixture.at);
        let parts = fixture.broken_apart(ground, &name, &mut self.map.groups);
        let elements = parts.into_iter().map(Element::Part).collect();
        self.splice_elements(i, elements)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::Vec3;
    use sukid_shared::city::{Fixture, FixtureKind};

    fn with_fixture(kind: FixtureKind) -> (Document, Selection) {
        let mut document = Document::blank(Vec2::splat(100.0), true);
        let fixture = document.add_element(Element::Fixture(Fixture {
            kind,
            at: Vec2::new(10.0, -5.0),
            yaw: 0.4,
            height: 0.0,
        }));
        (document, fixture)
    }

    #[test]
    fn a_fixture_breaks_apart_in_its_place_into_its_group() {
        let (mut document, fixture) = with_fixture(FixtureKind::Swings);
        let count = document.map.elements.len();
        document.checkpoint_now();
        let parts = document.break_apart(fixture);
        assert_eq!(parts.len(), FixtureKind::Swings.pieces().parts.len());
        assert_eq!(document.map.elements.len(), count - 1 + parts.len());
        assert!(!document.contains(fixture));
        assert_eq!(document.group_of(parts[0]), Some("Swings"));
        let mut members = document.members("Swings");
        members.sort();
        let mut all = parts.clone();
        all.sort();
        assert_eq!(members, all);
        // Undone, the fixture is whole again.
        assert!(document.undo());
        assert!(document.contains(fixture));
    }

    #[test]
    fn the_next_fixture_of_a_kind_gets_the_next_number() {
        let (mut document, first) = with_fixture(FixtureKind::Bench);
        document.break_apart(first);
        let second = document.add_element(Element::Fixture(Fixture {
            kind: FixtureKind::Bench,
            at: Vec2::new(-10.0, 5.0),
            yaw: 0.0,
            height: 0.0,
        }));
        let parts = document.break_apart(second);
        assert_eq!(document.group_of(parts[0]), Some("Bench 2"));
        assert_eq!(parent_group("Bench 2/legs"), Some("Bench 2"));
        assert_eq!(parent_group("Bench 2"), None);
    }

    #[test]
    fn g_selects_a_parts_group_then_the_group_above() {
        let (mut document, fixture) = with_fixture(FixtureKind::Shop);
        let parts = document.break_apart(fixture);
        // A part of a window of the shop.
        let pane = *parts
            .iter()
            .find(|&&part| {
                document
                    .group_of(part)
                    .is_some_and(|g| g.contains("/window"))
            })
            .unwrap();
        let (path, window) = document.widened(&[pane]).unwrap();
        assert!(path.starts_with("Shop/window"), "{path}");
        assert!(window.contains(&pane) && window.len() < parts.len());
        let (path, shop) = document.widened(&window).unwrap();
        assert_eq!(path, "Shop");
        assert_eq!(shop.len(), parts.len());
        // The whole shop is the widest there is.
        assert_eq!(document.widened(&shop), None);
    }

    #[test]
    fn parts_move_in_the_world_whatever_the_ground() {
        let (mut document, fixture) = with_fixture(FixtureKind::Swings);
        let parts = document.break_apart(fixture);
        let part = parts[0];
        let before = document.part(part).unwrap().at;
        document.translate(part, Vec2::new(2.0, 0.0));
        let after = document.part(part).unwrap().at;
        assert_eq!(after, before + Vec3::new(2.0, 0.0, 0.0));
        // Lifted below the ground, it stays there: a part can be dug in.
        document.lift_many(&[part], -5.0);
        assert!((document.part(part).unwrap().at.y - (after.y - 5.0)).abs() < 1e-5);
    }
}
