//! Zombies: they wander until they notice a player, then shamble towards the closest one (down to a
//! station and back up), and hit it once they reach it, or beat on the windows of the train it is shut
//! in, and climb in by a broken one. They go and see what makes a noise. A pack's know where the
//! players are, however far. In a store without power (see [`sukid_shared::hall`]), they stand among its mannequins,
//! until somebody comes too near, or a noise, or the light. Those left in the stations (see
//! [`sukid_shared::city::tunnel::dressing::left`]) sit slumped against a wall, their power down, until something
//! wakes them: a train that runs by, a shot, somebody who doesn't crouch.
//!
//! Every kind of them thinks alike: what is a kind's own is in [`super::kin`].

use super::hunting::{Assault, Detour};
use super::kin::{Hold, Kin, Rush, clamps};
use super::locomotion::{Locomotion, ground_near};
use super::paths::Route;
use super::senses::{Creature, Crowd, What};
use super::siege::{Siege, way_in};
use super::{Behavior, Goal, Intent, Me};
use bevy::math::ops;
use bevy::prelude::*;
use core::ops::RangeInclusive;
use sukid_shared::arena::Arena;
use sukid_shared::city::tunnel::{PLATFORM_EDGE, PLATFORM_HEIGHT, heading, right_of};
use sukid_shared::city::{self, rng::Rng};
use sukid_shared::npc::{Activity, NpcKind, RISE};
use sukid_shared::train::rail::{self, RailPlace};

/// With nobody to go after, it wanders this far, now and then.
const WANDER: (f32, f32) = (3.0, 10.0);
const WANDER_SPEED: f32 = 1.2;
const IDLE_TIME: (f32, f32) = (2.0, 6.0);
/// How near a player must come to be noticed, both on the surface or both under it, and how far it
/// must go to be lost, in meters.
const NOTICED: f32 = 28.0;
const LOST: f32 = 60.0;
/// The same for one that stands in the dark, without power.
const BRUSHED: f32 = 3.0;
const SHAKEN_OFF: f32 = 16.0;
/// How near who runs by wakes one that sits slumped, in meters: who walks, as one that stands in the dark. Who
/// crouches doesn't.
const ROUSED: f32 = 10.0;
/// They don't all get up at once: how late one may be, in seconds.
const LATE: f32 = 0.8;
/// How close it gets to where it heard something, in meters, and how long it tries, in seconds.
const INVESTIGATED: f32 = 3.0;
const CURIOSITY: f32 = 30.0;
/// How long it flees a scream, in seconds, how fast, in meters per second, and how far ahead of it it
/// looks for a way.
const FRIGHT: f32 = 6.0;
const FLIGHT_SPEED: f32 = 6.5;
const FLIGHT: f32 = 10.0;
/// On the stairs up from the track, how close a player must be for it to leave them, and how close to
/// a point of its way it is there, in meters.
const STRAYING: f32 = 8.0;
const ARRIVED: f32 = 0.6;
/// How far from a station's middle its platform may end, and how far from the track, in meters.
const PLATFORM_REACH: f32 = 45.0;
const PLATFORM_DEPTH: f32 = 9.0;
/// How far it steps back from a train to climb beside it, and how far past the platform's edge it goes, in
/// meters.
const ASIDE: f32 = 0.6;

#[derive(Component, Clone, Debug, Default, PartialEq)]
pub(crate) struct Zombie {
    /// Whether it knows where the players are, however far, and whether it is after one.
    pub(crate) hunter: bool,
    pub(crate) chasing: bool,
    /// The way it follows first, the last point first: the stairs up from the track.
    trail: Vec<Vec3>,
    assault: Assault,
    detour: Detour,
    route: Route,
    siege: Siege,
    /// Where it heard something, and for how long it still goes there, in seconds.
    heard: Option<(Vec3, f32)>,
    /// What it flees, and for how long still, in seconds.
    fled: Option<(Vec3, f32)>,
    /// With nobody to go after: where it wanders, or how long it stands still.
    wander: Option<Vec3>,
    idle: f32,
    /// Whether it sits slumped against a wall; and how long it still takes to be up from there, in seconds.
    pub(crate) slumped: bool,
    rising: f32,
    /// A Porter's rush.
    rush: Rush,
    /// Whom a Leech drinks from, and what it has in it, in a charger's full batteries.
    pub(super) drinks: Option<Entity>,
    pub(crate) swallowed: f32,
    /// What a Crawler holds on to.
    hold: Option<Hold>,
}

