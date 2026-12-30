//! What tells the kinds of zombies apart, whose mind is the same (see [`super::zombie`]): how they go and strike, the
//! rush of the Porter, the thirst of the Leech and the grip of the Crawler.

use super::hunting::Style;
use super::senses::{Creature, Crowd, STANDING, What};
use super::zombie::Zombie;
use super::{Blow, Goal, Intent, Me, NpcSystems};
use crate::players::PlayerActionSystems;
use bevy::math::ops;
use bevy::prelude::*;
use sukid_shared::battery::{COST, Charger, LOW, Power};
use sukid_shared::life::Life;
use sukid_shared::npc::{Activity, NpcKind};
use sukid_shared::player;
use sukid_shared::protocol::Position;
use sukid_shared::train::CarPlace;

/// How a kind goes after somebody.
pub(super) struct Kin {
    /// In meters per second.
    pub speed: f32,
    /// How close it gets before it strikes, from its feet to the target's, and how far up it reaches, in meters.
    pub range: f32,
    pub up: f32,
    pub blow: Style,
}

impl Kin {
    pub const fn of(kind: NpcKind) -> Self {
        match kind {
            // Slower than who walks, and as heavy as it looks.
            NpcKind::Porter => Self {
                speed: 3.4,
                range: 1.4,
                up: 1.0,
                blow: Style {
                    time: 1.1,
                    lands: 0.45,
                    cooldown: 1.2,
                    reach: 2.0,
                    damage: 25.0,
                    impulse: 320.0,
                    throw: 3.0,
                },
            },
            // Out of the gap at the ankles of who stands on the platform's edge, which it pulls down to it.
            NpcKind::Crawler => Self {
                speed: 3.0,
                range: 1.3,
                up: 1.4,
                blow: Style {
                    time: 0.8,
                    lands: 0.25,
                    cooldown: 0.9,
                    reach: 2.1,
                    damage: 8.0,
                    impulse: 60.0,
                    throw: -4.5,
                },
            },
            // Faster than a player walks, not than one runs. It hurts as soon as it touches, then every 0.8 s.
            _ => Self {
                speed: 5.5,
                range: 1.1,
                up: 1.0,
                blow: Style {
                    time: 0.6,
                    lands: 0.0,
                    cooldown: 0.2,
                    reach: 1.6,
                    damage: 15.0,
                    impulse: 150.0,
                    throw: 0.0,
                },
            },
        }
    }
}

/// How near and how far who a Porter rushes at is, in meters: closer, it strikes.
const RUN_UP: (f32, f32) = (3.0, 11.0);
/// How long it braces itself, seen and heard, runs, stands dazed against what stopped it, and rests before another, in
/// seconds.
const BRACE: f32 = 0.9;
const RUNS: f32 = 1.2;
const DAZED: f32 = 2.6;
const RESTS: f32 = 4.0;
/// How fast it rushes, in meters per second, and how close it must pass to throw somebody, in meters.
pub(super) const RUSH: f32 = 10.5;
const MEETS: f32 = 1.3;
/// What that does: more a fall than a blow, but for who has a wall behind them.
const RAM: Blow = Blow {
    target: Entity::PLACEHOLDER,
    reach: 1.8,
    damage: 10.0,
    impulse: 420.0,
    throw: 7.5,
};

/// A Porter's rush: it braces itself, facing who it is after, then runs straight on, whatever they do, and throws who
/// it meets. A wall leaves it dazed: that is when it is hurt.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Rush {
    stage: Stage,
    /// How long that still lasts, in seconds.
    left: f32,
    ahead: Vec3,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Stage {
    /// It walks, and may rush once rested.
    #[default]
    Walks,
    Braces,
    Runs,
    Dazed,
}

impl Rush {
    fn goes_to(&mut self, stage: Stage, left: f32) {
        (self.stage, self.left) = (stage, left);
    }

