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
const MIN_STANDABLE_NORMAL: f32 = 0.7;
/// How far a player can be pushed out of obstacles in a tick, in meters. It's more than players
/// move, so they never enter obstacles, but an obstacle landing on one doesn't teleport it.
const MAX_PUSH: f32 = 0.2;
/// Leaving an obstacle may push a player into another one: try again a few times.
const MAX_PUSHES: usize = 4;

/// The body of a player, a capsule centered on the origin.
static STANDING_BODY: LazyLock<Collider> = LazyLock::new(|| body(Stance::Standing));
static CROUCHING_BODY: LazyLock<Collider> = LazyLock::new(|| body(Stance::Crouching));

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
    };
    (body, feet + Vec3::Y * player::body_height(stance) / 2.0)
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

/// Moves a player out of the obstacles it's in. Returns where its feet end up.
pub fn push_out<'a>(
    obstacles: impl Iterator<Item = Obstacle<'a>> + Clone,
    feet: Vec3,
    stance: Stance,
) -> Vec3 {
    let mut pushed = feet;
    for _ in 0..MAX_PUSHES {
        // The deepest contact first, whatever the order of the obstacles.
        let deepest = obstacles
            .clone()
            .filter_map(|obstacle| obstacle.contact(pushed, stance, 0.0))
            .filter(|contact| contact.penetration > 0.0)
            .max_by(|a, b| a.penetration.total_cmp(&b.penetration));
        let Some(contact) = deepest else {
            break;
        };
        pushed += contact.normal * contact.penetration;
    }
    feet + (pushed - feet).clamp_length_max(MAX_PUSH)
}
