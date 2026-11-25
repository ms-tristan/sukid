//! What players do with items: picking them up, throwing them back, and the effect of using them.
//!
//! None of it is predicted by clients, as it depends on props, which only the server simulates.

use crate::players::{JustPressed, Motion, PlayerActionSystems};
use crate::props::PropSpawn;
use avian3d::prelude::{Forces, WriteRigidBodyForces};
use bevy::math::ops;
use bevy::prelude::*;
use core::f32::consts::TAU;
use lightyear::prelude::LocalTimeline;
use lightyear::prelude::input::native::ActionState;
use sukid_shared::arena::{self, HALF_EXTENT};
use sukid_shared::inventory::{Inventory, SelectedSlot};
use sukid_shared::items::{ItemKind, LastUse};
use sukid_shared::player;
use sukid_shared::props::{Grabbed, PropCaster, PropKind};
use sukid_shared::protocol::{Actions, PlayerId, PlayerInput, Position, Stance};

/// How fast items are thrown, in meters per second, besides the player's own speed.
const THROW_SPEED: f32 = 7.0;
/// Thrown items spin a little, in radians per second.
const THROW_SPIN: f32 = 4.0;
/// Where thrown items appear: this far from the player's eyes, and this much lower.
const THROW_DISTANCE: f32 = 0.6;
const THROW_DROP: f32 = 0.3;
/// How far thrown items appear from a wall the player faces, in meters.
const THROW_CLEARANCE: f32 = 0.4;
/// How fast the items of a player who leaves spread around it, in meters per second.
const SCATTER_SPEED: f32 = 1.5;
/// A hit never changes the speed of a prop by more than this, in meters per second, however light.
const MAX_HIT_SPEED: f32 = 14.0;

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(
        FixedUpdate,
        (pick_up_items, throw_items, hit_props)
            .chain()
            .in_set(PlayerActionSystems),
    );
    app.add_observer(drop_items_of_leaving_players);
}

fn pick_up_items(
    mut players: Query<(
        &PlayerId,
        &JustPressed,
        &ActionState<PlayerInput>,
        &Position,
        &Stance,
        &SelectedSlot,
        &mut Inventory,
    )>,
    caster: PropCaster,
    grabbed: Query<&Grabbed>,
    mut commands: Commands,
) {
    // Despawning is deferred: two players must not pick up the same item on the same tick.
    let mut taken = Vec::new();
    for (id, pressed, input, feet, stance, selected, mut inventory) in &mut players {
        if !pressed.contains(Actions::PICK_UP) {
            continue;
        }
        let eye = player::eye_position(feet.0, *stance);
        let Some(hit) = caster.target(eye, input.0.aim()) else {
            continue;
        };
        let Some(item) = hit.kind.item() else {
            continue;
        };
        let held_by_another = grabbed
            .get(hit.entity)
            .is_ok_and(|grabbed| grabbed.by != id.0);
        if held_by_another || taken.contains(&hit.entity) {
            continue;
        }
        // A full inventory isn't accessed mutably: it would count as changed, and be re-sent.
        if inventory.free_slot(selected.0).is_some() && inventory.insert(item, selected.0) {
            taken.push(hit.entity);
            commands.entity(hit.entity).despawn();
        }
    }
}

fn throw_items(
    mut players: Query<(
        &JustPressed,
        &ActionState<PlayerInput>,
        &Position,
        &Stance,
        &Motion,
        &SelectedSlot,
        &mut Inventory,
    )>,
    mut commands: Commands,
) {
    for (pressed, input, feet, stance, motion, selected, mut inventory) in &mut players {
        // Likewise, throwing nothing doesn't access the inventory mutably.
        if !pressed.contains(Actions::THROW) || inventory.get(selected.0).is_none() {
            continue;
        }
        let Some(item) = inventory.take(selected.0) else {
            continue;
        };
        let direction = input.0.aim().direction();
        let eye = player::eye_position(feet.0, *stance);
        let from = throw_origin(eye, direction);
        commands.spawn(
            PropSpawn {
                orientation: input.0.aim().heading().to_quat(),
                velocity: motion.velocity + direction * THROW_SPEED,
                angular_velocity: input.0.aim().heading().to_quat() * Vec3::NEG_X * THROW_SPIN,
                ..item_spawn(item, from)
            }
            .bundle(),
        );
    }
}

/// Where a thrown item appears: in front of the player, but not inside a wall.
fn throw_origin(eye: Vec3, direction: Vec3) -> Vec3 {
    let distance = arena::raycast(eye, direction, THROW_DISTANCE + THROW_CLEARANCE)
        .map_or(THROW_DISTANCE, |wall| (wall - THROW_CLEARANCE).max(0.0));
    eye + direction * distance - Vec3::Y * THROW_DROP
}

