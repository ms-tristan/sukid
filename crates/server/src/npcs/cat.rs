//! Cats: they stroll around where they live, sit, sleep, run away from running players and
//! zombies, and let walking players pet them.

use super::locomotion::{Locomotion, free_ground, ground_near, street};
use super::senses::{Creature, Crowd, What};
use super::{Behavior, Goal, Intent, Me};
use bevy::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::city::rng::Rng;
use sukid_shared::npc::{Activity, NpcKind};

/// How close a running player may come before a cat runs away, in meters; asleep, it notices later.
const ALARM: f32 = 7.0;
const SLEEPING_ALARM: f32 = 3.5;
/// Zombies are frightening whatever their pace.
const ZOMBIE_ALARM: f32 = 6.0;
/// How long it runs, at least, once frightened, in seconds, and how fast, in meters per second.
const FLIGHT_TIME: f32 = 2.5;
const RUN_SPEED: f32 = 5.5;
/// How far ahead it aims when running away, in meters.
const RUN_AHEAD: f32 = 4.0;
const WALK_SPEED: f32 = 0.9;
/// It strolls this far from where it lives, at most, in meters, this far at a time.
const TERRITORY: f32 = 12.0;
const STROLL: (f32, f32) = (2.0, 6.0);
const SIT_TIME: (f32, f32) = (3.0, 9.0);
const SLEEP_TIME: (f32, f32) = (15.0, 40.0);
/// After a stroll, the chance that it lies down to sleep rather than sit.
const NAP_CHANCE: f32 = 0.3;
/// How long it stays put once petted, in seconds.
const PURR_TIME: f32 = 3.0;

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(crate) enum Cat {
    Strolling { to: Vec3 },
    Sitting { left: f32 },
    Sleeping { left: f32 },
    Fleeing { from: Entity, left: f32 },
    Purring { left: f32 },
}

impl Default for Cat {
    fn default() -> Self {
        Self::Sitting { left: SIT_TIME.0 }
    }
}

impl Behavior for Cat {
    const KIND: NpcKind = NpcKind::Cat;

    fn locomotion(_feet: Vec3) -> Locomotion {
        Locomotion::Paws
    }

    fn habitat(_: &Arena, rng: &mut Rng) -> Vec3 {
        street(rng)
    }

    fn think(&mut self, me: &Me<'_>, crowd: &Crowd, rng: &mut Rng) -> Intent {
        let asleep = matches!(self, Self::Sleeping { .. });
        if let Some(threat) = fright(me, crowd, asleep) {
            *self = Self::Fleeing {
                from: threat.entity,
                left: FLIGHT_TIME,
            };
        } else if me.petted && !asleep {
            // A sleeping cat sleeps on, petted or not.
            *self = Self::Purring { left: PURR_TIME };
        }
        match self {
            Self::Fleeing { from, left } => {
                *left -= me.dt;
                let threat = crowd
                    .around(me.entity, me.feet, ALARM * 2.0)
                    .find(|c| c.entity == *from);
                match threat {
                    Some(threat) if *left > 0.0 => run_from(me, threat),
                    _ => {
                        *self = Self::Sitting {
                            left: rng.range(SIT_TIME.0, SIT_TIME.1),
                        };
                        Intent::default()
                    }
                }
            }
            Self::Sitting { left } | Self::Purring { left } => {
                *left -= me.dt;
                if *left <= 0.0 {
                    *self = stroll(me, rng);
                }
                Intent::default()
            }
            Self::Sleeping { left } => {
                *left -= me.dt;
                if *left <= 0.0 {
                    *self = stroll(me, rng);
                }
                Intent::new(Activity::Sleep, Goal::Stay)
            }
            Self::Strolling { to } => {
                if me.blocked || me.feet.xz().distance(to.xz()) < 0.05 {
                    *self = if rng.chance(NAP_CHANCE) {
                        Self::Sleeping {
                            left: rng.range(SLEEP_TIME.0, SLEEP_TIME.1),
                        }
                    } else {
                        Self::Sitting {
                            left: rng.range(SIT_TIME.0, SIT_TIME.1),
                        }
                    };
                    return Intent::default();
                }
                Intent::new(
                    Activity::Walk,
                    Goal::Walk {
                        to: *to,
                        speed: WALK_SPEED,
                    },
                )
            }
        }
    }
}

