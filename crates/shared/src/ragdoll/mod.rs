//! The bodies the dead leave: ragdolls of props held together by joints.
//!
//! Each part is a prop ([`PropKind::Body`](crate::props::PropKind::Body)): the server simulates it
//! like any other, players push it, grab it and hit it, and clients see it interpolated. A
//! [`Corpse`] says which body a part belongs to, and whose it was, so that the client can draw
//! the whole body with all of them.
//!
//! A body is built on a [`Skeleton`]: the human one (players and zombies), and those of the
//! animals. Its parts are laid out in the space of the creature: feet at the origin, facing `-Z`,
//! its left towards `-X`. Clients draw them in the same space.

mod cat;
mod human;
mod pigeon;

pub use cat::{CatPart, SCALE as CAT_SCALE};
pub use human::HumanPart;
pub use pigeon::PigeonPart;

use crate::npc::{Npc, NpcKind};
use crate::props::PropDefinition;
use bevy::math::Isometry3d;
use bevy::prelude::*;
use lightyear::prelude::PeerId;
use serde::{Deserialize, Serialize};

/// Marks the parts of a body.
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Reflect)]
#[component(immutable)]
pub struct Corpse {
    /// Tells the bodies apart: every part of a body has the same id, unique in the game.
    pub id: u32,
    /// Whose body it is.
    pub of: Remains,
}

/// Who left a body.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum Remains {
    /// A player: its color is on the cape.
    Player(PeerId),
    /// A creature of the city, with its looks.
    Npc(Npc),
}

impl Remains {
    pub const fn skeleton(self) -> Skeleton {
        match self {
            Self::Player(_) => Skeleton::Human,
            Self::Npc(npc) => npc.kind.definition().skeleton,
        }
    }

    /// How many times bigger than its skeleton the body is.
    pub const fn size(self) -> f32 {
        match self {
            Self::Player(_) => 1.0,
            Self::Npc(npc) => npc.kind.definition().size,
        }
    }

    /// What its body is made of, the part holding the others first: a Crawler has no legs.
    pub fn body(self) -> impl Iterator<Item = BodyPart> {
        use HumanPart::{LeftShin, LeftThigh, RightShin, RightThigh};
        let is_legless = matches!(self, Self::Npc(npc) if npc.kind == NpcKind::Crawler);
        let is_a_leg = |part: &BodyPart| {
            matches!(
                part,
                BodyPart::Human(LeftThigh | LeftShin | RightThigh | RightShin)
            )
        };
        (self.skeleton().parts().iter().copied())
            .filter(move |part| !(is_legless && is_a_leg(part)))
    }

    /// How many robots' parts players find in it.
    pub const fn parts(self) -> u16 {
        match self {
            Self::Player(_) => 0,
            Self::Npc(npc) => npc.kind.definition().parts,
        }
    }

    /// See [`crate::npc::NpcKind::stance`].
    pub fn stance(self) -> Isometry3d {
        match self {
            Self::Player(_) => Isometry3d::IDENTITY,
            Self::Npc(npc) => npc.kind.stance(),
        }
    }
}

/// How a body is built.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Skeleton {
    Human,
    Cat,
    Pigeon,
}

impl Skeleton {
    pub const ALL: [Self; 3] = [Self::Human, Self::Cat, Self::Pigeon];

    /// Every part of the body, the one holding the others (see [`BodyPart::parent`]) first.
    pub const fn parts(self) -> &'static [BodyPart] {
        match self {
            Self::Human => &HUMAN,
            Self::Cat => &CAT,
            Self::Pigeon => &PIGEON,
        }
    }

    /// The part holding the others: the pelvis of a human, the trunk of an animal.
    pub const fn root(self) -> BodyPart {
        self.parts()[0]
    }

    pub const fn head(self) -> BodyPart {
        match self {
            Self::Human => BodyPart::Human(HumanPart::Head),
            Self::Cat => BodyPart::Cat(CatPart::Head),
            Self::Pigeon => BodyPart::Pigeon(PigeonPart::Head),
        }
    }
}

/// Wraps each part of a species in a [`BodyPart`], in a constant.
macro_rules! parts {
    ($species:ident, $part:ident) => {{
        let mut parts = [BodyPart::$species($part::ALL[0]); $part::ALL.len()];
        let mut i = 0;
        while i < parts.len() {
            parts[i] = BodyPart::$species($part::ALL[i]);
            i += 1;
        }
        parts
    }};
}

const HUMAN: [BodyPart; HumanPart::ALL.len()] = parts!(Human, HumanPart);
const CAT: [BodyPart; CatPart::ALL.len()] = parts!(Cat, CatPart);
const PIGEON: [BodyPart; PigeonPart::ALL.len()] = parts!(Pigeon, PigeonPart);

