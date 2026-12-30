//! The creatures of the city: pigeons, cats, zombies and their kin, the Listener and Grandfather Frost.
//!
//! Only the server decides what they do (`sukid_server::npcs`); clients see them interpolated,
//! like the props. What both sides must agree on is here: what each kind is ([`NpcDefinition`]),
//! what it's doing ([`Activity`]), and the shape players aim at and hit.
//!
//! Adding a kind is adding an [`NpcKind`] and its definition here, its behavior on the server and
//! its looks on the client (see "Extending" in the README).

use crate::aim::Aim;
use crate::arena::Arena;
use crate::items::ItemKind;
use crate::life::Life;
use crate::obstacles;
use crate::player;
use crate::props::{PropHit, PropKind};
use crate::protocol::Position;
use crate::ragdoll::{CAT_SCALE, Skeleton};
use avian3d::prelude::Collider;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use core::f32::consts::FRAC_PI_2;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// How close to the aimed line a creature must be to be targeted when nothing is exactly on it, in
/// meters: a pigeon is small.
const TARGETING_TOLERANCE: f32 = 0.15;

/// How much taller than a player the Listener stands: it still goes through a door.
const LISTENER_SIZE: f32 = 1.3;
/// The same of Grandfather Frost, whose hat brushes the lintels.
const FROST_SIZE: f32 = 1.5;
/// How long Grandfather Frost's blow takes, and when its staff lands, in seconds: raised as clients show it, it hits
/// when the server says so.
pub const FROST_BLOW: f32 = 1.7;
pub const FROST_LANDS: f32 = 0.95;
/// How much bigger than another zombie the Porter is: it still goes through a door.
const PORTER_SIZE: f32 = 1.2;
/// How long a zombie that sat slumped takes to get up, in seconds: its clip lasts as long.
pub const RISE: f32 = 2.0;
/// How many times more shots and blows hurt a dazzled creature (see [`Activity::Dazzled`]).
pub const DAZZLED_HURT: f32 = 3.0;

/// What a creature is.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
pub enum NpcKind {
    Pigeon,
    Cat,
    Zombie,
    /// Blind, it hunts by ear.
    Listener,
    /// A department store's Grandfather Frost: an automaton that wakes with the store's power.
    Frost,
    /// A zombie that carried luggage: slow, hard to put down, it rushes at who it is after and throws them off their
    /// feet.
    Porter,
    /// A zombie that charged the others: it drinks robots' batteries, and the crew's.
    Leech,
    /// A zombie without legs, which lies between the rails.
    Crawler,
}

/// What every creature of a kind has in common.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NpcDefinition {
    pub label: &'static str,
    /// The body it leaves when it dies.
    pub skeleton: Skeleton,
    /// How many times bigger than its skeleton it is.
    pub size: f32,
    /// The shape hits and props meet.
    pub body: BodyShape,
    /// The health points it spawns with, at most [`player::MAX_HEALTH`].
    pub health: f32,
    /// How many times less shots and blows hurt it than they would another.
    pub toughness: f32,
    /// How many looks it comes in (see [`Npc::variant`]).
    pub variants: u8,
    /// Whether players can pet it, clicking it with empty hands.
    pub pettable: bool,
    /// How many live in the city, unless the server says otherwise.
    pub population: usize,
    /// What it leaves when it dies, besides its body.
    pub drops: Option<PropKind>,
    /// How many robots' parts its body has in it.
    pub parts: u16,
}

/// A body standing on its feet, as an upright capsule.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyShape {
    pub radius: f32,
    pub height: f32,
}

impl BodyShape {
    /// Where the capsule's center is when the feet are at `feet`.
    pub fn center(self, feet: Vec3) -> Vec3 {
        feet + Vec3::Y * self.height / 2.0
    }

    fn collider(self) -> Collider {
        Collider::capsule(self.radius, (self.height - 2.0 * self.radius).max(0.0))
    }
}

