//! Player rules, shared by the server (authoritative simulation) and the clients (prediction).
//!
//! Prediction only works if the client computes exactly what the server computes from the same
//! inputs, so this module must stay deterministic: fixed timestep, no randomness, no local state.

use crate::aim::{Aim, Aiming, Gaze};
use crate::arena::Arena;
use crate::doors::{self, Door, DoorSwing};
use crate::life::Life;
use crate::obstacles::{self, CONTACT_MARGIN, Obstacle};
use crate::props::collider_radius;
use crate::props::{Grabbed, PlayerContact, PropKind};
use crate::protocol::{
    Actions, Climb, FramePosition, Heading, HorizontalVelocity, JumpTiming, Orientation, PlayerId,
    PlayerInput, Position, Stance, Traversal, VerticalVelocity,
};
use crate::train::{self, Car, CarDoors, CarPlace};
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
/// How fast a player turns to face its slide, or the wall it climbs, in radians per second.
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
///
/// A player in a car moves in its frame (see [`step_aboard`]), and its position in the world is
/// the car's wherever it is: a passenger walks in a moving car as on the ground. It steps in when
/// its middle goes into a car, and out when it leaves it.
#[allow(clippy::type_complexity)]
fn move_players(
    time: Res<Time<Fixed>>,
    arena: Res<Arena>,
    mut players: Query<
        (
            &PlayerId,
            &ActionState<PlayerInput>,
            &mut Position,
            &mut FramePosition,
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
    doors: Query<(&Door, &DoorSwing)>,
    cars: Query<(&Car, &CarPlace, &CarDoors)>,
) {
    let dt = time.delta_secs();
    for (
        id,
        input,
        mut position,
        mut frame,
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
        let ride = match frame.car {
            Some(car) => {
                // Not seen yet, as a client hears of a passenger before its car: it waits for it.
                // The server puts back in the world whoever rides a car gone.
                let Some(ride) = cars.iter().find(|(other, ..)| **other == car) else {
                    continue;
                };
                Some(ride)
            }
            None => None,
        };
        let state = PlayerState {
            position: ride.map_or(*position, |_| Position(frame.feet)),
            heading: *heading,
            vertical_velocity: *vertical_velocity,
            horizontal_velocity: *horizontal_velocity,
            stance: *stance,
            traversal: *traversal,
            jump: *jump,
        };
        let (next, next_frame, world) = match ride {
            Some((&car, place, car_doors)) => {
                let turn = place.rotation().inverse();
                let feet = place.to_world(frame.feet);
                let props: Vec<Obstacle> = blocking_props(props.iter(), feet, Some(id.0))
                    .map(|prop| Obstacle {
                        position: place.to_local(prop.position),
                        orientation: turn * prop.orientation,
                        ..prop
                    })
                    .collect();
                let next =
                    step_aboard(input.0, state, place, *car_doors, props.iter().copied(), dt);
                let world = place.to_world(next.position.0);
                if next.traversal == Traversal::Free && !train::inside(next.position.0 + MIDDLE) {
                    let velocity = turned(next.horizontal_velocity, place.rotation());
                    // Through a gangway, straight into the next car: never a tick in the world,
                    // which a moving train would leave behind.
                    let next_car = cars
                        .iter()
                        .find(|(other, place, _)| **other != car && place.holds(world + MIDDLE));
                    match next_car {
                        Some((&other, place, _)) => {
                            let next = PlayerState {
                                horizontal_velocity: turned(velocity, place.rotation().inverse()),
                                ..next
                            };
                            let frame = FramePosition {
                                car: Some(other),
                                feet: place.to_local(world),
                            };
                            (next, frame, world)
                        }
                        None => {
                            let next = PlayerState {
                                horizontal_velocity: velocity,
                                ..next
                            };
                            (next, FramePosition::world(world), world)
                        }
                    }
                } else {
                    let frame = FramePosition {
                        car: Some(car),
                        feet: next.position.0,
                    };
                    (next, frame, world)
                }
            }
            None => {
                let feet = state.position.0;
                // Gathered once: a step tests the obstacles several times, and each pass over
                // every prop and door of the map cost more than the tests themselves.
                let obstacles: Vec<Obstacle> = blocking_props(props.iter(), feet, Some(id.0))
                    .chain(doors::blocking_doors(doors.iter(), arena.doors(), feet))
                    .chain(train::blocking_cars(
                        cars.iter().map(|(_, place, doors)| (place, doors)),
                        feet,
                    ))
                    .collect();
                let next = step(input.0, state, &arena, obstacles.iter().copied(), dt);
                let world = next.position.0;
                let boarded = (next.traversal == Traversal::Free)
                    .then(|| {
                        cars.iter()
                            .find(|(_, place, _)| place.holds(world + MIDDLE))
                    })
                    .flatten();
                match boarded {
                    Some((&car, place, _)) => {
                        let turn = place.rotation().inverse();
                        let next = PlayerState {
                            horizontal_velocity: turned(next.horizontal_velocity, turn),
                            ..next
                        };
                        let frame = FramePosition {
                            car: Some(car),
                            feet: place.to_local(world),
                        };
                        (next, frame, world)
                    }
                    None => (next, FramePosition::world(world), world),
                }
            }
        };
        // Only write actual changes: unchanged components are not re-sent over the network.
        position.set_if_neq(Position(world));
        frame.set_if_neq(next_frame);
        heading.set_if_neq(next.heading);
        vertical_velocity.set_if_neq(next.vertical_velocity);
        horizontal_velocity.set_if_neq(next.horizontal_velocity);
        stance.set_if_neq(next.stance);
        traversal.set_if_neq(next.traversal);
        jump.set_if_neq(next.jump);
    }
}

/// A horizontal velocity of a frame in another, turned by `rotation` from the first.
fn turned(velocity: HorizontalVelocity, rotation: Quat) -> HorizontalVelocity {
    HorizontalVelocity((rotation * Vec3::new(velocity.x, 0.0, velocity.y)).xz())
}

/// How high above a player's feet its middle is, which says which car it is in, in meters.
const MIDDLE: Vec3 = Vec3::new(0.0, 0.5, 0.0);

/// Advances a player in a car by `dt` seconds: the rules of [`step`] in the car's frame, where its
/// walls, its floor and its leaves (as open as `doors` says) stand still, with `props` (in its
/// frame too). Nothing else stops it there (see [`train::interior`]).
///
/// `state` holds its feet and its horizontal velocity in the car's frame, its heading in the
/// world, and so does the state returned. Its input's direction is in the car's frame (its client
/// turns it), its aim in the world, as every other rule reads it: where the car is only turns the
/// aim, which only the heading follows, so a passenger's feet never depend on it.
pub fn step_aboard<'a>(
    input: PlayerInput,
    state: PlayerState,
    place: &CarPlace,
    doors: CarDoors,
    props: impl Iterator<Item = Obstacle<'a>> + Clone,
    dt: f32,
) -> PlayerState {
    let turn = place.rotation().inverse();
    let input = input.with_aim(Aim::from_direction(turn * input.aim().direction()));
    let state = PlayerState {
        heading: Heading::new(state.heading.0 - place.yaw),
        ..state
    };
    let obstacles = train::obstacles(CarPlace::default(), doors).chain(props);
    let next = step(input, state, train::interior(), obstacles, dt);
    PlayerState {
        heading: Heading::new(next.heading.0 + place.yaw),
        ..next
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
        let reach = collider_radius(collider) + HEIGHT;
        let is_near = prop.distance_squared(feet) < reach * reach;
        (blocks && is_near).then_some(Obstacle {
            collider,
            position: prop.0,
            orientation: orientation.0,
        })
    })
}

