//! How creatures move: walking on paws, flying, or walking like a player.
//!
//! Every kind follows the same rules as players' bodies: the city and heavy props stop them, and
//! walkers stay on the ground. Zombies walk with the players' own rules ([`player::step`]), at
//! their own pace, and climb as players do what stops them, if it's low; the others with simpler
//! ones, fit for small bodies.

use super::senses::STANDING;
use super::{Goal, Intent, NpcStep};
use avian3d::prelude::Collider;
use bevy::math::ops;
use bevy::prelude::*;
use core::f32::consts::TAU;
use sukid_shared::aim::Aim;
use sukid_shared::arena::Arena;
use sukid_shared::city::{self, rng::Rng, tunnel::PLATFORM_HEIGHT};
use sukid_shared::climb;
use sukid_shared::doors::{self, Door, DoorSwing};
use sukid_shared::life::Life;
use sukid_shared::npc::{Activity, Npc, NpcKind};
use sukid_shared::obstacles;
use sukid_shared::player::{self, PlayerState};
use sukid_shared::props::{Grabbed, PropKind};
use sukid_shared::protocol::{
    Actions, Heading, Orientation, PlayerInput, Position, Stance, Traversal,
};
use sukid_shared::train::{self, CarDoors, CarPlace};

/// How fast small creatures turn to face where they go, in radians per second.
const TURN_SPEED: f32 = 9.0;
/// How fast birds fly, in meters per second.
const FLIGHT_SPEED: f32 = 7.0;
/// How high above the straight line a flight arcs, per meter flown, and at least, in meters:
/// birds climb over what is between them and where they land.
const FLIGHT_ARC: f32 = 0.25;
const MIN_FLIGHT_ARC: f32 = 1.5;
const MAX_FLIGHT_ARC: f32 = 5.0;
/// A creature that covered less than this share of the distance it wanted to cover was blocked.
const BLOCKED_SHARE: f32 = 0.3;
/// A zombie that covered less than this share of it looks for a ledge ahead: coming aslant, it would slide
/// along a platform rather than climb.
const SLOWED_SHARE: f32 = 0.9;
/// The highest ledge a zombie climbs onto, in meters: a platform's from its track, a crate, a car's
/// window from the platform, not two crates.
const CLIMBED: f32 = 1.4;
const _: () = assert!(CLIMBED > PLATFORM_HEIGHT);
/// It climbs nothing to get to what is this much lower, in meters: the wall round a station's stairs
/// would leave it over them.
const LOWER: f32 = 1.5;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(FixedUpdate, move_creatures.in_set(NpcStep::Move));
}

/// How a creature moves, and the state of its moves.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(crate) enum Locomotion {
    /// Walks on the ground, a small body that heavy props stop.
    Paws,
    /// Walks on the ground, or stands on a perch, or flies.
    Wings(Option<Flight>),
    /// Walks like a player, on the players' rules.
    Legs(PlayerState),
}

impl Locomotion {
    pub fn legs(feet: Vec3) -> Self {
        Self::Legs(PlayerState {
            position: Position(feet),
            ..default()
        })
    }
}

/// A flight from one point to another, along an arc.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Flight {
    from: Vec3,
    to: Vec3,
    /// How far along it the bird is, from 0 to 1.
    progress: f32,
}

impl Flight {
    fn new(from: Vec3, to: Vec3) -> Self {
        Self {
            from,
            to,
            progress: 0.0,
        }
    }

    fn arc(&self) -> f32 {
        (self.from.distance(self.to) * FLIGHT_ARC).clamp(MIN_FLIGHT_ARC, MAX_FLIGHT_ARC)
    }

    /// About how long the path is, in meters.
    fn length(&self) -> f32 {
        self.from.distance(self.to) + 2.0 * self.arc()
    }

    fn position(&self) -> Vec3 {
        let t = self.progress;
        self.from.lerp(self.to, t) + Vec3::Y * 4.0 * self.arc() * t * (1.0 - t)
    }
}

/// How the last move went, for the creature to think about.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Footing {
    pub blocked: bool,
    pub climbing: bool,
}

