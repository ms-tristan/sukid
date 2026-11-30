//! What is on the map, one thing at a time: finding it, moving it, turning it, adding it and
//! removing it.

use bevy::math::{Vec2, Vec3, Vec3Swizzles};
use sukid_shared::city::{Bench, CouncilPalace, Element, Rooftops, Row, TownHall, turn_by};
use sukid_shared::map::{Creature, Placement};
use sukid_shared::npc::NpcKind;
use sukid_shared::props::PropKind;
use sukid_shared::terrain::Terrain;

use super::{Copied, Document, Edge, MIN_BLOCK, MIN_ROW, RowEnd, Selection, Size, Turns};
use crate::footprint::{self, Footprint};

impl Document {
    /// Whether this is still on the map: a selection outlives the changes that remove its thing.
    pub fn contains(&self, selection: Selection) -> bool {
        match selection {
            Selection::Element(i) => i < self.map.elements.len(),
            Selection::Prop(i) => i < self.map.props.len(),
            Selection::Creature(i) => i < self.map.creatures.len(),
            Selection::Spawn(i) => i < self.map.spawns.len(),
        }
    }

    /// Where something stands, at ground level.
    pub fn position(&self, selection: Selection) -> Option<Vec3> {
        let on_ground = |p: Vec2| self.on_ground(p);
        match selection {
            Selection::Element(i) => {
                let footprint = footprint::of(self.map.elements.get(i)?)?;
                Some(on_ground(footprint.center()))
            }
            Selection::Prop(i) => Some(self.map.props.get(i)?.position),
            Selection::Creature(i) => Some(on_ground(self.map.creatures.get(i)?.at)),
            Selection::Spawn(i) => Some(*self.map.spawns.get(i)?),
        }
    }

    /// The ground an element covers.
    pub fn footprint(&self, selection: Selection) -> Option<Footprint> {
        match selection {
            Selection::Element(i) => footprint::of(self.map.elements.get(i)?),
            _ => None,
        }
    }

    /// The radius of the smallest circle round the thing, in meters: how far its scale handle is.
    pub fn radius(&self, selection: Selection) -> Option<f32> {
        match selection {
            Selection::Prop(i) => {
                let prop = self.map.props.get(i)?;
                Some(prop.kind.definition().shape.bounding_radius() * prop.scale)
            }
            _ => Some(self.footprint(selection)?.radius()),
        }
    }

    /// What the thing is, in a few words.
    pub fn describe(&self, selection: Selection) -> String {
        match selection {
            Selection::Element(i) => self
                .map
                .elements
                .get(i)
                .map_or_else(String::new, element_label),
            Selection::Prop(i) => self
                .map
                .props
                .get(i)
                .map_or_else(String::new, |p| p.kind.definition().label.into()),
            Selection::Creature(i) => self
                .map
                .creatures
                .get(i)
                .map_or_else(String::new, |c| c.kind.definition().label.into()),
            Selection::Spawn(_) => "Player spawn".into(),
        }
    }

    /// Moves something on the ground plane. Props keep their height above the ground.
    pub fn translate(&mut self, selection: Selection, by: Vec2) {
        if by == Vec2::ZERO {
            return;
        }
        match selection {
            Selection::Element(i) => {
                if let Some(element) = self.map.elements.get_mut(i) {
                    translate_element(element, by);
                    self.touch_city();
                }
            }
            Selection::Prop(i) => {
                let Some(&Placement { position, .. }) = self.map.props.get(i) else {
                    return;
                };
                let above = position.y - self.ground(position.xz());
                let to = position.xz() + by;
                let y = self.ground(to) + above;
                self.map.props[i].position = Vec3::new(to.x, y, to.y);
                self.touch_objects();
            }
            Selection::Creature(i) => {
                if let Some(creature) = self.map.creatures.get_mut(i) {
                    creature.at += by;
                    self.touch_objects();
                }
            }
            Selection::Spawn(i) => {
                let Some(&spawn) = self.map.spawns.get(i) else {
                    return;
                };
                let to = spawn.xz() + by;
                self.map.spawns[i] = Vec3::new(to.x, self.ground(to), to.y);
                self.touch_objects();
            }
        }
    }

