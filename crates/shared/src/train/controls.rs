//! What a driver works in a car, at the post by each of its ends: the lever of its brake, the button of the
//! horn, and the handles of its end doors, which turn for nothing while no car is coupled there; and, from
//! the track, the lever of its coupler, which lets go of the train coupled to it.
//!
//! All with the pick-up press, as its side doors: the server decides which ([`used_control`]) and what it
//! does, and clients move what was worked as [`CarControls`] says.

use avian3d::prelude::Collider;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use super::{Block, CarDoors, CarPlace, placed, windows};
use crate::arena::Arena;
use crate::player;

/// What a driver reaches of a brake's lever, from its pivot, up or down, and of a horn's button.
const LEVER: Block = Block {
    center: Vec3::new(0.0, 0.1, 0.0),
    size: Vec3::new(0.24, 0.8, 0.22),
};
const BUTTON: Block = Block {
    center: Vec3::ZERO,
    size: Vec3::new(0.16, 0.24, 0.2),
};

/// What is reached of a coupler to let it go, around its face: from either side of the track.
const COUPLER: Block = Block {
    center: Vec3::ZERO,
    size: Vec3::new(0.7, 0.6, 1.5),
};

/// How a car's controls stand, an entry for each of its ends where there are two, the rear one first.
#[derive(
    Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect,
)]
pub struct CarControls {
    /// Whether its brake is on: on every car of its train, or none.
    pub brake: bool,
    /// How many times its horn's buttons were pressed, and its end doors' handles tried, wrapping round:
    /// clients show each one.
    pub pressed: [u8; 2],
    pub tried: [u8; 2],
    /// Whether another train is coupled at each end: what its lever there lets go of. Not a car of its own.
    pub coupled: [bool; 2],
}

/// How many times a horn sounded, wrapping round: clients sound it each time.
#[derive(
    Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect,
)]
pub struct Blasts(pub u8);

/// One of a car's controls, at its rear (0) or its front (1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Brake(usize),
    Button(usize),
    /// An end door nothing is coupled to: it stays shut.
    EndDoor(usize),
    /// The coupler holding another train.
    Coupler(usize),
}

/// The control of the car at `place` a player whose eyes are at `eye`, aiming along `direction` (a unit
/// vector), works with the pick-up press, and how far it is: the first within reach, unless the city, the
/// car's walls, or something else to use, `nearer` meters away, are in front of it.
///
/// The server decides with this, and clients show with it what would be worked.
pub fn used_control(
    arena: &Arena,
    place: CarPlace,
    (doors, coupled): (CarDoors, [bool; 2]),
    eye: Vec3,
    direction: Vec3,
    nearer: Option<f32>,
) -> Option<(Control, f32)> {
    if !place.is_near(eye) {
        return None;
    }
    let built = place.kind.built();
    let layout = &built.layout;
    let turn = place.rotation();
    let cast = |block: Block| {
        let collider = Collider::cuboid(block.size.x, block.size.y, block.size.z);
        let hit = collider.cast_ray(
            place.to_world(block.center),
            turn,
            eye,
            direction,
            player::REACH,
            true,
        );
        hit.map(|(distance, _)| distance)
    };
    let around = |at: Vec3, reach: Block| Block {
        center: at + reach.center,
        ..reach
    };
    let levers = layout.brakes.iter().enumerate();
    let buttons = layout.buttons.iter().enumerate();
    let (control, distance) = (levers.map(|(end, &at)| (Control::Brake(end), around(at, LEVER))))
        .chain(buttons.map(|(end, &at)| (Control::Button(end), around(at, BUTTON))))
        .chain(
            (0..2)
                .filter(|&end| !doors.ends[end])
                .filter_map(|end| Some((Control::EndDoor(end), layout.passage(end)?))),
        )
        .chain(
            (layout.couplers.iter().enumerate())
                .filter(|&(end, _)| coupled.get(end) == Some(&true))
                .map(|(end, &at)| (Control::Coupler(end), around(at, COUPLER))),
        )
        .filter_map(|(control, block)| Some((control, cast(block)?)))
        .min_by(|(_, a), (_, b)| a.total_cmp(b))?;
    let is_hidden = placed(place, &layout.solids, &built.solids)
        .chain(windows(place, doors))
        .any(|wall| {
            wall.collider
                .cast_ray(
                    wall.position,
                    wall.orientation,
                    eye,
                    direction,
                    distance,
                    true,
                )
                .is_some()
        });
    let is_first = nearer.is_none_or(|other| distance < other)
        && !is_hidden
        && arena.raycast(eye, direction, distance).is_none();
    is_first.then_some((control, distance))
}