fn move_creatures(
    time: Res<Time<Fixed>>,
    arena: Res<Arena>,
    mut creatures: Query<
        (
            &Npc,
            &Intent,
            &Life,
            &mut Locomotion,
            &mut Position,
            &mut Heading,
            &mut Footing,
        ),
        Without<PropKind>,
    >,
    props: Query<
        (
            &PropKind,
            &Position,
            &Orientation,
            &Collider,
            Option<&Grabbed>,
        ),
        Without<Npc>,
    >,
    doors: Query<(&Door, &DoorSwing)>,
    cars: Query<(Entity, &CarPlace, &CarDoors)>,
) {
    let dt = time.delta_secs();
    for (npc, intent, life, mut locomotion, mut position, mut heading, mut footing) in
        &mut creatures
    {
        if !life.is_alive() {
            continue;
        }
        let feet = position.0;
        if let Goal::Cling { car, at } = intent.goal {
            if let Ok((_, place, _)) = cars.get(car) {
                let in_it = place.rotation() * Vec3::NEG_X * at.x;
                position.set_if_neq(Position(place.to_world(at)));
                heading.set_if_neq(turn(*heading, in_it.xz(), dt));
            }
            continue;
        }
        // One without legs goes under a train as if there was none.
        let is_low = npc.kind == NpcKind::Crawler;
        // Gathered once, as for players (see `player::move_players`).
        let obstacles: Vec<obstacles::Obstacle> = player::blocking_props(props.iter(), feet, None)
            .chain(doors::blocking_doors(doors.iter(), arena.doors(), feet))
            .chain(
                train::blocking_cars((cars.iter()).map(|(_, place, doors)| (place, doors)), feet)
                    .filter(|_| !is_low),
            )
            .collect();
        let obstacles = obstacles.iter().copied();
        let mut climbing = false;
        let (next, facing, blocked) = match (&mut *locomotion, intent.goal) {
            (Locomotion::Wings(flight), Goal::Fly(to)) => {
                let (next, facing) = fly(flight, feet, *heading, to, dt);
                (next, facing, false)
            }
            (Locomotion::Wings(flight), goal) => {
                *flight = None;
                walk(&arena, npc.kind, feet, *heading, goal, obstacles, dt)
            }
            (Locomotion::Paws, goal) => walk(&arena, npc.kind, feet, *heading, goal, obstacles, dt),
            (Locomotion::Legs(state), goal) => {
                // The server may have moved it, as it moves players.
                state.position = *position;
                state.heading = *heading;
                // Not onto a train that runs: it would be gone from under it.
                let climbs = (npc.kind.is_zombie() && !is_low)
                    && intent.activity != Activity::Rush
                    && !(cars.iter())
                        .any(|(_, car, _)| car.is_near(feet) && car.speed.abs() >= STANDING);
                let blocked;
                (*state, blocked) = shamble(*state, goal, climbs, &arena, obstacles, dt);
                climbing = matches!(state.traversal, Traversal::Climb(_));
                (state.position.0, state.heading, blocked)
            }
        };
        // Only write actual changes: unchanged components are not re-sent over the network.
        position.set_if_neq(Position(next));
        heading.set_if_neq(facing);
        footing.set_if_neq(Footing { blocked, climbing });
    }
}

/// A step of a creature on legs towards the goal, and whether it was blocked. What stops or slows one
/// that `climbs`, it climbs onto at once, if it's low enough: before it looks for a way round.
pub(super) fn shamble<'a>(
    mut state: PlayerState,
    goal: Goal,
    climbs: bool,
    arena: &Arena,
    obstacles: impl Iterator<Item = obstacles::Obstacle<'a>> + Clone,
    dt: f32,
) -> (PlayerState, bool) {
    let feet = state.position.0;
    let input = stride(feet, state.heading, goal, dt);
    // Faster than legs run: the rest is what it carries on with.
    if let Goal::Walk { speed, .. } = goal
        && speed > player::RUN_SPEED
    {
        state.momentum.velocity = input.direction() * (speed - player::RUN_SPEED);
    }
    let next = player::step(input, state, arena, obstacles.clone(), dt);
    let Goal::Walk { to, speed } = goal else {
        return (next, false);
    };
    let wanted = (speed * dt).min(feet.xz().distance(to.xz()));
    let moved = feet.xz().distance(next.position.xz());
    // A climb starts and ends slowly: nothing is in its way.
    if state.traversal != Traversal::Free || moved >= wanted * SLOWED_SHARE {
        return (next, false);
    }
    let climbs =
        climbs && feet.y - to.y < LOWER && climb::can_grab(false, state.vertical_velocity.0);
    let ledge = climbs
        .then(|| climb::find(arena, feet, input.direction(), obstacles.clone()))
        .flatten()
        .filter(|climb| climb.to.y - climb.from.y <= CLIMBED);
    let Some(climb) = ledge else {
        return (next, moved < wanted * BLOCKED_SHARE);
    };
    let state = PlayerState {
        traversal: Traversal::Climb(climb),
        ..state
    };
    (player::step(input, state, arena, obstacles, dt), false)
}

