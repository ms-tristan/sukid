//! Pigeons: they peck around the square, fly up to high edges, and take off as soon as anyone or
//! anything comes close.

use super::locomotion::{Locomotion, free_ground, ground_near};
use super::senses::{Creature, Crowd, What};
use super::{Behavior, Goal, Intent, Me};
use bevy::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::city::rng::Rng;
use sukid_shared::npc::{Activity, NpcKind};

/// How close anything may come before a pigeon on the ground flies off, in meters.
const GROUND_ALARM: f32 = 5.0;
/// Perched up high, it feels safer.
const PERCH_ALARM: f32 = 3.0;
/// How far it flees, in meters: perches closer or further than this aren't a refuge.
const REFUGE_DISTANCE: (f32, f32) = (8.0, 35.0);
/// A perch with someone this close isn't a refuge, nor one another pigeon took.
const PERCH_ROOM: f32 = 4.0;
const PERCH_SHARING: f32 = 0.5;
/// How fast it walks, in meters per second, and how far it goes in one go.
const WALK_SPEED: f32 = 0.5;
const WANDER: f32 = 2.0;
/// How long it stays on the ground, and on a perch, in seconds.
const GROUND_TIME: (f32, f32) = (15.0, 45.0);
const PERCH_TIME: (f32, f32) = (10.0, 30.0);
/// How long one peck, and one stroll, take, in seconds.
const PECK_TIME: (f32, f32) = (0.6, 1.6);
const IDLE_TIME: (f32, f32) = (0.5, 3.0);
/// Flown down from a perch, it lands this far from where it appeared, at most, in meters.
const FEEDING_GROUND: f32 = 25.0;
/// Where pigeons live: around the middle of the square, in meters.
const SQUARE: f32 = 40.0;
/// Landed this close to where it flew, it's there.
const LANDED: f32 = 0.05;

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(crate) enum Pigeon {
    /// On the ground: walking, pecking or looking around until `left` runs out, then elsewhere.
    Grounded {
        left: f32,
        doing: Doing,
    },
    Flying {
        to: Vec3,
    },
    Perched {
        left: f32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Doing {
    Idle { left: f32 },
    Peck { left: f32 },
    Walk { to: Vec3 },
}

impl Default for Pigeon {
    fn default() -> Self {
        Self::Grounded {
            left: GROUND_TIME.0,
            doing: Doing::Idle { left: 0.0 },
        }
    }
}

impl Behavior for Pigeon {
    const KIND: NpcKind = NpcKind::Pigeon;

    fn locomotion(_feet: Vec3) -> Locomotion {
        Locomotion::Wings(None)
    }

    fn habitat(arena: &Arena, rng: &mut Rng) -> Vec3 {
        let square = Vec3::Y * arena.ground(Vec3::ZERO);
        square + Vec3::new(rng.range(-SQUARE, SQUARE), 0.0, rng.range(-SQUARE, SQUARE))
    }

    fn think(&mut self, me: &Me<'_>, crowd: &Crowd, rng: &mut Rng) -> Intent {
        let alarm = match self {
            Self::Grounded { .. } => GROUND_ALARM,
            Self::Perched { .. } => PERCH_ALARM,
            Self::Flying { .. } => 0.0,
        };
        let threat = crowd
            .around(me.entity, me.feet, alarm)
            .find(|creature| creature.what != What::Npc(NpcKind::Pigeon));
        if let Some(threat) = threat {
            let to = refuge(me, threat, crowd, rng);
            *self = Self::Flying { to };
        }
        match self {
            Self::Flying { to } => {
                if me.feet.distance(*to) < LANDED {
                    // Up on a wall, or on anything that isn't the ground streets are on.
                    let up_high =
                        free_ground(me.arena, to.xz()).is_none_or(|ground| to.y > ground.y + 0.3);
                    *self = if up_high {
                        Self::Perched {
                            left: rng.range(PERCH_TIME.0, PERCH_TIME.1),
                        }
                    } else {
                        Self::Grounded {
                            left: rng.range(GROUND_TIME.0, GROUND_TIME.1),
                            doing: Doing::Idle { left: 0.5 },
                        }
                    };
                    return Intent::default();
                }
                Intent::new(Activity::Fly, Goal::Fly(*to))
            }
            Self::Perched { left } => {
                *left -= me.dt;
                if *left <= 0.0 {
                    let around = me.home.lerp(me.feet, 0.5);
                    if let Some(to) = ground_near(me.arena, around, 0.0, FEEDING_GROUND, rng) {
                        *self = Self::Flying { to };
                    }
                }
                Intent::default()
            }
            Self::Grounded { left, doing } => {
                *left -= me.dt;
                if *left <= 0.0 {
                    if let Some(to) = perch(me, crowd, rng, |_| true) {
                        *self = Self::Flying { to };
                        return Intent::new(Activity::Fly, Goal::Fly(to));
                    }
                    *left = GROUND_TIME.0;
                }
                forage(me, doing, rng)
            }
        }
    }
}

/// Pecks, looks around, and walks a little, in turn.
fn forage(me: &Me, doing: &mut Doing, rng: &mut Rng) -> Intent {
    let done = match doing {
        Doing::Idle { left } | Doing::Peck { left } => {
            *left -= me.dt;
            *left <= 0.0
        }
        Doing::Walk { to } => me.blocked || me.feet.xz().distance(to.xz()) < 0.05,
    };
    if done {
        *doing = match rng.pick(3) {
            0 => Doing::Peck {
                left: rng.range(PECK_TIME.0, PECK_TIME.1),
            },
            1 => match ground_near(me.arena, me.feet, 0.5, WANDER, rng) {
                Some(to) => Doing::Walk { to },
                None => Doing::Idle { left: 0.5 },
            },
            _ => Doing::Idle {
                left: rng.range(IDLE_TIME.0, IDLE_TIME.1),
            },
        };
    }
    match *doing {
        Doing::Idle { .. } => Intent::default(),
        Doing::Peck { .. } => Intent::new(Activity::Peck, Goal::Stay),
        Doing::Walk { to } => Intent::new(
            Activity::Walk,
            Goal::Walk {
                to,
                speed: WALK_SPEED,
            },
        ),
    }
}

/// Where to flee from `threat`: the perch furthest from it among a few, or the ground away from it.
fn refuge(me: &Me, threat: &Creature, crowd: &Crowd, rng: &mut Rng) -> Vec3 {
    let away = (me.feet - threat.feet).xz().normalize_or(Vec2::X);
    perch(me, crowd, rng, |perch| {
        (perch - me.feet).xz().dot(away) > 0.0
    })
    .or_else(|| {
        let ahead = me.feet + Vec3::new(away.x, 0.0, away.y) * REFUGE_DISTANCE.0 * 1.5;
        ground_near(me.arena, ahead, 0.0, 4.0, rng)
    })
    .unwrap_or(me.feet + Vec3::Y * 4.0)
}

/// A free perch at a refuge's distance that `accept` likes, the furthest of a few tries.
fn perch(me: &Me, crowd: &Crowd, rng: &mut Rng, accept: impl Fn(Vec3) -> bool) -> Option<Vec3> {
    let perches = me.arena.perches();
    (0..12)
        .filter_map(|_| perches.get(rng.pick(perches.len())).copied())
        .filter(|&perch| {
            let distance = perch.distance(me.feet);
            (REFUGE_DISTANCE.0..REFUGE_DISTANCE.1).contains(&distance)
                && accept(perch)
                && crowd.around(me.entity, perch, PERCH_ROOM).all(|creature| {
                    creature.what == What::Npc(NpcKind::Pigeon)
                        && creature.feet.distance(perch) > PERCH_SHARING
                })
        })
        .max_by(|a, b| a.distance(me.feet).total_cmp(&b.distance(me.feet)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::npcs::senses::Creature;

    fn me(feet: Vec3) -> Me<'static> {
        Me {
            arena: crate::town_square(),
            entity: Entity::from_raw_u32(1).unwrap(),
            feet,
            home: feet,
            blocked: false,
            petted: false,
            dt: 1.0 / 64.0,
        }
    }

    fn player_at(feet: Vec3) -> Creature {
        Creature {
            entity: Entity::from_raw_u32(2).unwrap(),
            feet,
            velocity: Vec3::ZERO,
            what: What::Player,
        }
    }

    #[test]
    fn pigeons_fly_away_from_whoever_comes_close() {
        let feet = Vec3::new(10.0, 0.15, 10.0);
        let mut pigeon = Pigeon::default();
        let mut rng = Rng::new(1);
        let calm = pigeon.think(&me(feet), &Crowd::of([]), &mut rng);
        assert_ne!(calm.activity, Activity::Fly);
        let player = player_at(feet + Vec3::X * 2.0);
        let crowd = Crowd::of([player]);
        let intent = pigeon.think(&me(feet), &crowd, &mut rng);
        assert_eq!(intent.activity, Activity::Fly);
        let Goal::Fly(to) = intent.goal else {
            panic!("{intent:?}");
        };
        // Away from the player.
        assert!(
            to.distance(player.feet) > feet.distance(player.feet),
            "{to}"
        );
        // Landed, it settles down.
        let landed = pigeon.think(&me(to), &Crowd::of([]), &mut rng);
        assert_ne!(landed.activity, Activity::Fly);
        assert!(!matches!(pigeon, Pigeon::Flying { .. }));
    }

    #[test]
    fn other_pigeons_are_no_threat() {
        let feet = Vec3::new(10.0, 0.15, 10.0);
        let mut pigeon = Pigeon::default();
        let other = Creature {
            what: What::Npc(NpcKind::Pigeon),
            ..player_at(feet + Vec3::X)
        };
        let intent = pigeon.think(&me(feet), &Crowd::of([other]), &mut Rng::new(1));
        assert_ne!(intent.activity, Activity::Fly);
    }
}
