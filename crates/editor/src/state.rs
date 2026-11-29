//! What the editor is doing: the tool in hand, what is selected, where the mouse points.

use bevy::math::{Vec2, Vec3};
use bevy::prelude::Ray3d;
use bevy::prelude::Resource;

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

/// What is selected: one thing, or several. The last one chosen is the primary one: the one the
/// inspector shows when there is only a single thing to show, and the one a drag grabs.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct Selected {
    items: Vec<Selection>,
}

impl Selected {
    /// Everything selected, in the order it was chosen.
    pub fn items(&self) -> &[Selection] {
        &self.items
    }

    /// The thing chosen last.
    pub fn primary(&self) -> Option<Selection> {
        self.items.last().copied()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn contains(&self, selection: Selection) -> bool {
        self.items.contains(&selection)
    }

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

    /// Adds it, as the primary one, unless it's already selected.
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

    pub fn say(&mut self, text: impl Into<String>) {
        self.text = text.into();
        self.error = false;
        self.age = 0.0;
    }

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
    /// Quarter turns, for what is laid out along the axes.
    pub quarter: u8,
    /// Radians, for the rest.
    pub yaw: f32,
    /// Which side of its street a row of houses faces, flipped by `F`.
    pub street: StreetSide,
}

impl Turn {
    /// The step of a free turn, in radians.
    pub const STEP: f32 = core::f32::consts::PI / 12.0;

    /// Turns by `steps` of [`Self::STEP`] (and as many quarters, for what is laid out along the
    /// axes): positive is clockwise seen from above.
    pub fn rotate(&mut self, steps: i32) {
        self.quarter = (i32::from(self.quarter) + steps).rem_euclid(4) as u8;
        self.yaw = (self.yaw + steps as f32 * Self::STEP).rem_euclid(core::f32::consts::TAU);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::Vec2;
    use sukid_shared::props::PropKind;

    #[test]
    fn selecting_replaces_and_toggling_adds_and_removes() {
        let mut selected = Selected::default();
        assert!(selected.is_empty() && selected.primary().is_none());
        selected.select(Selection::Prop(1));
        selected.toggle(Selection::Prop(2));
        assert_eq!(selected.items(), [Selection::Prop(1), Selection::Prop(2)]);
        // The last one chosen is the primary one.
        assert_eq!(selected.primary(), Some(Selection::Prop(2)));
        selected.toggle(Selection::Prop(1));
        assert_eq!(selected.items(), [Selection::Prop(2)]);
        selected.select(Selection::Spawn(0));
        assert_eq!(selected.len(), 1);
        selected.clear();
        assert!(selected.is_empty());
    }

    #[test]
    fn nothing_is_selected_twice() {
        let mut selected = Selected::default();
        selected.add(Selection::Prop(0));
        selected.add(Selection::Prop(0));
        selected.replace([Selection::Prop(3), Selection::Prop(3), Selection::Prop(4)]);
        assert_eq!(selected.items(), [Selection::Prop(3), Selection::Prop(4)]);
        selected.set(None);
        assert!(selected.is_empty());
        selected.set(Some(Selection::Prop(7)));
        assert!(selected.contains(Selection::Prop(7)));
    }

    #[test]
    fn what_left_the_document_is_forgotten() {
        let mut document = Document::blank(Vec2::splat(50.0), false);
        let kept = document.add_prop(PropKind::Crate, Vec2::ZERO, 0.0);
        let mut selected = Selected::default();
        selected.replace([kept, Selection::Prop(9), Selection::Creature(0)]);
        selected.retain_valid(&document);
        assert_eq!(selected.items(), [kept]);
    }
}