/// The input of a player who would do what the creature wants, facing where it goes (`heading` until
/// now): a player's body faces its aim.
fn stride(feet: Vec3, heading: Heading, goal: Goal, dt: f32) -> PlayerInput {
    let facing = |heading: Heading| Aim::from_direction(heading.to_quat() * Vec3::NEG_Z);
    match goal {
        Goal::Walk { to, speed } => {
            let direction = (to - feet).xz().normalize_or_zero();
            // A shorter stick walks slower.
            let (full, actions) = if speed > player::WALK_SPEED {
                (player::RUN_SPEED, Actions::RUN)
            } else {
                (player::WALK_SPEED, Actions::NONE)
            };
            PlayerInput::new(direction * (speed / full).min(1.0), actions)
                .with_aim(facing(turn(heading, direction, dt)))
        }
        Goal::Face(point) => {
            // Aiming faces the aim at once.
            let eye = player::eye_position(feet, Stance::Standing);
            PlayerInput::new(Vec2::ZERO, Actions::AIM).with_aim(Aim::from_direction(point - eye))
        }
        Goal::Stay | Goal::Fly(_) | Goal::Cling { .. } => {
            PlayerInput::default().with_aim(facing(heading))
        }
    }
}

/// A step on paws (or a bird's feet) towards the goal. Returns where the feet end up, which way
/// it faces, and whether it was blocked.
fn walk<'a>(
    arena: &Arena,
    kind: NpcKind,
    feet: Vec3,
    heading: Heading,
    goal: Goal,
    obstacles: impl Iterator<Item = obstacles::Obstacle<'a>> + Clone,
    dt: f32,
) -> (Vec3, Heading, bool) {
    let (to, speed) = match goal {
        Goal::Walk { to, speed } => (to, speed),
        Goal::Face(point) => {
            let towards = (point - feet).xz();
            return (feet, turn(heading, towards, dt), false);
        }
        Goal::Stay | Goal::Fly(_) | Goal::Cling { .. } => return (feet, heading, false),
    };
    let towards = (to - feet).xz();
    let distance = towards.length();
    let step = (speed * dt).min(distance);
    if step <= 0.0 {
        return (feet, heading, false);
    }
    let direction = towards / distance;
    let target = feet + Vec3::new(direction.x, 0.0, direction.y) * step;
    let body = kind.definition().body;
    let moved = obstacles::push_body_out(obstacles, arena.clamp(target), |feet| {
        (kind.collider(), body.center(feet))
    });
    let moved = arena.clamp(moved);
    // Down steps and ramps, onto the ground.
    let moved = moved.with_y(arena.ground(moved));
    let covered = moved.xz().distance(feet.xz());
    (
        moved,
        turn(heading, direction, dt),
        covered < step * BLOCKED_SHARE,
    )
}

/// A tick of a flight to `to`: a new flight if it was going elsewhere. Returns where the bird ends
/// up, and which way it faces.
fn fly(
    flight: &mut Option<Flight>,
    feet: Vec3,
    heading: Heading,
    to: Vec3,
    dt: f32,
) -> (Vec3, Heading) {
    if feet.distance_squared(to) < 1e-8 {
        *flight = None;
        return (to, heading);
    }
    let current = match flight {
        Some(current) if current.to == to => current,
        _ => flight.insert(Flight::new(feet, to)),
    };
    current.progress = (current.progress + FLIGHT_SPEED * dt / current.length().max(0.1)).min(1.0);
    let next = current.position();
    let facing = turn(heading, (current.to - current.from).xz(), dt);
    if current.progress >= 1.0 {
        *flight = None;
    }
    (next, facing)
}

