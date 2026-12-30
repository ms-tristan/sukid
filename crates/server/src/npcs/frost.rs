//! Grandfather Frost: the automaton a department store had made for its children, twice as tall as they were, who
//! nodded and gave them their presents. It has stood on its plinth since the night the store closed, and wakes with
//! its power, or once somebody hurts it: the store's power then comes on with it.
//!
//! It walks every floor of its store (see [`super::paths`]), and goes for whoever it sees: ahead of it, with nothing in
//! between. Who gets out of its sight is looked for where they were last seen or heard; who crouches behind a counter
//! is passed by. No door stops it. Its staff comes down slowly and hits like a train, and the cold it was built to blow
//! at children empties the batteries of whoever stays near it: it is fought from afar, and dazzled by a camera first
//! (see [`Activity::Dazzled`]).

use super::hunting::{Assault, Detour, Style};
use super::locomotion::Locomotion;
use super::paths::Route;
use super::senses::{Creature, Crowd, What};
use super::{Behavior, Goal, Intent, Me, NpcStep};
use crate::doors::Opening;
use bevy::math::ops;
use bevy::prelude::*;
use bevy::time::common_conditions::on_timer;
use core::time::Duration;
use sukid_shared::arena::Arena;
use sukid_shared::battery::Power;
use sukid_shared::city::rng::Rng;
use sukid_shared::doors::{CLOSED, Door, DoorSwing};
use sukid_shared::life::Life;
use sukid_shared::npc::{Activity, FROST_BLOW, FROST_LANDS, NpcKind};
use sukid_shared::player;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{PlayerId, Position, Stance};
use sukid_shared::uses::SwitchedOff;

/// How fast it goes round its floors, and after somebody, in meters per second: its zombies are slower
/// than that, who runs is faster.
const PACE: f32 = 2.0;
const CHARGE: f32 = 6.5;
/// How long it takes to wake, in seconds: for who threw the breaker to see it.
const WAKING: f32 = 3.5;
/// How far it sees, in meters; how far from straight ahead, as the cosine of the angle; and how near it feels somebody
/// behind it.
const SIGHT: f32 = 26.0;
const AHEAD: f32 = 0.35;
const FELT: f32 = 4.0;
/// How long it goes on for where it last saw or heard somebody, and stays there, looking around, in seconds.
const MEMORY: f32 = 14.0;
const LOOKS: f32 = 3.0;
/// How long it stands at each place of its round, in seconds.
const STOPS: (f32, f32) = (1.0, 3.0);
const ARRIVED: f32 = 1.2;
const STRIKE_RANGE: f32 = 2.3;
const BLOW: Style = Style {
    time: FROST_BLOW,
    lands: FROST_LANDS,
    cooldown: 0.8,
    reach: 3.1,
    damage: 45.0,
    impulse: 520.0,
    throw: 0.0,
};
/// How far its cold is felt, in meters, on its floor alone; how long a full battery lasts in it, in seconds; and how
/// often it bites.
const COLD: f32 = 6.0;
const STOREY: f32 = 2.5;
const LASTS: f32 = 40.0;
const BITES: Duration = Duration::from_millis(250);
/// How near the middle of a shut leaf it is to push it open, in meters.
const PUSHES: f32 = 1.5;

#[derive(Component, Clone, Debug, Default, PartialEq)]
pub(crate) struct Frost {
    awake: bool,
    /// How long it still takes to wake, in seconds.
    waking: f32,
    /// Where it last saw or heard somebody, and for how long it still goes there, in seconds.
    lead: Option<(Vec3, f32)>,
    /// Where its round takes it next, and how long it stands before, in seconds.
    round: Option<Vec3>,
    stands: f32,
    assault: Assault,
    detour: Detour,
    route: Route,
}

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        FixedUpdate,
        (push_doors, throw_breaker, chill.run_if(on_timer(BITES))).in_set(NpcStep::Move),
    );
}

impl Behavior for Frost {
    const KINDS: &'static [NpcKind] = &[NpcKind::Frost];
    const DAZZLED: f32 = 5.0;

    fn locomotion(feet: Vec3) -> Locomotion {
        Locomotion::legs(feet)
    }

    /// Where the map places it: it isn't of the population.
    fn habitat(_: &Arena, _: &mut Rng) -> Vec3 {
        Vec3::ZERO
    }

    fn startle(&mut self) {
        // Its blow is lost, and so is whoever it was after.
        self.assault = Assault::default();
        self.lead = None;
        self.stands = 0.0;
    }

