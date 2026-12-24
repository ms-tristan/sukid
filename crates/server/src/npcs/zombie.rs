//! Zombies: they shamble towards the closest living player, wherever it is (down to a station
//! and back up), and hit it once they reach it.

use super::horde;
use super::locomotion::{Locomotion, ground_near};
use super::senses::{Creature, Crowd, What};
use super::{Behavior, Blow, Goal, Intent, Me};
use bevy::math::ops;
use bevy::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::city::tunnel::PLATFORM_HEIGHT;
use sukid_shared::city::{self, rng::Rng};
use sukid_shared::npc::{Activity, NpcKind};

/// How fast a zombie walks, in meters per second: half as fast as a walking player, who keeps away
/// only by going on.
const SPEED: f32 = 3.0;
/// How close it gets before it strikes, from its feet to the target's, in meters; how far its blow
/// reaches, lunging.
const STRIKE_RANGE: f32 = 1.1;
const STRIKE_REACH: f32 = 1.6;
/// How long a blow lasts, when it lands, and how long the zombie waits before the next, in seconds.
const STRIKE_TIME: f32 = 0.9;
const STRIKE_LANDS: f32 = 0.45;
const COOLDOWN: f32 = 0.5;
/// How much a blow hurts, in health points, and pushes, in newton-seconds.
const DAMAGE: f32 = 15.0;
const IMPULSE: f32 = 150.0;
/// Blocked, it tries another way round for a while: this far aside, in radians, and this long.
const DETOUR_ANGLE: f32 = 1.2;
const DETOUR_TIME: f32 = 1.0;
/// With nobody to go after, it wanders this far, now and then.
const WANDER: (f32, f32) = (3.0, 10.0);
const WANDER_SPEED: f32 = 1.2;
const IDLE_TIME: (f32, f32) = (2.0, 6.0);
/// On a trail, how close a player must be for it to leave it, and how close to a point it is there,
/// in meters.
const NOTICED: f32 = 8.0;
const ARRIVED: f32 = 0.6;

#[derive(Component, Clone, Debug, Default, PartialEq)]
pub(crate) struct Zombie {
    /// The way it follows first, the last point first: the horde's along a tunnel, or
    /// the stairs up from the track.
    trail: Vec<Vec3>,
    /// The blow under way: at whom, and for how long so far, in seconds.
    strike: Option<(Entity, f32)>,
    /// How long before it can strike again, in seconds.
    cooldown: f32,
    /// The way round an obstacle it tries: how far aside it turns, and for how long still.
    detour: Option<(f32, f32)>,
    /// With nobody to go after: where it wanders, or how long it stands still.
    wander: Option<Vec3>,
    idle: f32,
}

impl Behavior for Zombie {
    const KIND: NpcKind = NpcKind::Zombie;

    fn locomotion(feet: Vec3) -> Locomotion {
        Locomotion::legs(feet)
    }

    /// The far ends of the avenues: they come from outside the town.
    fn habitat(_: &Arena, rng: &mut Rng) -> Vec3 {
        let end = city::AVENUE_END * 0.92;
        let across = rng.range(-city::AVENUE * 0.35, city::AVENUE * 0.35);
        let along = if rng.chance(0.5) { end } else { -end };
        if rng.chance(0.5) {
            Vec3::new(across, 0.0, along)
        } else {
            Vec3::new(along, 0.0, across)
        }
    }

    fn think(&mut self, me: &Me<'_>, crowd: &Crowd, rng: &mut Rng) -> Intent {
        self.cooldown = (self.cooldown - me.dt).max(0.0);
        let prey = crowd.closest(me.entity, me.feet, |creature| creature.what == What::Player);
        if let Some((target, elapsed)) = &mut self.strike {
            let before = *elapsed;
            *elapsed += me.dt;
            let target = *target;
            let victim = crowd.closest(me.entity, me.feet, |creature| creature.entity == target);
            let goal = victim.map_or(Goal::Stay, |victim| Goal::Face(victim.feet));
            let mut intent = Intent::new(Activity::Strike, goal);
            if before < STRIKE_LANDS && *elapsed >= STRIKE_LANDS {
                intent.blow = Some(Blow {
                    target,
                    reach: STRIKE_REACH,
                    damage: DAMAGE,
                    impulse: IMPULSE,
                });
            }
            if *elapsed >= STRIKE_TIME {
                self.strike = None;
                self.cooldown = COOLDOWN;
            }
            return intent;
        }
        let Some(prey) = prey else {
            return self.wander(me, rng);
        };
        self.wander = None;
        self.follow_trail(me.feet, prey);
        if reaches(me.feet, prey) {
            if self.cooldown <= 0.0 {
                self.strike = Some((prey.entity, 0.0));
                return Intent::new(Activity::Strike, Goal::Face(prey.feet));
            }
            return Intent::new(Activity::Idle, Goal::Face(prey.feet));
        }
        // Down a station's stairs, or up them, if the prey is underground and it isn't.
        let way = (self.trail.last().copied()).unwrap_or_else(|| me.arena.way(me.feet, prey.feet));
        Intent::new(Activity::Walk, self.chase(me, way, rng))
    }
}