    /// Goes on with its rush, or starts one at `prey`.
    pub fn go_on(&mut self, me: &Me, crowd: &Crowd, prey: Option<&Creature>) -> Option<Intent> {
        self.left -= me.dt;
        let is_over = self.left <= 0.0;
        let towards = |prey: &Creature| (prey.feet - me.feet).with_y(0.0).normalize_or(me.facing);
        match self.stage {
            Stage::Walks => {
                let prey = prey.filter(|prey| is_over && has_a_run_up(me, prey))?;
                self.ahead = towards(prey);
                self.goes_to(Stage::Braces, BRACE);
            }
            Stage::Braces if is_over => self.goes_to(Stage::Runs, RUNS),
            // Until it goes, it follows them with its eyes.
            Stage::Braces => self.ahead = prey.map_or(self.ahead, towards),
            Stage::Runs => {
                let met = crowd.closest(me.entity, me.feet, |creature| {
                    let offset = creature.feet - me.feet;
                    creature.what == What::Player
                        && offset.length() < MEETS
                        && offset.dot(self.ahead) > 0.0
                });
                if let Some(met) = met {
                    self.goes_to(Stage::Walks, RESTS);
                    let mut intent = Intent::new(Activity::Rush, Goal::Face(met.feet));
                    intent.blow = Some(Blow {
                        target: met.entity,
                        ..RAM
                    });
                    return Some(intent);
                }
                if me.blocked {
                    self.goes_to(Stage::Dazed, DAZED);
                } else if is_over {
                    self.goes_to(Stage::Walks, RESTS);
                }
            }
            Stage::Dazed if is_over => self.goes_to(Stage::Walks, RESTS),
            Stage::Dazed => {}
        }
        let ahead = me.feet + self.ahead * 4.0;
        Some(match self.stage {
            Stage::Walks => return None,
            Stage::Braces => Intent::new(Activity::Brace, Goal::Face(ahead)),
            Stage::Runs => Intent::new(
                Activity::Rush,
                Goal::Walk {
                    to: ahead,
                    speed: RUSH,
                },
            ),
            Stage::Dazed => Intent::new(Activity::Dazzled, Goal::Stay),
        })
    }
}

/// Whether nothing but floor is between a Porter and `prey`, far enough for it to rush at them.
fn has_a_run_up(me: &Me, prey: &Creature) -> bool {
    let offset = prey.feet - me.feet;
    let chest = me.feet + Vec3::Y * player::HEIGHT / 2.0;
    let is_clear = |towards: Dir3| {
        (me.arena)
            .raycast(chest, *towards, offset.length())
            .is_none()
    };
    ops::abs(offset.y) < 0.5
        && (RUN_UP.0..RUN_UP.1).contains(&offset.length())
        && Dir3::new(offset).is_ok_and(is_clear)
}

/// How near a Leech must be to clamp what it drinks from, and how far that must go to tear itself off, in meters.
const CLAMPS: f32 = 1.4;
const TEARS_OFF: f32 = 2.6;
/// How long it takes to drink a whole robot, and a whole battery of a charger, in seconds.
const EMPTIES: f32 = 12.0;
const EMPTIES_A_BATTERY: f32 = 60.0;
/// Killed, what it drank goes back to whoever is that near, in meters.
const SPILLS: f32 = 12.0;

/// Whether a Leech at `feet` drinks from `prey`, which it did already or not.
pub(super) fn clamps(feet: Vec3, prey: &Creature, already: bool) -> bool {
    let offset = prey.feet - feet;
    let reach = if already { TEARS_OFF } else { CLAMPS };
    ops::abs(offset.y) < 1.2 && offset.xz().length() < reach
}

/// Leeches take what they drink, down to [`LOW`]: thieves, they put nobody down and stop no train. Killed, one gives
/// it back, to the nearest robots first, then to the chargers.
fn drink(
    time: Res<Time<Fixed>>,
    mut leeches: Query<(&Position, &Life, &mut Zombie)>,
    mut robots: Query<(Entity, &Position, &Life, &mut Power)>,
    mut chargers: Query<(Entity, &Position, &mut Charger)>,
) {
    let dt = time.delta_secs();
    for (at, life, mut leech) in &mut leeches {
        if !life.is_alive() {
            if leech.swallowed <= 0.0 {
                continue;
            }
            let mut left = core::mem::take(&mut leech.swallowed);
            let away = |other: &Position| other.distance(at.0);
            let mut robots: Vec<_> = (robots.iter_mut())
                .filter(|(_, other, life, _)| life.is_alive() && away(other) < SPILLS)
                .collect();
            robots.sort_by(|a, b| away(a.1).total_cmp(&away(b.1)));
            for (.., power) in &mut robots {
                let given = (left / COST).min(1.0 - power.0).max(0.0);
                power.0 += given;
                left -= given * COST;
            }
            for (_, other, mut charger) in &mut chargers {
                if left > 0.0 && away(other) < SPILLS {
                    left -= charger.fill(left);
                }
            }
            continue;
        }
        let Some(from) = leech.drinks else {
            continue;
        };
        if let Ok((.., mut power)) = robots.get_mut(from) {
            let taken = (dt / EMPTIES).min(power.0 - LOW).max(0.0);
            power.0 -= taken;
            leech.swallowed += taken * COST;
        } else if let Ok((.., mut charger)) = chargers.get_mut(from) {
            let taken = (dt / EMPTIES_A_BATTERY).min(charger.left() - LOW).max(0.0);
            leech.swallowed += charger.draw(taken);
        }
    }
}