/// Shows where players aim while they aim or use something (see [`Aiming`]), and how far up or
/// down they look (see [`Gaze`]).
fn update_aiming(
    mut players: Query<(
        &ActionState<PlayerInput>,
        &mut Aiming,
        Option<&mut Gaze>,
        Option<&Life>,
    )>,
) {
    for (input, mut aiming, gaze, life) in &mut players {
        let actions = input.0.actions();
        let aims = actions.contains(Actions::AIM) || actions.contains(Actions::USE);
        let alive = life.is_none_or(Life::is_alive);
        aiming.set_if_neq(Aiming((aims && alive).then_some(input.0.aim())));
        if let Some(mut gaze) = gaze
            && alive
        {
            gaze.set_if_neq(Gaze::of(input.0.aim()));
        }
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
/// - Players face where they look (their aim), at once: the game is seen through their eyes, so
///   their body is always under the view, and they never shoot or swing behind their back.
///   Sliding, they face the slide, unless they aim behind it; climbing, the wall, unless they aim
///   or use something.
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
    // Under something low, a crouching or sliding player stays down until there's room.
    let stance = if stance == Stance::Standing
        && state.stance != Stance::Standing
        && !has_room(arena, state.position.0, Stance::Standing, obstacles.clone())
    {
        Stance::Crouching
    } else {
        stance
    };
    let height = body_height(stance);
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
    let mut target = state.position.0 + Vec3::new(velocity.x, vertical_velocity, velocity.y) * dt;
    // A head going up stops under a ceiling, a lintel, a stair above: it doesn't go through it,
    // nor is it pushed aside.
    let mut bumped = false;
    if vertical_velocity > 0.0
        && let Some(ceiling) = arena.ceiling(target.xz(), state.position.0.y, height)
        && target.y + height > ceiling
    {
        target.y = (ceiling - height).max(state.position.0.y);
        bumped = true;
    }
    let moved = arena.clamp_body(target, height);
    let pushed = obstacles::push_out(obstacles.clone(), moved, stance);
    // Obstacles may have pushed the player into a wall or the ground.
    let mut position = if pushed == moved {
        moved
    } else {
        arena.clamp_body(pushed, height)
    };

    if vertical_velocity > 0.0 {
        // Bumping into something overhead ends the jump: the player starts falling.
        if bumped || pushed.y < moved.y - CONTACT_MARGIN {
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
        turn(state.heading, velocity, dt)
    } else {
        input.aim().heading()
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
    // Up a wall, the body faces it, unless the player aims or uses something.
    let actions = input.actions();
    let heading = if actions.contains(Actions::USE) || actions.contains(Actions::AIM) {
        input.aim().heading()
    } else {
        turn(state.heading, climb.direction(), dt)
    };
    PlayerState {
        position: Position(climb.position()),
        heading,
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

/// Whether a player standing in `stance` with its feet at `feet` fits there: nothing of the city
/// nor a heavy prop is in its body.
pub fn has_room<'a>(
    arena: &Arena,
    feet: Vec3,
    stance: Stance,
    obstacles: impl Iterator<Item = Obstacle<'a>>,
) -> bool {
    arena.has_room(feet, body_height(stance)) && !obstacles::overlaps(obstacles, feet, stance)
}

/// Where a player faces after `dt` seconds turning `towards` a direction (on the ground plane).
fn turn(heading: Heading, towards: Vec2, dt: f32) -> Heading {
    if towards == Vec2::ZERO {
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
mod tests;
