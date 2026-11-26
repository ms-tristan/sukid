//! Player rules, shared by the server (authoritative simulation) and the clients (prediction).
//!
//! Prediction only works if the client computes exactly what the server computes from the same
//! inputs, so this module must stay deterministic: fixed timestep, no randomness, no local state.

use crate::aim::Aiming;
use crate::arena;
use crate::life::Life;
use crate::obstacles::{self, CONTACT_MARGIN, Obstacle};
use crate::props::{Grabbed, PlayerContact, PropKind};
use crate::protocol::{
    Actions, Heading, Orientation, PlayerId, PlayerInput, Position, Stance, VerticalVelocity,
};
use avian3d::prelude::Collider;
use bevy::prelude::*;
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
/// Health points a player spawns with and can never exceed.
pub const MAX_HEALTH: f32 = 100.0;
/// Height of a player's eyes below the top of its body, in meters.
const EYES_BELOW_TOP: f32 = 0.2;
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
            (move_players, update_aiming).in_set(PlayerMovementSystems),
        );
    }
}

/// The simulated state of a player: every component [`step`] reads and writes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerState {
    pub position: Position,
    pub heading: Heading,
    pub vertical_velocity: VerticalVelocity,
    pub stance: Stance,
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
    mut players: Query<
        (
            &PlayerId,
            &ActionState<PlayerInput>,
            &mut Position,
            &mut Heading,
            &mut VerticalVelocity,
            &mut Stance,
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
    for (id, input, mut position, mut heading, mut vertical_velocity, mut stance, life) in
        &mut players
    {
        if life.is_some_and(|life| !life.is_alive()) {
            continue;
        }
        let state = PlayerState {
            position: *position,
            heading: *heading,
            vertical_velocity: *vertical_velocity,
            stance: *stance,
        };
        let obstacles = props
            .iter()
            .filter_map(|(kind, prop, orientation, collider, grabbed)| {
                // Grabbed props go through their holder: players could ride them otherwise.
                let held_by_player = grabbed.is_some_and(|grabbed| grabbed.by == id.0);
                let blocks = kind.player_contact() == PlayerContact::Blocked && !held_by_player;
                let reach = kind.definition().shape.bounding_radius() + HEIGHT;
                let is_near = prop.distance_squared(state.position.0) < reach * reach;
                (blocks && is_near).then_some(Obstacle {
                    collider,
                    position: prop.0,
                    orientation: orientation.0,
                })
            });
        let next = step(input.0, state, obstacles, time.delta_secs());
        // Only write actual changes: unchanged components are not re-sent over the network.
        position.set_if_neq(next.position);
        heading.set_if_neq(next.heading);
        vertical_velocity.set_if_neq(next.vertical_velocity);
        stance.set_if_neq(next.stance);
    }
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
/// - A jump can only start from the ground or a prop. Holding the button jumps again on landing.
/// - Players keep control of their horizontal movement in the air.
/// - Players turn to face where they move. While they aim or use something, they face where they
///   aim at once: they never shoot or swing behind their back.
/// - The city (see [`arena`]) and heavy props (`obstacles`) stop players, who can stand on them.
pub fn step<'a>(
    input: PlayerInput,
    state: PlayerState,
    obstacles: impl Iterator<Item = Obstacle<'a>> + Clone,
    dt: f32,
) -> PlayerState {
    let actions = input.actions();
    let stance = if actions.contains(Actions::CROUCH) {
        Stance::Crouching
    } else {
        Stance::Standing
    };
    let speed = match stance {
        Stance::Crouching => CROUCH_SPEED,
        Stance::Standing if actions.contains(Actions::RUN) => RUN_SPEED,
        Stance::Standing => WALK_SPEED,
    };
    let stands = |feet: Vec3| {
        feet.y <= arena::ground(feet) || obstacles::supports(obstacles.clone(), feet, stance)
    };

    let grounded = state.vertical_velocity.0 <= 0.0 && stands(state.position.0);
    // Semi-implicit Euler: update the velocity, then move with the new one.
    let mut vertical_velocity = if grounded && actions.contains(Actions::JUMP) {
        JUMP_SPEED - GRAVITY * dt
    } else if grounded {
        0.0
    } else {
        state.vertical_velocity.0 - GRAVITY * dt
    };
    let direction = input.direction();
    let horizontal = direction * speed * dt;
    let displacement = Vec3::new(horizontal.x, vertical_velocity * dt, horizontal.y);
    let moved = arena::clamp(state.position.0 + displacement);
    let pushed = obstacles::push_out(obstacles.clone(), moved, stance);
    // Obstacles may have pushed the player into a wall or the ground.
    let mut position = if pushed == moved {
        moved
    } else {
        arena::clamp(pushed)
    };

    if vertical_velocity > 0.0 {
        // Bumping into something overhead ends the jump: the player starts falling.
        if pushed.y < moved.y - CONTACT_MARGIN {
            vertical_velocity = -GRAVITY * dt;
        }
    } else {
        // The walls of an obstacle aren't exactly vertical to floating-point numbers: sliding along
        // one must not lift the player off the ground.
        let ground = arena::ground(position);
        if position.y < ground + CONTACT_MARGIN {
            position.y = ground;
        }
        // The ground, or the top of an obstacle, stops the fall.
        if stands(position) {
            vertical_velocity = 0.0;
        }
    }

    let heading = if actions.contains(Actions::USE) || actions.contains(Actions::AIM) {
        input.aim().heading()
    } else if direction == Vec2::ZERO {
        state.heading
    } else {
        state
            .heading
            .rotated_towards(Heading::facing(direction), TURN_SPEED * dt)
    };
    PlayerState {
        position: Position(position),
        heading,
        vertical_velocity: VerticalVelocity(vertical_velocity),
        stance,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aim::Aim;
    use crate::config::TICK_DURATION;

    const DT: f32 = 1.0 / 64.0;

    /// Advances a player by a tick, without any prop around.
    fn tick(input: PlayerInput, state: PlayerState) -> PlayerState {
        step(input, state, core::iter::empty(), DT)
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
            state = step(input, state, crates.iter().map(TestCrate::obstacle), DT);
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
        assert_eq!(tick(PlayerInput::default(), state), state);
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

    #[test]
    fn jumps_rise_and_land() {
        let jump = PlayerInput::new(Vec2::ZERO, Actions::JUMP);
        let mut state = tick(jump, on_avenue());
        assert!(!state.is_grounded());
        let mut apex = 0.0_f32;
        let mut ticks = 1;
        while !state.is_grounded() {
            state = tick(PlayerInput::default(), state);
            apex = apex.max(state.position.y);
            ticks += 1;
            assert!(ticks < 200, "never landed");
        }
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

    #[test]
    fn eyes_are_inside_the_body() {
        for stance in [Stance::Standing, Stance::Crouching] {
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