impl Zombie {
    /// One that goes along `points` before it chases anyone.
    pub fn along(mut points: Vec<Vec3>) -> Self {
        points.reverse();
        Self {
            trail: points,
            ..default()
        }
    }

    /// Goes on to the next point of its trail once at one, and leaves it for a `prey` close by.
    fn follow_trail(&mut self, feet: Vec3, prey: &Creature) {
        let offset = prey.feet - feet;
        if ops::abs(offset.y) < 1.0 && offset.xz().length() < NOTICED {
            self.trail.clear();
        }
        if (self.trail.last()).is_some_and(|point| point.xz().distance(feet.xz()) < ARRIVED) {
            self.trail.pop();
        }
    }

    /// Straight at `target`, or round what is in the way.
    fn chase(&mut self, me: &Me, target: Vec3, rng: &mut Rng) -> Goal {
        // Down on the track, under who stands on the platform: by its stairs.
        let above = target.y - me.feet.y > PLATFORM_HEIGHT / 2.0;
        if me.blocked && above && self.trail.is_empty() && me.arena.is_underground(me.feet) {
            self.trail = horde::up_from_the_track(me.arena, me.feet).unwrap_or_default();
            self.trail.reverse();
        }
        if me.blocked && self.detour.is_none() {
            let side = if rng.chance(0.5) { 1.0 } else { -1.0 };
            self.detour = Some((side * DETOUR_ANGLE, DETOUR_TIME));
        }
        let towards = target - me.feet;
        let towards = match &mut self.detour {
            Some((angle, left)) => {
                *left -= me.dt;
                let turned = Vec2::from_angle(*angle).rotate(towards.xz());
                if *left <= 0.0 {
                    self.detour = None;
                }
                Vec3::new(turned.x, 0.0, turned.y)
            }
            None => towards,
        };
        Goal::Walk {
            to: me.feet + towards,
            speed: SPEED,
        }
    }

    /// Nobody around: it stands, then shambles somewhere near, and so on.
    fn wander(&mut self, me: &Me, rng: &mut Rng) -> Intent {
        if let Some(to) = self.wander {
            if me.blocked || me.feet.xz().distance(to.xz()) < 0.1 {
                self.wander = None;
                self.idle = rng.range(IDLE_TIME.0, IDLE_TIME.1);
            } else {
                let speed = WANDER_SPEED;
                return Intent::new(Activity::Walk, Goal::Walk { to, speed });
            }
        }
        self.idle -= me.dt;
        if self.idle <= 0.0 {
            self.wander = ground_near(me.arena, me.feet, WANDER.0, WANDER.1, rng);
            self.idle = IDLE_TIME.0;
        }
        Intent::default()
    }
}

/// Whether the zombie at `feet` is close enough to strike `prey`.
fn reaches(feet: Vec3, prey: &Creature) -> bool {
    let offset = prey.feet - feet;
    ops::abs(offset.y) < 1.0 && offset.xz().length() < STRIKE_RANGE
}

#[cfg(test)]
mod tests {
    use super::*;

    const AVENUE: Vec3 = Vec3::new(2.0, 0.0, 110.0);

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

    fn player(entity: u32, feet: Vec3) -> Creature {
        Creature {
            entity: Entity::from_raw_u32(entity).unwrap(),
            feet,
            velocity: Vec3::ZERO,
            what: What::Player,
        }
    }

    #[test]
    fn zombies_go_for_the_closest_player_and_strike_once_there() {
        let mut zombie = Zombie::default();
        let mut rng = Rng::new(1);
        let near = player(2, AVENUE + Vec3::X * 20.0);
        let far = player(3, AVENUE + Vec3::NEG_X * 40.0);
        let crowd = Crowd::of([far, near]);
        let intent = zombie.think(&me(AVENUE), &crowd, &mut rng);
        let Goal::Walk { to, speed } = intent.goal else {
            panic!("{intent:?}");
        };
        assert!(to.x > AVENUE.x && speed == SPEED, "{to}");

        // Within reach: one blow, landing once, a moment after it starts.
        let at = near.feet - Vec3::X * 0.8;
        let mut blows = 0;
        for _ in 0..(STRIKE_TIME * 64.0) as usize + 2 {
            let intent = zombie.think(&me(at), &crowd, &mut rng);
            if let Some(blow) = intent.blow {
                assert_eq!(blow.target, near.entity);
                blows += 1;
            }
        }
        assert_eq!(blows, 1);
    }

    #[test]
    fn zombies_wander_when_nobody_is_around() {
        let mut zombie = Zombie::default();
        let mut rng = Rng::new(1);
        let walks = (0..64 * 10)
            .map(|_| zombie.think(&me(AVENUE), &Crowd::of([]), &mut rng))
            .any(|intent| intent.activity == Activity::Walk);
        assert!(walks);
    }
}