    fn think(&mut self, me: &Me<'_>, crowd: &Crowd, rng: &mut Rng) -> Intent {
        let nearest =
            || crowd.closest(me.entity, me.feet, |creature| creature.what == What::Player);
        if !self.awake {
            if me.asleep && !me.hurt {
                return Intent::new(Activity::Sleep, Goal::Stay);
            }
            (self.awake, self.waking) = (true, WAKING);
        }
        if self.waking > 0.0 {
            self.waking -= me.dt;
            // Its head turns to whoever did it.
            let goal = nearest().map_or(Goal::Stay, |player| Goal::Face(player.feet));
            return Intent::new(Activity::Idle, goal);
        }
        if let Some(blow) = self.assault.go_on(&BLOW, me, crowd) {
            return blow;
        }
        let prey = crowd.closest(me.entity, me.feet, |creature| sees(me, creature));
        if let Some(prey) = prey {
            let offset = prey.feet - me.feet;
            if ops::abs(offset.y) < 1.0 && offset.xz().length() < STRIKE_RANGE {
                return self.assault.strike(prey);
            }
        }
        if let Some(somebody) = prey.map(|prey| prey.feet).or(crowd.heard(me, 1.0)) {
            self.lead = Some((somebody, MEMORY));
        }
        if let Some((to, left)) = &mut self.lead {
            *left -= me.dt;
            let to = *to;
            if *left > 0.0 && me.feet.distance(to) > ARRIVED {
                return self.walk(me, to, CHARGE, Activity::Run, rng);
            }
            (self.lead, self.round, self.stands) = (None, None, LOOKS);
        }
        if self.stands > 0.0 {
            self.stands -= me.dt;
            return Intent::new(Activity::Idle, Goal::Stay);
        }
        // Of three places picked, the nearest to somebody: its round has it come across them sooner or later.
        let round = self.round.or_else(|| {
            let somewhere: Vec<Vec3> = (0..3)
                .filter_map(|_| me.paths.somewhere(me.feet, rng))
                .collect();
            let near = nearest().map_or(me.feet, |player| player.feet);
            let away = |place: &Vec3| place.distance_squared(near);
            somewhere
                .into_iter()
                .min_by(|a, b| away(a).total_cmp(&away(b)))
        });
        // Out of a hall, it goes back where it stood.
        let to = round.unwrap_or(me.home);
        self.round = Some(to);
        if me.feet.distance(to) < ARRIVED {
            (self.round, self.stands) = (None, rng.range(STOPS.0, STOPS.1));
            return Intent::new(Activity::Idle, Goal::Stay);
        }
        self.walk(me, to, PACE, Activity::Walk, rng)
    }
}

impl Frost {
    fn walk(&mut self, me: &Me, to: Vec3, speed: f32, activity: Activity, rng: &mut Rng) -> Intent {
        let next = self.route.towards(me, me.arena.way(me.feet, to));
        // What it can't get to is given up, sooner or later, for somewhere else.
        if me.blocked && rng.chance(0.005) {
            self.round = None;
        }
        let to = self.detour.towards(me, next, rng);
        Intent::new(activity, Goal::Walk { to, speed })
    }
}

/// Whether it sees a player: ahead, or felt behind it, with nothing of the city between their eyes.
fn sees(me: &Me, player: &Creature) -> bool {
    let offset = player.feet - me.feet;
    let away = offset.length();
    if player.what != What::Player || away > SIGHT {
        return false;
    }
    let ahead = offset.xz().normalize_or_zero().dot(me.facing.xz()) > AHEAD;
    let stance = match player.low {
        true => Stance::Crouching,
        false => Stance::Standing,
    };
    let eyes = me.feet + Vec3::Y * NpcKind::Frost.definition().body.height * 0.9;
    let to = player::eye_position(player.feet, stance) - eyes;
    let distance = to.length();
    (ahead || away < FELT)
        && Dir3::new(to)
            .is_ok_and(|towards| me.arena.light_stops(eyes, *towards, distance).is_none())
}

/// Its cold: batteries near it run down.
fn chill(
    frosts: Query<(&Frost, &Position, &Life)>,
    mut players: Query<(&Position, &Life, &mut Power), With<PlayerId>>,
) {
    let bite = BITES.as_secs_f32() / LASTS;
    for (_, at, _) in frosts
        .iter()
        .filter(|(frost, _, life)| frost.awake && life.is_alive())
    {
        for (feet, _, mut power) in players
            .iter_mut()
            .filter(|(_, life, power)| life.is_alive() && power.0 > 0.0)
        {
            let offset = feet.0 - at.0;
            if ops::abs(offset.y) < STOREY && offset.xz().length() < COLD {
                power.0 = (power.0 - bite).max(0.0);
            }
        }
    }
}

