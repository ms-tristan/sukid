//! What is on the map, one thing at a time: finding it, moving it, turning it, adding it and
//! removing it.

use bevy::math::{Vec2, Vec3, Vec3Swizzles};
use sukid_shared::city::{Element, PartShape};
use sukid_shared::map::{Creature, Placement};
use sukid_shared::npc::NpcKind;
use sukid_shared::pose::Pose;
use sukid_shared::props::PropKind;
use sukid_shared::terrain::Terrain;

use super::identity::Slot;
use super::{Copied, Document, Edge, MIN_BLOCK, MIN_ROW, RowEnd, Selection, Size};
use crate::footprint::{self, Footprint};

impl Document {
    /// The ground an element covers.
    pub fn footprint(&self, selection: Selection) -> Option<Footprint> {
        match self.slot(selection)? {
            Slot::Element(i) => footprint::of(self.map.elements.get(i)?),
            _ => None,
        }
    }

    /// The radius of the smallest circle round the thing, in meters: how far its scale handle is.
    pub fn radius(&self, selection: Selection) -> Option<f32> {
        match self.slot(selection)? {
            Slot::Prop(i) => {
                let prop = self.map.props.get(i)?;
                Some(prop.kind.definition().shape.bounding_radius() * prop.pose.scale)
            }
            _ => Some(self.footprint(selection)?.radius()),
        }
    }

    /// What the thing is, in a few words.
    pub fn describe(&self, selection: Selection) -> String {
        match self.slot(selection) {
            Some(Slot::Element(i)) => element_label(&self.map.elements[i]),
            Some(Slot::Prop(i)) => self.map.props[i].kind.definition().label.into(),
            Some(Slot::Creature(i)) => self.map.creatures[i].kind.definition().label.into(),
            Some(Slot::Spawn(_)) => "Player spawn".into(),
            None => String::new(),
        }
    }

    /// Where an end of a row of houses would go if dragged to `to`: along its street, at least
    /// [`MIN_ROW`] from the other end. `None` if that's where it is, or if the row is too short.
    pub fn row_end_target(&self, element: Selection, end: RowEnd, to: Vec2) -> Option<Vec2> {
        let Some(Element::Row(row)) = self.element(element) else {
            return None;
        };
        let (moving, other) = match end {
            RowEnd::Start => (row.start, row.end),
            RowEnd::End => (row.end, row.start),
        };
        let along_x = (row.end.y - row.start.y).abs() < 1e-3;
        let new = if along_x {
            Vec2::new(to.x, other.y)
        } else {
            Vec2::new(other.x, to.y)
        };
        (new != moving && new.distance(other) >= MIN_ROW).then_some(new)
    }

    /// Moves one end of a row of houses (see [`Self::row_end_target`]).
    pub fn set_row_end(&mut self, element: Selection, end: RowEnd, to: Vec2) {
        let Some(new) = self.row_end_target(element, end, to) else {
            return;
        };
        let Some(index) = self.element_index(element) else {
            return;
        };
        if let Some(Element::Row(row)) = self.map.elements.get_mut(index) {
            match end {
                RowEnd::Start => row.start = new,
                RowEnd::End => row.end = new,
            }
            self.touch_city();
        }
    }

    /// Where an edge of a block of rooftops would go if dragged to `to` (an `x` for the west and
    /// east edges, a `z` for the others): at least [`MIN_BLOCK`] from the opposite edge. `None`
    /// if that's where it is.
    pub fn edge_target(&self, element: Selection, edge: Edge, to: f32) -> Option<f32> {
        let Some(Element::Rooftops(block)) = self.element(element) else {
            return None;
        };
        // The west and north sides stay on their side of the opposite one.
        let (current, room) = match edge {
            Edge::West => (block.x0, block.x1 - MIN_BLOCK),
            Edge::North => (block.z0, block.z1 - MIN_BLOCK),
            Edge::East => (block.x1, block.x0 + MIN_BLOCK),
            Edge::South => (block.z1, block.z0 + MIN_BLOCK),
        };
        let fits = match edge {
            Edge::West | Edge::North => to <= room,
            Edge::East | Edge::South => to >= room,
        };
        (fits && to != current).then_some(to)
    }

