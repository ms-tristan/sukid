//! Sliding: a running player who crouches drops low and slides on, feet first, until friction
//! stops it. Slopes push it downhill, and on one steep enough a crouching player slides without
//! having to run first.
//!
//! Part of the movement rules (see [`crate::player::step`]): deterministic, like them.

use crate::player::{GRAVITY, RUN_SPEED, WALK_SPEED};
use bevy::math::{Vec2, Vec3};

/// A player must be moving at least this fast to start a slide on flat ground, in meters per
/// second: faster than walking, so only a run turns into a slide.
pub const MIN_START_SPEED: f32 = (WALK_SPEED + RUN_SPEED) / 2.0;
/// The speed a slide gains when it starts, in meters per second: the push of dropping into it.
const START_BOOST: f32 = 2.0;
/// No slide goes faster, in meters per second, however long the slope.
pub const MAX_SPEED: f32 = 16.0;
/// How fast friction slows a slide down, in meters per second squared. From a run, a slide on
/// flat ground lasts about 1.5 s and covers about 9 m.
pub const FRICTION: f32 = 8.0;
/// A slide slower than this stops, in meters per second.
pub const STOP_SPEED: f32 = 2.5;
/// How fast a slide turns towards the movement input, in radians per second: a little steering,
/// not a turn.
const STEERING: f32 = 1.5;

/// How fast gravity pulls a player downhill on ground facing `normal`, on the ground plane, in
/// meters per second squared.
///
/// Along a slope of angle θ, gravity pulls with `g sin θ`, of which `cos θ` is horizontal: with a
/// unit normal, that is `g × n.y × n.xz`. The movement keeps players on the ground, so the
/// horizontal part is the one that matters.
pub fn downhill(normal: Vec3) -> Vec2 {
    GRAVITY * normal.y * Vec2::new(normal.x, normal.z)
}

/// Whether ground facing `normal` is steep enough for gravity to beat friction: a slide on it
/// speeds up, and a crouching player slides down it from standing still.
pub fn is_steep(normal: Vec3) -> bool {
    downhill(normal).length() > FRICTION
}

/// The velocity a slide starts with, on the ground facing `normal`, for a player that was moving
/// at `velocity` and just crouched (`just_crouched`), or that crouches on steep ground. `None`
/// if it doesn't slide.
pub fn start(velocity: Vec2, normal: Vec3, just_crouched: bool) -> Option<Vec2> {
    let speed = velocity.length();
    if just_crouched && speed >= MIN_START_SPEED {
        Some(velocity / speed * (speed + START_BOOST).min(MAX_SPEED))
    } else if is_steep(normal) {
        Some(velocity)
    } else {
        None
    }
}

/// The velocity of a slide after `dt` seconds on the ground facing `normal`, steered towards
/// `direction` (the movement input). `None` once it has stopped.
pub fn glide(velocity: Vec2, direction: Vec2, normal: Vec3, dt: f32) -> Option<Vec2> {
    let steered = match (velocity.try_normalize(), direction.try_normalize()) {
        (Some(heading), Some(wanted)) => {
            let angle = heading
                .angle_to(wanted)
                .clamp(-STEERING * dt, STEERING * dt);
            Vec2::from_angle(angle).rotate(velocity)
        }
        _ => velocity,
    };
    let pulled = steered + downhill(normal) * dt;
    // Friction slows the slide down, but never sends it back.
    let speed = pulled.length();
    let slowed = pulled * ((speed - FRICTION * dt).max(0.0) / speed.max(f32::EPSILON));
    let keeps_going = slowed.length() >= STOP_SPEED || is_steep(normal);
    keeps_going.then(|| slowed.clamp_length_max(MAX_SPEED))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 64.0;

    /// Ground rising towards +x with a slope of `degrees`.
    fn slope(degrees: f32) -> Vec3 {
        let (sin, cos) = degrees.to_radians().sin_cos();
        Vec3::new(-sin, cos, 0.0)
    }

    /// Slides from `velocity` until it stops, at most `seconds` long. Returns the distance covered
    /// and the time it took.
    fn slide(velocity: Vec2, normal: Vec3, seconds: f32) -> (f32, f32) {
        let (mut velocity, mut distance, mut time) = (velocity, 0.0, 0.0);
        while let Some(next) = glide(velocity, Vec2::ZERO, normal, DT) {
            velocity = next;
            distance += velocity.length() * DT;
            time += DT;
            if time >= seconds {
                break;
            }
        }
        (distance, time)
    }

    #[test]
    fn only_running_starts_a_slide_on_flat_ground() {
        let flat = Vec3::Y;
        assert_eq!(start(Vec2::X * WALK_SPEED, flat, true), None);
        let started = start(Vec2::X * RUN_SPEED, flat, true).unwrap();
        assert!((started.length() - RUN_SPEED - START_BOOST).abs() < 1e-4);
        assert!(started.normalize().distance(Vec2::X) < 1e-6);
        // Crouching for a while isn't crouching now.
        assert_eq!(start(Vec2::X * RUN_SPEED, flat, false), None);
    }

    #[test]
    fn a_slide_from_a_run_covers_a_few_meters() {
        let velocity = start(Vec2::X * RUN_SPEED, Vec3::Y, true).unwrap();
        let (distance, time) = slide(velocity, Vec3::Y, 10.0);
        assert!((7.0..10.0).contains(&distance), "{distance} m");
        assert!((1.0..2.0).contains(&time), "{time} s");
    }

    #[test]
    fn gentle_slopes_need_a_run_and_steep_ones_do_not() {
        assert!(!is_steep(slope(12.0)));
        assert_eq!(start(Vec2::ZERO, slope(12.0), true), None);
        assert!(is_steep(slope(32.0)));
        assert_eq!(start(Vec2::ZERO, slope(32.0), false), Some(Vec2::ZERO));
        // From standing still, the slope pulls the player downhill, and on and on.
        let (distance, time) = slide(Vec2::ZERO, slope(32.0), 3.0);
        assert!(time >= 3.0 && distance > 5.0, "{distance} m in {time} s");
    }

    #[test]
    fn slopes_make_slides_longer_downhill_and_shorter_uphill() {
        let gentle = slope(12.0);
        let (flat, _) = slide(Vec2::X * 12.0, Vec3::Y, 10.0);
        let (uphill, _) = slide(Vec2::X * 12.0, gentle, 10.0);
        let (downhill, _) = slide(Vec2::NEG_X * 12.0, gentle, 10.0);
        assert!(
            uphill < flat && flat < downhill,
            "{uphill} < {flat} < {downhill}"
        );
    }

    #[test]
    fn slides_never_exceed_their_top_speed_nor_turn_sharply() {
        // Down a steep slope, the ground rising towards +x.
        let mut velocity = Vec2::NEG_X * MAX_SPEED;
        for _ in 0..64 {
            velocity = glide(velocity, Vec2::ZERO, slope(45.0), DT).unwrap();
            assert!(velocity.length() <= MAX_SPEED + 1e-4);
        }
        let mut velocity = Vec2::X * 12.0;
        for _ in 0..64 {
            velocity = glide(velocity, Vec2::Y, Vec3::Y, DT).unwrap();
        }
        // A second of steering toward +y turns it by about STEERING radians, not a quarter turn.
        let turned = Vec2::X.angle_to(velocity.normalize());
        assert!(turned > 0.5 && turned < 1.2 * STEERING, "{turned} rad");
    }
}