/// How near a car that runs a Crawler must be to catch it, in meters, how fast it goes along it, in meters per second,
/// and how far in from its end it sits on an open one.
const CATCHES: f32 = 0.6;
const HAULS: f32 = 1.3;
const ABOARD: f32 = 0.6;
/// How high under the car it holds on, over the track, in meters.
const UNDER: f32 = 0.25;

/// What a Crawler holds on to: a car that ran over it, and where it is, in its frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Hold {
    car: Entity,
    at: Vec3,
}

impl Hold {
    /// Keeps hold of the car it has, or catches one that runs over it: it hauls itself along under it to its nearest
    /// end, then onto its deck, if it has no walls, towards the `prey` who rides it. It lets go once the car stands.
    pub fn go_on(hold: Option<Self>, me: &Me, crowd: &Crowd, prey: Option<Vec3>) -> Option<Self> {
        let runs = |place: &CarPlace| place.speed.abs() >= STANDING;
        let Some(Self { car, at }) = hold else {
            return crowd.cars().find_map(|(car, place)| {
                let at = place.to_local(me.feet);
                let over = at.abs().xz();
                let half = Vec2::new(place.kind.length(), place.kind.width()) / 2.0 + CATCHES;
                let is_over = over.cmplt(half).all() && at.y < place.kind.layout().floor();
                (runs(place) && is_over).then_some(Self { car, at })
            });
        };
        let (_, place) = crowd
            .cars()
            .find(|(other, place)| *other == car && runs(place))?;
        let (floor, half) = (place.kind.layout().floor(), place.kind.length() / 2.0);
        let end = at.x.signum();
        let is_out = ops::abs(at.x) >= half;
        let goes = if at.y >= floor {
            let ends = Vec3::new(half - ABOARD, 0.0, place.kind.width() / 2.0 - ABOARD);
            let prey = (prey.filter(|&prey| place.holds(prey + Vec3::Y * player::HEIGHT / 2.0)))
                .map_or(at, |prey| place.to_local(prey));
            prey.clamp(-ends, ends).with_y(floor)
        } else if !is_out {
            Vec3::new(end * (half + 0.05), UNDER, 0.0)
        } else if place.kind.is_closed() {
            at
        } else {
            at.with_y(floor)
        };
        Some(Self {
            car,
            at: at.move_towards(goes, HAULS * me.dt),
        })
    }

    pub fn goal(self) -> Goal {
        Goal::Cling {
            car: self.car,
            at: self.at,
        }
    }
}

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        FixedUpdate,
        drink.after(NpcSystems).before(PlayerActionSystems),
    );
}

#[cfg(test)]
mod tests {
    use super::super::Behavior;
    use super::super::locomotion::shamble;
    use super::*;
    use sukid_shared::arena::Arena;
    use sukid_shared::city::rng::Rng;
    use sukid_shared::life::{Death, DeathCause};
    use sukid_shared::map::Map;
    use sukid_shared::player::PlayerState;
    use sukid_shared::train::{CarDoors, CarKind};

    const DT: f32 = 1.0 / 64.0;

    fn player(feet: Vec3) -> Creature {
        Creature {
            entity: Entity::from_raw_u32(7).unwrap(),
            feet,
            velocity: Vec3::ZERO,
            what: What::Player,
            low: false,
            spared: false,
            flat: false,
            quiet: false,
        }
    }