    /// Moves an edge of a block of rooftops (see [`Self::edge_target`]).
    pub fn set_edge(&mut self, element: Selection, edge: Edge, to: f32) {
        let Some(to) = self.edge_target(element, edge, to) else {
            return;
        };
        let Some(index) = self.element_index(element) else {
            return;
        };
        if let Some(Element::Rooftops(block)) = self.map.elements.get_mut(index) {
            match edge {
                Edge::West => block.x0 = to,
                Edge::East => block.x1 = to,
                Edge::North => block.z0 = to,
                Edge::South => block.z1 = to,
            }
            self.touch_city();
        }
    }

    /// Moves something so that its middle is at `at` on the ground plane.
    pub fn move_to(&mut self, selection: Selection, at: Vec2) {
        if let Some(here) = self.position(selection) {
            self.translate(selection, at - here.xz());
        }
    }

    /// How big something is.
    pub fn size(&self, selection: Selection) -> Size {
        let Some(Slot::Element(index)) = self.slot(selection) else {
            return self.scale(selection).map_or(Size::Fixed, Size::Uniform);
        };
        match self.map.elements.get(index) {
            Some(Element::Row(row)) => Size::Length(row.start.distance(row.end)),
            Some(Element::Rooftops(block)) => Size::Area(Vec2::new(
                (block.x1 - block.x0).abs(),
                (block.z1 - block.z0).abs(),
            )),
            Some(element) => element.scale().map_or(Size::Fixed, Size::Uniform),
            None => Size::Fixed,
        }
    }

    /// Resizes what can be resized, from its west and north sides or its start: a row keeps its
    /// direction, a block its corner. What isn't allowed (too short, too small) is ignored, and
    /// so is a size of the wrong kind.
    pub fn set_size(&mut self, selection: Selection, size: Size) {
        if let Size::Uniform(scale) = size {
            self.set_scale(selection, scale);
            return;
        }
        let Some(Slot::Element(index)) = self.slot(selection) else {
            return;
        };
        match (self.map.elements.get(index).copied(), size) {
            (Some(Element::Row(row)), Size::Length(length)) => {
                let direction = (row.end - row.start).normalize_or_zero();
                self.set_row_end(selection, RowEnd::End, row.start + direction * length);
            }
            (Some(Element::Rooftops(block)), Size::Area(area)) => {
                self.set_edge(selection, Edge::East, block.x0 + area.x);
                self.set_edge(selection, Edge::South, block.z0 + area.y);
            }
            _ => {}
        }
    }

    /// Takes something off the map. The last place to appear stays: a map needs one.
    pub fn remove(&mut self, selection: Selection) -> bool {
        match self.slot(selection) {
            None => return false,
            Some(Slot::Spawn(_)) if self.map.spawns.len() <= 1 => return false,
            Some(slot) => self.take(slot),
        }
        true
    }

    /// What a thing is made of, to put another like it on the map later. `None` for what there is
    /// only one of: the landmarks are laid out in one place.
    pub fn copy_of(&self, selection: Selection) -> Option<Copied> {
        Some(match self.slot(selection)? {
            Slot::Element(i) => {
                let element = *self.map.elements.get(i)?;
                footprint::of(&element)?;
                Copied::Element(element)
            }
            Slot::Prop(i) => Copied::Prop(*self.map.props.get(i)?),
            Slot::Creature(i) => Copied::Creature(*self.map.creatures.get(i)?),
            Slot::Spawn(i) => Copied::Spawn(*self.map.spawns.get(i)?),
        })
    }

