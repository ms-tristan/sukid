//! How a thing stands on the map, whatever kind of thing it is: where, turned and sized how, and
//! which of that it is free to change. Every other operation on a single thing (moving it,
//! turning it, tipping it, sizing it) goes through the three functions that know the kinds:
//! [`Document::pose`], [`Document::freedom`] and [`Document::set_pose`].

use bevy::math::{Vec2, Vec3};
use sukid_shared::city::Element;
use sukid_shared::pose::{Freedom, Pose, SCALES};

use super::identity::Slot;
use super::{Document, Selection, Turns};
use crate::footprint;

impl Document {
    /// How the thing stands. What stands on the ground is at the middle of its footprint, at the
    /// height of the ground there.
    pub fn pose(&self, selection: Selection) -> Option<Pose> {
        Some(match self.slot(selection)? {
            Slot::Element(i) => {
                let element = self.map.elements.get(i)?;
                if let Element::Part(part) = element {
                    // Where it is in the world, whatever the ground.
                    return Some(Pose::at(part.at).facing(part.yaw));
                }
                let middle = footprint::of(element)?.center();
                let floating = element.height().unwrap_or(0.0);
                let pose = match element {
                    // A row's direction is the way its houses face.
                    Element::Row(row) => {
                        Pose::default().facing((-row.facing.x).atan2(-row.facing.y))
                    }
                    element => element.pose().unwrap_or_default(),
                };
                Pose {
                    position: self.on_ground(middle) + Vec3::Y * floating,
                    ..pose
                }
            }
            Slot::Prop(i) => self.map.props.get(i)?.pose,
            Slot::Creature(i) => {
                let pose = self.map.creatures.get(i)?.pose;
                Pose {
                    position: self.on_ground(pose.ground_position()),
                    ..pose
                }
            }
            Slot::Spawn(i) => *self.map.spawns.get(i)?,
        })
    }

    /// What can be changed of the thing's pose.
    pub fn freedom(&self, selection: Selection) -> Freedom {
        match self.slot(selection) {
            Some(Slot::Element(i)) => match &self.map.elements[i] {
                // Houses are lined up along the axes.
                Element::Row(_) => Freedom {
                    height: true,
                    turn: Some(Turns::Quarters),
                    ..Freedom::PLACED
                },
                element => element.freedom(),
            },
            Some(Slot::Prop(_)) => Freedom::BODY,
            Some(Slot::Creature(_)) => Freedom::TURNING,
            // Players choose where they look: a place to appear has no facing the game honors.
            Some(Slot::Spawn(_)) => Freedom {
                height: true,
                ..Freedom::PLACED
            },
            None => Freedom::PLACED,
        }
    }

    /// Stands the thing as `pose` says, as far as it is free to: what it isn't free to change is
    /// left as it is.
    pub fn set_pose(&mut self, selection: Selection, pose: Pose) {
        let (Some(slot), Some(old)) = (self.slot(selection), self.pose(selection)) else {
            return;
        };
        let free = self.freedom(selection);
        let moved = pose.ground_position() - old.ground_position();
        let turned = free.turn.is_some() && pose.yaw != old.yaw;
        match slot {
            Slot::Element(i) => {
                if let Element::Part(part) = &mut self.map.elements[i] {
                    part.at = pose.position;
                    if free.turn.is_some() {
                        part.yaw = pose.yaw;
                    }
                    self.touch_city();
                    return;
                }
                let ground = self.ground(pose.ground_position());
                let element = &mut self.map.elements[i];
                element.translate(moved);
                // Moved up or down, it floats as high as it is put; moved along the ground, it
                // keeps its height above it.
                if pose.position.y != old.position.y {
                    element.set_height(pose.position.y - ground);
                }
                // What has a pose of its own is turned and sized through it.
                if let Some(mut own) = element.pose() {
                    if free.turn == Some(Turns::Free) {
                        own.yaw = pose.yaw;
                    }
                    if free.scale {
                        own.scale = pose.scale;
                    }
                    element.set_pose(own);
                }
                if let (Element::Row(row), true) = (element, turned) {
                    // A quarter turn here is a negative one in yaw.
                    let quarters = ((pose.yaw - old.yaw) / core::f32::consts::FRAC_PI_2).round();
                    for _ in 0..(-(quarters as i32)).rem_euclid(4) {
                        row.quarter_turn();
                    }
                }
                self.touch_city();
            }
            Slot::Prop(i) => {
                let above = old.position.y - self.ground(old.ground_position());
                let new = &mut self.map.props[i].pose;
                *new = Pose {
                    scale: pose.scale.clamp(*SCALES.start(), *SCALES.end()),
                    ..pose
                };
                // Moved on the ground only, it keeps its height above it; moved up or down, the
                // height asked for is the one it gets.
                if pose.position.y == old.position.y {
                    let y = self.ground(pose.ground_position()) + above;
                    self.map.props[i].pose.position.y = y;
                }
                self.touch_objects();
            }
            Slot::Creature(i) => {
                let creature = &mut self.map.creatures[i];
                creature.pose.position = Vec3::new(pose.position.x, 0.0, pose.position.z);
                creature.pose.yaw = pose.yaw;
                self.touch_objects();
            }
            Slot::Spawn(i) => {
                let at = pose.ground_position();
                let above = old.position.y - self.ground(old.ground_position());
                let height = if pose.position.y == old.position.y {
                    self.ground(at) + above
                } else {
                    pose.position.y
                };
                self.map.spawns[i] = Pose::at(Vec3::new(at.x, height, at.y));
                self.touch_objects();
            }
        }
    }