    /// Turns something: by `angle` radians, or by a quarter turn for what is laid out along the
    /// axes (see [`Turns`]).
    pub fn rotate(&mut self, selection: Selection, angle: f32) {
        match selection {
            Selection::Element(i) => {
                if let Some(element) = self.map.elements.get_mut(i)
                    && rotate_element(element, angle)
                {
                    self.touch_city();
                }
            }
            Selection::Prop(i) => {
                if let Some(prop) = self.map.props.get_mut(i) {
                    prop.yaw += angle;
                    self.touch_objects();
                }
            }
            Selection::Creature(i) => {
                if let Some(creature) = self.map.creatures.get_mut(i) {
                    creature.yaw += angle;
                    self.touch_objects();
                }
            }
            Selection::Spawn(_) => {}
        }
    }

    /// Whether something can be turned at all, and by how much a click turns it.
    pub fn turns(&self, selection: Selection) -> Option<Turns> {
        match selection {
            Selection::Element(i) => match self.map.elements.get(i)? {
                // Houses are lined up along the axes.
                Element::Row(_) => Some(Turns::Quarters),
                Element::Bench(_) => Some(Turns::Free),
                element => element.yaw().map(|_| Turns::Free),
            },
            Selection::Prop(_) | Selection::Creature(_) => Some(Turns::Free),
            Selection::Spawn(_) => None,
        }
    }

    /// Which way something faces, as an angle around the vertical axis (see [`Turns`]).
    pub fn yaw(&self, selection: Selection) -> Option<f32> {
        match selection {
            Selection::Prop(i) => Some(self.map.props.get(i)?.yaw),
            Selection::Creature(i) => Some(self.map.creatures.get(i)?.yaw),
            Selection::Element(i) => {
                let facing = match self.map.elements.get(i)? {
                    Element::Row(row) => row.facing,
                    Element::Bench(bench) => bench.facing,
                    element => return element.yaw(),
                };
                // The same angle as a prop facing that way: `-z` is 0.
                Some((-facing.x).atan2(-facing.y))
            }
            Selection::Spawn(_) => None,
        }
    }

    /// Turns something to face `yaw`: exactly for props and creatures, to the nearest quarter
    /// turn for what is laid out along the axes.
    pub fn set_yaw(&mut self, selection: Selection, yaw: f32) {
        match selection {
            Selection::Prop(i) => {
                if let Some(prop) = self.map.props.get_mut(i) {
                    prop.yaw = yaw;
                    self.touch_objects();
                }
            }
            Selection::Creature(i) => {
                if let Some(creature) = self.map.creatures.get_mut(i) {
                    creature.yaw = yaw;
                    self.touch_objects();
                }
            }
            Selection::Element(_) => {
                let Some(now) = self.yaw(selection) else {
                    return;
                };
                if let Some(Turns::Free) = self.turns(selection) {
                    self.rotate(selection, yaw - now);
                    return;
                }
                let quarters = ((yaw - now) / core::f32::consts::FRAC_PI_2).round() as i32;
                // A quarter turn here is a negative one in yaw.
                for _ in 0..(-quarters).rem_euclid(4) {
                    self.rotate(selection, 0.0);
                }
            }
            Selection::Spawn(_) => {}
        }
    }

    /// How far a prop is tipped forward and rolled sideways, in radians, if it can be: props, which
    /// are physical bodies, turn about every axis.
    pub fn tilt(&self, selection: Selection) -> Option<(f32, f32)> {
        match selection {
            Selection::Prop(i) => self.map.props.get(i).map(|prop| (prop.pitch, prop.roll)),
            _ => None,
        }
    }

    /// Tips and rolls a prop, in radians.
    pub fn set_tilt(&mut self, selection: Selection, pitch: f32, roll: f32) {
        if let Selection::Prop(i) = selection
            && let Some(prop) = self.map.props.get_mut(i)
        {
            (prop.pitch, prop.roll) = (pitch, roll);
            self.touch_objects();
        }
    }

