//! The doors of the map: the server hangs one in each doorway the arena lists, opens and closes
//! them for the players who use them (see [`crate::items`]), and swings them, never through a
//! body in their way. A player the leaf can push aside into free room doesn't stop it: the
//! movement rules push it out (gates open outwards, towards whoever opens them). Its handle turns
//! before it swings. A locked door doesn't open: it rattles.
//!
//! A door is a kinematic body of the physics simulation, so props bump into it; players and
//! creatures meet it through the movement rules (see [`sukid_shared::doors`]).

use avian3d::prelude::{Position as BodyPosition, RigidBody, Rotation as BodyRotation};
use bevy::prelude::*;
use lightyear::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::doors::{CLOSED, Door, DoorSwing, DoorTries, Doorway};
use sukid_shared::life::Life;
use sukid_shared::obstacles::{self, CONTACT_MARGIN};
use sukid_shared::player::{self, PlayerMovementSystems};
use sukid_shared::protocol::{Position, Stance};

/// Where the server swings a door to, once its handle has turned: in how long, in seconds.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Opening {
    pub(crate) target: f32,
    latch: f32,
}

impl Opening {
    /// Swings `doorway` open away from `from`, locked or not.
    pub(crate) fn swing(&mut self, doorway: &Doorway, from: Vec3) {
        self.target = doorway.opening_from(from);
    }
}

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(
        PreUpdate,
        hang_doors.run_if(resource_exists_and_changed::<Arena>),
    );
    app.add_systems(FixedUpdate, swing_doors.after(PlayerMovementSystems));
}

/// One entity per doorway of the arena, closed.
fn hang_doors(arena: Res<Arena>, doors: Query<Entity, With<Door>>, mut commands: Commands) {
    for door in &doors {
        commands.entity(door).despawn();
    }
    for (index, doorway) in arena.doors().iter().enumerate() {
        let Ok(index) = u16::try_from(index) else {
            warn!("the map has more doors than the game can tell apart: the last ones stay open");
            break;
        };
        commands.spawn((
            Name::new("Door"),
            Door(index),
            DoorTries(0),
            hung(doorway, 0.0),
            Replicate::to_clients(NetworkTarget::All),
            InterpolationTarget::to_clients(NetworkTarget::All),
            RigidBody::Kinematic,
            doorway.style.collider().clone(),
        ));
    }
}

/// A door's leaf at a swing, staying there.
pub(crate) fn hung(doorway: &Doorway, swing: f32) -> impl Bundle + use<> {
    let (middle, rotation) = doorway.leaf(swing);
    let opening = Opening {
        target: swing,
        latch: 0.0,
    };
    (
        DoorSwing(swing),
        opening,
        BodyPosition(middle),
        BodyRotation(rotation),
    )
}

/// What a player using a door does to it: turns its handle and opens it away from `from` (its eyes) if it
/// is closed, closes it otherwise. A locked door rattles instead.
pub(crate) fn use_door(
    doorway: &Doorway,
    swing: DoorSwing,
    opening: &mut Opening,
    tries: &mut DoorTries,
    from: Vec3,
) {
    let is_shut = swing.0.abs() < CLOSED && opening.target == 0.0;
    if doorway.locked || is_shut {
        tries.0 = tries.0.wrapping_add(1);
    }
    if doorway.locked {
        return;
    }
    if is_shut {
        opening.swing(doorway, from);
        opening.latch = doorway.style.latch();
    } else {
        opening.target = 0.0;
    }
}

/// Swings every door towards where it goes, unless a living body is in the way.
fn swing_doors(
    time: Res<Time<Fixed>>,
    arena: Res<Arena>,
    mut doors: Query<(
        &Door,
        &mut Opening,
        &mut DoorSwing,
        &mut BodyPosition,
        &mut BodyRotation,
    )>,
    bodies: Query<(&Position, Option<&Stance>, &Life), Without<Door>>,
) {
    let dt = time.delta_secs();
    for (door, mut opening, mut swing, mut body_position, mut body_rotation) in &mut doors {
        if swing.0 == opening.target {
            continue;
        }
        if swing.0 == 0.0 && opening.latch > 0.0 {
            opening.latch -= dt;
            continue;
        }
        let Some(doorway) = arena.doors().get(usize::from(door.0)) else {
            continue;
        };
        let next = doorway.swung(swing.0, opening.target, dt);
        // How deep the leaf is in the bodies around it that it can't push aside, at a swing: it
        // must not go deeper.
        let depth = |swing: f32| {
            let leaf = doorway.obstacle(swing);
            bodies
                .iter()
                .filter(|(feet, _, life)| life.is_alive() && doorway.is_near(feet.0))
                .filter(|(feet, stance, _)| {
                    stance.is_none_or(|&stance| !pushed_aside(&arena, &leaf, feet.0, stance))
                })
                .filter_map(|(feet, stance, _)| {
                    let stance = stance.copied().unwrap_or_default();
                    let (body, center) = obstacles::player_body(feet.0, stance);
                    leaf.touch(body, center, 0.0)
                })
                .map(|contact| contact.penetration)
                .fold(0.0_f32, f32::max)
        };
        let blocked = depth(next) > CONTACT_MARGIN.max(depth(swing.0) + 1e-4);
        if blocked {
            continue;
        }
        swing.0 = next;
        let (middle, rotation) = doorway.leaf(next);
        body_position.0 = middle;
        body_rotation.0 = rotation;
    }
}

/// Whether a player with its feet at `feet` can be pushed out of `leaf` into free room: the
/// movement rules then push it (see [`obstacles::push_out`]); against a wall, it stops the door.
fn pushed_aside(arena: &Arena, leaf: &obstacles::Obstacle, feet: Vec3, stance: Stance) -> bool {
    let pushed = obstacles::push_out(core::iter::once(*leaf), feet, stance);
    let height = player::body_height(stance);
    arena.clamp_body(pushed, height).distance(pushed) < CONTACT_MARGIN
        && !obstacles::overlaps(core::iter::once(*leaf), pushed, stance)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sukid_shared::doors::DoorStyle;

    fn doorway(locked: bool) -> Doorway {
        Doorway {
            hinge: Vec3::ZERO,
            yaw: 0.0,
            style: DoorStyle::Flat,
            locked,
            reverse: false,
        }
    }

    #[test]
    fn using_a_door_opens_it_away_then_closes_it() {
        let door = doorway(false);
        let (mut opening, mut tries) = (Opening::default(), DoorTries(0));
        let eye = Vec3::new(0.4, 1.6, 1.0);
        use_door(&door, DoorSwing(0.0), &mut opening, &mut tries, eye);
        assert!(opening.target > 0.0 && opening.latch > 0.0);
        use_door(&door, DoorSwing(0.5), &mut opening, &mut tries, eye);
        assert_eq!(opening.target, 0.0);
        // Its handle turned once: nobody turns it to shut it.
        assert_eq!(tries.0, 1);
    }

    #[test]
    fn a_locked_door_only_rattles() {
        let door = doorway(true);
        let (mut opening, mut tries) = (Opening::default(), DoorTries(0));
        for _ in 0..3 {
            use_door(&door, DoorSwing(0.0), &mut opening, &mut tries, Vec3::Z);
        }
        assert_eq!(opening.target, 0.0);
        assert_eq!(tries.0, 3);
    }
}