/// Turns towards `towards` (on the ground plane), at the speed of small creatures.
fn turn(heading: Heading, towards: Vec2, dt: f32) -> Heading {
    if towards.length_squared() < 1e-8 {
        heading
    } else {
        heading.rotated_towards(Heading::facing(towards), TURN_SPEED * dt)
    }
}

/// Feet on free ground at `point` (on the ground plane): out of every obstacle, in the city.
pub(crate) fn free_ground(arena: &Arena, point: Vec2) -> Option<Vec3> {
    // From the terrain: from under it, the ground of a station under it would be found.
    let feet = Vec3::new(point.x, arena.floor(point), point.y);
    let feet = feet.with_y(arena.ground(feet));
    let clamped = arena.clamp(feet);
    (clamped.xz().distance(feet.xz()) < 1e-3).then_some(clamped)
}

/// Somewhere in the streets, picked at random: on the square, its boulevard, or an avenue (behind
/// the houses is out of reach).
pub(crate) fn street(rng: &mut Rng) -> Vec3 {
    let around_square = (city::SQUARE / 2.0 + Vec2::splat(city::BOULEVARD)) * 0.95;
    let avenue = Vec2::new(city::AVENUE / 2.0 * 0.8, city::AVENUE_END * 0.95);
    let half = match rng.pick(3) {
        0 => around_square,
        1 => avenue,
        _ => avenue.yx(),
    };
    Vec3::new(rng.range(-half.x, half.x), 0.0, rng.range(-half.y, half.y))
}

