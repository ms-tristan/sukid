//! The Listener: blind, it stands where it appeared until it hears something, runs there, strikes
//! whoever it finds, and goes back once all is quiet. Who stands still or crouches goes unheard,
//! a noise made elsewhere leads it away, and only brushing past it is as good as talking.

use super::hunting::{Assault, Detour, Style};
use super::locomotion::Locomotion;
use super::senses::{Creature, Crowd, What};
use super::{Behavior, Goal, Intent, Me};
use bevy::math::ops;
use bevy::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::city::rng::Rng;
use sukid_shared::npc::{Activity, NpcKind};
use sukid_shared::player;

/// How fast it runs at what it hears, in meters per second: faster than a walking player, not than a
/// running one, whom it hears; and how fast it goes back.
const CHARGE: f32 = 7.0;
const RETURN: f32 = 2.0;
/// How much further than other creatures it hears.
const EARS: f32 = 1.5;
/// How far it hears a player run, and walk, and how near one is touched, in meters.
const RUNNING: f32 = 18.0;
const WALKING: f32 = 6.0;
const TOUCHED: f32 = 1.3;
/// A player going faster than this walks, in meters per second: who crouches is silent.
const SILENT: f32 = (player::CROUCH_SPEED + player::WALK_SPEED) / 2.0;
/// How long it listens around where it last heard something, in seconds.
const PATIENCE: f32 = 7.0;
/// How long it goes on for a noise it doesn't get to, in seconds.
const STUBBORNNESS: f32 = 20.0;
/// How close it gets to what it goes for, in meters.
const ARRIVED: f32 = 1.0;
const STRIKE_RANGE: f32 = 1.7;
const BLOW: Style = Style {
    time: 1.0,
    lands: 0.4,
    cooldown: 0.6,
    reach: 2.3,
    damage: 45.0,
    impulse: 420.0,
    throw: 0.0,
};

#[derive(Component, Clone, Debug, Default, PartialEq)]
pub(crate) struct Listener {
    /// Where it last heard something.
    heard: Option<Vec3>,
    /// How long since it heard it, and since it is there, in seconds.
    since: f32,
    waited: f32,
    assault: Assault,
    detour: Detour,
}

impl Behavior for Listener {
    const KINDS: &'static [NpcKind] = &[NpcKind::Listener];

    fn locomotion(feet: Vec3) -> Locomotion {
        Locomotion::legs(feet)
    }

    /// Where the map places it: it isn't of the population.
    fn habitat(_: &Arena, _: &mut Rng) -> Vec3 {
        Vec3::ZERO
    }

    fn think(&mut self, me: &Me<'_>, crowd: &Crowd, rng: &mut Rng) -> Intent {
        if let Some(blow) = self.assault.go_on(&BLOW, me, crowd) {
            return blow;
        }
        let prey = crowd.closest(me.entity, me.feet, |creature| hears(me.feet, creature));
        if let Some(noise) = prey.map(|prey| prey.feet).or(crowd.heard(me, EARS)) {
            self.heard = Some(noise);
            (self.since, self.waited) = (0.0, 0.0);
        }
        if let Some(prey) = prey
            && within(me.feet, prey.feet, STRIKE_RANGE)
        {
            return self.assault.strike(prey);
        }
        let Some(noise) = self.heard else {
            return self.go_home(me, rng);
        };
        self.since += me.dt;
        if me.feet.xz().distance(noise.xz()) < ARRIVED {
            self.waited += me.dt;
        }
        if self.waited > PATIENCE || self.since > STUBBORNNESS {
            self.heard = None;
        } else if self.waited == 0.0 {
            let to = self.detour.towards(me, noise, rng);
            return Intent::new(Activity::Run, Goal::Walk { to, speed: CHARGE });
        }
        Intent::default()
    }
}

impl Listener {
    fn go_home(&mut self, me: &Me, rng: &mut Rng) -> Intent {
        if me.feet.xz().distance(me.home.xz()) < ARRIVED {
            return Intent::default();
        }
        let to = self.detour.towards(me, me.home, rng);
        Intent::new(Activity::Walk, Goal::Walk { to, speed: RETURN })
    }
}

