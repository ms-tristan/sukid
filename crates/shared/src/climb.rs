//! Climbing: a player moving towards a wall whose top it can reach, and jumping, pulls itself up
//! onto it. It also catches a ledge during a jump, which reaches higher.
//!
//! Finding a ledge is what games usually do, with the movement's own collisions:
//! 1. reach forward, just past the body, and look straight down from as high as a hand reaches
//!    for the first surface (the city's or a heavy prop's): the top of the wall;
//! 2. check that it's a ledge: high enough not to be a step, with nothing above it, and that the
//!    standing body fits all the way up beside the wall and on top of it.
//!
//! Failing that, it looks lower for a ledge under something, where it fits crouching: a window's
//! sill, a car's too, which it climbs onto to go through.
//!
//! The climb then follows a fixed path, up then forward, over a few ticks: a pure function of
//! where it started and where it ends, which the server and the prediction compute alike (see
//! [`crate::player::step`]). Inputs only ask for it; the server finds the ledge itself.

use crate::arena::Arena;
use crate::obstacles::{self, Obstacle};
use crate::player;
use crate::protocol::{Climb, Stance};
use bevy::math::{Vec2, Vec3, Vec3Swizzles};

/// How high above its feet a player reaches for a ledge, in meters: about a raised hand.
pub const REACH: f32 = 2.3;
/// Lower tops are stepped or jumped onto, not climbed onto, in meters.
pub const MIN_HEIGHT: f32 = 0.5;
/// Falling faster than this, a player can't catch a ledge, in meters per second: it would cancel
/// a fall that hurts.
pub const MAX_FALL_SPEED: f32 = 8.0;
/// How far past its body a player looks for the top of a wall, in meters, nearest first: where it
/// puts its hands, and its feet at the end of the climb.
const PROBES: [f32; 3] = [0.2, 0.45, 0.7];
/// Under something, how high it reaches for a ledge, in meters: a crouching body's height apart at
/// most, not to miss an opening. And how far past its body, a thin wall's sill first.
const HANDS_UNDER: [f32; 4] = [REACH, 1.9, 1.5, 1.1];
const PROBES_UNDER: [f32; 4] = [0.04, 0.2, 0.45, 0.7];
/// The movement input must be at least this strong: a player climbs where it goes.
const MIN_INTENT: f32 = 0.3;
/// How long a climb lasts, in ticks: this, plus [`TICKS_PER_METER`] for each meter climbed. About
/// 0.4 s for a low wall, 0.6 s at full reach: the body is felt pulling itself up.
const BASE_TICKS: f32 = 22.0;
const TICKS_PER_METER: f32 = 8.0;
/// The share of the climb spent rising beside the wall; the rest moves onto the top.
const RISE_SHARE: f32 = 0.6;
/// The body is checked this often on the way up, in meters.
const COLUMN_STEP: f32 = 0.5;
/// A body pushed by less than this fits where it is, in meters: it only touches a wall.
const FIT_TOLERANCE: f32 = 1e-3;

/// Whether a player can start a climb: from the ground, or during a jump or a short fall.
pub fn can_grab(grounded: bool, vertical_velocity: f32) -> bool {
    grounded || vertical_velocity > -MAX_FALL_SPEED
}

