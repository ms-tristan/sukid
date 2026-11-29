//! Player rules, shared by the server (authoritative simulation) and the clients (prediction).
//!
//! Prediction only works if the client computes exactly what the server computes from the same
//! inputs, so this module must stay deterministic: fixed timestep, no randomness, no local state.

use crate::aim::Aiming;
use crate::arena::Arena;
use crate::life::Life;
use crate::obstacles::{self, CONTACT_MARGIN, Obstacle};
use crate::props::{Grabbed, PlayerContact, PropKind};
use crate::protocol::{
    Actions, Climb, Heading, HorizontalVelocity, JumpTiming, Orientation, PlayerId, PlayerInput,
    Position, Stance, Traversal, VerticalVelocity,
};
use crate::{climb, slide};
use avian3d::prelude::Collider;
use bevy::prelude::*;
use lightyear::prelude::PeerId;
use lightyear::prelude::input::native::ActionState;

/// Ground speed of a walking player, in meters per second.
pub const WALK_SPEED: f32 = 6.0;
/// Ground speed of a running player, in meters per second.
pub const RUN_SPEED: f32 = 10.0;
/// Ground speed of a crouching player, in meters per second.
pub const CROUCH_SPEED: f32 = 3.0;
/// Vertical speed at the start of a jump, in meters per second.
pub const JUMP_SPEED: f32 = 8.0;
/// Downward acceleration, in meters per second squared. With [`JUMP_SPEED`], a jump rises about
/// 1.3 m and lasts about 0.67 s: snappier than real gravity, as usual in games.
pub const GRAVITY: f32 = 24.0;
/// How fast a player turns to face its movement direction, in radians per second.
pub const TURN_SPEED: f32 = 12.0;
/// Radius of a player's body, in meters.
pub const RADIUS: f32 = 0.4;
/// Height of a standing player's body, in meters.
pub const HEIGHT: f32 = 1.8;
/// Height of a crouching player's body, in meters.
pub const CROUCH_HEIGHT: f32 = 1.1;
/// Height of a sliding player's body, in meters: lying back, feet first.
pub const SLIDE_HEIGHT: f32 = 0.9;
/// Health points a player spawns with and can never exceed.
pub const MAX_HEALTH: f32 = 100.0;
/// Height of a player's eyes below the top of its body, in meters.
const EYES_BELOW_TOP: f32 = 0.2;
/// How far below its feet the ground may drop for a player walking on it to stay on it, in meters:
/// it walks down a ramp or a step instead of falling off it.
const STEP_DOWN: f32 = 0.3;
/// A player moved less than this far from where it was going was blocked on the way, in meters.
const BLOCKED: f32 = 1e-4;
/// How far from its eyes a player can grab props and pick up items, in meters.
pub const REACH: f32 = 3.5;
/// The force a player can pull props with, in newtons. As a prop weighs `mass × GRAVITY`, players
/// can lift up to 50 kg, the slower the heavier, and drag somewhat heavier props on the floor.
pub const STRENGTH: f32 = 1200.0;

/// The system set moving players, to order gameplay systems relative to it.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlayerMovementSystems;

/// Moves players according to their inputs, every fixed tick.
pub struct PlayerMovementPlugin;

impl Plugin for PlayerMovementPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            (move_players.run_if(resource_exists::<Arena>), update_aiming)
                .in_set(PlayerMovementSystems),
        );
    }
}

/// The simulated state of a player: every component [`step`] reads and writes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerState {
    pub position: Position,
    pub heading: Heading,
    pub vertical_velocity: VerticalVelocity,
    pub horizontal_velocity: HorizontalVelocity,
    pub stance: Stance,
    pub traversal: Traversal,
    pub jump: JumpTiming,
}

impl PlayerState {
    /// Whether the player stands on the ground or on a prop: [`step`] stops its fall.
    pub fn is_grounded(&self) -> bool {
        self.vertical_velocity.0 == 0.0
    }
}

/// Height of a player's body, in meters.
pub const fn body_height(stance: Stance) -> f32 {
    match stance {
        Stance::Standing => HEIGHT,
        Stance::Crouching => CROUCH_HEIGHT,
        Stance::Sliding => SLIDE_HEIGHT,
    }
}

/// Where a player looks from, aims from and reaches from.
pub fn eye_position(feet: Vec3, stance: Stance) -> Vec3 {
    feet + Vec3::Y * (body_height(stance) - EYES_BELOW_TOP)
}