    /// Puts a copy on the map, where it was taken from. Returns it.
    pub fn paste_one(&mut self, copied: Copied) -> Selection {
        match copied {
            Copied::Element(element) => self.insert_element(self.map.elements.len(), element),
            Copied::Prop(prop) => self.push_prop(prop),
            Copied::Creature(creature) => self.push_creature(creature),
            Copied::Spawn(spawn) => self.push_spawn(spawn),
        }
    }

    // Adding to the map.

    /// Adds an element to the city, in the place the order of the city asks.
    pub fn add_element(&mut self, element: Element) -> Selection {
        // The ground comes first, and the plaza right after it.
        let at = match element {
            Element::Ground => 0,
            Element::Plaza => self
                .map
                .elements
                .iter()
                .position(|e| *e == Element::Ground)
                .map_or(0, |i| i + 1),
            _ => self.map.elements.len(),
        };
        self.insert_element(at, element)
    }

    /// Adds or removes a landmark: there is at most one of each.
    pub fn toggle_landmark(&mut self, element: Element) -> Option<Selection> {
        if let Some(i) = self.map.elements.iter().position(|e| *e == element) {
            self.take(Slot::Element(i));
            None
        } else {
            Some(self.add_element(element))
        }
    }

    /// Puts a prop at `at`, resting on the ground.
    pub fn add_prop(&mut self, kind: PropKind, at: Vec2, yaw: f32) -> Selection {
        let mut placement = Placement::new(kind, Vec3::new(at.x, 0.0, at.y), yaw);
        placement.pose.position.y = self.ground(at) + rest_height(&placement);
        self.push_prop(placement)
    }

    /// Puts a creature at `at`, which the server places on the ground when it starts.
    pub fn add_creature(&mut self, kind: NpcKind, at: Vec2, yaw: f32) -> Selection {
        self.push_creature(Creature::new(kind, at, yaw))
    }

    /// Adds a place for players to appear, on the ground at `at`.
    pub fn add_spawn(&mut self, at: Vec2) -> Selection {
        let position = Vec3::new(at.x, self.ground(at), at.y);
        self.push_spawn(Pose::at(position))
    }

    /// Puts every prop on the ground again, at the height it rests on it. Returns how many moved.
    pub fn drop_props(&mut self) -> usize {
        let props: Vec<Selection> = self.props().map(|(prop, _)| prop).collect();
        self.drop_many(&props)
    }

    /// Levels the terrain under an element, and a margin around it, to the height at its middle:
    /// what a building needs to stand on. Returns whether the ground changed.
    pub fn level_under(&mut self, selection: Selection, margin: f32) -> bool {
        let Some(footprint) = self.footprint(selection) else {
            return false;
        };
        let height = self.ground(footprint.center());
        let Some(terrain) = self.map.terrain.as_mut() else {
            return false;
        };
        let changed = crate::brush::level(terrain, &footprint, margin, height);
        if changed {
            self.touch_city();
            self.touch_objects();
        }
        changed
    }

    /// Gives the map relief, flat at first.
    pub fn add_terrain(&mut self, cell: f32) -> Result<(), sukid_shared::terrain::TerrainError> {
        self.map.terrain = Some(Terrain::covering(self.map.half_extent, cell)?);
        self.touch_all();
        Ok(())
    }

    /// Flattens the ground: the map has no terrain any more.
    pub fn remove_terrain(&mut self) {
        self.map.terrain = None;
        self.touch_all();
    }

    /// Changes the limits of the map. Its terrain, if it has one, is resampled to cover them.
    pub fn resize(&mut self, half_extent: Vec2) {
        self.map.half_extent = half_extent;
        if let Some(old) = &self.map.terrain
            && let Ok(covering) = Terrain::covering(half_extent, old.cell())
            && let Ok(resampled) =
                old.resampled(covering.cell(), covering.columns(), covering.rows())
        {
            self.map.terrain = Some(resampled);
        }
        self.touch_all();
    }
}