impl Behavior for Zombie {
    const KINDS: &'static [NpcKind] = &[
        NpcKind::Zombie,
        NpcKind::Porter,
        NpcKind::Leech,
        NpcKind::Crawler,
    ];
    const DAZZLED: f32 = 4.0;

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

    /// Its eyes are out until it is up.
    fn sees(&self) -> bool {
        !self.slumped && self.rising <= 0.0
    }

    fn startle(&mut self) {
        self.assault = Assault::default();
        self.rush = Rush::default();
        self.drinks = None;
        self.hold = None;
    }

    fn think(&mut self, me: &Me<'_>, crowd: &Crowd, rng: &mut Rng) -> Intent {
        if let Some(down) = self.sit(me, crowd, rng) {
            return down;
        }
        if let Some(flight) = self.flee(me, crowd, rng) {
            return flight;
        }
        let kin = Kin::of(me.kind);
        let is_a_leech = me.kind == NpcKind::Leech;
        // A Leech has no use for who is flat: then it is the crew's charger it is after.
        let is_worth_it =
            |creature: &Creature| !(is_a_leech && creature.flat) && self.notices(me, creature.feet);
        let prey = crowd
            .closest(me.entity, me.feet, |creature| {
                creature.what == What::Player && is_worth_it(creature)
            })
            .or_else(|| crowd.charger(me.feet, |charger| is_a_leech && is_worth_it(charger)));
        self.chasing = prey.is_some();
        if me.kind == NpcKind::Crawler {
            self.hold = Hold::go_on(self.hold, me, crowd, prey.map(|prey| prey.feet));
        }
        if let Some(mut blow) = self.assault.go_on(&kin.blow, me, crowd) {
            blow.goal = self.hold.map_or(blow.goal, Hold::goal);
            // A Crawler pulls down who is over it: on a level with it, that would drag them behind its back.
            let is_level = prey.is_none_or(|prey| prey.feet.y - me.feet.y < PLATFORM_HEIGHT / 2.0);
            if let Some(landed) = blow.blow.as_mut().filter(|_| is_level) {
                landed.throw = landed.throw.max(0.0);
            }
            return blow;
        }
        if me.kind == NpcKind::Porter
            && let Some(rush) = self.rush.go_on(me, crowd, prey)
        {
            return rush;
        }
        let drank = self.drinks.take();
        let prey = match (prey, self.hold) {
            (Some(prey), _) => prey,
            (None, Some(hold)) => return Intent::new(Activity::Cling, hold.goal()),
            (None, None) => return self.investigate(me, crowd, rng),
        };
        self.wander = None;
        self.heard = None;
        self.follow_trail(me.feet, prey);
        if is_a_leech {
            if clamps(me.feet, prey, drank == Some(prey.entity)) {
                self.drinks = Some(prey.entity);
                let (to, speed) = (prey.feet, kin.speed);
                let goal = match me.feet.distance(to) > kin.range {
                    true => Goal::Walk { to, speed },
                    false => Goal::Face(to),
                };
                return Intent::new(Activity::Drain, goal);
            }
        } else if reaches(&kin, me, crowd, prey) {
            // Each in its turn: a pack doesn't kill at once whoever it catches.
            let mut blow = match prey.spared {
                true => Intent::new(Activity::Idle, Goal::Face(prey.feet)),
                false => self.assault.strike(prey),
            };
            blow.goal = self.hold.map_or(blow.goal, Hold::goal);
            return blow;
        }
        if me.kind == NpcKind::Crawler {
            // Straight at them, along the track: under who stands on the platform, it waits there.
            let (to, speed) = (prey.feet, kin.speed);
            return match self.hold {
                Some(hold) => Intent::new(Activity::Cling, hold.goal()),
                None => Intent::new(Activity::Run, Goal::Walk { to, speed }),
            };
        }
        let window = way_in(me, crowd, prey.feet);
        let gait = (kin.speed, kin.range);
        if window.is_none()
            && let Some(siege) = self.siege.go_on(me, crowd, prey.feet, gait, rng)
        {
            return siege;
        }
        // Down a station's stairs, or up them, if the prey is underground and it isn't.
        let way = (self.trail.last().copied())
            .or(window)
            .unwrap_or_else(|| me.arena.way(me.feet, prey.feet));
        Intent::new(Activity::Run, self.chase(me, crowd, way, rng))
    }
}

