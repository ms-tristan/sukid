//! Collisions between the body of a player and the props it can't walk through.
//!
//! Like the rest of the movement rules, this runs on the server and in client-side prediction: it
//! must not depend on the order of the obstacles, which differs between the two.

use crate::player;
use crate::protocol::Stance;
use avian3d::collision::collider::contact_query;
use avian3d::prelude::Collider;
use bevy::prelude::*;
use std::sync::LazyLock;

/// A body this close to a surface touches it, in meters.
pub const CONTACT_MARGIN: f32 = 0.01;
/// Players can stand on surfaces whose normal goes up at least this much (45°).
pub const MIN_STANDABLE_NORMAL: f32 = 0.7;
/// How much wall a shot goes through, in meters, along its way: a car's side, a partition, not a
/// building's wall.
pub const PIERCED: f32 = 0.2;
/// How far a player can be pushed out of obstacles in a tick, in meters. It's more than players
/// move, so they never enter obstacles, but an obstacle landing on one doesn't teleport it.
const MAX_PUSH: f32 = 0.2;
/// Leaving an obstacle may push a player into another one: try again a few times.
const MAX_PUSHES: usize = 4;

/// The body of a player, a capsule centered on the origin.
static STANDING_BODY: LazyLock<Collider> = LazyLock::new(|| body(Stance::Standing));
static CROUCHING_BODY: LazyLock<Collider> = LazyLock::new(|| body(Stance::Crouching));
static SLIDING_BODY: LazyLock<Collider> = LazyLock::new(|| body(Stance::Sliding));

fn body(stance: Stance) -> Collider {
    Collider::capsule(
        player::RADIUS,
        player::body_height(stance) - 2.0 * player::RADIUS,
    )
}

/// The collision shape of a player, and where it's centered when the player's feet are at `feet`.
pub fn player_body(feet: Vec3, stance: Stance) -> (&'static Collider, Vec3) {
    let body: &'static Collider = match stance {
        Stance::Standing => &STANDING_BODY,
        Stance::Crouching => &CROUCHING_BODY,
        Stance::Sliding => &SLIDING_BODY,
    };
    (body, feet + Vec3::Y * player::body_height(stance) / 2.0)
}

/// How far along the line from `origin` along `direction` (a unit vector) the body of a player
/// with its feet at `feet` is, up to `range`; with `radius`, how far a ball of that radius thrown
/// along the line goes before it touches the body.
///
/// The server judges hits with it, and clients aim with it: both must agree.
pub fn cast_body(
    feet: Vec3,
    stance: Stance,
    origin: Vec3,
    direction: Vec3,
    range: f32,
    radius: f32,
) -> Option<f32> {
    let (body, center) = player_body(feet, stance);
    cast_capsule(body, center, origin, direction, range, radius)
}

/// How far along the line from `origin` along `direction` (a unit vector) an upright `body`
/// centered on `center` is, up to `range`; with `radius`, how far a ball of that radius thrown
/// along the line goes before it touches the body.
pub fn cast_capsule(
    body: &Collider,
    center: Vec3,
    origin: Vec3,
    direction: Vec3,
    range: f32,
    radius: f32,
) -> Option<f32> {
    if radius > 0.0 {
        // Only fails for unsupported shapes, and balls support capsules.
        contact_query::time_of_impact(
            &Collider::sphere(radius),
            origin,
            Quat::IDENTITY,
            direction,
            body,
            center,
            Quat::IDENTITY,
            Vec3::ZERO,
            range,
        )
        .ok()
        .flatten()
        .map(|hit| hit.time_of_impact)
    } else {
        body.cast_ray(center, Quat::IDENTITY, origin, direction, range, true)
            .map(|(distance, _)| distance)
    }
}

/// Something solid, besides the city itself (see [`crate::arena`]).
#[derive(Clone, Copy, Debug)]
pub struct Obstacle<'a> {
    pub collider: &'a Collider,
    pub position: Vec3,
    pub orientation: Quat,
}

/// Where a player touches an obstacle.
#[derive(Clone, Copy, Debug)]
pub struct BodyContact {
    /// From the obstacle towards the player.
    pub normal: Vec3,
    /// How deep the player is inside the obstacle, in meters (negative when it's only close).
    pub penetration: f32,
}

impl Obstacle<'_> {
    /// How a player at `feet` touches the obstacle, if they're within `margin` meters.
    pub fn contact(&self, feet: Vec3, stance: Stance, margin: f32) -> Option<BodyContact> {
        let (body, center) = player_body(feet, stance);
        self.touch(body, center, margin)
    }

    /// How an upright `body` centered on `center` touches the obstacle, if they're within
    /// `margin` meters.
    pub fn touch(&self, body: &Collider, center: Vec3, margin: f32) -> Option<BodyContact> {
        let contact = contact_query::contact(
            body,
            center,
            Quat::IDENTITY,
            self.collider,
            self.position,
            self.orientation,
            margin,
        )
        // Only fails for unsupported shapes, and capsules support all of ours.
        .ok()
        .flatten()?;
        Some(BodyContact {
            // The body isn't rotated: its local space has the axes of the world.
            normal: -contact.local_normal1,
            penetration: contact.penetration,
        })
    }
}

