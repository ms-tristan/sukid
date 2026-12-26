//! Doors: leaves hung in the city's doorways, which players open and close.
//!
//! The map's elements say where doors hang ([`Doorway`]s, listed by the arena); the server spawns
//! one entity per doorway ([`Door`], its index in that list) and swings it ([`DoorSwing`]),
//! which every client interpolates like a prop. A door is solid at every angle: it stops players,
//! creatures, props and shots, so the leaf's place is a pure function of its doorway and its
//! swing ([`Doorway::leaf`]), which both sides compute alike.
//!
//! Players open a door by picking it up, as they would an item: the server finds the door aimed
//! at, and swings it away from them. Its handle turns first
//! ([`DoorTries`], [`DoorStyle::latch`]). A locked door doesn't move: it rattles.

use std::sync::LazyLock;

use avian3d::prelude::Collider;
use bevy::math::ops;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::arena::Arena;
use crate::city::FIXTURE_SCALE;
use crate::obstacles::Obstacle;
use crate::player;

/// How far behind the city's surface a door may be and still be used, in meters: its frame
/// stands around it.
const FRAME: f32 = 0.15;

/// How much bigger than its leaf a door is to whoever aims at it to use it, on every side, in
/// meters: aiming at its edge is enough, as aiming next to a prop is.
const USE_MARGIN: f32 = 0.1;

/// A door of the map: its place among the arena's doorways (see [`crate::arena::Arena::doors`]).
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
#[component(immutable)]
pub struct Door(pub u16);

/// How far a door is open, in radians around its hinge: 0 when closed, positive or negative
/// depending on the side it opened towards (see [`Doorway::leaf`]).
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Reflect)]
pub struct DoorSwing(pub f32);

impl Ease for DoorSwing {
    fn interpolating_curve_unbounded(start: Self, end: Self) -> impl Curve<Self> {
        FunctionCurve::new(Interval::EVERYWHERE, move |t| {
            Self(start.0 + (end.0 - start.0) * t)
        })
    }
}

/// How many times players turned the handle of the door while it was shut, wrapping round: every client
/// turns it once per try. A locked door only rattles.
#[derive(
    Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect,
)]
pub struct DoorTries(pub u8);

/// What a door is made of: its size, how far and how fast it swings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DoorStyle {
    /// The door of a flat, padded with leatherette.
    #[default]
    Flat,
    /// The steel door of a stairwell, onto the street.
    Entrance,
    /// A shop's door, glazed in an aluminium frame.
    Glazed,
    /// A door of planks: sheds, booths, cellars.
    Plank,
    /// One leaf of a garage's double gate.
    Garage,
    /// A low steel door, crouched through.
    Hatch,
    /// The armoured door of a shelter: thick and slow.
    Blast,
}

impl DoorStyle {
    pub const ALL: [Self; 7] = [
        Self::Flat,
        Self::Entrance,
        Self::Glazed,
        Self::Plank,
        Self::Garage,
        Self::Hatch,
        Self::Blast,
    ];

    /// The leaf's width (from the hinge to the free edge), height and thickness, in meters: the
    /// size it was designed at, built as big as the fixtures it hangs in.
    pub const fn size(self) -> Vec3 {
        let [x, y, z] = match self {
            Self::Flat => [0.9, 2.05, 0.06],
            Self::Entrance => [1.0, 2.1, 0.06],
            Self::Glazed => [1.0, 2.1, 0.05],
            Self::Plank => [0.9, 1.95, 0.05],
            Self::Garage => [1.3, 2.3, 0.05],
            Self::Hatch => [0.9, 1.25, 0.06],
            Self::Blast => [1.1, 2.0, 0.22],
        };
        const S: f32 = FIXTURE_SCALE;
        Vec3::new(x * S, y * S, z * S)
    }

    /// How far it opens, in radians.
    pub const fn reach(self) -> f32 {
        match self {
            Self::Garage => 1.9,
            Self::Hatch | Self::Blast => 1.5,
            _ => 1.7,
        }
    }

    /// How fast it swings, in radians per second.
    pub const fn speed(self) -> f32 {
        match self {
            Self::Flat | Self::Plank | Self::Glazed => 3.2,
            Self::Entrance | Self::Hatch => 2.4,
            Self::Garage => 1.6,
            Self::Blast => 0.75,
        }
    }