impl Zombie {
    /// One that knows where the players are, however far, or not, and that is after one, or not.
    pub fn minding(hunter: bool, chasing: bool) -> Self {
        Self {
            hunter,
            chasing,
            ..default()
        }
    }

    /// One left in a station: slumped against a wall, or up already.
    pub fn left(slumped: bool) -> Self {
        Self {
            slumped,
            ..default()
        }
    }

    /// What it does until it is up, if it isn't: it sits there, until something wakes it, then gets up.
    fn sit(&mut self, me: &Me, crowd: &Crowd, rng: &mut Rng) -> Option<Intent> {
        if self.slumped {
            let noise = crowd.heard(me, 1.0);
            let brushed = |creature: &Creature| {
                let near = if creature.is_running() {
                    creature.heard_within(ROUSED)
                } else {
                    BRUSHED
                };
                creature.what == What::Player
                    && !creature.low
                    && creature.feet.distance_squared(me.feet) < near * near
            };
            if noise.is_some() || me.hurt || crowd.closest(me.entity, me.feet, brushed).is_some() {
                self.slumped = false;
                // It has no legs to get up on.
                let rise = if me.kind == NpcKind::Crawler {
                    0.0
                } else {
                    RISE
                };
                self.rising = rise + rng.range(0.0, LATE);
                self.heard = noise.map(|at| (at, CURIOSITY));
            }
        } else if self.rising <= 0.0 {
            return None;
        }
        self.rising = (self.rising - me.dt).max(0.0);
        let is_down = self.slumped || self.rising > RISE || me.kind == NpcKind::Crawler;
        let activity = match is_down {
            true => Activity::Slumped,
            false => Activity::Rising,
        };
        Some(Intent::new(activity, Goal::Stay))
    }

    /// Whether it goes for a player at `prey`, or keeps going.
    fn notices(&self, me: &Me, prey: Vec3) -> bool {
        let within = |reach: f32| me.feet.distance_squared(prey) < reach * reach;
        let (noticed, lost) = match me.asleep {
            true => (BRUSHED, SHAKEN_OFF),
            false => (NOTICED, LOST),
        };
        self.hunter
            || if self.chasing {
                within(lost)
            } else {
                within(noticed) && me.arena.is_underground(me.feet) == me.arena.is_underground(prey)
            }
    }

    /// Goes on to the next point of its trail once at one, and leaves it for a `prey` close by.
    fn follow_trail(&mut self, feet: Vec3, prey: &Creature) {
        let offset = prey.feet - feet;
        if ops::abs(offset.y) < 1.0 && offset.xz().length() < STRAYING {
            self.trail.clear();
        }
        if (self.trail.last()).is_some_and(|point| point.xz().distance(feet.xz()) < ARRIVED) {
            self.trail.pop();
        }
    }