impl NpcKind {
    pub const ALL: [Self; 8] = [
        Self::Pigeon,
        Self::Cat,
        Self::Zombie,
        Self::Listener,
        Self::Frost,
        Self::Porter,
        Self::Leech,
        Self::Crawler,
    ];

    pub const fn definition(self) -> NpcDefinition {
        match self {
            Self::Pigeon => NpcDefinition {
                label: "Pigeon",
                skeleton: Skeleton::Pigeon,
                size: 1.0,
                // Larger than the bird: it would be tedious to hit otherwise.
                body: BodyShape {
                    radius: 0.14,
                    height: 0.3,
                },
                health: 5.0,
                toughness: 1.0,
                variants: 3,
                pettable: false,
                population: 18,
                drops: None,
                parts: 0,
            },
            Self::Cat => NpcDefinition {
                label: "Cat",
                skeleton: Skeleton::Cat,
                size: 1.0,
                body: BodyShape {
                    radius: 0.2 * CAT_SCALE,
                    height: 0.4 * CAT_SCALE,
                },
                health: 20.0,
                toughness: 1.0,
                variants: 4,
                pettable: true,
                population: 6,
                drops: None,
                parts: 0,
            },
            Self::Zombie => NpcDefinition {
                label: "Zombie",
                skeleton: Skeleton::Human,
                size: 1.0,
                body: BodyShape {
                    radius: player::RADIUS,
                    height: player::HEIGHT,
                },
                health: player::MAX_HEALTH,
                // A little under a fifth more than a player: the sixth shot of a pistol puts it down.
                toughness: 1.19,
                variants: 3,
                pettable: false,
                population: 30,
                drops: None,
                parts: 1,
            },
            Self::Listener => NpcDefinition {
                label: "Listener",
                skeleton: Skeleton::Human,
                size: LISTENER_SIZE,
                body: BodyShape {
                    radius: player::RADIUS * LISTENER_SIZE,
                    height: player::HEIGHT * LISTENER_SIZE,
                },
                health: 100.0,
                toughness: 5.0,
                variants: 1,
                pettable: false,
                // One of a kind: only where a map puts it.
                population: 0,
                drops: Some(PropKind::Item(ItemKind::Throat)),
                parts: 0,
            },
            Self::Frost => NpcDefinition {
                label: "Grandfather Frost",
                skeleton: Skeleton::Human,
                size: FROST_SIZE,
                body: BodyShape {
                    radius: player::RADIUS * FROST_SIZE,
                    height: player::HEIGHT * FROST_SIZE,
                },
                health: 100.0,
                toughness: 12.0,
                variants: 1,
                pettable: false,
                population: 0,
                // What it ran on, all these years.
                drops: Some(PropKind::Battery),
                parts: 0,
            },
            Self::Porter => NpcDefinition {
                label: "Porter",
                size: PORTER_SIZE,
                body: BodyShape {
                    radius: player::RADIUS * PORTER_SIZE,
                    height: player::HEIGHT * PORTER_SIZE,
                },
                // Twenty shots of a pistol, but seven once it has run into a wall.
                toughness: 4.0,
                parts: 3,
                ..Self::left_somewhere()
            },
            Self::Leech => NpcDefinition {
                label: "Leech",
                toughness: 0.95,
                parts: 2,
                ..Self::left_somewhere()
            },
            Self::Crawler => NpcDefinition {
                label: "Crawler",
                body: BodyShape {
                    radius: 0.32,
                    height: 0.64,
                },
                toughness: 0.6,
                ..Self::left_somewhere()
            },
        }
    }

    /// A zombie of a kind that comes in one look, and only where it was left.
    const fn left_somewhere() -> NpcDefinition {
        NpcDefinition {
            variants: 1,
            population: 0,
            ..Self::Zombie.definition()
        }
    }

    /// Whether it is a zombie, of any kind.
    pub const fn is_zombie(self) -> bool {
        matches!(
            self,
            Self::Zombie | Self::Porter | Self::Leech | Self::Crawler
        )
    }