    /// How long its handle takes to let it go, in seconds: then it swings.
    pub const fn latch(self) -> f32 {
        match self {
            Self::Flat | Self::Plank | Self::Glazed => 0.12,
            Self::Entrance => 0.16,
            Self::Garage | Self::Hatch => 0.28,
            // A wheel, which draws its bolts.
            Self::Blast => 0.7,
        }
    }

    /// Whether it only opens one way, towards positive swings (a gate opening outwards, an
    /// armoured door): the others open away from whoever opens them.
    pub const fn one_way(self) -> bool {
        matches!(self, Self::Garage | Self::Blast)
    }

    /// The name of its model (`models/fixtures/door_<name>.glb`).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Flat => "flat",
            Self::Entrance => "entrance",
            Self::Glazed => "glazed",
            Self::Plank => "plank",
            Self::Garage => "garage",
            Self::Hatch => "hatch",
            Self::Blast => "blast",
        }
    }

    /// Whether it is made of metal (how it sounds).
    pub const fn is_metal(self) -> bool {
        matches!(
            self,
            Self::Entrance | Self::Garage | Self::Hatch | Self::Blast
        )
    }

    /// The shape players aim at to use the door: the leaf, a little bigger (see [`USE_MARGIN`]),
    /// centered on its middle.
    fn handle(self) -> &'static Collider {
        static HANDLES: LazyLock<Vec<Collider>> = LazyLock::new(|| {
            DoorStyle::ALL
                .iter()
                .map(|style| {
                    let size = style.size() + Vec3::splat(2.0 * USE_MARGIN);
                    Collider::cuboid(size.x, size.y, size.z)
                })
                .collect()
        });
        &HANDLES[self as usize]
    }

    /// The collision shape of the leaf, centered on its middle.
    pub fn collider(self) -> &'static Collider {
        static COLLIDERS: LazyLock<Vec<Collider>> = LazyLock::new(|| {
            DoorStyle::ALL
                .iter()
                .map(|style| {
                    let size = style.size();
                    Collider::cuboid(size.x, size.y, size.z)
                })
                .collect()
        });
        &COLLIDERS[self as usize]
    }
}

/// Where a door hangs: at the foot of its hinged edge, its leaf running along `yaw` when closed.
///
/// The leaf lies along the local `x` axis from the hinge, and its faces look along `z`; a
/// positive swing turns its free edge towards `-z`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Doorway {
    /// The foot of the hinged edge, in the middle of the leaf's thickness, in world space.
    pub hinge: Vec3,
    /// How far the closed leaf is turned around the vertical axis, in radians.
    pub yaw: f32,
    pub style: DoorStyle,
    /// A locked door never opens.
    pub locked: bool,
    /// A leaf hung the other way round (the left one of a gate): a one-way door opens towards
    /// negative swings instead.
    pub reverse: bool,
}

impl Doorway {
    /// The middle of the leaf and its rotation, open by `swing` radians.
    pub fn leaf(&self, swing: f32) -> (Vec3, Quat) {
        let rotation = Quat::from_rotation_y(self.yaw + swing);
        let size = self.style.size();
        let middle = self.hinge + rotation * Vec3::new(size.x / 2.0, size.y / 2.0, 0.0);
        (middle, rotation)
    }