    /// What a zombie of a `kind`, at `from`, wants on each tick of `seconds`, and where it is, while `prey` is there.
    fn lives(kind: NpcKind, from: Vec3, seconds: f32, crowd: &Crowd) -> Vec<(Intent, Vec3)> {
        let arena = Arena::new(&Map::empty(Vec2::splat(60.0)));
        let mut zombie = Zombie::minding(true, false);
        let mut state = PlayerState {
            position: Position(from),
            ..default()
        };
        let (mut rng, mut blocked) = (Rng::new(1), false);
        (0..(seconds / DT) as usize)
            .map(|_| {
                let me = Me {
                    kind,
                    blocked,
                    ..Me::at(&arena, state.position.0)
                };
                let intent = zombie.think(&me, crowd, &mut rng);
                let climbs = intent.activity != Activity::Rush;
                (state, blocked) =
                    shamble(state, intent.goal, climbs, &arena, core::iter::empty(), DT);
                (intent, state.position.0)
            })
            .collect()
    }

    #[test]
    fn a_porter_braces_itself_then_rushes_straight_on_and_throws_who_it_meets() {
        let crowd = Crowd::of([player(Vec3::X * 8.0)]);
        let life = lives(NpcKind::Porter, Vec3::ZERO, 3.0, &crowd);
        let does = |activity| life.iter().filter(move |(it, _)| it.activity == activity);
        let braced = does(Activity::Brace).count() as f32 * DT;
        assert!((braced - BRACE).abs() < 0.1, "braced for {braced} s");
        let ran = does(Activity::Rush).count() as f32 * DT;
        assert!((0.4..1.0).contains(&ran), "7 m in {ran} s");
        let (hit, at) = life.iter().find(|(it, _)| it.blow.is_some()).unwrap();
        assert_eq!(hit.blow.unwrap().throw, RAM.throw);
        assert!((at.x - 8.0).abs() < MEETS + 0.2 && at.z.abs() < 0.1, "{at}");
    }

    #[test]
    fn a_porter_that_misses_runs_into_the_wall_and_stands_dazed() {
        let arena = Arena::new(&Map::empty(Vec2::splat(60.0)));
        let edge = arena.clamp(Vec3::X * 1e4);
        let from = edge - Vec3::X * 6.0;
        let mut rush = Rush::default();
        let me = |feet: Vec3, blocked| Me {
            kind: NpcKind::Porter,
            blocked,
            ..Me::at(&arena, feet)
        };
        let prey = player(from + Vec3::X * 5.0);
        let nobody = Crowd::default();
        let mut state = PlayerState {
            position: Position(from),
            ..default()
        };
        let (mut blocked, mut dazed) = (false, 0);
        for _ in 0..(6.0 / DT) as usize {
            // Gone from there once it runs.
            let intent = rush.go_on(&me(state.position.0, blocked), &nobody, Some(&prey));
            let Some(intent) = intent else { continue };
            assert!(intent.blow.is_none());
            dazed += usize::from(intent.activity == Activity::Dazzled);
            (state, blocked) = shamble(state, intent.goal, false, &arena, core::iter::empty(), DT);
        }
        let dazed = dazed as f32 * DT;
        assert!((dazed - DAZED).abs() < 0.1, "dazed for {dazed} s");
    }

    #[test]
    fn a_leech_drinks_and_strikes_nobody_and_leaves_who_is_flat_for_the_charger() {
        let crowd = Crowd::of([player(Vec3::X * 5.0)]);
        let life = lives(NpcKind::Leech, Vec3::ZERO, 3.0, &crowd);
        assert!(life.iter().all(|(it, _)| it.blow.is_none()));
        let (last, at) = life.last().unwrap();
        assert_eq!(last.activity, Activity::Drain);
        assert!((at.x - 5.0).abs() < CLAMPS, "{at}");

        let mut flat = player(Vec3::X * 5.0);
        flat.flat = true;
        let charger = player(Vec3::NEG_X * 5.0);
        let crowd = Crowd::of([flat]).with_charger(charger);
        let life = lives(NpcKind::Leech, Vec3::ZERO, 3.0, &crowd);
        let (last, at) = life.last().unwrap();
        assert_eq!(last.activity, Activity::Drain);
        assert!((at.x + 5.0).abs() < CLAMPS, "{at}");
    }