/// Whether a player at `feet` stands on an obstacle.
pub fn supports<'a>(
    obstacles: impl Iterator<Item = Obstacle<'a>>,
    feet: Vec3,
    stance: Stance,
) -> bool {
    obstacles
        .filter_map(|obstacle| obstacle.contact(feet, stance, CONTACT_MARGIN))
        .any(|contact| contact.normal.y >= MIN_STANDABLE_NORMAL)
}

/// Which way the steepest obstacle a player at `feet` stands on faces, if it stands on one.
///
/// The steepest, whatever the order of the obstacles: a slope wins over a flat top it touches at
/// the same time.
pub fn ground_normal<'a>(
    obstacles: impl Iterator<Item = Obstacle<'a>>,
    feet: Vec3,
    stance: Stance,
) -> Option<Vec3> {
    obstacles
        .filter_map(|obstacle| obstacle.contact(feet, stance, CONTACT_MARGIN))
        .map(|contact| contact.normal)
        .filter(|normal| normal.y >= MIN_STANDABLE_NORMAL)
        // Equally steep, the order of the components decides.
        .min_by(|a, b| {
            (a.y.total_cmp(&b.y))
                .then(a.x.total_cmp(&b.x))
                .then(a.z.total_cmp(&b.z))
        })
}

/// The height of the first standable top of an obstacle met going straight down from `point`,
/// at most `depth` meters below it. `Err` if `point` is inside an obstacle: there is no surface to
/// reach there.
pub fn surface_below<'a>(
    obstacles: impl Iterator<Item = Obstacle<'a>>,
    point: Vec3,
    depth: f32,
) -> Result<Option<f32>, Inside> {
    let mut surface = None::<f32>;
    for obstacle in obstacles {
        // Solid: a line starting inside the obstacle stops at once.
        let hit = obstacle.collider.cast_ray(
            obstacle.position,
            obstacle.orientation,
            point,
            Vec3::NEG_Y,
            depth,
            true,
        );
        match hit {
            Some((0.0, _)) => return Err(Inside),
            Some((distance, normal)) if normal.y >= MIN_STANDABLE_NORMAL => {
                let top = point.y - distance;
                surface = Some(surface.map_or(top, |highest| highest.max(top)));
            }
            _ => {}
        }
    }
    Ok(surface)
}

/// A point is inside an obstacle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inside;

/// Whether a player at `feet` would be inside an obstacle, deeper than touching it.
pub fn overlaps<'a>(
    mut obstacles: impl Iterator<Item = Obstacle<'a>>,
    feet: Vec3,
    stance: Stance,
) -> bool {
    obstacles.any(|obstacle| {
        obstacle
            .contact(feet, stance, 0.0)
            .is_some_and(|contact| contact.penetration > CONTACT_MARGIN)
    })
}

/// Moves a player out of the obstacles it's in. Returns where its feet end up.
pub fn push_out<'a>(
    obstacles: impl Iterator<Item = Obstacle<'a>> + Clone,
    feet: Vec3,
    stance: Stance,
) -> Vec3 {
    push_body_out(obstacles, feet, |feet| player_body(feet, stance))
}

/// Moves any upright body out of the obstacles it's in: `body` gives its shape and its center for
/// feet somewhere. Returns where its feet end up.
pub fn push_body_out<'a, 'b>(
    obstacles: impl Iterator<Item = Obstacle<'a>> + Clone,
    feet: Vec3,
    body: impl Fn(Vec3) -> (&'b Collider, Vec3),
) -> Vec3 {
    let mut pushed = feet;
    for _ in 0..MAX_PUSHES {
        let (shape, center) = body(pushed);
        // The deepest contact first, whatever the order of the obstacles.
        let deepest = obstacles
            .clone()
            .filter_map(|obstacle| obstacle.touch(shape, center, 0.0))
            .filter(|contact| contact.penetration > 0.0)
            .max_by(|a, b| a.penetration.total_cmp(&b.penetration));
        let Some(contact) = deepest else {
            break;
        };
        pushed += contact.normal * contact.penetration;
    }
    feet + (pushed - feet).clamp_length_max(MAX_PUSH)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_and_swings_meet_bodies() {
        let feet = Vec3::new(0.0, 0.0, -5.0);
        let eye = player::eye_position(Vec3::ZERO, Stance::Standing);
        let chest = Vec3::Y * player::HEIGHT / 2.0;
        let shot = cast_body(feet, Stance::Standing, chest, Vec3::NEG_Z, 60.0, 0.0).unwrap();
        assert!((shot - (5.0 - player::RADIUS)).abs() < 1e-3, "{shot}");
        // Over the head of a crouching player, a shot misses, and a swing too short reaches nothing.
        assert_eq!(
            cast_body(feet, Stance::Crouching, eye, Vec3::NEG_Z, 60.0, 0.0),
            None
        );
        assert_eq!(
            cast_body(feet, Stance::Standing, eye, Vec3::NEG_Z, 2.6, 0.3),
            None
        );
        // A swing is wider than a shot.
        let beside = Vec3::new(0.5, 0.0, -2.0);
        assert_eq!(
            cast_body(beside, Stance::Standing, eye, Vec3::NEG_Z, 2.6, 0.0),
            None
        );
        assert!(cast_body(beside, Stance::Standing, eye, Vec3::NEG_Z, 2.6, 0.3).is_some());
    }
}
