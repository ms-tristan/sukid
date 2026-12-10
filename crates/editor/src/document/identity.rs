//! Which thing of the map a [`Selection`] is: its [`Id`] says, wherever the thing is in the lists,
//! and everything that adds to the map or takes from it keeps the ids in step.

use sukid_shared::city::Element;
use sukid_shared::map::{Creature, Placement};

use sukid_shared::pose::Pose;

use super::{Document, Id, Selection};

/// Where a thing is in the lists of the map, as of now: not to be kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Slot {
    Element(usize),
    Prop(usize),
    Creature(usize),
    Spawn(usize),
}

fn find(ids: &[Id], id: Id) -> Option<usize> {
    ids.iter().position(|&candidate| candidate == id)
}

impl Document {
    /// Where the thing is in the lists, or `None` if it is not on the map any more.
    pub(super) fn slot(&self, selection: Selection) -> Option<Slot> {
        match selection {
            Selection::Element(id) => self.ids.element_place(id).map(Slot::Element),
            Selection::Prop(id) => find(&self.ids.props, id).map(Slot::Prop),
            Selection::Creature(id) => find(&self.ids.creatures, id).map(Slot::Creature),
            Selection::Spawn(id) => find(&self.ids.spawns, id).map(Slot::Spawn),
        }
    }

    /// Whether this is still on the map: a selection outlives the changes that remove its thing.
    pub fn contains(&self, selection: Selection) -> bool {
        self.slot(selection).is_some()
    }

    /// The element, if the selection is one that is still on the map.
    pub fn element(&self, selection: Selection) -> Option<&Element> {
        match self.slot(selection)? {
            Slot::Element(i) => self.map.elements.get(i),
            _ => None,
        }
    }

    /// The prop, if the selection is one that is still on the map.
    pub fn prop(&self, selection: Selection) -> Option<&Placement> {
        match self.slot(selection)? {
            Slot::Prop(i) => self.map.props.get(i),
            _ => None,
        }
    }

    /// The creature, if the selection is one that is still on the map.
    pub fn creature(&self, selection: Selection) -> Option<&Creature> {
        match self.slot(selection)? {
            Slot::Creature(i) => self.map.creatures.get(i),
            _ => None,
        }
    }

    /// Puts an element in the place of the one selected (the same thing, changed).
    pub fn replace_element(&mut self, selection: Selection, element: Element) {
        if let Some(Slot::Element(i)) = self.slot(selection) {
            self.map.elements[i] = element;
            self.touch_city();
            self.touch_objects();
        }
    }

    /// Puts a prop in the place of the one selected (the same thing, changed).
    pub fn replace_prop(&mut self, selection: Selection, prop: Placement) {
        if let Some(Slot::Prop(i)) = self.slot(selection) {
            self.map.props[i] = prop;
            self.touch_objects();
        }
    }

    /// Puts a creature in the place of the one selected (the same thing, changed).
    pub fn replace_creature(&mut self, selection: Selection, creature: Creature) {
        if let Some(Slot::Creature(i)) = self.slot(selection) {
            self.map.creatures[i] = creature;
            self.touch_objects();
        }
    }

    /// The place of an element in the city's list, which is the order it is built in.
    pub fn element_index(&self, selection: Selection) -> Option<usize> {
        match self.slot(selection)? {
            Slot::Element(index) => Some(index),
            _ => None,
        }
    }

    /// Every element, with what names it.
    pub fn elements(&self) -> impl Iterator<Item = (Selection, &Element)> {
        let named = self.ids.elements.iter().map(|&id| Selection::Element(id));
        named.zip(&self.map.elements)
    }

    /// Every prop, with what names it.
    pub fn props(&self) -> impl Iterator<Item = (Selection, &Placement)> {
        let named = self.ids.props.iter().map(|&id| Selection::Prop(id));
        named.zip(&self.map.props)
    }

    /// Every creature, with what names it.
    pub fn creatures(&self) -> impl Iterator<Item = (Selection, &Creature)> {
        let named = self.ids.creatures.iter().map(|&id| Selection::Creature(id));
        named.zip(&self.map.creatures)
    }

    /// Every place to appear, with what names it.
    pub fn spawns(&self) -> impl Iterator<Item = (Selection, &Pose)> {
        let named = self.ids.spawns.iter().map(|&id| Selection::Spawn(id));
        named.zip(&self.map.spawns)
    }

    /// Adds an element at `at` in the city's list.
    pub(super) fn insert_element(&mut self, at: usize, element: Element) -> Selection {
        let id = self.ids.mint();
        self.map.elements.insert(at, element);
        self.ids.elements.insert(at, id);
        self.ids.moved();
        self.touch_city();
        Selection::Element(id)
    }

    pub(super) fn push_prop(&mut self, prop: Placement) -> Selection {
        let id = self.ids.mint();
        self.map.props.push(prop);
        self.ids.props.push(id);
        self.touch_objects();
        Selection::Prop(id)
    }

    pub(super) fn push_creature(&mut self, creature: Creature) -> Selection {
        let id = self.ids.mint();
        self.map.creatures.push(creature);
        self.ids.creatures.push(id);
        self.touch_objects();
        Selection::Creature(id)
    }

    pub(super) fn push_spawn(&mut self, spawn: Pose) -> Selection {
        let id = self.ids.mint();
        self.map.spawns.push(spawn);
        self.ids.spawns.push(id);
        self.touch_objects();
        Selection::Spawn(id)
    }

    /// Puts `elements` in the place of the one at `at` in the city's list. Returns them.
    pub(super) fn splice_elements(&mut self, at: usize, elements: Vec<Element>) -> Vec<Selection> {
        let ids: Vec<Id> = elements.iter().map(|_| self.ids.mint()).collect();
        self.map.elements.splice(at..=at, elements);
        self.ids.elements.splice(at..=at, ids.iter().copied());
        self.ids.moved();
        self.touch_city();
        ids.into_iter().map(Selection::Element).collect()
    }

    /// Takes the thing in `slot` off the map.
    pub(super) fn take(&mut self, slot: Slot) {
        match slot {
            Slot::Element(i) => {
                self.map.elements.remove(i);
                self.ids.elements.remove(i);
                self.ids.moved();
                self.touch_city();
            }
            Slot::Prop(i) => {
                self.map.props.remove(i);
                self.ids.props.remove(i);
                self.touch_objects();
            }
            Slot::Creature(i) => {
                self.map.creatures.remove(i);
                self.ids.creatures.remove(i);
                self.touch_objects();
            }
            Slot::Spawn(i) => {
                self.map.spawns.remove(i);
                self.ids.spawns.remove(i);
                self.touch_objects();
            }
        }
    }
}