    /// How its skeleton, which stands along `y` and faces `-z`, is about its feet: upright, but for a Crawler, flat on
    /// its front around them.
    pub fn stance(self) -> Isometry3d {
        match self {
            Self::Crawler => Isometry3d::new(
                Vec3::new(0.0, 0.26, 1.45) * player::SIZE,
                Quat::from_rotation_x(-FRAC_PI_2),
            ),
            _ => Isometry3d::IDENTITY,
        }
    }

    /// The name of the kind in the server's settings.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Pigeon => "pigeon",
            Self::Cat => "cat",
            Self::Zombie => "zombie",
            Self::Listener => "listener",
            Self::Frost => "frost",
            Self::Porter => "porter",
            Self::Leech => "leech",
            Self::Crawler => "crawler",
        }
    }

    /// The collision shape of its body, computed once.
    pub fn collider(self) -> &'static Collider {
        static COLLIDERS: LazyLock<[Collider; NpcKind::ALL.len()]> =
            LazyLock::new(|| NpcKind::ALL.map(|kind| kind.definition().body.collider()));
        &COLLIDERS[self as usize]
    }

    /// How far along the line from `origin` along `direction` (a unit vector) the body of a
    /// creature with its feet at `feet` is, up to `range`; with `radius`, how far a ball of that
    /// radius thrown along it goes before it touches the body. The server judges hits with it,
    /// and clients aim with it.
    pub fn cast_body(
        self,
        feet: Vec3,
        origin: Vec3,
        direction: Vec3,
        range: f32,
        radius: f32,
    ) -> Option<f32> {
        let center = self.definition().body.center(feet);
        obstacles::cast_capsule(self.collider(), center, origin, direction, range, radius)
    }
}

/// Marks a creature, and says what it is.
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
#[component(immutable)]
pub struct Npc {
    pub kind: NpcKind,
    /// Which of the kind's looks it has (its coat, its clothes), below
    /// [`NpcDefinition::variants`].
    pub variant: u8,
}

/// What a creature is doing, as the server decided it: the client plays it.
#[derive(
    Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Reflect,
)]
pub enum Activity {
    /// Standing or sitting around.
    #[default]
    Idle,
    /// Going somewhere at its own pace.
    Walk,
    /// Running away.
    Run,
    /// Pecking at the ground.
    Peck,
    Sleep,
    /// In the air.
    Fly,
    /// Attacking whoever it's after.
    Strike,
    /// Beating on the windows of the train whoever it's after is shut in.
    Pound,
    /// Pulling itself up onto a ledge (see [`crate::climb`]).
    Climb,
    /// Dazzled by a camera's flash: it sees nothing, and stands there.
    Dazzled,
    /// Sitting against a wall, its power down, as machines left there for years do.
    Slumped,
    /// Its power back, getting up from there, over [`RISE`] seconds.
    Rising,
    /// A Porter about to rush at who it faces, and rushing.
    Brace,
    Rush,
    /// A Leech drinking the battery of a robot, or of a charger.
    Drain,
    /// A Crawler holding on to a car that runs.
    Cling,
}

impl Activity {
    /// Like the stance of a player, an activity switches when the interpolation timeline reaches
    /// the tick of the change, in step with the interpolated position.
    pub(crate) fn interpolate(start: Self, end: Self, t: f32) -> Self {
        if t < 1.0 { start } else { end }
    }
}

/// How many times players petted a creature, wrapping around. Each one plays a pat.
#[derive(
    Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Reflect,
)]
pub struct Pats(pub u16);

/// A creature found along a line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NpcHit {
    pub entity: Entity,
    pub npc: Npc,
    /// How far along the line, in meters.
    pub distance: f32,
}

/// Finds living creatures along lines.
#[derive(SystemParam)]
pub struct NpcCaster<'w, 's> {
    arena: Res<'w, Arena>,
    npcs: Query<
        'w,
        's,
        (
            Entity,
            &'static Npc,
            &'static Position,
            Option<&'static Life>,
        ),
    >,
}