/// Feet on free ground somewhere between `min` and `max` meters from `center`, if one of a few
/// tries finds some.
pub(crate) fn ground_near(
    arena: &Arena,
    center: Vec3,
    min: f32,
    max: f32,
    rng: &mut Rng,
) -> Option<Vec3> {
    (0..8).find_map(|_| {
        let angle = rng.range(0.0, TAU);
        let distance = rng.range(min, max);
        let offset = Vec2::new(ops::cos(angle), ops::sin(angle)) * distance;
        free_ground(arena, center.xz() + offset)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Open, flat ground: the south avenue.
    const AVENUE: Vec3 = Vec3::new(2.0, 0.0, 110.0);

    #[test]
    fn flights_arc_and_land_where_they_go() {
        let to = AVENUE + Vec3::new(10.0, 5.0, 0.0);
        let mut flight = None;
        let (mut feet, mut heading) = (AVENUE, Heading::default());
        let mut apex = 0.0_f32;
        for _ in 0..64 * 5 {
            (feet, heading) = fly(&mut flight, feet, heading, to, 1.0 / 64.0);
            apex = apex.max(feet.y);
        }
        assert_eq!(flight, None);
        assert!(feet.distance(to) < 1e-4, "{feet}");
        assert!(apex > to.y + 0.5, "{apex}");
        let facing = heading.to_quat() * Vec3::NEG_Z;
        assert!(facing.distance(Vec3::X) < 0.05, "{facing}");
    }

    #[test]
    fn small_creatures_walk_on_the_ground_and_walls_stop_them() {
        let goal = Goal::Walk {
            to: AVENUE + Vec3::X * 3.0,
            speed: 2.0,
        };
        let (mut feet, mut heading) = (AVENUE, Heading::default());
        for _ in 0..64 {
            (feet, heading, _) = walk(
                crate::town_square(),
                NpcKind::Cat,
                feet,
                heading,
                goal,
                core::iter::empty(),
                1.0 / 64.0,
            );
        }
        assert!((feet.x - AVENUE.x - 2.0).abs() < 1e-3, "{feet}");
        assert_eq!(feet.y, 0.0);
        // Into the fountain, in the middle of the square's east side.
        let (start, into) = (Vec3::new(20.0, 0.15, 0.0), Vec3::new(30.0, 0.15, 0.0));
        let goal = Goal::Walk {
            to: into,
            speed: 2.0,
        };
        let mut feet = start;
        let mut blocked = false;
        for _ in 0..64 * 5 {
            (feet, _, blocked) = walk(
                crate::town_square(),
                NpcKind::Cat,
                feet,
                heading,
                goal,
                core::iter::empty(),
                1.0 / 64.0,
            );
        }
        assert!(blocked, "{feet}");
        assert!(feet.x < 23.0, "{feet}");
    }

    #[test]
    fn walkers_face_where_they_go_and_keep_facing_there() {
        let dt = 1.0 / 64.0;
        let mut state = PlayerState {
            position: Position(AVENUE),
            ..default()
        };
        let mut walk = |goal: Goal| {
            for _ in 0..64 {
                let input = stride(state.position.0, state.heading, goal, dt);
                let arena = crate::town_square();
                state = player::step(input, state, arena, core::iter::empty(), dt);
            }
            state.heading.to_quat() * Vec3::NEG_Z
        };
        for direction in [Vec3::X, Vec3::Z, Vec3::NEG_X, Vec3::new(0.6, 0.0, -0.8)] {
            let to = AVENUE + direction * 100.0;
            let facing = walk(Goal::Walk { to, speed: 3.0 });
            assert!(facing.dot(direction) > 0.99, "{facing} going {direction}");
            let facing = walk(Goal::Stay);
            assert!(facing.dot(direction) > 0.99, "{facing} after {direction}");
        }
    }

    #[test]
    fn zombies_climb_low_ledges_and_go_on_the_others_stop_there() {
        let dt = 1.0 / 64.0;
        // Whether one going at `speed` gets over a block `height` tall and 2 m deep across its way, to
        // a point `lower` than it, without wasting time.
        let gets = |height: f32, speed: f32, climbs: bool, (aside, lower): (f32, f32)| {
            let block = Collider::cuboid(2.0, height, 16.0);
            let block = obstacles::Obstacle {
                collider: &block,
                position: AVENUE + Vec3::new(3.0, height / 2.0, 0.0),
                orientation: Quat::IDENTITY,
            };
            let to = AVENUE + Vec3::new(8.0, -lower, aside);
            let mut state = PlayerState {
                position: Position(AVENUE),
                ..default()
            };
            let mut blocked = false;
            // Its walk, and a climb.
            let walk = (to - AVENUE).xz().length() / speed;
            for _ in 0..(64.0 * (walk + 1.0)) as usize {
                let around = core::iter::once(block);
                let arena = crate::town_square();
                (state, blocked) =
                    shamble(state, Goal::Walk { to, speed }, climbs, arena, around, dt);
            }
            let over = state.position.xz().distance(to.xz()) < 0.1;
            assert!(!over || !blocked, "{height} m at {speed} m/s");
            over
        };
        let crosses = |height, speed, climbs, lower| gets(height, speed, climbs, (0.0, lower));
        for height in [0.6, 1.0, PLATFORM_HEIGHT] {
            assert!(crosses(height, 3.0, true, 0.0), "{height}");
            assert!(gets(height, 3.0, true, (5.0, 0.0)), "{height} aslant");
        }
        assert!(!crosses(1.6, 3.0, true, 0.0));
        assert!(!crosses(1.0, 3.0, false, 0.0));
        assert!(!crosses(1.0, 3.0, true, 4.0));
        // Wandering, it doesn't bother.
        assert!(!crosses(1.0, 1.2, true, 0.0));
    }

    #[test]
    fn free_ground_is_out_of_the_city() {
        assert!(free_ground(crate::town_square(), AVENUE.xz()).is_some());
        // The middle of the eastern fountain.
        assert_eq!(
            free_ground(crate::town_square(), Vec2::new(28.0, 0.0)),
            None
        );
        let mut rng = Rng::new(3);
        for _ in 0..20 {
            let feet = ground_near(crate::town_square(), AVENUE, 2.0, 5.0, &mut rng).unwrap();
            let distance = feet.xz().distance(AVENUE.xz());
            assert!((2.0..=5.0 + 1e-4).contains(&distance), "{feet}");
        }
    }
}
