//! What the creatures that hunt share: the blows they strike, and the way round what stops them.

use super::senses::{Creature, Crowd};
use super::{Blow, Goal, Intent, Me};
use bevy::prelude::*;
use sukid_shared::city::rng::Rng;
use sukid_shared::npc::Activity;

/// Blocked, it tries another way round for a while: this far aside, in radians, and this long.
const DETOUR_ANGLE: f32 = 1.2;
const DETOUR_TIME: f32 = 1.0;

/// How a kind strikes. Times are in seconds.
pub(super) struct Style {
    /// How long a blow lasts, when it lands (0: at once), and how long before the next.
    pub time: f32,
    pub lands: f32,
    pub cooldown: f32,
    /// How far it reaches, lunging, in meters.
    pub reach: f32,
    /// How much it hurts, in health points, and pushes, in newton-seconds.
    pub damage: f32,
    pub impulse: f32,
    /// How fast it throws a player away, or towards itself, in meters per second.
    pub throw: f32,
}

/// The blow under way, or the wait before the next one.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Assault {
    /// At whom, and for how long so far, in seconds.
    blow: Option<(Entity, f32)>,
    cooldown: f32,
}

impl Assault {
    /// Goes on with the blow under way, if there's one.
    pub fn go_on(&mut self, style: &Style, me: &Me, crowd: &Crowd) -> Option<Intent> {
        self.cooldown = (self.cooldown - me.dt).max(0.0);
        let (target, elapsed) = self.blow.as_mut()?;
        let before = *elapsed;
        *elapsed += me.dt;
        let target = *target;
        let victim = crowd.closest(me.entity, me.feet, |creature| creature.entity == target);
        let goal = victim.map_or(Goal::Stay, |victim| Goal::Face(victim.feet));
        let mut intent = Intent::new(Activity::Strike, goal);
        if before <= style.lands && *elapsed > style.lands {
            intent.blow = Some(Blow {
                target,
                reach: style.reach,
                damage: style.damage,
                impulse: style.impulse,
                throw: style.throw,
            });
        }
        if *elapsed >= style.time {
            self.blow = None;
            self.cooldown = style.cooldown;
        }
        Some(intent)
    }

    /// Strikes `prey`, within reach, or faces it until it can again.
    pub fn strike(&mut self, prey: &Creature) -> Intent {
        if self.cooldown > 0.0 {
            return Intent::new(Activity::Idle, Goal::Face(prey.feet));
        }
        self.blow = Some((prey.entity, 0.0));
        Intent::new(Activity::Strike, Goal::Face(prey.feet))
    }
}

/// The way round an obstacle it tries: how far aside it turns, and for how long still.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Detour(Option<(f32, f32)>);

impl Detour {
    /// The way to `target`, or round what is in the way: where to walk to.
    pub fn towards(&mut self, me: &Me, target: Vec3, rng: &mut Rng) -> Vec3 {
        if me.blocked && self.0.is_none() {
            let side = if rng.chance(0.5) { 1.0 } else { -1.0 };
            self.0 = Some((side * DETOUR_ANGLE, DETOUR_TIME));
        }
        let towards = target - me.feet;
        let Some((angle, left)) = &mut self.0 else {
            return target;
        };
        *left -= me.dt;
        let turned = Vec2::from_angle(*angle).rotate(towards.xz());
        if *left <= 0.0 {
            self.0 = None;
        }
        me.feet + Vec3::new(turned.x, towards.y, turned.y)
    }
}