    /// Straight at `target`, or round what is in the way.
    fn chase(&mut self, me: &Me, crowd: &Crowd, target: Vec3, rng: &mut Rng) -> Goal {
        // Down on the track, under who stands on the platform, and stopped by a train: up its edge
        // beside the train, or by its stairs.
        let above = target.y - me.feet.y > PLATFORM_HEIGHT / 2.0;
        if me.blocked && above && self.trail.is_empty() && me.arena.is_underground(me.feet) {
            // Off what stops it, to have room to climb.
            let from = me.feet - (target - me.feet).with_y(0.0).normalize_or_zero() * ASIDE;
            self.trail = up_from_the_track(me.arena, crowd, from).unwrap_or_default();
            self.trail.reverse();
        }
        let next = self.route.towards(me, target);
        Goal::Walk {
            to: self.detour.towards(me, next, rng),
            speed: Kin::of(me.kind).speed,
        }
    }

    /// Away from the Listener's voice, a hunter too: it forgets whoever it was after meanwhile.
    fn flee(&mut self, me: &Me, crowd: &Crowd, rng: &mut Rng) -> Option<Intent> {
        if let Some(scream) = crowd.frightened(me) {
            *self = Self {
                hunter: self.hunter,
                swallowed: self.swallowed,
                fled: Some((scream, FRIGHT)),
                ..default()
            };
        }
        let (scream, left) = self.fled.as_mut()?;
        *left -= me.dt;
        let away = (me.feet - *scream).with_y(0.0).normalize_or(Vec3::X);
        if *left <= 0.0 {
            self.fled = None;
        }
        let to = self.detour.towards(me, me.feet + away * FLIGHT, rng);
        let speed = FLIGHT_SPEED;
        Some(Intent::new(Activity::Run, Goal::Walk { to, speed }))
    }

