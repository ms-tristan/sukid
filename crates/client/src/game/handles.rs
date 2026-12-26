//! The handles of doors, the city's and the cars': each turns as its door is opened, and jerks when it
//! won't open. Whose handle was used, and what for, is said by what shows the door (see [`super::doors`]
//! and [`super::driving`]); how it moves is here.

use bevy::prelude::*;
use core::f32::consts::TAU;

/// How long a sprung handle is held down once its door is let go, and takes to come back up, in seconds.
const HELD: f32 = 0.14;
const BACK: f32 = 0.2;
/// How long a handle that won't turn is jerked, how many times, and how far, out of a whole turn of it.
pub(super) const JERKED: f32 = 0.5;
const JERKS: f32 = 3.0;
const GIVES: f32 = 0.4;

/// How a handle moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Motion {
    /// Up, its door shut.
    #[default]
    Rests,
    /// Turned as far as it goes, then let go of.
    Pressed,
    /// Turned as far as it goes, and left there: a bolt, while its door is open.
    Thrown,
    /// And back, as it shuts.
    Drawn,
    /// Tried for nothing.
    Jerked,
}

/// A handle, on the pivot it turns around, along `z`.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct DoorHandle {
    /// How far it turns, in radians, and how long that takes, in seconds.
    turn: f32,
    latch: f32,
    /// How it lies on its door.
    lies: Quat,
    motion: Motion,
    /// How long it has moved so, in seconds.
    since: f32,
}

impl DoorHandle {
    pub fn new(turn: f32, latch: f32, lies: Quat) -> Self {
        Self {
            turn,
            latch,
            lies,
            motion: Motion::Rests,
            since: 0.0,
        }
    }

    /// The same, thrown already: its door is open.
    pub fn thrown(self) -> Self {
        Self {
            motion: Motion::Thrown,
            since: self.latch,
            ..self
        }
    }

    pub fn press(&mut self) {
        self.go(Motion::Pressed);
    }

    pub fn throw(&mut self) {
        self.go(Motion::Thrown);
    }

    pub fn draw(&mut self) {
        self.go(Motion::Drawn);
    }

    pub fn jerk(&mut self) {
        self.go(Motion::Jerked);
    }

    fn go(&mut self, motion: Motion) {
        (self.motion, self.since) = (motion, 0.0);
    }

    /// How far it is turned now, out of 1, and whether it is still moving.
    fn turned(&self) -> (f32, bool) {
        let eased = |t: f32| {
            let t = t.clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let down = eased(self.since / self.latch);
        match self.motion {
            Motion::Rests => (0.0, false),
            Motion::Thrown => (down, self.since < self.latch),
            Motion::Drawn => (1.0 - down, self.since < self.latch),
            Motion::Pressed => {
                let up = eased((self.since - self.latch - HELD) / BACK);
                (down - up, self.since < self.latch + HELD + BACK)
            }
            Motion::Jerked => {
                let jerk = (self.since / JERKED * JERKS * TAU / 2.0).sin().abs();
                let on = self.since < JERKED;
                (if on { GIVES * jerk } else { 0.0 }, on)
            }
        }
    }
}

pub(super) fn turn(time: Res<Time>, mut handles: Query<(&mut DoorHandle, &mut Transform)>) {
    let dt = time.delta_secs();
    for (mut handle, mut transform) in &mut handles {
        let (turned, moves) = handle.turned();
        let rotation = handle.lies * Quat::from_rotation_z(turned * handle.turn);
        if transform.rotation != rotation {
            transform.rotation = rotation;
        }
        if moves {
            handle.since += dt;
        } else if !matches!(handle.motion, Motion::Rests | Motion::Thrown) {
            handle.go(Motion::Rests);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(mut handle: DoorHandle, since: f32) -> f32 {
        handle.since = since;
        handle.turned().0
    }

    #[test]
    fn a_pressed_handle_comes_back_a_thrown_one_stays_a_jerked_one_hardly_gives() {
        let handle = DoorHandle::new(1.0, 0.2, Quat::IDENTITY);
        assert_eq!(at(handle, 5.0), 0.0);
        let mut pressed = handle;
        pressed.press();
        assert_eq!(at(pressed, 0.0), 0.0);
        assert_eq!(at(pressed, 0.2 + HELD / 2.0), 1.0);
        assert_eq!(at(pressed, 0.2 + HELD + BACK), 0.0);
        let mut thrown = handle;
        thrown.throw();
        assert_eq!(at(thrown, 9.0), 1.0);
        thrown.draw();
        assert_eq!(at(thrown, 9.0), 0.0);
        let mut jerked = handle;
        jerked.jerk();
        let furthest = (0..100).map(|step| at(jerked, step as f32 * JERKED / 100.0));
        let furthest = furthest.fold(0.0, f32::max);
        assert!((0.3..0.5).contains(&furthest), "{furthest}");
        assert_eq!(at(jerked, JERKED + 0.01), 0.0);
    }
}