    /// Puts a prop exactly at `position`, up or down included.
    pub fn set_position(&mut self, selection: Selection, position: Vec3) {
        if let Selection::Prop(i) = selection
            && let Some(prop) = self.map.props.get_mut(i)
        {
            prop.position = position;
            self.touch_objects();
        }
    }

    /// Sets the height of a prop, in meters.
    pub fn set_height(&mut self, selection: Selection, y: f32) {
        if let Selection::Prop(i) = selection
            && let Some(prop) = self.map.props.get_mut(i)
        {
            prop.position.y = y;
            self.touch_objects();
        }
    }

    /// Where an end of a row of houses would go if dragged to `to`: along its street, at least
    /// [`MIN_ROW`] from the other end. `None` if that's where it is, or if the row is too short.
    pub fn row_end_target(&self, index: usize, end: RowEnd, to: Vec2) -> Option<Vec2> {
        let Some(Element::Row(row)) = self.map.elements.get(index) else {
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
    pub fn set_row_end(&mut self, index: usize, end: RowEnd, to: Vec2) {
        let Some(new) = self.row_end_target(index, end, to) else {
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
    pub fn edge_target(&self, index: usize, edge: Edge, to: f32) -> Option<f32> {
        let Some(Element::Rooftops(block)) = self.map.elements.get(index) else {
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
    pub fn set_edge(&mut self, index: usize, edge: Edge, to: f32) {
        let Some(to) = self.edge_target(index, edge, to) else {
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
        if let Selection::Prop(_) = selection {
            return self.scale(selection).map_or(Size::Fixed, Size::Uniform);
        }
        let Selection::Element(index) = selection else {
            return Size::Fixed;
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
        let Selection::Element(index) = selection else {
            return;
        };
        match (self.map.elements.get(index).copied(), size) {
            (Some(Element::Row(row)), Size::Length(length)) => {
                let direction = (row.end - row.start).normalize_or_zero();
                self.set_row_end(index, RowEnd::End, row.start + direction * length);
            }
            (Some(Element::Rooftops(block)), Size::Area(area)) => {
                self.set_edge(index, Edge::East, block.x0 + area.x);
                self.set_edge(index, Edge::South, block.z0 + area.y);
            }
            _ => {}
        }
    }

    /// Takes something off the map. The last place to appear stays: a map needs one.
    pub fn remove(&mut self, selection: Selection) -> bool {
        match selection {
            Selection::Element(i) if i < self.map.elements.len() => {
                self.map.elements.remove(i);
                self.touch_city();
            }
            Selection::Prop(i) if i < self.map.props.len() => {
                self.map.props.remove(i);
                self.touch_objects();
            }
            Selection::Creature(i) if i < self.map.creatures.len() => {
                self.map.creatures.remove(i);
                self.touch_objects();
            }
            Selection::Spawn(i) if i < self.map.spawns.len() && self.map.spawns.len() > 1 => {
                self.map.spawns.remove(i);
                self.touch_objects();
            }
            _ => return false,
        }
        true
    }

    /// What a thing is made of, to put another like it on the map later. `None` for what there is
    /// only one of: the landmarks are laid out in one place.
    pub fn copy_of(&self, selection: Selection) -> Option<Copied> {
        Some(match selection {
            Selection::Element(i) => {
                let element = *self.map.elements.get(i)?;
                footprint::of(&element)?;
                Copied::Element(element)
            }
            Selection::Prop(i) => Copied::Prop(*self.map.props.get(i)?),
            Selection::Creature(i) => Copied::Creature(*self.map.creatures.get(i)?),
            Selection::Spawn(i) => Copied::Spawn(*self.map.spawns.get(i)?),
        })
    }

    /// Puts a copy on the map, where it was taken from. Returns it.
    pub fn paste_one(&mut self, copied: Copied) -> Selection {
        match copied {
            Copied::Element(element) => {
                self.map.elements.push(element);
                self.touch_city();
                Selection::Element(self.map.elements.len() - 1)
            }
            Copied::Prop(prop) => {
                self.map.props.push(prop);
                self.touch_objects();
                Selection::Prop(self.map.props.len() - 1)
            }
            Copied::Creature(creature) => {
                self.map.creatures.push(creature);
                self.touch_objects();
                Selection::Creature(self.map.creatures.len() - 1)
            }
            Copied::Spawn(spawn) => {
                self.map.spawns.push(spawn);
                self.touch_objects();
                Selection::Spawn(self.map.spawns.len() - 1)
            }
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
        self.map.elements.insert(at, element);
        self.touch_city();
        Selection::Element(at)
    }

    /// Adds or removes a landmark: there is at most one of each.
    pub fn toggle_landmark(&mut self, element: Element) -> Option<Selection> {
        if let Some(i) = self.map.elements.iter().position(|e| *e == element) {
            self.map.elements.remove(i);
            self.touch_city();
            None
        } else {
            Some(self.add_element(element))
        }
    }

    /// Puts a prop at `at`, resting on the ground.
    pub fn add_prop(&mut self, kind: PropKind, at: Vec2, yaw: f32) -> Selection {
        let mut placement = Placement::new(kind, Vec3::new(at.x, 0.0, at.y), yaw);
        placement.position.y = self.ground(at) + rest_height(&placement);
        self.map.props.push(placement);
        self.touch_objects();
        Selection::Prop(self.map.props.len() - 1)
    }

    /// Puts a creature at `at`, which the server places on the ground when it starts.
    pub fn add_creature(&mut self, kind: NpcKind, at: Vec2, yaw: f32) -> Selection {
        self.map.creatures.push(Creature { kind, at, yaw });
        self.touch_objects();
        Selection::Creature(self.map.creatures.len() - 1)
    }

    /// Adds a place for players to appear, on the ground at `at`.
    pub fn add_spawn(&mut self, at: Vec2) -> Selection {
        let position = Vec3::new(at.x, self.ground(at), at.y);
        self.map.spawns.push(position);
        self.touch_objects();
        Selection::Spawn(self.map.spawns.len() - 1)
    }

    /// Puts every prop on the ground again, at the height it rests on it. Returns how many moved.
    pub fn drop_props(&mut self) -> usize {
        let props: Vec<Selection> = (0..self.map.props.len()).map(Selection::Prop).collect();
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
    let size = placement.kind.definition().shape.size() * placement.scale;
    (turned * size).y / 2.0 + 0.02
}

/// What an element is, in a few words.
pub fn element_label(element: &Element) -> String {
    match element {
        Element::Ground => "Ground".into(),
        Element::Plaza => "Plaza".into(),
        Element::Boundaries => "Avenue ends".into(),
        Element::Horizon => "Horizon".into(),
        Element::DropTower => "Drop tower".into(),
        Element::TrainingYard => "Training yard".into(),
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
    }
}

pub(super) fn translate_element(element: &mut Element, by: Vec2) {
    match element {
        Element::Row(Row { start, end, .. }) => {
            *start += by;
            *end += by;
        }
        Element::Rooftops(Rooftops { x0, x1, z0, z1 }) => {
            *x0 += by.x;
            *x1 += by.x;
            *z0 += by.y;
            *z1 += by.y;
        }
        Element::TownHall(TownHall { x, z, .. })
        | Element::CouncilPalace(CouncilPalace { x, z, .. }) => {
            *x += by.x;
            *z += by.y;
        }
        Element::Fountain(fountain) => fountain.center += by,
        Element::Stall(stall) => stall.at += by,
        Element::Bench(bench) => bench.at += by,
        Element::Tree(tree) => tree.at += by,
        Element::Lantern(lantern) => lantern.at += by,
        Element::Imported(model) => model.at += by,
        _ => {}
    }
}

/// Turns an element on the spot by `angle` radians, or by a quarter for a row of houses. Returns
/// whether it can turn.
pub(super) fn rotate_element(element: &mut Element, angle: f32) -> bool {
    let quarter = Vec2::perp;
    match element {
        Element::Row(Row { start, end, facing }) => {
            let middle = (*start + *end) / 2.0;
            *start = middle + quarter(*start - middle);
            *end = middle + quarter(*end - middle);
            *facing = quarter(*facing);
            true
        }
        Element::Bench(Bench { facing, .. }) => {
            *facing = turn_by(*facing, angle);
            true
        }
        element => match element.yaw_mut() {
            Some(yaw) => {
                *yaw += angle;
                true
            }
            None => false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sukid_shared::city::Tree;

    fn document() -> Document {
        Document::blank(Vec2::splat(100.0), true)
    }

    #[test]
    fn props_keep_their_height_above_a_changing_ground() {
        let mut doc = document();
        doc.map.terrain.as_mut().unwrap().set_node(30, 25, 3.0);
        let node = doc.map.terrain.as_ref().unwrap().node_position(30, 25);
        let selection = doc.add_prop(PropKind::Crate, node, 0.0);
        let Selection::Prop(i) = selection else {
            unreachable!()
        };
        assert!(doc.map.props[i].position.y > 3.0);
        let before = doc.map.props[i].position.y - doc.ground(node);
        doc.translate(selection, Vec2::new(40.0, 0.0));
        let at = doc.map.props[i].position;
        assert!((at.y - doc.ground(at.xz()) - before).abs() < 1e-4);
    }

    #[test]
    fn elements_move_and_turn_with_their_parts() {
        let mut doc = document();
        let row = doc.add_element(Element::Row(Row {
            start: Vec2::new(0.0, 0.0),
            end: Vec2::new(20.0, 0.0),
            facing: Vec2::Y,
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
        }));
        // Everything placed in one spot scales as a whole; a spawn point has no size.
        assert_eq!(doc.size(tree), Size::Uniform(1.0));
        doc.set_size(tree, Size::Uniform(2.5));
        assert_eq!(doc.size(tree), Size::Uniform(2.5));
        doc.set_size(tree, Size::Uniform(1_000.0));
        assert_eq!(doc.size(tree), Size::Uniform(50.0));
        assert_eq!(doc.size(Selection::Spawn(0)), Size::Fixed);
    }

    #[test]
    fn a_prop_turns_about_every_axis_and_scales() {
        let mut doc = document();
        let prop = doc.add_prop(PropKind::Crate, Vec2::new(4.0, 4.0), 0.0);
        assert_eq!(doc.tilt(prop), Some((0.0, 0.0)));
        doc.set_tilt(prop, 0.5, -0.25);
        doc.set_yaw(prop, 1.0);
        assert_eq!(doc.tilt(prop), Some((0.5, -0.25)));
        let Selection::Prop(i) = prop else {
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
        }));
        assert_eq!(doc.tilt(tree), None);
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
            x: 0.0,
            z: -100.0,
            yaw: 0.0,
            scale: 1.0,
        }));
        let tree = doc.add_element(Element::Tree(Tree {
            at: Vec2::new(5.0, 5.0),
            yaw: 0.0,
            scale: 1.0,
        }));
        let bench = doc.add_element(Element::Bench(Bench {
            at: Vec2::new(8.0, 8.0),
            facing: Vec2::Y,
            scale: 1.0,
        }));
        for thing in [palace, tree, bench] {
            assert_eq!(doc.turns(thing), Some(Turns::Free));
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
        assert!(!doc.remove(Selection::Spawn(0)));
        let second = doc.add_spawn(Vec2::new(10.0, 10.0));
        assert!(doc.remove(second));
        assert_eq!(doc.copy_of(Selection::Element(0)), None);
        let tree = doc.add_element(Element::Tree(Tree {
            at: Vec2::ZERO,
            yaw: 0.0,
            scale: 1.0,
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
        big.scale = 2.0;
        assert!(rest_height(&big) > 1.9 * (crate_height - 0.02));
    }
}