    /// Nobody around: it goes and sees what it heard, and stays around there.
    fn investigate(&mut self, me: &Me, crowd: &Crowd, rng: &mut Rng) -> Intent {
        if let Some(noise) = crowd.heard(me, 1.0) {
            self.heard = Some((noise, CURIOSITY));
        }
        if let Some((noise, left)) = &mut self.heard {
            *left -= me.dt;
            let noise = *noise;
            if *left > 0.0 && me.feet.xz().distance(noise.xz()) > INVESTIGATED {
                return Intent::new(Activity::Run, self.chase(me, crowd, noise, rng));
            }
            self.heard = None;
            self.wander = None;
        }
        if me.asleep {
            return Intent::new(Activity::Sleep, Goal::Stay);
        }
        if me.kind == NpcKind::Crawler {
            return Intent::default();
        }
        self.wander(me, rng)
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

/// The way up onto the platform for who is down on the track at `feet`: up its edge, or if a train is in
/// the way, by the nearest of its stairs, across the track to their foot, then to their top. `None` out
/// of a station.
fn up_from_the_track(arena: &Arena, crowd: &Crowd, feet: Vec3) -> Option<Vec<Vec3>> {
    let rails = arena.rails();
    let near = |&(_, at): &(RailPlace, Vec3)| at.distance(feet) < PLATFORM_REACH;
    let stops = arena.stops().iter();
    let (stop, at) = stops
        .map(|&stop| (stop, rail::point(rails, stop)))
        .find(near)?;
    let yaw = rails[stop.stretch].yaw_at(stop.along);
    let beside = at + heading(yaw) * (feet - at).dot(heading(yaw));
    let edge = [right_of(yaw), -right_of(yaw)]
        .map(|side| beside + side * (PLATFORM_EDGE + ASIDE) + Vec3::Y * PLATFORM_HEIGHT)
        .into_iter()
        .find(|&on| ops::abs(arena.ground(on + Vec3::Y * 0.1) - on.y) < 0.1);
    if let Some(edge) = edge.filter(|_| !crowd.is_under_a_car(beside)) {
        return Some(vec![edge]);
    }
    let (out, [foot, top]) = [heading(yaw), -heading(yaw)]
        .into_iter()
        .filter_map(|out| Some((out, stairs(arena, at, out, right_of(yaw))?.1)))
        .min_by(|(_, [a, _]), (_, [b, _])| a.distance(feet).total_cmp(&b.distance(feet)))?;
    Some(vec![at + out * (foot - at).dot(out), foot, top])
}

/// The stairs from the track onto the platform of the station whose middle is at `stop`, at its
/// end towards `out`: which side the platform is on, their foot and their top. Found by walking the
/// platform to its end: only over its stairs does the ground go down step by step.
fn stairs(arena: &Arena, stop: Vec3, out: Vec3, right: Vec3) -> Option<(Vec3, [Vec3; 2])> {
    const STEP: f32 = 0.1;
    /// Higher than a step of theirs, less than two.
    const DROP: RangeInclusive<f32> = -0.25..=0.25;
    let descent = |across: Vec3| {
        let from = stop + across + Vec3::Y * PLATFORM_HEIGHT;
        let mut height = arena.ground(from + Vec3::Y * 0.1);
        if (height - from.y).abs() > 0.1 {
            return None;
        }
        let mut top = from;
        for step in 1..(PLATFORM_REACH / STEP) as usize {
            let at = from + out * (step as f32 * STEP);
            let ground = arena.ground(at.with_y(height + 0.1));
            if !DROP.contains(&(ground - height)) {
                return None;
            }
            if ground > from.y - 0.05 {
                top = at.with_y(ground);
            }
            if ground < stop.y + 0.05 {
                return Some([at.with_y(ground) + out * 0.5, top - out]);
            }
            height = ground;
        }
        None
    };
    [right, -right].into_iter().find_map(|side| {
        let offsets = ((PLATFORM_DEPTH - PLATFORM_EDGE) / 0.2) as usize;
        let found: Vec<[Vec3; 2]> = (1..offsets)
            .filter_map(|i| descent(side * (PLATFORM_EDGE + i as f32 * 0.2)))
            .collect();
        // Down the middle of them.
        found.get(found.len() / 2).map(|&stairs| (side, stairs))
    })
}

/// Whether it is close enough to strike `prey`, not through the floor of a car.
fn reaches(kin: &Kin, me: &Me, crowd: &Crowd, prey: &Creature) -> bool {
    let offset = prey.feet - me.feet;
    (-1.0..kin.up).contains(&offset.y)
        && offset.xz().length() < kin.range
        && !(offset.y > 1.0 && crowd.is_indoors(prey.feet))
}

#[cfg(test)]
mod tests {
    use super::super::locomotion::shamble;
    use super::super::noise::Noise;
    use super::*;
    use sukid_shared::map::Map;
    use sukid_shared::pack::MapPack;
    use sukid_shared::player::PlayerState;
    use sukid_shared::protocol::Position;
    use sukid_shared::train::{self, CarDoors, CarKind, CarPlace};

    const AVENUE: Vec3 = Vec3::new(2.0, 0.0, 110.0);
    const KIN: Kin = Kin::of(NpcKind::Zombie);

    fn me(feet: Vec3) -> Me<'static> {
        Me::at(crate::town_square(), feet)
    }

    fn player(entity: u32, feet: Vec3) -> Creature {
        Creature {
            entity: Entity::from_raw_u32(entity).unwrap(),
            feet,
            velocity: Vec3::ZERO,
            what: What::Player,
            low: false,
            spared: false,
            flat: false,
            quiet: false,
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
        assert!(to.x > AVENUE.x && speed == KIN.speed, "{to}");

        // Within reach: one blow, landing once, a moment after it starts.
        let at = near.feet - Vec3::X * 0.8;
        let mut blows = 0;
        for _ in 0..(KIN.blow.time * 64.0) as usize + 2 {
            let intent = zombie.think(&me(at), &crowd, &mut rng);
            if let Some(blow) = intent.blow {
                assert_eq!(blow.target, near.entity);
                blows += 1;
            }
        }
        assert_eq!(blows, 1);
    }

    #[test]
    fn zombies_notice_who_comes_near_and_hunters_know_where_everyone_is() {
        let mut rng = Rng::new(1);
        let mut chases = |zombie: &mut Zombie, away: f32| {
            let crowd = Crowd::of([player(2, AVENUE + Vec3::NEG_Z * away)]);
            zombie.think(&me(AVENUE), &crowd, &mut rng);
            zombie.chasing
        };
        let mut zombie = Zombie::default();
        assert!(!chases(&mut zombie, NOTICED + 1.0));
        assert!(chases(&mut zombie, NOTICED - 1.0));
        // Once after someone, it doesn't let go so soon.
        assert!(chases(&mut zombie, LOST - 1.0));
        assert!(!chases(&mut zombie, LOST + 1.0));
        assert!(chases(&mut Zombie::minding(true, false), LOST + 50.0));
    }

    /// Where a hunter starting at `from` gets to strike `prey`, a player standing still, `car` standing
    /// there if any, and how long it takes, in seconds.
    fn chase(arena: &Arena, from: Vec3, prey: Vec3, car: Option<CarPlace>) -> (Vec3, f32) {
        let shut = CarDoors::default();
        let mut crowd = Crowd::of([player(2, prey)]);
        if let Some(car) = car {
            crowd = crowd.with_car(car, shut);
        }
        let mut zombie = Zombie::minding(true, false);
        let mut me = Me { arena, ..me(from) };
        let mut rng = Rng::new(1);
        let mut state = PlayerState {
            position: Position(from),
            ..default()
        };
        for tick in 0..64 * 120 {
            let goal = zombie.think(&me, &crowd, &mut rng).goal;
            if !matches!(goal, Goal::Walk { .. }) {
                return (me.feet, tick as f32 * me.dt);
            }
            let around = car.into_iter().flat_map(|car| train::obstacles(car, shut));
            (state, me.blocked) = shamble(state, goal, true, arena, around, me.dt);
            me.feet = state.position.0;
        }
        panic!("from {from} to {prey}: stuck at {}", me.feet);
    }

    /// At every station: up from the track, by its stairs if a train is in the way, and down from the
    /// surface where there are stairs to it.
    #[test]
    fn zombies_find_their_way_onto_the_platforms() {
        for name in ["kedrovy.sukmap", "outpost.ron", "tunnels.ron"] {
            let path = format!("{}/../shared/maps/{name}", env!("CARGO_MANIFEST_DIR"));
            let map = MapPack::load(path.as_ref()).unwrap().map;
            let arena = Arena::new(&map);
            assert!(!arena.stops().is_empty());
            for &stop in arena.stops() {
                let track = rail::point(arena.rails(), stop);
                let right = right_of(arena.rails()[stop.stretch].yaw_at(stop.along));
                let platform = track.y + PLATFORM_HEIGHT;
                let prey = [right, -right]
                    .map(|side| (track + side * 2.5).with_y(platform))
                    .into_iter()
                    .find(|&at| (arena.ground(at + Vec3::Y * 0.1) - platform).abs() < 0.1)
                    .unwrap();
                let mut starts = vec![track];
                // The modules' own map has no surface.
                if map.terrain.is_some() {
                    let exit = arena.exit_near(track, 80.0).expect("a way out");
                    let mut rng = Rng::new(3);
                    let outside = (0..200)
                        .filter_map(|_| ground_near(&arena, exit, 30.0, 45.0, &mut rng))
                        .filter(|&at| arena.is_open_sky(at));
                    starts.extend(outside.take(8));
                }
                for from in starts {
                    let (at, _) = chase(&arena, from, prey, None);
                    assert!((at.y - platform).abs() < 0.2, "{name}: {at}");
                }
                // Up its edge, it's there at once.
                let (_, seconds) = chase(&arena, track, prey, None);
                assert!(seconds < 4.0, "{name}: {seconds} s");
                let car = CarPlace {
                    position: track,
                    yaw: arena.rails()[stop.stretch].yaw_at(stop.along),
                    speed: 0.0,
                    ..default()
                };
                let across = (track - prey).with_y(0.0).normalize() * 2.2;
                let (at, _) = chase(&arena, track + across, prey, Some(car));
                assert!((at.y - platform).abs() < 0.2, "{name}: {at}");
            }
        }
    }

    #[test]
    fn zombies_climb_into_a_train_by_a_broken_window_only() {
        let arena = Arena::new(&Map::empty(Vec2::splat(200.0)));
        // Its floor is at the level of the ground, a platform.
        let car = CarPlace {
            position: Vec3::new(20.0, -CarKind::Metro.layout().floor(), -7.0),
            yaw: 0.6,
            speed: 0.0,
            ..default()
        };
        let prey = car.to_world(Vec3::new(-2.0, CarKind::Metro.layout().floor(), 0.0));
        // Whether one starting at `from`, in the car's frame, gets to strike the player in it.
        let gets_in = |broken: u32, from: Vec3| {
            let doors = CarDoors {
                broken,
                ..default()
            };
            let crowd = Crowd::of([player(2, prey)]).with_car(car, doors);
            let from = car.to_world(from.with_y(CarKind::Metro.layout().floor()));
            let mut me = Me {
                arena: &arena,
                ..me(from)
            };
            let mut state = PlayerState {
                position: Position(from),
                ..default()
            };
            let (mut zombie, mut rng) = (Zombie::minding(true, false), Rng::new(1));
            (0..64 * 20).any(|_| {
                let intent = zombie.think(&me, &crowd, &mut rng);
                let around = train::obstacles(car, doors);
                (state, me.blocked) = shamble(state, intent.goal, true, &arena, around, me.dt);
                me.feet = state.position.0;
                intent.blow.is_some()
            })
        };
        // Its panes are those of its left side, then those of its right side.
        let side = CarKind::Metro.layout().panes.len() / 2;
        for start in [-9.0, -2.0, 0.0, 6.0] {
            let platform = Vec3::new(start, 0.0, 4.0);
            assert!(!gets_in(0, platform), "from {start}");
            for pane in 0..side {
                let there = platform * Vec3::new(1.0, 1.0, -1.0);
                assert!(gets_in(1 << pane, there), "{pane} from {start}");
                assert!(gets_in(1 << (side + pane), platform), "{pane} from {start}");
            }
            // On the other side, it's no way in.
            assert!(!gets_in(1, platform), "from {start}");
        }
    }

    #[test]
    fn zombies_go_and_see_what_makes_a_noise() {
        let mut zombie = Zombie::default();
        let mut rng = Rng::new(1);
        let shot = AVENUE + Vec3::X * 20.0;
        let noise = Noise {
            at: shot,
            reach: 30.0,
        };
        let goes = |zombie: &mut Zombie, feet: Vec3, crowd: &Crowd, rng: &mut Rng| {
            matches!(
                zombie.think(&me(feet), crowd, rng).goal,
                Goal::Walk { to, speed } if to == shot && speed == KIN.speed
            )
        };
        let heard = Crowd::of([]).with_noise(noise);
        let far = AVENUE + Vec3::NEG_X * 20.0;
        assert!(!goes(&mut zombie, far, &heard, &mut rng));
        assert!(goes(&mut zombie, AVENUE, &heard, &mut rng));
        // It goes on once it's over, until it is there.
        let silence = Crowd::of([]);
        assert!(goes(&mut zombie, AVENUE, &silence, &mut rng));
        assert!(!goes(&mut zombie, shot, &silence, &mut rng));
        assert!(!goes(&mut zombie, AVENUE, &silence, &mut rng));
    }

    #[test]
    fn who_sits_slumped_is_woken_by_noise_or_who_doesnt_crouch_and_takes_time_to_get_up() {
        let mut rng = Rng::new(1);
        let beside = |crouching: bool, away: f32, speed: f32| {
            Crowd::of([Creature {
                velocity: Vec3::X * speed,
                low: crouching,
                ..player(2, AVENUE + Vec3::NEG_Z * away)
            }])
        };
        let mut does = |zombie: &mut Zombie, crowd: &Crowd| {
            let intent = zombie.think(&me(AVENUE), crowd, &mut rng);
            assert!(intent.activity == Activity::Run || intent.goal == Goal::Stay);
            intent.activity
        };
        let mut zombie = Zombie::left(true);
        let felt = Crowd::of([Creature {
            velocity: Vec3::X * 7.5,
            quiet: true,
            ..player(2, AVENUE + Vec3::NEG_Z * (ROUSED / 2.0 + 0.5))
        }]);
        for quiet in [
            felt,
            beside(true, 0.8, 0.0),
            beside(false, BRUSHED + 0.5, 4.5),
            beside(false, ROUSED + 0.5, 7.5),
        ] {
            assert_eq!(does(&mut zombie, &quiet), Activity::Slumped);
        }
        let train = Noise {
            at: AVENUE + Vec3::X * 25.0,
            reach: 30.0,
        };
        let sits = || Zombie::left(true);
        for woken in [
            beside(false, BRUSHED - 0.5, 0.0),
            beside(false, ROUSED - 0.5, 7.5),
            Crowd::of([]).with_noise(train),
        ] {
            let mut zombie = sits();
            does(&mut zombie, &woken);
            assert!(!zombie.slumped);
            // Then nothing more is needed: it gets up, and only then goes for somebody.
            let up = (0..64 * 5).find(|_| {
                let activity = does(&mut zombie, &beside(false, 9.0, 0.0));
                !matches!(activity, Activity::Slumped | Activity::Rising)
            });
            let seconds = up.expect("it gets up") as f32 / 64.0;
            assert!(
                (RISE - 0.1..RISE + LATE + 0.1).contains(&seconds),
                "{seconds}"
            );
            assert_eq!(does(&mut zombie, &beside(false, 9.0, 0.0)), Activity::Run);
        }
    }

    #[test]
    fn a_pack_strikes_in_turn() {
        let mut rng = Rng::new(1);
        let prey = player(2, AVENUE + Vec3::NEG_Z * 0.8);
        let mut strikes = |spared: bool| {
            let crowd = Crowd::of([Creature { spared, ..prey }]);
            let mut zombie = Zombie::default();
            zombie.think(&me(AVENUE), &crowd, &mut rng).activity == Activity::Strike
        };
        assert!(strikes(false) && !strikes(true));
    }

    #[test]
    fn a_blow_lands_as_it_touches_then_every_eight_tenths_of_a_second() {
        let mut rng = Rng::new(1);
        let crowd = Crowd::of([player(2, AVENUE + Vec3::NEG_Z * 0.8)]);
        let mut zombie = Zombie::default();
        let lands = |_: &usize| zombie.think(&me(AVENUE), &crowd, &mut rng).blow.is_some();
        let blows: Vec<usize> = (0..64 * 4).filter(lands).collect();
        assert!(blows[0] <= 1, "{blows:?}");
        let apart = (blows.windows(2)).map(|pair| (pair[1] - pair[0]) as f32 / 64.0);
        assert!(blows.len() == 5 && apart.into_iter().all(|gap| (gap - 0.8).abs() < 0.05));
    }

    #[test]
    fn even_a_hunter_flees_a_scream_then_comes_back() {
        let mut rng = Rng::new(1);
        let mut zombie = Zombie::minding(true, false);
        let prey = AVENUE + Vec3::NEG_Z * 5.0;
        let mut away = |zombie: &mut Zombie, crowd: &Crowd| {
            let Goal::Walk { to, .. } = zombie.think(&me(AVENUE), crowd, &mut rng).goal else {
                panic!("it doesn't walk");
            };
            to.distance(prey) > AVENUE.distance(prey)
        };
        let calm = Crowd::of([player(2, prey)]);
        assert!(!away(&mut zombie, &calm));
        assert!(!away(
            &mut zombie,
            &Crowd::of([player(2, prey)]).with_scream(prey + Vec3::NEG_Z * 20.0)
        ));
        assert!(away(
            &mut zombie,
            &Crowd::of([player(2, prey)]).with_scream(prey)
        ));
        let flight = (0..64 * 20)
            .take_while(|_| away(&mut zombie, &calm))
            .count();
        assert!((flight as f32 / 64.0 - FRIGHT).abs() < 0.1, "{flight}");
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