    // What follows asks or changes one part of the pose.

    /// Where something stands, at ground level.
    pub fn position(&self, selection: Selection) -> Option<Vec3> {
        self.pose(selection).map(|pose| pose.position)
    }

    /// Which way something faces, if it turns (see [`Turns`]).
    pub fn yaw(&self, selection: Selection) -> Option<f32> {
        self.freedom(selection)
            .turn
            .and(self.pose(selection))
            .map(|pose| pose.yaw)
    }

    /// Whether something can be turned at all, and by how much a click turns it.
    pub fn turns(&self, selection: Selection) -> Option<Turns> {
        self.freedom(selection).turn
    }

    /// How far a thing is tipped forward and rolled sideways, in radians, if it can be.
    pub fn tilt(&self, selection: Selection) -> Option<(f32, f32)> {
        let pose = self.pose(selection)?;
        self.freedom(selection)
            .tilt
            .then_some((pose.pitch, pose.roll))
    }

    /// How many times bigger than its definition something is, if it can be sized.
    pub fn scale(&self, selection: Selection) -> Option<f32> {
        let pose = self.pose(selection)?;
        self.freedom(selection).scale.then_some(pose.scale)
    }

    /// Moves something on the ground plane. What lies above the ground keeps its height above it.
    pub fn translate(&mut self, selection: Selection, by: Vec2) {
        if let Some(pose) = self.pose(selection)
            && by != Vec2::ZERO
        {
            let at = pose.ground_position() + by;
            let position = Vec3::new(at.x, pose.position.y, at.y);
            self.set_pose(selection, Pose { position, ..pose });
        }
    }

    /// Turns something by `angle` radians (or by a quarter turn, for what is laid out along the
    /// axes).
    pub fn rotate(&mut self, selection: Selection, angle: f32) {
        if let (Some(pose), Some(turns)) = (self.pose(selection), self.turns(selection)) {
            let yaw = match turns {
                Turns::Free => pose.yaw + angle,
                // A quarter turn here is a negative one in yaw.
                Turns::Quarters => pose.yaw - core::f32::consts::FRAC_PI_2,
            };
            self.set_pose(selection, Pose { yaw, ..pose });
        }
    }

    /// Turns something to face `yaw`: exactly for what turns freely, to the nearest quarter turn
    /// for what is laid out along the axes.
    pub fn set_yaw(&mut self, selection: Selection, yaw: f32) {
        if let Some(pose) = self.pose(selection) {
            self.set_pose(selection, Pose { yaw, ..pose });
        }
    }

    /// Tips and rolls a thing, in radians.
    pub fn set_tilt(&mut self, selection: Selection, pitch: f32, roll: f32) {
        if let Some(pose) = self.pose(selection)
            && self.freedom(selection).tilt
        {
            self.set_pose(
                selection,
                Pose {
                    pitch,
                    roll,
                    ..pose
                },
            );
        }
    }

    /// Puts a thing exactly at `position`, up or down included.
    pub fn set_position(&mut self, selection: Selection, position: Vec3) {
        if let Some(pose) = self.pose(selection) {
            self.set_pose(selection, Pose { position, ..pose });
        }
    }

    /// Sets the height of a thing that can be put up and down, in meters.
    pub fn set_height(&mut self, selection: Selection, y: f32) {
        if let Some(pose) = self.pose(selection)
            && self.freedom(selection).height
        {
            let position = pose.position.with_y(y);
            self.set_pose(selection, Pose { position, ..pose });
        }
    }

    /// Sizes what can be sized (within the limits the game accepts), around its middle. Returns
    /// whether it changed.
    pub fn set_scale(&mut self, selection: Selection, scale: f32) -> bool {
        let (Some(pose), true) = (self.pose(selection), self.freedom(selection).scale) else {
            return false;
        };
        let scale = scale.clamp(*SCALES.start(), *SCALES.end());
        if scale == pose.scale {
            return false;
        }
        self.set_pose(selection, Pose { scale, ..pose });
        true
    }
}