/// Applies the uses that started on this tick (see [`sukid_shared::items::ItemSystems`]).
fn hit_props(
    timeline: Res<LocalTimeline>,
    players: Query<(&LastUse, &Position, &Stance)>,
    caster: PropCaster,
    mut bodies: Query<Forces>,
) {
    for (last_use, feet, stance) in &players {
        let Some(item_use) = last_use.0.filter(|last| last.tick == timeline.tick()) else {
            continue;
        };
        let usage = item_use.item.definition().usage;
        let eye = player::eye_position(feet.0, *stance);
        let direction = item_use.aim.direction();
        let Some(hit) = caster.cast(eye, direction, usage.range, usage.radius) else {
            continue;
        };
        if let Ok(mut forces) = bodies.get_mut(hit.entity) {
            let impulse = hit_impulse(usage.impulse, hit.kind.definition().mass);
            let point = eye + direction * hit.distance;
            forces.apply_linear_impulse_at_point(direction * impulse, point);
        }
    }
}

/// How hard a hit pushes a prop, so that light ones don't fly away at absurd speeds.
fn hit_impulse(impulse: f32, mass: f32) -> f32 {
    impulse.min(mass * MAX_HIT_SPEED)
}

/// Players drop everything they carry when they leave.
fn drop_items_of_leaving_players(
    trigger: On<Remove<Inventory>>,
    players: Query<(&Inventory, &Position)>,
    mut commands: Commands,
) {
    let Ok((inventory, feet)) = players.get(trigger.entity) else {
        return;
    };
    let count = inventory.items().count().max(1) as f32;
    for (index, item) in inventory.items().enumerate() {
        let (sin, cos) = ops::sin_cos(index as f32 / count * TAU);
        let outwards = Vec3::new(cos, 0.0, sin);
        let from = feet.0 + outwards * player::RADIUS + Vec3::Y * player::HEIGHT / 2.0;
        commands.spawn(
            PropSpawn {
                velocity: outwards * SCATTER_SPEED,
                ..item_spawn(item, from)
            }
            .bundle(),
        );
    }
}

/// An item appearing around `position`, inside the city and above the ground.
fn item_spawn(item: ItemKind, position: Vec3) -> PropSpawn {
    let kind = PropKind::Item(item);
    let radius = kind.definition().shape.bounding_radius();
    let limit = HALF_EXTENT - Vec2::splat(radius);
    let position = Vec3::new(
        position.x.clamp(-limit.x, limit.x),
        position.y,
        position.z.clamp(-limit.y, limit.y),
    );
    let lowest = arena::ground(position) + radius;
    PropSpawn::new(kind, position.with_y(position.y.max(lowest)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hits_move_heavy_props_less() {
        let impulse = ItemKind::Hammer.definition().usage.impulse;
        let speeds = [PropKind::Crate, PropKind::HeavyCrate, PropKind::SteelBlock].map(|kind| {
            let mass = kind.definition().mass;
            hit_impulse(impulse, mass) / mass
        });
        assert!(speeds.is_sorted_by(|a, b| a > b), "{speeds:?}");
        assert!(speeds[0] <= MAX_HIT_SPEED);
        assert!(speeds[2] > 0.5, "{speeds:?}");
    }

    #[test]
    fn items_appear_inside_the_city() {
        for item in ItemKind::ALL {
            let spawn = item_spawn(item, Vec3::new(1e3, -5.0, -1e3));
            let radius = spawn.kind.definition().shape.bounding_radius();
            assert!(spawn.position.x + radius <= HALF_EXTENT.x);
            assert!(spawn.position.z - radius >= -HALF_EXTENT.y);
            assert!(spawn.position.y >= radius);
        }
    }

    #[test]
    fn items_are_not_thrown_into_walls() {
        let throw_length = |eye: Vec3, direction: Vec3| {
            (throw_origin(eye, direction) + Vec3::Y * THROW_DROP).distance(eye)
        };
        // In the open.
        let open = throw_length(Vec3::new(0.0, 1.6, 0.0), Vec3::NEG_Z);
        assert!((open - THROW_DISTANCE).abs() < 1e-5, "{open}");
        // Against the eastern fountain, as close as a player gets.
        let eye = Vec3::new(30.0 - 7.15 - player::RADIUS, 1.6, 0.0);
        let blocked = throw_length(eye, Vec3::X);
        assert!(blocked < 0.1, "{blocked}");
    }
}