/// Moves every living entity that has an input. The dead don't move: they're a body now.
///
/// On the server, that is every player. On a client, it is only its own predicted player, which
/// is also re-simulated here when Lightyear replays ticks during a rollback.
///
/// Clients see props a little in the past, so a player may mispredict bumping into a moving one:
/// the correction is smoothed like any other. Props at rest are at the same place on both sides.
fn move_players(
    time: Res<Time<Fixed>>,
    arena: Res<Arena>,
    mut players: Query<
        (
            &PlayerId,
            &ActionState<PlayerInput>,
            &mut Position,
            &mut Heading,
            &mut VerticalVelocity,
            &mut HorizontalVelocity,
            &mut Stance,
            &mut Traversal,
            &mut JumpTiming,
            Option<&Life>,
        ),
        Without<PropKind>,
    >,
    props: Query<(
        &PropKind,
        &Position,
        &Orientation,
        &Collider,
        Option<&Grabbed>,
    )>,
) {
    for (
        id,
        input,
        mut position,
        mut heading,
        mut vertical_velocity,
        mut horizontal_velocity,
        mut stance,
        mut traversal,
        mut jump,
        life,
    ) in &mut players
    {
        if life.is_some_and(|life| !life.is_alive()) {
            continue;
        }
        let state = PlayerState {
            position: *position,
            heading: *heading,
            vertical_velocity: *vertical_velocity,
            horizontal_velocity: *horizontal_velocity,
            stance: *stance,
            traversal: *traversal,
            jump: *jump,
        };
        let obstacles = blocking_props(props.iter(), state.position.0, Some(id.0));
        let next = step(input.0, state, &arena, obstacles, time.delta_secs());
        // Only write actual changes: unchanged components are not re-sent over the network.
        position.set_if_neq(next.position);
        heading.set_if_neq(next.heading);
        vertical_velocity.set_if_neq(next.vertical_velocity);
        horizontal_velocity.set_if_neq(next.horizontal_velocity);
        stance.set_if_neq(next.stance);
        traversal.set_if_neq(next.traversal);
        jump.set_if_neq(next.jump);
    }
}

/// The props near `feet` that stop a body: those players can't walk through, but those `holder`
/// holds (players could ride them otherwise).
pub fn blocking_props<'a>(
    props: impl Iterator<
        Item = (
            &'a PropKind,
            &'a Position,
            &'a Orientation,
            &'a Collider,
            Option<&'a Grabbed>,
        ),
    > + Clone,
    feet: Vec3,
    holder: Option<PeerId>,
) -> impl Iterator<Item = Obstacle<'a>> + Clone {
    props.filter_map(move |(kind, prop, orientation, collider, grabbed)| {
        let held = grabbed.is_some_and(|grabbed| Some(grabbed.by) == holder);
        let blocks = kind.player_contact() == PlayerContact::Blocked && !held;
        let reach = kind.definition().shape.bounding_radius() + HEIGHT;
        let is_near = prop.distance_squared(feet) < reach * reach;
        (blocks && is_near).then_some(Obstacle {
            collider,
            position: prop.0,
            orientation: orientation.0,
        })
    })
}

/// Shows where players aim while they aim or use something (see [`Aiming`]).
fn update_aiming(mut players: Query<(&ActionState<PlayerInput>, &mut Aiming, Option<&Life>)>) {
    for (input, mut aiming, life) in &mut players {
        let actions = input.0.actions();
        let aims = actions.contains(Actions::AIM) || actions.contains(Actions::USE);
        let alive = life.is_none_or(Life::is_alive);
        aiming.set_if_neq(Aiming((aims && alive).then_some(input.0.aim())));
    }
}