/// Whether it hears a player, or feels it, standing at `feet`.
fn hears(feet: Vec3, player: &Creature) -> bool {
    let speed = player.velocity.xz().length();
    let reach = if player.is_running() {
        player.heard_within(RUNNING)
    } else if speed > SILENT {
        WALKING
    } else {
        TOUCHED
    };
    player.what == What::Player && within(feet, player.feet, reach)
}

/// Whether `other` is within `reach` meters of `feet`, on about the same level.
fn within(feet: Vec3, other: Vec3, reach: f32) -> bool {
    let offset = other - feet;
    ops::abs(offset.y) < 2.5 && offset.xz().length() < reach
}

#[cfg(test)]
mod tests {
    use super::super::noise::Noise;
    use super::*;

    const HOME: Vec3 = Vec3::new(2.0, 0.0, 110.0);

    fn me(feet: Vec3) -> Me<'static> {
        Me {
            home: HOME,
            ..Me::at(crate::town_square(), feet)
        }
    }

    fn player(away: f32, speed: f32) -> Crowd {
        Crowd::of([Creature {
            entity: Entity::from_raw_u32(2).unwrap(),
            feet: HOME + Vec3::X * away,
            velocity: Vec3::X * speed,
            what: What::Player,
            low: false,
            spared: false,
            flat: false,
            quiet: false,
        }])
    }

    #[test]
    fn it_hears_who_runs_or_walks_near_and_not_who_sneaks_past() {
        let mut rng = Rng::new(1);
        let mut charges = |crowd: Crowd| {
            let intent = Listener::default().think(&me(HOME), &crowd, &mut rng);
            intent.activity == Activity::Run
        };
        assert!(charges(player(15.0, player::RUN_SPEED)));
        assert!(!charges(player(15.0, player::WALK_SPEED)));
        assert!(charges(player(5.0, player::WALK_SPEED)));
        assert!(!charges(player(2.0, player::CROUCH_SPEED)));
        assert!(!charges(player(2.0, 0.0)));
        // On felt, who runs is heard half as far.
        let mut felt = player(15.0, player::RUN_SPEED);
        felt.muffle();
        assert!(!charges(felt));
    }

    #[test]
    fn a_noise_leads_it_away_and_it_comes_back() {
        let mut rng = Rng::new(1);
        let mut listener = Listener::default();
        let bottle = HOME + Vec3::X * 20.0;
        let noise = Noise {
            at: bottle,
            reach: 16.0,
        };
        let crowd = player(1.8, 0.0).with_noise(noise);
        let intent = listener.think(&me(HOME), &crowd, &mut rng);
        assert_eq!(
            intent.goal,
            Goal::Walk {
                to: bottle,
                speed: CHARGE
            }
        );
        // There, it listens for a while, then walks home.
        let quiet = Crowd::of([]);
        let mut listened = 0.0;
        let back = loop {
            let intent = listener.think(&me(bottle), &quiet, &mut rng);
            if intent.goal != Goal::Stay {
                break intent;
            }
            listened += 1.0 / 64.0;
            assert!(listened < 2.0 * PATIENCE);
        };
        assert!(listened > PATIENCE);
        assert_eq!(
            back.goal,
            Goal::Walk {
                to: HOME,
                speed: RETURN
            }
        );
    }

    #[test]
    fn it_strikes_who_it_touches_hard() {
        let mut rng = Rng::new(1);
        let mut listener = Listener::default();
        let crowd = player(1.0, 0.0);
        let blows: Vec<_> = (0..(BLOW.time * 64.0) as usize + 2)
            .filter_map(|_| listener.think(&me(HOME), &crowd, &mut rng).blow)
            .collect();
        assert_eq!(blows.len(), 1);
        // Two leave a player standing, barely.
        assert!(2.0 * blows[0].damage < player::MAX_HEALTH);
        assert!(3.0 * blows[0].damage > player::MAX_HEALTH);
    }
}
