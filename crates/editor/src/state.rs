//! What the editor is doing: the tool in hand, what is selected, where the mouse points.

use bevy::math::{Vec2, Vec3};
use bevy::prelude::Ray3d;
use bevy::prelude::{ButtonInput, KeyCode, Resource};

use crate::brush::Brush;
use crate::catalog::Entry;
use crate::document::{Document, Selection};

/// The tool in hand.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub enum Tool {
    /// Click to select, drag to move.
    Select,
    /// Click to put something on the map.
    Place(Entry),
    /// Paint the relief.
    Terrain,
}

/// What is selected: one thing, or several, in the order they were chosen.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct Selected {
    items: Vec<Selection>,
}

impl Selected {
    /// Everything selected, in the order it was chosen.
    pub fn items(&self) -> &[Selection] {
        &self.items
    }

    /// Whether nothing is selected.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// How many things are selected.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether this is one of the selected things.
    pub fn contains(&self, selection: Selection) -> bool {
        self.items.contains(&selection)
    }

    /// Selects nothing.
    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// Selects only this.
    pub fn select(&mut self, selection: Selection) {
        self.items.clear();
        self.items.push(selection);
    }

    /// Selects only this, or nothing.
    pub fn set(&mut self, selection: Option<Selection>) {
        self.items.clear();
        self.items.extend(selection);
    }

    /// Adds it if it isn't selected, removes it if it is.
    pub fn toggle(&mut self, selection: Selection) {
        match self.items.iter().position(|&item| item == selection) {
            Some(at) => {
                self.items.remove(at);
            }
            None => self.items.push(selection),
        }
    }

    /// Selects these, and nothing else.
    pub fn select_all(&mut self, items: impl IntoIterator<Item = Selection>) {
        self.items.clear();
        self.items.extend(items);
        let mut seen = std::collections::HashSet::new();
        self.items.retain(|item| seen.insert(*item));
    }

    /// Adds it, unless it's already selected.
    pub fn add(&mut self, selection: Selection) {
        if !self.contains(selection) {
            self.items.push(selection);
        }
    }

    /// Selects exactly these.
    pub fn replace(&mut self, selections: impl IntoIterator<Item = Selection>) {
        self.items.clear();
        for selection in selections {
            self.add(selection);
        }
    }

    /// Forgets what is no longer in the document.
    pub fn retain_valid(&mut self, document: &Document) {
        self.items.retain(|&item| document.contains(item));
    }
}

/// Which of the keys that change what a click or a drag does are held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

impl Modifiers {
    /// Reads the keyboard: either key of a pair counts.
    pub fn read(keys: &ButtonInput<KeyCode>) -> Self {
        Self {
            shift: keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]),
            ctrl: keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]),
            alt: keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]),
        }
    }

    /// A click adds to what is selected instead of replacing it.
    pub fn adds(self) -> bool {
        self.shift || self.ctrl
    }
}

/// How positions snap, and what helps to see them.
#[derive(Resource, Debug)]
pub struct Grid {
    /// The size of a step, in meters; 0 for no snapping.
    pub snap: f32,
    pub show: bool,
    pub show_bounds: bool,
}

impl Default for Grid {
    fn default() -> Self {
        Self {
            snap: 1.0,
            show: true,
            show_bounds: true,
        }
    }
}

impl Grid {
    /// `p` moved to the nearest point of the grid, or as it is when snapping is off.
    pub fn snapped(&self, p: Vec2) -> Vec2 {
        if self.snap > 0.0 {
            (p / self.snap).round() * self.snap
        } else {
            p
        }
    }
}

/// Where the mouse points.
#[derive(Resource, Default, Debug)]
pub struct Cursor {
    pub ray: Option<Ray3d>,
    /// Where the ray meets the ground.
    pub ground: Option<Vec3>,
    /// The same, snapped to the grid, on the ground.
    pub snapped: Option<Vec3>,
    /// What is under it, when it can be selected.
    pub hover: Option<Selection>,
}

/// What the interface wants for itself, as of the last frame it was drawn.
#[derive(Resource, Default, Debug)]
pub struct UiState {
    /// The mouse is over a panel or a window.
    pub over_ui: bool,
    /// A text field has the keyboard.
    pub typing: bool,
}