/// What frightens the cat, if anything: a running player, or a zombie, close enough.
fn fright<'a>(me: &Me, crowd: &'a Crowd, asleep: bool) -> Option<&'a Creature> {
    let alarm = if asleep { SLEEPING_ALARM } else { ALARM };
    crowd
        .around(me.entity, me.feet, alarm.max(ZOMBIE_ALARM))
        .find(|creature| {
            let distance = creature.feet.distance(me.feet);
            match creature.what {
                What::Player => creature.is_running() && distance < alarm,
                What::Npc(NpcKind::Zombie) => distance < ZOMBIE_ALARM,
                What::Npc(_) | What::Prop => false,
            }
        })
}

/// Runs straight away from `threat`, sliding along what is in the way.
fn run_from(me: &Me, threat: &Creature) -> Intent {
    let away = (me.feet - threat.feet).xz().normalize_or(Vec2::X);
    // Blocked, it turns aside rather than pressing against the wall.
    let away = if me.blocked { away.perp() } else { away };
    let ahead = me.feet.xz() + away * RUN_AHEAD;
    let to = free_ground(me.arena, ahead).unwrap_or(me.feet + Vec3::new(away.x, 0.0, away.y));
    Intent::new(
        Activity::Run,
        Goal::Walk {
            to,
            speed: RUN_SPEED,
        },
    )
}

/// Off somewhere in its territory.
fn stroll(me: &Me, rng: &mut Rng) -> Cat {
    let around = if me.feet.distance(me.home) > TERRITORY {
        me.home
    } else {
        me.feet
    };
    match ground_near(me.arena, around, STROLL.0, STROLL.1, rng) {
        Some(to) => Cat::Strolling { to },
        None => Cat::Sitting {
            left: rng.range(SIT_TIME.0, SIT_TIME.1),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sukid_shared::player;

    const AVENUE: Vec3 = Vec3::new(2.0, 0.0, 110.0);

    fn me(petted: bool) -> Me<'static> {
        Me {
            arena: crate::town_square(),
            entity: Entity::from_raw_u32(1).unwrap(),
            feet: AVENUE,
            home: AVENUE,
            blocked: false,
            petted,
            dt: 1.0 / 64.0,
        }
    }

    fn player(speed: f32) -> Creature {
        Creature {
            entity: Entity::from_raw_u32(2).unwrap(),
            feet: AVENUE + Vec3::X * 3.0,
            velocity: Vec3::NEG_X * speed,
            what: What::Player,
        }
    }

    #[test]
    fn cats_run_from_running_players_only() {
        let mut cat = Cat::default();
        let mut rng = Rng::new(1);
        let walker = Crowd::of([player(player::WALK_SPEED)]);
        assert_ne!(
            cat.think(&me(false), &walker, &mut rng).activity,
            Activity::Run
        );
        let runner = Crowd::of([player(player::RUN_SPEED)]);
        let intent = cat.think(&me(false), &runner, &mut rng);
        assert_eq!(intent.activity, Activity::Run);
        let Goal::Walk { to, .. } = intent.goal else {
            panic!("{intent:?}");
        };
        assert!(to.x < AVENUE.x, "{to}");
    }

    #[test]
    fn petted_cats_stay_and_sleeping_ones_sleep_on() {
        let mut cat = Cat::Strolling {
            to: AVENUE + Vec3::Z * 3.0,
        };
        let mut rng = Rng::new(1);
        let intent = cat.think(&me(true), &Crowd::of([]), &mut rng);
        assert_eq!(intent, Intent::default());
        assert!(matches!(cat, Cat::Purring { .. }));
        let mut cat = Cat::Sleeping { left: 10.0 };
        let intent = cat.think(&me(true), &Crowd::of([]), &mut rng);
        assert_eq!(intent.activity, Activity::Sleep);
    }
}