/// A part of a body.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
pub enum BodyPart {
    Human(HumanPart),
    Cat(CatPart),
    Pigeon(PigeonPart),
}

/// How a part hangs from its parent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BodyJoint {
    /// A ball joint (hips, shoulders, neck, waist): the part swings up to `swing` radians away
    /// from its rest direction along `axis`, and twists around it by up to `twist`.
    Ball { axis: Vec3, swing: f32, twist: f32 },
    /// A hinge (knees, elbows): the part turns around `axis` between `min` and `max` radians.
    Hinge { axis: Vec3, min: f32, max: f32 },
}

impl BodyPart {
    /// Every part of every skeleton.
    pub fn all() -> impl Iterator<Item = Self> {
        Skeleton::ALL
            .into_iter()
            .flat_map(|skeleton| skeleton.parts().iter().copied())
    }

    pub const fn skeleton(self) -> Skeleton {
        match self {
            Self::Human(_) => Skeleton::Human,
            Self::Cat(_) => Skeleton::Cat,
            Self::Pigeon(_) => Skeleton::Pigeon,
        }
    }

    /// Where the part comes in [`Skeleton::parts`].
    pub fn index(self) -> usize {
        self.skeleton()
            .parts()
            .iter()
            .position(|part| *part == self)
            .unwrap_or_default()
    }

    pub const fn definition(self) -> PropDefinition {
        match self {
            Self::Human(part) => part.definition(),
            Self::Cat(part) => part.definition(),
            Self::Pigeon(part) => part.definition(),
        }
    }

    /// Where the part is in the creature's rest pose, in its space.
    pub fn rest(self) -> Isometry3d {
        match self {
            Self::Human(part) => part.rest(),
            Self::Cat(part) => part.rest(),
            Self::Pigeon(part) => part.rest(),
        }
    }

    /// The part it hangs from, where, and how; `None` for the root, which holds everything.
    pub fn parent(self) -> Option<(Self, Vec3, BodyJoint)> {
        match self {
            Self::Human(part) => part
                .parent()
                .map(|(parent, at, joint)| (Self::Human(parent), at, joint)),
            Self::Cat(part) => part
                .parent()
                .map(|(parent, at, joint)| (Self::Cat(parent), at, joint)),
            Self::Pigeon(part) => part
                .parent()
                .map(|(parent, at, joint)| (Self::Pigeon(parent), at, joint)),
        }
    }

    /// Where the part is when a body is left, in the space of the creature.
    pub fn fallen(self) -> Isometry3d {
        match self {
            // Standing, arms down.
            Self::Human(part) => part.fallen(),
            // Animals drop as they stood.
            Self::Cat(_) | Self::Pigeon(_) => self.rest(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_hangs_from_the_root_of_its_skeleton() {
        for skeleton in Skeleton::ALL {
            let parts = skeleton.parts();
            assert_eq!(skeleton.root().parent(), None, "{skeleton:?}");
            for &part in parts {
                assert_eq!(part.skeleton(), skeleton);
                assert_eq!(parts[part.index()], part);
                let mut current = part;
                for _ in 0..parts.len() {
                    match current.parent() {
                        Some((parent, ..)) => current = parent,
                        None => break,
                    }
                }
                assert_eq!(current, skeleton.root(), "{part:?}");
            }
        }
    }

    #[test]
    fn joints_are_where_the_parts_meet() {
        for part in BodyPart::all() {
            let Some((parent, anchor, _)) = part.parent() else {
                continue;
            };
            // Each part reaches its joint, give or take the gap left between the shapes.
            for side in [part, parent] {
                let rest = side.rest();
                let local = rest.rotation.inverse() * (anchor - Vec3::from(rest.translation));
                let collider = side.definition().shape.collider();
                let distance = collider.distance_to_point(Vec3::ZERO, Quat::IDENTITY, local, true);
                let gap = 0.08_f32.min(side.definition().shape.bounding_radius());
                assert!(distance < gap, "{part:?} / {side:?}: {distance} m");
            }
        }
    }

    #[test]
    fn bodies_stand_on_their_feet() {
        use avian3d::prelude::SimpleCollider;
        for skeleton in Skeleton::ALL {
            let lowest = skeleton
                .parts()
                .iter()
                .map(|part| {
                    let rest = part.rest();
                    let shape = part.definition().shape.collider();
                    let aabb = shape.aabb(Vec3::from(rest.translation), rest.rotation, 0.0);
                    aabb.min.y
                })
                .fold(f32::MAX, f32::min);
            assert!((0.0..0.05).contains(&lowest), "{skeleton:?}: {lowest} m");
        }
    }
}