    /// The leaf as an obstacle, open by `swing` radians.
    pub fn obstacle(&self, swing: f32) -> Obstacle<'static> {
        let (position, orientation) = self.leaf(swing);
        Obstacle {
            collider: self.style.collider(),
            position,
            orientation,
        }
    }

    /// Which way the faces of the closed leaf look: its local `z`.
    pub fn normal(&self) -> Vec3 {
        Quat::from_rotation_y(self.yaw) * Vec3::Z
    }

    /// The swing a door opened by someone at `from` goes to: away from them, unless it only opens
    /// one way.
    pub fn opening_from(&self, from: Vec3) -> f32 {
        let reach = self.style.reach();
        let side = (from - self.hinge).dot(self.normal());
        if self.style.one_way() {
            if self.reverse { -reach } else { reach }
        } else if side >= 0.0 {
            reach
        } else {
            -reach
        }
    }

    /// How far along the line from `origin` along `direction` (a unit vector) the leaf open by
    /// `swing` is, up to `range`.
    pub fn cast(&self, swing: f32, origin: Vec3, direction: Vec3, range: f32) -> Option<f32> {
        let (middle, rotation) = self.leaf(swing);
        self.style
            .collider()
            .cast_ray(middle, rotation, origin, direction, range, true)
            .map(|(distance, _)| distance)
    }

    /// How far along the line from `origin` along `direction` (a unit vector) a player aiming at
    /// the leaf open by `swing` meets it to use it, up to `range` (see [`DoorStyle::handle`]).
    fn reached(&self, swing: f32, origin: Vec3, direction: Vec3, range: f32) -> Option<f32> {
        let (middle, rotation) = self.leaf(swing);
        self.style
            .handle()
            .cast_ray(middle, rotation, origin, direction, range, true)
            .map(|(distance, _)| distance)
    }

    /// Whether the leaf open by `swing` could be near a body with its feet at `feet`: a quick
    /// test before an exact one.
    pub fn is_near(&self, feet: Vec3) -> bool {
        let reach = self.style.size().x + player::HEIGHT;
        self.hinge.distance_squared(feet) < reach * reach
    }

    /// The swing after `dt` seconds going towards `target`.
    pub fn swung(&self, swing: f32, target: f32, dt: f32) -> f32 {
        let step = self.style.speed() * dt;
        let left = target - swing;
        if ops::abs(left) <= step {
            target
        } else {
            swing + step.copysign(left)
        }
    }
}

/// A door counts as closed below this swing, in radians: it is opened, not closed, by the next
/// use.
pub const CLOSED: f32 = 0.05;

/// The doors near `feet` that stop a body there, from the doors' entities and the arena's
/// doorways.
pub fn blocking_doors<'a, 'b>(
    doors: impl Iterator<Item = (&'a Door, &'a DoorSwing)> + Clone + 'a,
    doorways: &'a [Doorway],
    feet: Vec3,
) -> impl Iterator<Item = Obstacle<'b>> + Clone + 'a {
    doors.filter_map(move |(door, swing)| {
        let doorway = doorways.get(usize::from(door.0))?;
        // Far doors are skipped before their leaf is placed: most doors are far.
        if !doorway.is_near(feet) {
            return None;
        }
        // The leaf's collider lives as long as the program: any shorter will do.
        let obstacle: Obstacle<'b> = doorway.obstacle(swing.0);
        Some(obstacle)
    })
}

/// The door that a player whose eyes are at `eye`, aiming along `direction` (a unit vector),
/// uses when it picks up what it aims at, among `doors` (whatever names each, its doorway and its
/// swing): the nearest within reach, unless the city stands in front of it (more than its frame
/// does) or the prop aimed at, `prop` meters away, is nearer.
///
/// The server decides with this; the tests check that every door of a map can be used with it.
pub fn used<'a, T>(
    arena: &Arena,
    doors: impl IntoIterator<Item = (T, &'a Doorway, f32)>,
    eye: Vec3,
    direction: Vec3,
    prop: Option<f32>,
) -> Option<T> {
    let wall = arena.raycast(eye, direction, player::REACH);
    doors
        .into_iter()
        .filter_map(|(door, doorway, swing)| {
            let distance = doorway.reached(swing, eye, direction, player::REACH)?;
            Some((door, distance))
        })
        .filter(|&(_, distance)| wall.is_none_or(|wall| distance <= wall + FRAME))
        .filter(|&(_, distance)| prop.is_none_or(|prop| distance < prop))
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(door, _)| door)
}