/// The climb onto the ledge in front of a player with its feet at `feet`, going towards
/// `direction` (the movement input), if there is one within reach.
pub fn find<'a>(
    arena: &Arena,
    feet: Vec3,
    direction: Vec2,
    obstacles: impl Iterator<Item = Obstacle<'a>> + Clone,
) -> Option<Climb> {
    if direction.length() < MIN_INTENT {
        return None;
    }
    let forward = direction.normalize();
    let onto = |hand: f32, probes: &[f32], stance| {
        let ledge = probes.iter().find_map(|probe| {
            let ahead = feet.xz() + forward * (player::RADIUS + probe);
            let hand = Vec3::new(ahead.x, feet.y + hand, ahead.y);
            let top = surface_below(arena, hand, obstacles.clone())?;
            (top >= feet.y + MIN_HEIGHT).then_some(Vec3::new(ahead.x, top, ahead.y))
        })?;
        let rise = ledge.y - feet.y;
        // `ceil` of a rise within reach: a handful of steps.
        let steps = (rise / COLUMN_STEP).ceil() as usize;
        let mut column = (0..=steps).map(|i| feet + Vec3::Y * rise * i as f32 / steps as f32);
        let city = arena.ground(ledge) >= ledge.y;
        let on_top = match stance {
            Stance::Standing => city || obstacles::supports(obstacles.clone(), ledge, stance),
            // Onto nothing of the city but a window's sill: it would get past walls elsewhere. An
            // obstacle's may be too thin to hold it up: it goes on through.
            _ => !city || arena.is_in_an_open_window(ledge),
        };
        let fits = |at: Vec3, stance| {
            let clamped = arena.clamp_body(at, player::body_height(stance));
            clamped.distance_squared(at) < FIT_TOLERANCE * FIT_TOLERANCE
                && !obstacles::overlaps(obstacles.clone(), at, stance)
        };
        (on_top && fits(ledge, stance) && column.all(|at| fits(at, Stance::Standing))).then_some(
            Climb {
                from: feet,
                to: ledge,
                ticks: 0,
                crouching: stance == Stance::Crouching,
            },
        )
    };
    onto(REACH, &PROBES, Stance::Standing).or_else(|| {
        let mut hands = HANDS_UNDER.into_iter();
        hands.find_map(|hand| onto(hand, &PROBES_UNDER, Stance::Crouching))
    })
}

/// The height of the first surface below `point`, the city's or a heavy prop's: `None` if
/// `point` is inside something.
fn surface_below<'a>(
    arena: &Arena,
    point: Vec3,
    obstacles: impl Iterator<Item = Obstacle<'a>>,
) -> Option<f32> {
    let city = arena.surface_below(point)?;
    let props = obstacles::surface_below(obstacles, point, point.y - city).ok()?;
    Some(props.map_or(city, |top| top.max(city)))
}

impl Climb {
    /// How long the climb lasts, in ticks.
    pub fn duration(&self) -> u8 {
        let ticks = BASE_TICKS + TICKS_PER_METER * (self.to.y - self.from.y).max(0.0);
        // `as` saturates: a climb lasts between 1 and 255 ticks, whatever the path.
        (ticks.round() as u8).max(1)
    }

    /// Whether the player is on top.
    pub fn is_over(&self) -> bool {
        self.ticks >= self.duration()
    }

    /// The same climb, a tick later.
    pub fn advanced(self) -> Self {
        Self {
            ticks: self.ticks.saturating_add(1),
            ..self
        }
    }

    /// How far along the climb the player is, from 0 to 1.
    pub fn progress(&self) -> f32 {
        (f32::from(self.ticks) / f32::from(self.duration())).min(1.0)
    }

    /// Where the player's feet are: rising beside the wall, then moving onto its top, each part
    /// starting and ending gently.
    pub fn position(&self) -> Vec3 {
        if self.is_over() {
            return self.to;
        }
        let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
        let progress = self.progress();
        let beside = self.from.with_y(self.to.y);
        if progress < RISE_SHARE {
            self.from.lerp(beside, smooth(progress / RISE_SHARE))
        } else {
            beside.lerp(
                self.to,
                smooth((progress - RISE_SHARE) / (1.0 - RISE_SHARE)),
            )
        }
    }

    /// About where the middle of the ledge's edge is, where the hands hold on: at the height of
    /// the top, and just past the last probe that found nothing. Exact when the player touches
    /// the wall, as it usually does.
    pub fn edge(&self) -> Vec3 {
        let reach = (self.to - self.from).xz().length();
        let ahead = (reach - PROBES[0]).max(player::RADIUS);
        let edge = self.from.xz() + self.direction() * ahead;
        Vec3::new(edge.x, self.to.y, edge.y)
    }