/// Advances a player by `dt` seconds.
///
/// - Crouching lasts while the button is held. It slows the player down, and wins over running.
/// - Crouching while running slides on (see [`slide`]), until friction stops the slide, the player
///   jumps or lets crouch go; on steep ground, crouching slides even from standing still.
/// - A jump can only start from the ground or a prop, or a moment after walking off one (see
///   [`jump`](crate::jump)). A press shortly before landing jumps on landing, and so does holding
///   the button. Letting it go while going up cuts the jump short.
/// - Jumping towards a wall within reach climbs onto it, also during a jump (see [`climb`]).
/// - Players keep control of their horizontal movement in the air.
/// - Players turn to face where they move. While they aim or use something, they face where they
///   aim at once: they never shoot or swing behind their back. Sliding, they face the slide, unless
///   they aim behind it.
/// - The city (see [`Arena`]) and heavy props (`obstacles`) stop players, who can stand on them,
///   and walk up and down ramps and steps.
pub fn step<'a>(
    input: PlayerInput,
    state: PlayerState,
    arena: &Arena,
    obstacles: impl Iterator<Item = Obstacle<'a>> + Clone,
    dt: f32,
) -> PlayerState {
    if let Traversal::Climb(climb) = state.traversal {
        return climbing(input, state, climb, dt);
    }
    let actions = input.actions();
    let direction = input.direction();
    let on_ground = |feet: Vec3, stance| {
        feet.y <= arena.ground(feet) || obstacles::supports(obstacles.clone(), feet, stance)
    };
    let grounded = state.vertical_velocity.0 <= 0.0 && on_ground(state.position.0, state.stance);
    let held = actions.contains(Actions::JUMP);
    let jumps = state.jump.jumps(held, grounded);
    if held
        && climb::can_grab(grounded, state.vertical_velocity.0)
        && let Some(climb) = climb::find(arena, state.position.0, direction, obstacles.clone())
    {
        return climbing(input, state, climb, dt);
    }

    let slide = (grounded && !jumps)
        .then(|| {
            let normal = ground_normal(arena, state.position.0, state.stance, obstacles.clone());
            let velocity = state.horizontal_velocity.0;
            // A slide lasts while crouch is held: letting it go stands up, running if run is held.
            let started = match state.stance {
                _ if !actions.contains(Actions::CROUCH) => None,
                Stance::Sliding => Some(velocity),
                _ => slide::start(velocity, normal, state.stance == Stance::Standing),
            };
            started.and_then(|velocity| slide::glide(velocity, direction, normal, dt))
        })
        .flatten();
    let stance = if slide.is_some() {
        Stance::Sliding
    } else if actions.contains(Actions::CROUCH) {
        Stance::Crouching
    } else {
        Stance::Standing
    };
    let velocity = slide.unwrap_or_else(|| {
        direction
            * match stance {
                Stance::Crouching | Stance::Sliding => CROUCH_SPEED,
                Stance::Standing if actions.contains(Actions::RUN) => RUN_SPEED,
                Stance::Standing => WALK_SPEED,
            }
    });
    let stands = |feet: Vec3| on_ground(feet, stance);

    // Semi-implicit Euler: update the velocity, then move with the new one.
    let vertical_velocity = if jumps {
        JUMP_SPEED - GRAVITY * dt
    } else if grounded {
        0.0
    } else {
        state.vertical_velocity.0 - GRAVITY * dt
    };
    let mut vertical_velocity = state.jump.cut(held, jumps, vertical_velocity);
    let target = state.position.0 + Vec3::new(velocity.x, vertical_velocity, velocity.y) * dt;
    let moved = arena.clamp(target);
    let pushed = obstacles::push_out(obstacles.clone(), moved, stance);
    // Obstacles may have pushed the player into a wall or the ground.
    let mut position = if pushed == moved {
        moved
    } else {
        arena.clamp(pushed)
    };

    if vertical_velocity > 0.0 {
        // Bumping into something overhead ends the jump: the player starts falling.
        if pushed.y < moved.y - CONTACT_MARGIN {
            vertical_velocity = -GRAVITY * dt;
        }
    } else {
        let ground = arena.ground(position);
        // The walls of an obstacle aren't exactly vertical to floating-point numbers: sliding along
        // one must not lift the player off the ground.
        let touches = position.y < ground + CONTACT_MARGIN;
        // Walking down a ramp or a step keeps the player on the ground, unless a prop holds it.
        let walks_down = grounded
            && position.y - ground <= STEP_DOWN
            && !obstacles::supports(obstacles.clone(), position, stance);
        if touches || walks_down {
            position.y = ground;
        }
        // The ground, or the top of an obstacle, stops the fall.
        if stands(position) {
            vertical_velocity = 0.0;
        }
    }

    // A wall stops what goes into it: a slide carries on along it, or not at all.
    let horizontal_velocity = if (position - target).xz().length() > BLOCKED {
        ((position - state.position.0).xz() / dt).clamp_length_max(velocity.length())
    } else {
        velocity
    };
    // A slide goes feet first: the body faces it, and the arms aim anywhere in front of it. Only
    // an aim behind it turns the body round.
    let aims_ahead = input.aim().direction().xz().dot(velocity) >= 0.0;
    let heading = if stance == Stance::Sliding && aims_ahead {
        turn(
            PlayerInput::new(direction, Actions::NONE),
            state.heading,
            velocity,
            dt,
        )
    } else {
        turn(input, state.heading, direction, dt)
    };
    PlayerState {
        position: Position(position),
        heading,
        vertical_velocity: VerticalVelocity(vertical_velocity),
        horizontal_velocity: HorizontalVelocity(horizontal_velocity),
        stance,
        traversal: Traversal::Free,
        jump: state.jump.next(held, grounded, jumps),
    }
}

/// A tick of a climb: the player follows its path, and stands on the ledge once it's over.
fn climbing(input: PlayerInput, state: PlayerState, climb: Climb, dt: f32) -> PlayerState {
    let climb = climb.advanced();
    let (stance, traversal) = if !climb.is_over() {
        (Stance::Standing, Traversal::Climb(climb))
    } else if input.actions().contains(Actions::CROUCH) {
        (Stance::Crouching, Traversal::Free)
    } else {
        (Stance::Standing, Traversal::Free)
    };
    PlayerState {
        position: Position(climb.position()),
        heading: turn(input, state.heading, climb.direction(), dt),
        vertical_velocity: VerticalVelocity(0.0),
        horizontal_velocity: HorizontalVelocity(Vec2::ZERO),
        stance,
        traversal,
        // Nothing to jump from up a wall: once on top, the player is on the ground again.
        jump: JumpTiming {
            held: input.actions().contains(Actions::JUMP),
            ..JumpTiming::default()
        },
    }
}

/// Where a player faces after `dt` seconds going `towards` (on the ground plane): its aim at once
/// while it aims or uses something, otherwise turning towards where it goes.
fn turn(input: PlayerInput, heading: Heading, towards: Vec2, dt: f32) -> Heading {
    let actions = input.actions();
    if actions.contains(Actions::USE) || actions.contains(Actions::AIM) {
        input.aim().heading()
    } else if towards == Vec2::ZERO {
        heading
    } else {
        heading.rotated_towards(Heading::facing(towards), TURN_SPEED * dt)
    }
}