impl NpcCaster<'_, '_> {
    /// The first living creature within `radius` of the line from `origin` along `direction` (a
    /// unit vector), up to `range`. The line doesn't go through the city.
    pub fn cast(&self, origin: Vec3, direction: Vec3, range: f32, radius: f32) -> Option<NpcHit> {
        let range = self
            .arena
            .raycast(origin, direction, range)
            .unwrap_or(range);
        self.npcs
            .iter()
            .filter(|(.., life)| life.is_none_or(Life::is_alive))
            .filter_map(|(entity, npc, feet, _)| {
                let distance = npc
                    .kind
                    .cast_body(feet.0, origin, direction, range, radius)?;
                Some(NpcHit {
                    entity,
                    npc: *npc,
                    distance,
                })
            })
            .min_by(|a, b| a.distance.total_cmp(&b.distance))
    }

    /// The creature a player whose eyes are at `eye` can reach, if any.
    pub fn target(&self, eye: Vec3, aim: Aim) -> Option<NpcHit> {
        let direction = aim.direction();
        self.cast(eye, direction, player::REACH, 0.0)
            .or_else(|| self.cast(eye, direction, player::REACH, TARGETING_TOLERANCE))
    }
}

/// The creature a player with empty hands pets when it clicks, given what it reaches: one that
/// can be petted, unless a prop is in front of it. The server decides with this, and clients show
/// the player what the server would decide.
pub fn petted(creature: Option<NpcHit>, prop: Option<PropHit>) -> Option<NpcHit> {
    creature.filter(|creature| {
        creature.npc.kind.definition().pettable
            && prop.is_none_or(|prop| creature.distance < prop.distance)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ragdoll::BodyPart;

    #[test]
    fn definitions_are_consistent() {
        for kind in NpcKind::ALL {
            let definition = kind.definition();
            assert!(definition.health > 0.0 && definition.health <= player::MAX_HEALTH);
            assert!(definition.variants > 0, "{kind:?}");
            assert!(definition.body.height >= 2.0 * definition.body.radius);
            assert_eq!(NpcKind::ALL[kind as usize], kind);
            // The body it leaves is about the size of the one it had.
            let size = definition
                .skeleton
                .parts()
                .iter()
                .map(|part: &BodyPart| (kind.stance() * part.rest()).translation.y)
                .fold(0.0_f32, f32::max)
                * definition.size;
            assert!(size < definition.body.height * 1.2, "{kind:?}");
        }
    }

    #[test]
    fn lines_meet_bodies_and_pets_need_a_clear_reach() {
        let feet = Vec3::new(0.0, 0.0, -2.0);
        let body = NpcKind::Cat.definition().body;
        let eye = Vec3::Y * body.height / 2.0;
        let hit = NpcKind::Cat.cast_body(feet, eye, Vec3::NEG_Z, 5.0, 0.0);
        assert!((hit.unwrap() - (2.0 - body.radius)).abs() < 1e-3, "{hit:?}");
        assert_eq!(NpcKind::Cat.cast_body(feet, eye, Vec3::X, 5.0, 0.0), None);

        let cat = NpcHit {
            entity: Entity::PLACEHOLDER,
            npc: Npc {
                kind: NpcKind::Cat,
                variant: 0,
            },
            distance: 1.0,
        };
        let crate_at = |distance| PropHit {
            entity: Entity::PLACEHOLDER,
            kind: PropKind::Crate,
            distance,
            is_met: true,
        };
        assert_eq!(petted(Some(cat), None), Some(cat));
        assert_eq!(petted(Some(cat), Some(crate_at(2.0))), Some(cat));
        assert_eq!(petted(Some(cat), Some(crate_at(0.5))), None);
        let zombie = NpcHit {
            npc: Npc {
                kind: NpcKind::Zombie,
                variant: 0,
            },
            ..cat
        };
        assert_eq!(petted(Some(zombie), None), None);
    }
}