/// The nearest door along the line from `origin` along `direction` (a unit vector), within
/// `range`: its entity, and how far it is.
pub fn nearest<'a>(
    doors: impl Iterator<Item = (Entity, &'a Door, &'a DoorSwing)>,
    doorways: &[Doorway],
    origin: Vec3,
    direction: Vec3,
    range: f32,
) -> Option<(Entity, f32)> {
    doors
        .filter_map(|(entity, door, swing)| {
            let doorway = doorways.get(usize::from(door.0))?;
            let distance = doorway.cast(swing.0, origin, direction, range)?;
            Some((entity, distance))
        })
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f32::consts::FRAC_PI_2;

    fn doorway(yaw: f32) -> Doorway {
        Doorway {
            hinge: Vec3::new(2.0, 0.0, 3.0),
            yaw,
            style: DoorStyle::Flat,
            locked: false,
            reverse: false,
        }
    }

    #[test]
    fn a_closed_leaf_runs_from_its_hinge_along_its_yaw() {
        let door = doorway(0.0);
        let (middle, _) = door.leaf(0.0);
        let size = DoorStyle::Flat.size();
        assert!((middle - Vec3::new(2.0 + size.x / 2.0, size.y / 2.0, 3.0)).length() < 1e-5);
        // Turned a quarter, it runs towards -z.
        let (middle, _) = doorway(FRAC_PI_2).leaf(0.0);
        assert!((middle - Vec3::new(2.0, size.y / 2.0, 3.0 - size.x / 2.0)).length() < 1e-5);
    }

    #[test]
    fn doors_open_away_from_who_opens_them() {
        let door = doorway(0.0);
        let front = door.hinge + Vec3::new(0.4, 1.6, 1.0);
        let back = door.hinge + Vec3::new(0.4, 1.6, -1.0);
        let away = door.opening_from(front);
        assert!(away > 0.0);
        // Open that way, the free edge went to the other side of the doorway.
        let (middle, _) = door.leaf(away);
        assert!(middle.z < door.hinge.z);
        assert!(door.opening_from(back) < 0.0);
        let (middle, _) = door.leaf(door.opening_from(back));
        assert!(middle.z > door.hinge.z);
    }

    #[test]
    fn one_way_doors_always_open_the_same_way() {
        let gate = Doorway {
            style: DoorStyle::Garage,
            ..doorway(0.0)
        };
        let reach = DoorStyle::Garage.reach();
        assert_eq!(gate.opening_from(gate.hinge + Vec3::Z), reach);
        assert_eq!(gate.opening_from(gate.hinge - Vec3::Z), reach);
        // The other leaf of the gate, hung the other way, opens the same side.
        let other = Doorway {
            reverse: true,
            ..gate
        };
        assert_eq!(other.opening_from(gate.hinge + Vec3::Z), -reach);
    }

    #[test]
    fn lines_meet_closed_doors_and_pass_open_ones() {
        let door = doorway(0.0);
        let eye = Vec3::new(2.45, 1.6, 5.0);
        let hit = door.cast(0.0, eye, Vec3::NEG_Z, 5.0).unwrap();
        let half = DoorStyle::Flat.size().z / 2.0;
        assert!((hit - (2.0 - half)).abs() < 1e-3, "{hit}");
        assert_eq!(door.cast(1.7, eye, Vec3::NEG_Z, 5.0), None);
    }

    #[test]
    fn swings_reach_their_target_without_overshooting() {
        let door = doorway(0.0);
        let speed = DoorStyle::Flat.speed();
        let mut swing = 0.0;
        let mut ticks = 0_usize;
        while swing != 1.7 {
            swing = door.swung(swing, 1.7, 1.0 / 64.0);
            ticks += 1;
            assert!(swing <= 1.7);
        }
        // A tick more at most, from the rounding of the steps.
        let expected = (1.7 / speed * 64.0).ceil() as usize;
        assert!(ticks.abs_diff(expected) <= 1, "{ticks} ticks");
        assert_eq!(door.swung(1.7, 0.0, 1.0), 0.0);
    }

    #[test]
    fn styles_fit_players_and_hatches_need_crouching() {
        for style in DoorStyle::ALL {
            let size = style.size();
            assert!(size.x > 2.0 * player::RADIUS + 0.05, "{style:?}");
            if style == DoorStyle::Hatch {
                assert!(size.y < player::HEIGHT && size.y > player::CROUCH_HEIGHT);
            } else {
                assert!(size.y > player::HEIGHT + 0.1, "{style:?}");
            }
            assert_eq!(DoorStyle::ALL[style as usize], style);
        }
    }
}