    /// The direction the player climbs towards, on the ground plane.
    pub fn direction(&self) -> Vec2 {
        (self.to - self.from).xz().normalize_or_zero()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::Map;
    use avian3d::prelude::Collider;
    use bevy::math::Quat;

    /// Open, flat ground: the south avenue.
    const START: Vec3 = Vec3::new(2.0, 0.0, 110.0);

    /// A crate `height` tall and 1 m deep, its near side `distance` m in front of `START` (+x).
    fn wall(height: f32, distance: f32) -> (Collider, Vec3) {
        (
            Collider::cuboid(1.0, height, 3.0),
            START + Vec3::new(distance + 0.5, height / 2.0, 0.0),
        )
    }

    fn find_at(walls: &[(Collider, Vec3)], feet: Vec3, direction: Vec2) -> Option<Climb> {
        let obstacles = walls.iter().map(|(collider, position)| Obstacle {
            collider,
            position: *position,
            orientation: Quat::IDENTITY,
        });
        // Open ground: only the walls are in the way.
        let arena = Arena::new(&Map::empty(Vec2::splat(200.0)));
        find(&arena, feet, direction, obstacles)
    }

    #[test]
    fn walls_within_reach_are_climbed_onto() {
        for height in [0.6, 1.2, 2.2] {
            let walls = [wall(height, player::RADIUS)];
            let climb = find_at(&walls, START, Vec2::X).expect("a ledge");
            assert!((climb.to.y - height).abs() < 1e-3, "{height}: {climb:?}");
            // On top, past the edge.
            assert!(climb.to.x > START.x + player::RADIUS, "{climb:?}");
            assert_eq!(climb.from, START);
        }
    }

    #[test]
    fn steps_and_high_walls_are_not_climbed() {
        let low = [wall(0.4, player::RADIUS)];
        assert_eq!(find_at(&low, START, Vec2::X), None);
        let high = [wall(3.0, player::RADIUS)];
        assert_eq!(find_at(&high, START, Vec2::X), None);
        // During a jump, the high wall is within reach.
        assert!(find_at(&high, START + Vec3::Y, Vec2::X).is_some());
    }

    #[test]
    fn players_climb_where_they_go_and_only_near_walls() {
        let walls = [wall(1.2, player::RADIUS)];
        assert_eq!(find_at(&walls, START, Vec2::ZERO), None);
        assert_eq!(find_at(&walls, START, Vec2::NEG_X), None);
        let far = [wall(1.2, 2.0)];
        assert_eq!(find_at(&far, START, Vec2::X), None);
    }

    #[test]
    fn ledges_without_room_on_top_are_not_climbed() {
        // A beam over the wall, out of reach.
        let under = |beam: f32| {
            let beam = Vec3::new(player::RADIUS + 0.5, beam + 0.5, 0.0);
            let walls = [
                wall(1.2, player::RADIUS),
                (Collider::cuboid(1.0, 1.0, 3.0), START + beam),
            ];
            find_at(&walls, START, Vec2::X).map(|climb| climb.crouching)
        };
        assert_eq!(under(1.2 + player::HEIGHT + 0.1), Some(false));
        // Too low to stand under: crouching.
        assert_eq!(under(1.2 + player::CROUCH_HEIGHT + 0.1), Some(true));
        assert_eq!(under(1.2 + player::CROUCH_HEIGHT - 0.1), None);
    }

    #[test]
    fn climbs_rise_then_move_onto_the_top() {
        let walls = [wall(1.2, player::RADIUS)];
        let mut climb = find_at(&walls, START, Vec2::X).unwrap();
        let mut previous = climb.position();
        assert_eq!(previous, START);
        let duration = climb.duration();
        assert!((20..40).contains(&duration), "{duration} ticks");
        while !climb.is_over() {
            climb = climb.advanced();
            let position = climb.position();
            assert!(position.y >= previous.y && position.x >= previous.x);
            // Beside the wall until the feet are at its top.
            if position.y < climb.to.y - 1e-3 {
                assert_eq!(position.x, START.x);
            }
            previous = position;
        }
        assert_eq!(previous, climb.to);
        assert_eq!(climb.direction(), Vec2::X);
        // The hands hold the top of the wall, at its edge.
        let edge = climb.edge();
        assert!((edge.x - (START.x + player::RADIUS)).abs() < 1e-4, "{edge}");
        assert!((edge.y - 1.2).abs() < 1e-4, "{edge}");
    }
}