/// Which way the ground under a player at `feet` faces: a ramp of the city, a heavy prop, or the
/// floor.
fn ground_normal<'a>(
    arena: &Arena,
    feet: Vec3,
    stance: Stance,
    obstacles: impl Iterator<Item = Obstacle<'a>>,
) -> Vec3 {
    let city = arena.ground(feet);
    // On a prop above the city's ground, the prop is what the player stands on.
    if feet.y > city + CONTACT_MARGIN
        && let Some(normal) = obstacles::ground_normal(obstacles, feet, stance)
    {
        return normal;
    }
    arena.ground_normal(feet)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aim::Aim;
    use crate::arena::town_square;
    use crate::city::{self, TRAINING_WALL_HEIGHTS};
    use crate::config::TICK_DURATION;
    use crate::jump;

    const DT: f32 = 1.0 / 64.0;

    /// Advances a player by a tick, without any prop around.
    fn tick(input: PlayerInput, state: PlayerState) -> PlayerState {
        step(input, state, town_square(), core::iter::empty(), DT)
    }

    /// Open, flat ground: the south avenue, beside the tree at the edge of the square.
    const START: Vec3 = Vec3::new(2.0, 0.0, 110.0);

    fn on_avenue() -> PlayerState {
        PlayerState {
            position: Position(START),
            ..default()
        }
    }

    fn run(input: PlayerInput, mut state: PlayerState, ticks: usize) -> PlayerState {
        for _ in 0..ticks {
            state = tick(input, state);
        }
        state
    }

    /// A cubic obstacle, 1 m wide, standing on the avenue.
    struct TestCrate {
        collider: Collider,
        position: Vec3,
    }

    impl TestCrate {
        /// Where it stands is relative to [`START`].
        fn new(x: f32, z: f32) -> Self {
            Self {
                collider: Collider::cuboid(1.0, 1.0, 1.0),
                position: START + Vec3::new(x, 0.5, z),
            }
        }

        fn obstacle(&self) -> Obstacle<'_> {
            Obstacle {
                collider: &self.collider,
                position: self.position,
                orientation: Quat::IDENTITY,
            }
        }
    }

    fn run_among(
        crates: &[TestCrate],
        input: PlayerInput,
        mut state: PlayerState,
        ticks: usize,
    ) -> PlayerState {
        for _ in 0..ticks {
            state = step(
                input,
                state,
                town_square(),
                crates.iter().map(TestCrate::obstacle),
                DT,
            );
        }
        state
    }

    /// Ground distance covered in one tick.
    fn ground_speed(actions: Actions) -> f32 {
        let input = PlayerInput::new(Vec2::X, actions);
        let next = tick(input, on_avenue());
        next.position.distance(START) / DT
    }

    #[test]
    fn idle_players_do_not_move() {
        let state = PlayerState {
            position: Position(START + Vec3::new(1.0, 0.0, 2.0)),
            heading: Heading::new(0.5),
            ..default()
        };
        // Once on the ground for a tick (it may jump a moment after leaving it), nothing changes.
        let settled = tick(PlayerInput::default(), state);
        assert_eq!(settled.position, state.position);
        assert_eq!(tick(PlayerInput::default(), settled), settled);
    }

    #[test]
    fn players_move_at_most_at_walk_speed() {
        assert_eq!(TICK_DURATION.as_secs_f32(), DT);
        let input = PlayerInput::from_direction(Vec2::new(1.0, 1.0));
        let next = tick(input, on_avenue());
        assert!(next.position.distance(START) <= WALK_SPEED * DT + 1e-6);
        assert!(next.position.distance(START) > 0.99 * WALK_SPEED * DT);
    }

    #[test]
    fn running_is_faster_and_crouching_slower() {
        assert!((ground_speed(Actions::NONE) - WALK_SPEED).abs() < 0.1);
        assert!((ground_speed(Actions::RUN) - RUN_SPEED).abs() < 0.1);
        assert!((ground_speed(Actions::CROUCH) - CROUCH_SPEED).abs() < 0.1);
        // Crouching wins over running.
        assert!((ground_speed(Actions::RUN | Actions::CROUCH) - CROUCH_SPEED).abs() < 0.1);
    }

    #[test]
    fn crouching_lasts_while_held() {
        let crouched = tick(PlayerInput::new(Vec2::ZERO, Actions::CROUCH), on_avenue());
        assert_eq!(crouched.stance, Stance::Crouching);
        let released = tick(PlayerInput::default(), crouched);
        assert_eq!(released.stance, Stance::Standing);
    }

    #[test]
    fn players_turn_towards_their_movement() {
        let state = run(PlayerInput::from_direction(Vec2::X), on_avenue(), 64);
        let forward = state.heading.to_quat() * Vec3::NEG_Z;
        assert!(forward.distance(Vec3::X) < 0.02, "{forward}");
    }

    #[test]
    fn players_stay_inside_the_arena() {
        // North across the square, through the passage under the town hall, to the end of the north avenue.
        let state = run(
            PlayerInput::from_direction(Vec2::NEG_Y),
            on_avenue(),
            10_000,
        );
        assert!(state.position.z < -200.0, "{:?}", state.position);
        assert_eq!(state.position.x, START.x);
        assert_eq!(state.position.y, 0.0);
    }

    #[test]
    fn players_walk_up_onto_the_square() {
        // From the south avenue to the raised square (15 cm up), which starts 43 m south of the center.
        let state = run(
            PlayerInput::from_direction(Vec2::NEG_Y),
            on_avenue(),
            64 * 12,
        );
        assert!(state.position.z < 40.0, "{:?}", state.position);
        assert_eq!(state.position.y, 0.15);
        assert!(state.is_grounded());
    }

    /// Jumps from the avenue, holding the button for `held` ticks. Returns the highest the feet
    /// went, and how many ticks the jump lasted.
    fn jump_for(held: usize) -> (f32, usize, PlayerState) {
        let jump = PlayerInput::new(Vec2::ZERO, Actions::JUMP);
        let mut state = tick(jump, on_avenue());
        assert!(!state.is_grounded());
        let mut apex = 0.0_f32;
        let mut ticks = 1;
        while !state.is_grounded() {
            let input = if ticks < held {
                jump
            } else {
                PlayerInput::default()
            };
            state = tick(input, state);
            apex = apex.max(state.position.y);
            ticks += 1;
            assert!(ticks < 200, "never landed");
        }
        (apex, ticks, state)
    }

    #[test]
    fn jumps_rise_and_land() {
        // Held all the way up.
        let (apex, ticks, state) = jump_for((JUMP_SPEED / GRAVITY / DT) as usize + 1);
        let expected_apex = JUMP_SPEED * JUMP_SPEED / (2.0 * GRAVITY);
        assert!((apex - expected_apex).abs() < 0.1, "apex {apex}");
        let expected_ticks = 2.0 * JUMP_SPEED / GRAVITY / DT;
        assert!(
            (ticks as f32 - expected_ticks).abs() <= 2.0,
            "{ticks} ticks"
        );
        assert_eq!(state.vertical_velocity.0, 0.0);
        assert_eq!(state.position.y, 0.0);
    }

    #[test]
    fn a_tap_hops_and_holding_longer_jumps_higher() {
        let full = (JUMP_SPEED / GRAVITY / DT) as usize + 1;
        let apexes: Vec<f32> = [1, 6, 12, full].map(|held| jump_for(held).0).into();
        assert!(apexes.is_sorted(), "{apexes:?}");
        // A tap rises about a quarter as high as a full jump.
        let (tap, full) = (apexes[0], apexes[3]);
        assert!(tap < 0.35 * full && tap > 0.15 * full, "{tap} / {full}");
    }

    #[test]
    fn players_can_still_jump_just_after_walking_off_an_edge() {
        let crates = [TestCrate::new(0.0, 0.0)];
        let walk = PlayerInput::from_direction(Vec2::X);
        let jump = PlayerInput::new(Vec2::X, Actions::JUMP);
        let on_top = PlayerState {
            position: Position(START + Vec3::Y),
            ..default()
        };
        let mut state = run_among(&crates, walk, on_top, 1);
        while state.is_grounded() {
            state = run_among(&crates, walk, state, 1);
            assert!(state.position.x < START.x + 2.0, "never left the crate");
        }
        // Falling, a moment later: the jump still goes.
        let falling = run_among(&crates, walk, state, usize::from(jump::COYOTE_TICKS) - 2);
        assert!(falling.vertical_velocity.0 < 0.0);
        let jumped = run_among(&crates, jump, falling, 1);
        assert!(jumped.vertical_velocity.0 > 0.0, "{jumped:?}");
        // Pressing again in the air doesn't jump twice.
        let released = run_among(&crates, walk, jumped, 1);
        let again = run_among(&crates, jump, released, 1);
        assert!(again.vertical_velocity.0 < released.vertical_velocity.0);
        // Too late.
        let late = run_among(&crates, walk, state, usize::from(jump::COYOTE_TICKS) + 1);
        assert!(late.position.y > 0.5, "{late:?}");
        let fell = run_among(&crates, jump, late, 1);
        assert!(fell.vertical_velocity.0 < 0.0, "{fell:?}");
    }

    /// Jumps high, then waits until the feet are below `height`, falling.
    fn falling_to(height: f32) -> PlayerState {
        let jump = PlayerInput::new(Vec2::ZERO, Actions::JUMP);
        let mut state = run(jump, on_avenue(), 30);
        while state.position.y > height || state.vertical_velocity.0 > 0.0 {
            state = tick(PlayerInput::default(), state);
        }
        state
    }

    #[test]
    fn a_press_just_before_landing_jumps_on_landing() {
        let jump = PlayerInput::new(Vec2::ZERO, Actions::JUMP);
        // A tap a few ticks before landing: the player hops as soon as it lands.
        let tapped = tick(jump, falling_to(0.3));
        let mut state = tapped;
        let mut hopped = false;
        for _ in 0..20 {
            state = tick(PlayerInput::default(), state);
            hopped |= state.vertical_velocity.0 > 0.0;
        }
        assert!(hopped, "{state:?}");
        // A tap long before landing is forgotten.
        let mut state = tick(jump, falling_to(1.2));
        for _ in 0..40 {
            state = tick(PlayerInput::default(), state);
            assert!(state.vertical_velocity.0 <= 0.0, "{state:?}");
        }
        assert!(state.is_grounded());
    }

    #[test]
    fn players_cannot_jump_in_the_air() {
        let jump = PlayerInput::new(Vec2::ZERO, Actions::JUMP);
        let mut state = tick(jump, on_avenue());
        // Holding jump in the air doesn't push the player up again: it only slows down.
        for _ in 0..10 {
            let next = tick(jump, state);
            assert!(next.vertical_velocity.0 < state.vertical_velocity.0);
            state = next;
        }
    }

    #[test]
    fn holding_jump_jumps_again_on_landing() {
        let jump = PlayerInput::new(Vec2::ZERO, Actions::JUMP);
        let mut state = tick(jump, on_avenue());
        let mut landings = 0;
        for _ in 0..200 {
            let next = tick(jump, state);
            if next.vertical_velocity.0 > state.vertical_velocity.0 {
                landings += 1;
            }
            state = next;
        }
        assert!(landings >= 3, "{landings} jumps");
    }

    #[test]
    fn players_move_horizontally_in_the_air() {
        let input = PlayerInput::new(Vec2::X, Actions::JUMP);
        let state = run(input, on_avenue(), 10);
        assert!(!state.is_grounded());
        assert!((state.position.x - START.x - 10.0 * WALK_SPEED * DT).abs() < 1e-4);
    }

    #[test]
    fn players_face_their_aim_while_using_something() {
        let aim = Aim::from_direction(Vec3::new(1.0, -0.5, 0.0));
        let walking = PlayerInput::from_direction(Vec2::NEG_X).with_aim(aim);
        let forward = run(walking, on_avenue(), 64).heading.to_quat() * Vec3::NEG_Z;
        assert!(forward.distance(Vec3::NEG_X) < 0.02, "{forward}");
        // At once, whichever way it walks: nobody shoots behind its back.
        for actions in [Actions::USE, Actions::AIM] {
            let using = PlayerInput::new(Vec2::NEG_X, actions).with_aim(aim);
            let forward = tick(using, on_avenue()).heading.to_quat() * Vec3::NEG_Z;
            assert!(forward.distance(Vec3::X) < 1e-3, "{forward}");
        }
    }

    #[test]
    fn obstacles_stop_players() {
        let crates = [TestCrate::new(3.0, 0.0)];
        let input = PlayerInput::new(Vec2::X, Actions::RUN);
        let state = run_among(&crates, input, on_avenue(), 128);
        // The crate's side is 2.5 m away.
        assert!(
            (state.position.x - START.x - (2.5 - RADIUS)).abs() < 0.02,
            "{state:?}"
        );
        assert_eq!(state.position.y, 0.0);
        assert!(state.is_grounded());
    }

    #[test]
    fn players_slide_along_obstacles() {
        let crates = [TestCrate::new(3.0, 0.0)];
        let input = PlayerInput::from_direction(Vec2::new(1.0, 1.0));
        let state = run_among(&crates, input, on_avenue(), 96);
        assert!(state.position.x > START.x + 4.0, "{state:?}");
    }

    #[test]
    fn players_jump_on_obstacles_and_stay_there() {
        let crates = [TestCrate::new(1.5, 0.0)];
        // Jump towards the crate, then stop above it.
        let jump = PlayerInput::new(Vec2::X, Actions::JUMP);
        let state = run_among(&crates, jump, on_avenue(), 18);
        let landed = run_among(&crates, PlayerInput::default(), state, 64);
        assert!((landed.position.y - 1.0).abs() < 0.02, "{landed:?}");
        assert!(landed.is_grounded());
        // Standing still doesn't drift, and nothing is re-sent over the network.
        let later = run_among(&crates, PlayerInput::default(), landed, 256);
        assert_eq!(later, landed);
        // Obstacles are as good as the floor to jump from.
        let jump = PlayerInput::new(Vec2::ZERO, Actions::JUMP);
        let jumped = run_among(&crates, jump, landed, 10);
        assert!(jumped.position.y > 1.8, "{jumped:?}");
        // Walking off the edge falls back to the floor.
        let walk = PlayerInput::from_direction(Vec2::X);
        let fallen = run_among(&crates, walk, landed, 64);
        assert_eq!(fallen.position.y, 0.0);
        assert!(fallen.is_grounded());
    }

    #[test]
    fn obstacles_do_not_depend_on_their_order() {
        let mut crates = [
            TestCrate::new(2.0, 0.6),
            TestCrate::new(2.0, -0.6),
            TestCrate::new(2.9, 0.0),
        ];
        let input = PlayerInput::new(Vec2::new(1.0, 0.2), Actions::RUN);
        let state = run_among(&crates, input, on_avenue(), 100);
        crates.reverse();
        assert_eq!(run_among(&crates, input, on_avenue(), 100), state);
    }

    #[test]
    fn obstacles_landing_on_players_push_them_out_smoothly() {
        let crates = [TestCrate::new(0.2, 0.0)];
        let mut state = on_avenue();
        for _ in 0..64 {
            let next = run_among(&crates, PlayerInput::default(), state, 1);
            assert!(next.position.distance(state.position.0) < 0.5, "{next:?}");
            state = next;
        }
        assert!(
            !crates[0]
                .obstacle()
                .contact(state.position.0, state.stance, 0.0)
                .is_some_and(|contact| contact.penetration > CONTACT_MARGIN)
        );
    }

    #[test]
    fn bumping_overhead_ends_the_jump() {
        let mut above = TestCrate::new(0.0, 0.0);
        above.position.y = HEIGHT + 0.5 + 0.3;
        let jump = PlayerInput::new(Vec2::ZERO, Actions::JUMP);
        let crates = [above];
        let mut state = run_among(&crates, jump, on_avenue(), 1);
        let mut apex = 0.0_f32;
        while !state.is_grounded() {
            state = run_among(&crates, PlayerInput::default(), state, 1);
            apex = apex.max(state.position.y);
        }
        assert!(apex < 0.35, "apex {apex}");
        assert_eq!(state.position.y, 0.0);
    }

    /// Runs `input` until the player stops sliding, at most `max_ticks`. Returns the state then.
    fn slide_out(input: PlayerInput, mut state: PlayerState, max_ticks: usize) -> PlayerState {
        for _ in 0..max_ticks {
            if state.stance != Stance::Sliding {
                return state;
            }
            state = tick(input, state);
        }
        panic!("still sliding after {max_ticks} ticks: {state:?}");
    }

    /// Along the avenue, which is long: a slide across it would end in a house.
    const NORTH: Vec2 = Vec2::NEG_Y;

    #[test]
    fn running_players_who_crouch_slide_on() {
        let running = run(PlayerInput::new(NORTH, Actions::RUN), on_avenue(), 32);
        // With a gamepad, crouching ends the run at once: the slide goes on with the speed.
        let crouch = PlayerInput::new(NORTH, Actions::CROUCH);
        let sliding = tick(crouch, running);
        assert_eq!(sliding.stance, Stance::Sliding);
        assert!(sliding.horizontal_velocity.length() > RUN_SPEED);
        let stopped = slide_out(crouch, sliding, 64 * 3);
        // Further than crouching for as long, slowing down all the way.
        let distance = running.position.z - stopped.position.z;
        assert!(distance > 7.0, "slid {distance} m");
        assert_eq!(stopped.stance, Stance::Crouching);
        assert!(stopped.is_grounded());
        // Crouching on: no second slide.
        assert_eq!(tick(crouch, stopped).stance, Stance::Crouching);
        // Letting the button go ends the slide at once: the player runs on.
        let run_on = PlayerInput::new(NORTH, Actions::RUN);
        let released = tick(run_on, run(crouch, sliding, 8));
        assert_eq!(released.stance, Stance::Standing);
        assert!((released.horizontal_velocity.length() - RUN_SPEED).abs() < 1e-3);
    }

    #[test]
    fn walking_or_standing_players_who_crouch_only_crouch() {
        let crouch = PlayerInput::new(NORTH, Actions::CROUCH);
        let walking = run(PlayerInput::from_direction(NORTH), on_avenue(), 32);
        assert_eq!(tick(crouch, walking).stance, Stance::Crouching);
        assert_eq!(tick(crouch, on_avenue()).stance, Stance::Crouching);
    }

    #[test]
    fn jumping_ends_a_slide_and_walls_stop_it() {
        let running = run(PlayerInput::new(NORTH, Actions::RUN), on_avenue(), 32);
        let sliding = tick(PlayerInput::new(NORTH, Actions::CROUCH), running);
        let jumped = tick(PlayerInput::new(NORTH, Actions::JUMP), sliding);
        assert!(!jumped.is_grounded());
        assert_eq!(jumped.stance, Stance::Standing);

        // A crate a meter in front of the slide.
        let ahead = START.z - running.position.z + 1.0 + RADIUS + 0.5;
        let crates = [TestCrate::new(0.0, -ahead)];
        let crouch = PlayerInput::new(NORTH, Actions::CROUCH);
        let stopped = run_among(&crates, crouch, sliding, 32);
        assert_eq!(stopped.stance, Stance::Crouching);
        let face = crates[0].position.z + 0.5;
        assert!(stopped.position.z > face + RADIUS - 0.02, "{stopped:?}");
    }

    #[test]
    fn sliding_players_face_the_slide_unless_they_aim_behind_it() {
        let running = run(PlayerInput::new(NORTH, Actions::RUN), on_avenue(), 64);
        let facing = |state: PlayerState| state.heading.to_quat() * Vec3::NEG_Z;
        let slide = |aim: Vec3| {
            let input = PlayerInput::new(NORTH, Actions::CROUCH | Actions::AIM)
                .with_aim(Aim::from_direction(aim));
            run(input, running, 8)
        };
        // Aiming to the side: the arm aims, the body slides on, feet first.
        let sideways = slide(Vec3::new(1.0, 0.0, -0.2));
        assert_eq!(sideways.stance, Stance::Sliding);
        assert!(
            facing(sideways).distance(Vec3::NEG_Z) < 0.02,
            "{sideways:?}"
        );
        // Aiming back: the body turns round.
        let back = slide(Vec3::new(0.2, 0.0, 1.0));
        assert!(facing(back).z > 0.9, "{back:?}");
    }

    #[test]
    fn sliding_players_are_lowest() {
        assert!(body_height(Stance::Sliding) < body_height(Stance::Crouching));
        assert!(body_height(Stance::Sliding) > 2.0 * RADIUS);
    }

    /// Ticks along a ramp from `start` (on it, or at its top), towards `direction`.
    fn on_ramp(at: Vec3) -> PlayerState {
        PlayerState {
            position: Position(at.with_y(town_square().ground(at))),
            ..default()
        }
    }

    #[test]
    fn players_walk_down_ramps_and_steps_without_falling() {
        let (foot, top) = city::steep_ramp();
        let mut state = on_ramp(top - Vec3::X * 0.5);
        let walk = PlayerInput::from_direction(Vec2::NEG_X);
        while state.position.x > foot.x {
            state = tick(walk, state);
            assert!(state.is_grounded(), "{state:?}");
            assert_eq!(state.position.y, town_square().ground(state.position.0));
        }
    }

    #[test]
    fn crouching_slides_down_the_steep_ramp_but_not_the_gentle_one() {
        let crouch = PlayerInput::new(Vec2::ZERO, Actions::CROUCH);
        let (foot, top) = city::steep_ramp();
        let start = on_ramp(top - Vec3::X * 0.5);
        let sliding = run(crouch, start, 16);
        assert_eq!(sliding.stance, Stance::Sliding);
        assert!(sliding.position.x < start.position.x - 0.1, "{sliding:?}");
        // Down to the bottom, faster and faster, and on over the floor.
        let stopped = slide_out(crouch, sliding, 64 * 10);
        assert!(stopped.position.x < foot.x - 1.0, "{stopped:?}");

        let (_, top) = city::gentle_ramp();
        let start = on_ramp(top - Vec3::X * 0.5);
        assert_eq!(tick(crouch, start).stance, Stance::Crouching);
    }

    #[test]
    fn players_climb_onto_what_they_jump_towards() {
        let crates = [TestCrate::new(1.4, 0.0)];
        let climb = PlayerInput::new(Vec2::X, Actions::JUMP);
        let first = run_among(&crates, climb, on_avenue(), 1);
        assert!(matches!(first.traversal, Traversal::Climb(_)), "{first:?}");
        // The climb goes on whatever the input, then the player stands on the crate.
        let mut state = first;
        for _ in 0..64 {
            state = run_among(&crates, PlayerInput::default(), state, 1);
            assert!(state.position.y <= 1.0 + 1e-6, "{state:?}");
        }
        assert_eq!(state.traversal, Traversal::Free);
        assert!((state.position.y - 1.0).abs() < 1e-3, "{state:?}");
        assert!(state.is_grounded());
        assert!(state.position.x > START.x + 1.0);
    }

    #[test]
    fn jumping_in_place_or_away_from_a_wall_only_jumps() {
        let crates = [TestCrate::new(1.4, 0.0)];
        for direction in [Vec2::ZERO, Vec2::NEG_X] {
            let jump = PlayerInput::new(direction, Actions::JUMP);
            let state = run_among(&crates, jump, on_avenue(), 1);
            assert_eq!(state.traversal, Traversal::Free);
            assert!(!state.is_grounded());
        }
    }

    #[test]
    fn players_catch_high_ledges_during_a_jump() {
        let walls = TRAINING_WALL_HEIGHTS;
        let index = walls.iter().position(|&h| h > climb::REACH).unwrap();
        let foot = city::training_wall_foot(index);
        let start = on_ramp(foot - Vec3::X * (RADIUS + 0.05));
        let towards = PlayerInput::new(Vec2::X, Actions::JUMP);
        let mut state = start;
        let mut ticks = 0;
        while !matches!(state.traversal, Traversal::Climb(_)) {
            state = tick(towards, state);
            ticks += 1;
            assert!(ticks < 64, "never caught the ledge: {state:?}");
        }
        state = run(PlayerInput::default(), state, 64);
        assert!(
            (state.position.y - foot.y - walls[index]).abs() < 1e-3,
            "{state:?}"
        );
        // The highest wall stays out of reach.
        let foot = city::training_wall_foot(walls.len() - 1);
        let mut state = on_ramp(foot - Vec3::X * (RADIUS + 0.05));
        for _ in 0..128 {
            state = tick(towards, state);
            assert_eq!(state.traversal, Traversal::Free);
        }
    }

    #[test]
    fn eyes_are_inside_the_body() {
        for stance in [Stance::Standing, Stance::Crouching, Stance::Sliding] {
            let eye = eye_position(Vec3::ZERO, stance);
            assert!(eye.y > 0.0 && eye.y < body_height(stance));
        }
    }

    #[test]
    fn players_spawned_in_the_air_fall() {
        let start = PlayerState {
            position: Position(START + Vec3::Y * 5.0),
            ..default()
        };
        let state = run(PlayerInput::default(), start, 128);
        assert_eq!(state.position.y, 0.0);
        assert!(state.is_grounded());
    }
}