/// The brush of the terrain tool.
#[derive(Resource, Default, Debug)]
pub struct BrushSettings(pub Brush);

/// A message for the status bar: what just happened, or what went wrong. It fades after a few
/// seconds.
#[derive(Resource, Default, Debug)]
pub struct Status {
    pub text: String,
    pub error: bool,
    /// Seconds since it was said.
    age: f32,
}

impl Status {
    /// How long a message stays, in seconds.
    const LIFETIME: f32 = 6.0;

    /// Says what happened.
    pub fn say(&mut self, text: impl Into<String>) {
        self.text = text.into();
        self.error = false;
        self.age = 0.0;
    }

    /// Says what went wrong.
    pub fn complain(&mut self, text: impl Into<String>) {
        self.text = text.into();
        self.error = true;
        self.age = 0.0;
    }

    /// Lets time pass; the message goes once it is old.
    pub fn tick(&mut self, seconds: f32) {
        self.age += seconds;
        if self.age > Self::LIFETIME {
            self.text.clear();
        }
    }
}

/// What is wrong with the map, as of the last check (see [`crate::validate`]).
#[derive(Resource, Default, Debug)]
pub struct Problems {
    pub list: Vec<crate::validate::Problem>,
    /// Whether the map was checked at all since it was opened.
    pub checked: bool,
}

/// Which side of its street a row of houses faces.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StreetSide {
    /// Towards the middle of the map.
    #[default]
    Inwards,
    /// Away from it.
    Outwards,
}

impl StreetSide {
    /// The other side.
    pub fn flipped(self) -> Self {
        match self {
            Self::Inwards => Self::Outwards,
            Self::Outwards => Self::Inwards,
        }
    }
}

/// How what is being placed is turned, by `Q` and `E`.
#[derive(Resource, Default, Debug)]
pub struct Turn {
    /// How far it is turned, in radians.
    pub yaw: f32,
    /// Which side of its street a row of houses faces, flipped by `F`.
    pub street: StreetSide,
}

impl Turn {
    /// The step of a free turn, in radians.
    const STEP: f32 = core::f32::consts::PI / 12.0;

    /// Turns by `steps` of [`Self::STEP`]: positive is clockwise seen from above.
    pub fn rotate(&mut self, steps: i32) {
        self.yaw = (self.yaw + steps as f32 * Self::STEP).rem_euclid(core::f32::consts::TAU);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Id;
    use bevy::math::Vec2;
    use sukid_shared::props::PropKind;

    #[test]
    fn selecting_replaces_and_toggling_adds_and_removes() {
        let mut selected = Selected::default();
        assert!(selected.is_empty());
        let (one, two) = (Selection::Prop(Id::test(1)), Selection::Prop(Id::test(2)));
        selected.select(one);
        selected.toggle(two);
        assert_eq!(selected.items(), [one, two]);
        selected.toggle(one);
        assert_eq!(selected.items(), [two]);
        selected.select(Selection::Spawn(Id::test(3)));
        assert_eq!(selected.len(), 1);
        selected.clear();
        assert!(selected.is_empty());
    }

    #[test]
    fn nothing_is_selected_twice() {
        let mut selected = Selected::default();
        selected.add(Selection::Prop(Id::test(0)));
        selected.add(Selection::Prop(Id::test(0)));
        selected.replace([
            Selection::Prop(Id::test(3)),
            Selection::Prop(Id::test(3)),
            Selection::Prop(Id::test(4)),
        ]);
        assert_eq!(
            selected.items(),
            [Selection::Prop(Id::test(3)), Selection::Prop(Id::test(4))]
        );
        selected.set(None);
        assert!(selected.is_empty());
        selected.set(Some(Selection::Prop(Id::test(7))));
        assert!(selected.contains(Selection::Prop(Id::test(7))));
    }

    #[test]
    fn what_left_the_document_is_forgotten() {
        let mut document = Document::blank(Vec2::splat(50.0), false);
        let kept = document.add_prop(PropKind::Crate, Vec2::ZERO, 0.0);
        let mut selected = Selected::default();
        selected.replace([
            kept,
            Selection::Prop(Id::test(9)),
            Selection::Creature(Id::test(0)),
        ]);
        selected.retain_valid(&document);
        assert_eq!(selected.items(), [kept]);
    }
}