/// Awake, it has its store lit: who hits it in the dark throws the breaker as surely as by hand.
fn throw_breaker(
    arena: Res<Arena>,
    frosts: Query<(&Frost, &Position)>,
    breakers: Query<(Entity, &PropKind, &Position), With<SwitchedOff>>,
    mut commands: Commands,
) {
    for (_, at) in frosts.iter().filter(|(frost, _)| frost.awake) {
        let Some(hall) = arena.hall(at.0) else {
            continue;
        };
        for (breaker, kind, place) in &breakers {
            if *kind == PropKind::Breaker && hall.contains(place.0) {
                commands.entity(breaker).remove::<SwitchedOff>();
            }
        }
    }
}

/// Shut doors open before it, but the locked ones.
fn push_doors(
    arena: Res<Arena>,
    frosts: Query<(&Frost, &Position, &Life)>,
    mut doors: Query<(&Door, &DoorSwing, &mut Opening)>,
) {
    for (frost, at, life) in &frosts {
        if !frost.awake || !life.is_alive() {
            continue;
        }
        for (door, swing, mut opening) in &mut doors {
            let shut = swing.0.abs() < CLOSED && opening.target == 0.0;
            let Some(doorway) = arena.doors().get(usize::from(door.0)) else {
                continue;
            };
            let near = || {
                let offset = doorway.leaf(0.0).0 - at.0;
                offset.xz().length() < PUSHES && (0.0..STOREY).contains(&offset.y)
            };
            if shut && !doorway.locked && near() {
                opening.swing(doorway, at.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::town_square;

    const HOME: Vec3 = Vec3::new(2.0, 0.0, 110.0);

    fn player(at: Vec3) -> Crowd {
        Crowd::of([Creature {
            entity: Entity::from_raw_u32(2).unwrap(),
            feet: at,
            velocity: Vec3::ZERO,
            what: What::Player,
            low: false,
            spared: false,
            flat: false,
            quiet: false,
        }])
    }

    #[test]
    fn it_sleeps_until_there_is_power_or_it_is_hurt() {
        let mut rng = Rng::new(1);
        let crowd = player(HOME + Vec3::Z * 3.0);
        let me = Me {
            asleep: true,
            facing: Vec3::Z,
            ..Me::at(town_square(), HOME)
        };
        let mut frost = Frost::default();
        assert_eq!(frost.think(&me, &crowd, &mut rng).activity, Activity::Sleep);
        let hurt = Me { hurt: true, ..me };
        assert_eq!(
            frost.clone().think(&hurt, &crowd, &mut rng).activity,
            Activity::Idle
        );
        let lit = Me {
            asleep: false,
            ..me
        };
        let mut ran = 0;
        let mut struck = 0;
        for _ in 0..64 * 8 {
            let intent = frost.think(&lit, &crowd, &mut rng);
            ran += usize::from(intent.activity == Activity::Run);
            struck += usize::from(intent.blow.is_some());
        }
        // It would have walked up to them: standing still here, it only wants to.
        assert!(ran > 64 && struck == 0, "{ran} {struck}");
        // Within its reach, one blow after another, each a while after it is raised.
        let near = player(HOME + Vec3::Z * 1.5);
        let blows = (0..64 * 5).filter(|_| frost.think(&lit, &near, &mut rng).blow.is_some());
        assert_eq!(blows.count(), 2);
    }

    #[test]
    fn it_sees_ahead_of_it_and_goes_where_it_last_saw_somebody() {
        let me = Me {
            facing: Vec3::Z,
            ..Me::at(town_square(), HOME)
        };
        let seen = |at: Vec3| {
            let crowd = player(at);
            let found = crowd.closest(me.entity, me.feet, |creature| sees(&me, creature));
            found.is_some()
        };
        assert!(seen(HOME + Vec3::Z * 12.0));
        assert!(!seen(HOME - Vec3::Z * 12.0), "behind it");
        assert!(seen(HOME - Vec3::Z * 3.0), "right behind it");
        assert!(!seen(HOME + Vec3::Z * (SIGHT + 1.0)));

        let mut frost = Frost {
            awake: true,
            ..default()
        };
        let mut rng = Rng::new(1);
        frost.think(&me, &player(HOME + Vec3::Z * 12.0), &mut rng);
        let intent = frost.think(&me, &Crowd::default(), &mut rng);
        assert!(
            matches!(intent.goal, Goal::Walk { to, speed: CHARGE } if to.z > HOME.z),
            "{intent:?}"
        );
        frost.startle();
        let intent = frost.think(&me, &Crowd::default(), &mut rng);
        assert_ne!(intent.activity, Activity::Run, "dazzled, it lost them");
    }
}