/// How high the center of a prop is above the ground when it lies there, in meters.
pub fn rest_height(placement: &Placement) -> f32 {
    let turned = bevy::math::Mat3::from_quat(placement.orientation()).abs();
    let size = placement.kind.definition().shape.size() * placement.pose.scale;
    (turned * size).y / 2.0 + 0.02
}

/// What an element is, in a few words.
pub fn element_label(element: &Element) -> String {
    match element {
        Element::Ground => "Ground".into(),
        Element::Plaza => "Plaza".into(),
        Element::Boundaries => "Avenue ends".into(),
        Element::Horizon => "Horizon".into(),
        Element::DropTower(_) => "Drop tower".into(),
        Element::TrainingYard(_) => "Training yard".into(),
        Element::TownHall(_) => "Town hall".into(),
        Element::CouncilPalace(_) => "Council palace".into(),
        Element::Row(row) => {
            let houses = (row.end - row.start).length();
            format!("House row ({houses:.0} m)")
        }
        Element::Rooftops(_) => "Rooftops".into(),
        Element::Fountain(_) => "Fountain".into(),
        Element::Stall(_) => "Stall".into(),
        Element::Bench(_) => "Bench".into(),
        Element::Tree(_) => "Tree".into(),
        Element::Lantern(_) => "Lantern".into(),
        Element::Imported(_) => "Imported model".into(),
        Element::Fixture(fixture) => fixture.kind.label().into(),
        Element::Module(module) => format!("Tunnel: {}", module.kind.label()),
        Element::Train(train) if train.cars == 1 => "Train (1 car)".into(),
        Element::Train(train) => format!("Train ({} cars)", train.cars),
        Element::Clip(_) => "Invisible wall".into(),
        Element::Ambient(ambient) => format!("Sound: {}", ambient.sound.label()),
        Element::Part(part) => match part.shape {
            PartShape::Box { material, .. } => {
                format!(
                    "{} ({})",
                    part.shape.label(),
                    material.name().replace('_', " ")
                )
            }
            PartShape::Sound(sound) => format!("Sound: {}", sound.label()),
            shape => shape.label().into(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sukid_shared::city::{Bench, CouncilPalace, Rooftops, Row, Tree};

    fn document() -> Document {
        Document::blank(Vec2::splat(100.0), true)
    }

    #[test]
    fn props_keep_their_height_above_a_changing_ground() {
        let mut doc = document();
        doc.map.terrain.as_mut().unwrap().set_node(30, 25, 3.0);
        let node = doc.map.terrain.as_ref().unwrap().node_position(30, 25);
        let selection = doc.add_prop(PropKind::Crate, node, 0.0);
        let Some(Slot::Prop(i)) = doc.slot(selection) else {
            unreachable!()
        };
        assert!(doc.map.props[i].pose.position.y > 3.0);
        let before = doc.map.props[i].pose.position.y - doc.ground(node);
        doc.translate(selection, Vec2::new(40.0, 0.0));
        let at = doc.map.props[i].pose.position;
        assert!((at.y - doc.ground(at.xz()) - before).abs() < 1e-4);
    }

    #[test]
    fn elements_move_and_turn_with_their_parts() {
        let mut doc = document();
        let row = doc.add_element(Element::Row(Row {
            start: Vec2::new(0.0, 0.0),
            end: Vec2::new(20.0, 0.0),
            facing: Vec2::Y,
            height: 0.0,
        }));
        doc.rotate(row, 0.0);
        let Element::Row(rotated) = doc.map.elements[1] else {
            unreachable!()
        };
        // A quarter turn about its middle.
        assert_eq!(rotated.start, Vec2::new(10.0, -10.0));
        assert_eq!(rotated.end, Vec2::new(10.0, 10.0));
        assert_eq!(rotated.facing, Vec2::NEG_X);
        doc.translate(row, Vec2::new(1.0, 2.0));
        let Element::Row(moved) = doc.map.elements[1] else {
            unreachable!()
        };
        assert_eq!(moved.start, Vec2::new(11.0, -8.0));
    }

    #[test]
    fn something_can_be_put_where_its_numbers_say() {
        let mut doc = document();
        let prop = doc.add_prop(PropKind::Crate, Vec2::new(5.0, 5.0), 0.0);
        doc.move_to(prop, Vec2::new(-12.0, 30.0));
        let at = doc.position(prop).unwrap();
        assert_eq!((at.x, at.z), (-12.0, 30.0));
    }

    #[test]
    fn rows_and_blocks_have_a_size_the_rest_does_not() {
        let mut doc = document();
        let row = doc.add_element(Element::Row(Row {
            start: Vec2::new(0.0, 0.0),
            end: Vec2::new(20.0, 0.0),
            facing: Vec2::Y,
            height: 0.0,
        }));
        assert_eq!(doc.size(row), Size::Length(20.0));
        doc.set_size(row, Size::Length(32.0));
        assert_eq!(doc.size(row), Size::Length(32.0));
        // Too short to be a row: ignored.
        doc.set_size(row, Size::Length(1.0));
        assert_eq!(doc.size(row), Size::Length(32.0));
        let block = doc.add_element(Element::Rooftops(Rooftops {
            x0: 0.0,
            x1: 30.0,
            z0: 0.0,
            z1: 20.0,
            height: 0.0,
        }));
        assert_eq!(doc.size(block), Size::Area(Vec2::new(30.0, 20.0)));
        doc.set_size(block, Size::Area(Vec2::new(44.0, 26.0)));
        assert_eq!(doc.size(block), Size::Area(Vec2::new(44.0, 26.0)));
        // A size of the wrong kind, and what has none.
        doc.set_size(block, Size::Length(5.0));
        assert_eq!(doc.size(block), Size::Area(Vec2::new(44.0, 26.0)));
        let tree = doc.add_element(Element::Tree(Tree {
            at: Vec2::ZERO,
            yaw: 0.0,
            scale: 1.0,
            height: 0.0,
        }));
        // Everything placed in one spot scales as a whole; a spawn point has no size.
        assert_eq!(doc.size(tree), Size::Uniform(1.0));
        doc.set_size(tree, Size::Uniform(2.5));
        assert_eq!(doc.size(tree), Size::Uniform(2.5));
        doc.set_size(tree, Size::Uniform(1_000.0));
        assert_eq!(doc.size(tree), Size::Uniform(50.0));
        let spawn = doc.spawns().next().unwrap().0;
        assert_eq!(doc.size(spawn), Size::Fixed);
    }

    #[test]
    fn everything_with_a_place_can_be_put_up_or_down() {
        let mut doc = document();
        let row = doc.add_element(Element::Row(Row {
            start: Vec2::ZERO,
            end: Vec2::new(20.0, 0.0),
            facing: Vec2::Y,
            height: 0.0,
        }));
        let roofs = doc.add_element(Element::Rooftops(Rooftops {
            x0: 0.0,
            x1: 20.0,
            z0: 10.0,
            z1: 30.0,
            height: 0.0,
        }));
        let palace = doc.add_element(Element::CouncilPalace(CouncilPalace {
            at: Vec2::new(0.0, -100.0),
            yaw: 0.0,
            scale: 1.0,
            height: 0.0,
        }));
        let tower = doc.add_element(Element::DropTower(Default::default()));
        let prop = doc.add_prop(PropKind::Crate, Vec2::new(4.0, 4.0), 0.0);
        let spawn = doc.spawns().next().unwrap().0;
        for thing in [row, roofs, palace, tower, prop, spawn] {
            assert!(doc.freedom(thing).height, "{thing:?}");
            let at = doc.position(thing).unwrap();
            doc.set_position(thing, at + Vec3::Y * 25.0);
            let up = doc.position(thing).unwrap();
            assert!((up.y - at.y - 25.0).abs() < 1e-3, "{thing:?}: {at} -> {up}");
            // Moved along the ground, it stays that high above it.
            doc.translate(thing, Vec2::new(3.0, 0.0));
            let aside = doc.position(thing).unwrap();
            assert!((aside.y - up.y).abs() < 1e-3);
        }
        // Without the ground in the way, the map is as sound as it was.
        assert_eq!(doc.problem(), None);
    }

    #[test]
    fn a_prop_turns_about_every_axis_and_scales() {
        let mut doc = document();
        let prop = doc.add_prop(PropKind::Crate, Vec2::new(4.0, 4.0), 0.0);
        assert_eq!(doc.tilt(prop), Some((0.0, 0.0)));
        doc.set_tilt(prop, 0.5, -0.25);
        doc.set_yaw(prop, 1.0);
        assert_eq!(doc.tilt(prop), Some((0.5, -0.25)));
        let Some(Slot::Prop(i)) = doc.slot(prop) else {
            unreachable!()
        };
        let orientation = doc.map.props[i].orientation();
        let expected = bevy::math::Quat::from_euler(bevy::math::EulerRot::YXZ, 1.0, 0.5, -0.25);
        assert!(orientation.angle_between(expected) < 1e-5);
        // Anywhere in space, up and down included, and as big as asked for.
        doc.set_position(prop, Vec3::new(1.0, 14.8, 2.0));
        assert_eq!(doc.position(prop), Some(Vec3::new(1.0, 14.8, 2.0)));
        doc.set_size(prop, Size::Uniform(2.0));
        assert_eq!(doc.size(prop), Size::Uniform(2.0));
        assert_eq!(
            doc.radius(prop),
            Some(PropKind::Crate.definition().shape.bounding_radius() * 2.0)
        );
        // What stands on the ground can't be tipped.
        let tree = doc.add_element(Element::Tree(Tree {
            at: Vec2::ZERO,
            yaw: 0.0,
            scale: 1.0,
            height: 0.0,
        }));
        assert_eq!(doc.tilt(tree), None);
    }

    #[test]
    fn a_selection_keeps_naming_its_thing_whatever_happens_around_it() {
        let mut doc = document();
        let tree = doc.add_element(Element::Tree(Tree {
            at: Vec2::new(5.0, 5.0),
            yaw: 0.0,
            scale: 1.0,
            height: 0.0,
        }));
        let first = doc.add_prop(PropKind::Crate, Vec2::new(1.0, 1.0), 0.0);
        let second = doc.add_prop(PropKind::Barrel, Vec2::new(2.0, 2.0), 0.0);
        // Something that goes in front of the list, and something before it that goes away.
        doc.toggle_landmark(Element::Plaza);
        assert_eq!(doc.describe(tree), "Tree");
        doc.checkpoint_now();
        assert!(doc.remove(first));
        assert_eq!(doc.describe(second), "Barrel");
        assert!(!doc.contains(first));
        // Undoing brings back what was there, under the name it had.
        doc.checkpoint_now();
        assert!(doc.remove(second));
        assert!(doc.undo());
        assert_eq!(doc.describe(second), "Barrel");
        assert!(doc.undo());
        assert_eq!(doc.describe(first), "Crate");
    }

    #[test]
    fn landmarks_are_added_once_and_in_order() {
        let mut doc = document();
        assert!(doc.toggle_landmark(Element::Plaza).is_some());
        assert_eq!(doc.map.elements, vec![Element::Ground, Element::Plaza]);
        assert!(doc.toggle_landmark(Element::Plaza).is_none());
        doc.toggle_landmark(Element::Horizon);
        doc.toggle_landmark(Element::Ground);
        assert_eq!(doc.map.elements, vec![Element::Horizon]);
        doc.toggle_landmark(Element::Ground);
        assert_eq!(doc.map.elements[0], Element::Ground);
    }

    #[test]
    fn everything_placed_turns_by_any_angle_around_its_middle() {
        let mut doc = document();
        let palace = doc.add_element(Element::CouncilPalace(CouncilPalace {
            at: Vec2::new(0.0, -100.0),
            yaw: 0.0,
            scale: 1.0,
            height: 0.0,
        }));
        let tree = doc.add_element(Element::Tree(Tree {
            at: Vec2::new(5.0, 5.0),
            yaw: 0.0,
            scale: 1.0,
            height: 0.0,
        }));
        let bench = doc.add_element(Element::Bench(Bench {
            at: Vec2::new(8.0, 8.0),
            yaw: 0.0,
            scale: 1.0,
            height: 0.0,
        }));
        for thing in [palace, tree, bench] {
            assert_eq!(doc.turns(thing), Some(crate::document::Turns::Free));
            let middle = doc.position(thing).unwrap();
            let before = doc.yaw(thing).unwrap();
            doc.set_yaw(thing, before + 0.7);
            // The same middle, turned by the angle asked for.
            assert!(doc.position(thing).unwrap().distance(middle) < 1e-4);
            let turned = doc.yaw(thing).unwrap() - before;
            assert!((turned - 0.7).abs() < 1e-4, "{turned}");
        }
        let Some(Footprint::Turned { half, yaw, .. }) = doc.footprint(palace) else {
            panic!("a turned building has a turned footprint")
        };
        assert_eq!(half, Vec2::new(50.0, 25.0));
        assert!((yaw - 0.7).abs() < 1e-4);
    }

    #[test]
    fn the_last_spawn_stays_and_landmarks_have_no_copies() {
        let mut doc = document();
        let first = doc.spawns().next().unwrap().0;
        assert!(!doc.remove(first));
        let second = doc.add_spawn(Vec2::new(10.0, 10.0));
        assert!(doc.remove(second));
        let ground = doc.elements().next().unwrap().0;
        assert_eq!(doc.copy_of(ground), None);
        let tree = doc.add_element(Element::Tree(Tree {
            at: Vec2::ZERO,
            yaw: 0.0,
            scale: 1.0,
            height: 0.0,
        }));
        let copy = doc.paste_one(doc.copy_of(tree).unwrap());
        assert_eq!(doc.position(tree), doc.position(copy));
    }

    #[test]
    fn resizing_keeps_the_relief_and_covers_the_new_limits() {
        let mut doc = document();
        doc.map.terrain.as_mut().unwrap().set_node(25, 25, 5.0);
        let at = doc.map.terrain.as_ref().unwrap().node_position(25, 25);
        let before = doc.ground(at);
        // A size that keeps a sample at the same place.
        doc.resize(Vec2::new(148.0, 80.0));
        assert!((doc.ground(at) - before).abs() < 0.2);
        let half = doc.map.terrain.as_ref().unwrap().half_size();
        assert!(half.cmpge(Vec2::new(148.0, 80.0)).all());
        assert_eq!(doc.problem(), None);
    }

    #[test]
    fn props_rest_on_their_largest_side() {
        let crate_height = rest_height(&Placement::new(PropKind::Crate, Vec3::ZERO, 0.0));
        let size = PropKind::Crate.definition().shape.size();
        assert!((crate_height - size.y / 2.0 - 0.02).abs() < 1e-5);
        let bat = PropKind::Item(sukid_shared::items::ItemKind::Bat);
        assert!(rest_height(&Placement::new(bat, Vec3::ZERO, 0.0)) < 0.3);
        // Bigger, it stands higher off the ground.
        let mut big = Placement::new(PropKind::Crate, Vec3::ZERO, 0.0);
        big.pose.scale = 2.0;
        assert!(rest_height(&big) > 1.9 * (crate_height - 0.02));
    }
}