    #[test]
    fn a_crawler_reaches_the_ankles_of_who_stands_at_the_edge_but_not_through_a_floor() {
        let on_the_edge = player(Vec3::new(0.0, 1.3, 1.0));
        let blows = |crowd: &Crowd| -> Vec<f32> {
            let life = lives(NpcKind::Crawler, Vec3::ZERO, 1.0, crowd);
            (life.iter().filter_map(|(it, _)| it.blow))
                .map(|blow| blow.throw)
                .collect()
        };
        let pulls = blows(&Crowd::of([on_the_edge]));
        assert!(pulls.len() == 1 && pulls[0] < 0.0, "{pulls:?}");
        let on_the_track = Crowd::of([player(Vec3::Z)]);
        assert_eq!(blows(&on_the_track), [0.0], "it drags them nowhere");
        let metro = CarPlace {
            position: Vec3::Y * 0.2,
            yaw: 0.0,
            speed: 0.0,
            kind: CarKind::Metro,
        };
        let aboard = Crowd::of([on_the_edge]).with_car(metro, CarDoors::default());
        assert!(blows(&aboard).is_empty());
    }

    #[test]
    fn a_crawler_run_over_climbs_onto_an_open_car_and_hangs_behind_a_closed_one() {
        let arena = Arena::new(&Map::empty(Vec2::splat(60.0)));
        let runs = |kind: CarKind, speed: f32, rider: Option<Vec3>| {
            let mut hold = None;
            let mut place = CarPlace {
                position: Vec3::Y * 0.2,
                yaw: 0.0,
                speed,
                kind,
            };
            for tick in 0..(8.0 / DT) as usize {
                place.position.x = tick as f32 * DT * speed;
                let crowd = Crowd::default().with_car(place, CarDoors::default());
                let me = Me {
                    kind: NpcKind::Crawler,
                    ..Me::at(&arena, Vec3::X * 2.0)
                };
                hold = Hold::go_on(hold, &me, &crowd, rider.map(|local| place.to_world(local)));
            }
            hold.map(|hold| hold.at)
        };
        assert_eq!(runs(CarKind::Handcar, 0.0, None), None, "it stands");
        let deck = runs(CarKind::Handcar, 3.0, None).unwrap();
        assert_eq!(deck.y, CarKind::Handcar.layout().floor());
        assert!(deck.x.abs() < CarKind::Handcar.length() / 2.0, "{deck}");
        let rider = deck * Vec3::new(-1.0, 1.0, 1.0);
        let after = runs(CarKind::Handcar, 3.0, Some(rider)).unwrap();
        assert!(after.distance(rider) < 0.1, "{after} after {rider}");
        let behind = runs(CarKind::Metro, 3.0, None).unwrap();
        assert!(behind.x.abs() > CarKind::Metro.length() / 2.0 && behind.y < 0.5);
    }

    #[test]
    fn what_a_leech_drank_goes_back_to_who_is_near_once_it_dies() {
        let mut app = App::new();
        app.insert_resource(Time::<Fixed>::from_hz(64.0));
        app.add_systems(Update, |world: &mut World| {
            let mut time = world.resource_mut::<Time<Fixed>>();
            let step = time.timestep();
            time.advance_by(step);
        });
        app.add_systems(Update, drink);
        let robot = (app.world_mut())
            .spawn((Position(Vec3::ZERO), Life::Alive, Power(0.5)))
            .id();
        let charger = (app.world_mut())
            .spawn((Position(Vec3::X * 2.0), Charger::full()))
            .id();
        let mut drinks = |from, seconds: f32| {
            let mut mind = Zombie::default();
            mind.drinks = Some(from);
            let leech = (app.world_mut())
                .spawn((Position(Vec3::X), Life::Alive, mind))
                .id();
            for _ in 0..(seconds / DT) as usize {
                app.update();
            }
            let left = |app: &App| {
                let world = app.world();
                let charger = world.get::<Charger>(charger).unwrap().left();
                (world.get::<Power>(robot).unwrap().0, charger)
            };
            let drained = left(&app);
            *app.world_mut().get_mut::<Life>(leech).unwrap() = Life::Dead(Death {
                cause: DeathCause::Fall,
                tick: default(),
                corpse: 0,
            });
            app.update();
            let given_back = left(&app);
            app.world_mut().despawn(leech);
            (drained, given_back)
        };
        // It stops at a fifth, however long it stays.
        let ((power, _), (back, _)) = drinks(robot, 2.0 * EMPTIES);
        assert!((power - LOW).abs() < 1e-3 && (back - 0.5).abs() < 1e-3);
        let ((_, left), (power, back)) = drinks(charger, 1.2 * EMPTIES_A_BATTERY);
        assert!((left - LOW).abs() < 1e-3, "{left}");
        // The robots first, then the battery it came from.
        assert_eq!(power, 1.0);
        assert!((back - (1.0 - 0.5 * COST)).abs() < 1e-3, "{back}");
    }
}
