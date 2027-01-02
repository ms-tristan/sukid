//! What players do with items: picking them up and throwing them back, and taking the supplies
//! they aim at. What using items does is in [`crate::combat`], and what hits one lying there sets it
//! off ([`set_off`]).
//!
//! Picking up is also how players use what they aim at: a door nearer than any prop opens or
//! closes instead (see [`crate::doors`]), a junction's lever sets its switch the other way, a train's
//! brake or horn does its work (see [`crate::trains`]), and a prop that has a use does what it does (see
//! [`crate::uses`]).
//!
//! None of it is predicted by clients, as it depends on props, which only the server simulates.
//! A gun keeps the rounds left in it when it's put back in the world ([`Loaded`]).

use crate::combat::Heal;
use crate::doors::{Opening, use_door};
use crate::players::{JustPressed, Motion, PlayerActionSystems};
use crate::props::PropSpawn;
use crate::trains::{DoorTargets, Switches, Worked, use_car_doors};
use crate::uses::Used;
use bevy::math::ops;
use bevy::prelude::*;
use core::f32::consts::TAU;
use lightyear::prelude::input::native::ActionState;
use lightyear::prelude::{LocalTimeline, PeerId};
use sukid_shared::aim::Aim;
use sukid_shared::arena::Arena;
use sukid_shared::battery::Giving;
use sukid_shared::doors::{self, Door, DoorSwing, DoorTries};
use sukid_shared::introduction::{Levers, used_lever};
use sukid_shared::inventory::{Carried, Inventory, SelectedSlot};
use sukid_shared::items::{LastUse, Loaded};
use sukid_shared::life::Life;
use sukid_shared::pickups::Supply;
use sukid_shared::player;
use sukid_shared::props::{Grabbed, PropCaster, PropHit, PropKind};
use sukid_shared::protocol::{
    Actions, Health, Orientation, PlayerId, PlayerInput, Position, Stance,
};
use sukid_shared::train::{self, CarControls, CarDoors, CarPlace, Control};

/// How fast items are thrown, in meters per second, besides the player's own speed.
const THROW_SPEED: f32 = 7.0;
/// Thrown items spin a little, in radians per second.
const THROW_SPIN: f32 = 4.0;
/// Where thrown items appear: this far from the player's eyes, and this much lower.
const THROW_DISTANCE: f32 = 0.6;
const THROW_DROP: f32 = 0.3;
/// How far thrown items appear from a wall the player faces, in meters.
const THROW_CLEARANCE: f32 = 0.4;
/// How fast the items of a dead player spread around it, in meters per second.
const SCATTER_SPEED: f32 = 1.5;
/// A hit never changes the speed of a prop by more than this, in meters per second, however light.
const MAX_HIT_SPEED: f32 = 14.0;

/// Something hit `item`, which lies in the world: a blow or a shot of `by`.
#[derive(Message, Clone, Copy, Debug)]
pub(crate) struct Struck {
    pub item: Entity,
    pub by: PeerId,
}

/// Whose blow set an item lying in the world off the last time: whoever it hurts then, they did.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct SetOffBy(pub PeerId);

pub(crate) fn plugin(app: &mut App) {
    app.add_message::<Struck>();
    app.add_systems(
        FixedUpdate,
        (pick_up_items, throw_items)
            .chain()
            .in_set(PlayerActionSystems),
    );
}

pub(crate) fn pick_up_items(
    mut players: Query<(
        Entity,
        &PlayerId,
        &JustPressed,
        &ActionState<PlayerInput>,
        &Position,
        &Stance,
        &SelectedSlot,
        &mut Inventory,
        &Health,
        &Life,
        &Giving,
    )>,
    caster: PropCaster,
    grabbed: Query<&Grabbed>,
    loaded: Query<&Loaded>,
    arena: Res<Arena>,
    mut doors: Query<(Entity, &Door, &DoorSwing, &mut Opening, &mut DoorTries)>,
    mut cars: Query<(Entity, &CarPlace, &CarDoors, &mut DoorTargets)>,
    controls: Query<&CarControls>,
    mut switches: Switches,
    mut levers: Query<&mut Levers>,
    mut heals: MessageWriter<Heal>,
    mut uses: MessageWriter<Used>,
    mut works: MessageWriter<Worked>,
    mut commands: Commands,
) {
    // Despawning is deferred: two players must not pick up the same item on the same tick.
    let mut taken = Vec::new();
    for (player, id, pressed, input, feet, stance, selected, mut inventory, health, life, giving) in
        &mut players
    {
        // A press on a teammate to give it power is for nothing else.
        if !pressed.contains(Actions::PICK_UP) || !life.is_alive() || giving.0.is_some() {
            continue;
        }
        let eye = player::eye_position(feet.0, *stance);
        let prop = caster.target(eye, input.0.aim());
        // A door, if it is nearer than the prop and nothing of the city is in front of it: of the
        // city, or of a train's car, the nearest.
        let direction = input.0.aim().direction();
        let prop_distance = prop.as_ref().map(|prop| prop.distance);
        let car_door = cars
            .iter()
            .filter_map(|(entity, place, car_doors, _)| {
                let (side, distance) =
                    train::used_side(&arena, *place, *car_doors, eye, direction, prop_distance)?;
                Some((entity, side, distance))
            })
            .min_by(|(.., a), (.., b)| a.total_cmp(b));
        let nearer = car_door
            .map(|(.., distance)| distance)
            .into_iter()
            .chain(prop_distance)
            .reduce(f32::min);
        let near = cars.iter().map(|(_, place, doors, _)| (place, doors));
        if let Some(switch) = train::used_switch(&arena, near, eye, direction, nearer) {
            switches.throw(switch);
            continue;
        }
        if let Ok(mut levers) = levers.single_mut() {
            let near = cars.iter().map(|(_, place, doors, _)| (place, doors));
            if let Some(lever) = used_lever(&arena, *levers, near, eye, direction, nearer) {
                levers.pull(lever);
                continue;
            }
        }
        // A coupler, a brake or a button aimed at isn't lost to what is only beside it, a horn on its bracket.
        let nearer_control = car_door
            .map(|(.., distance)| distance)
            .into_iter()
            .chain(prop.and_then(PropHit::in_front))
            .reduce(f32::min);
        let control = (cars.iter())
            .filter_map(|(car, place, car_doors, _)| {
                let coupled = controls.get(car).map_or([false; 2], |on| on.coupled);
                let worked = (*car_doors, coupled);
                let (control, distance) =
                    train::used_control(&arena, *place, worked, eye, direction, nearer_control)?;
                // What lies before a shut end door is picked up as easily as anywhere.
                let is_free = prop.is_none() || !matches!(control, Control::EndDoor(_));
                is_free.then_some((Worked { car, control }, distance))
            })
            .min_by(|(_, a), (_, b)| a.total_cmp(b));
        if let Some((worked, _)) = control {
            works.write(worked);
            continue;
        }
        let door = doors::used(
            &arena,
            doors.iter().filter_map(|(entity, door, swing, ..)| {
                Some((entity, arena.doors().get(usize::from(door.0))?, swing.0))
            }),
            eye,
            direction,
            nearer,
        );
        if let Some(entity) = door {
            if let Ok((_, door, swing, mut opening, mut tries)) = doors.get_mut(entity)
                && let Some(doorway) = arena.doors().get(usize::from(door.0))
            {
                use_door(doorway, *swing, &mut opening, &mut tries, eye);
            }
            continue;
        }
        if let Some((entity, side, _)) = car_door {
            if let Ok((_, _, car_doors, mut targets)) = cars.get_mut(entity) {
                use_car_doors(*car_doors, &mut targets, side);
            }
            continue;
        }
        let Some(hit) = prop else {
            continue;
        };
        let held_by_another = grabbed
            .get(hit.entity)
            .is_ok_and(|grabbed| grabbed.by != id.0);
        if held_by_another || taken.contains(&hit.entity) {
            continue;
        }
        if let Some(usage) = hit.kind.usage() {
            uses.write(Used {
                by: player,
                prop: hit.entity,
                usage,
                at: eye + direction * hit.distance,
            });
            continue;
        }
        // A full inventory isn't accessed mutably: it would count as changed, and be re-sent.
        let picked = match (hit.kind.item(), hit.kind.pickup()) {
            (Some(item), _) => {
                let carried = Carried::lying(item, loaded.get(hit.entity).ok());
                inventory.slot_for(item, selected.0).is_some()
                    && inventory.insert(carried, selected.0)
            }
            // Supplies are only taken by who needs them.
            (None, Some(pickup)) => match pickup.supply() {
                Supply::Rounds(rounds) => {
                    let needed = rounds
                        .iter()
                        .any(|&(kind, _)| inventory.ammunition().room(kind) > 0);
                    if needed {
                        for &(kind, count) in rounds {
                            inventory.restock(kind, count);
                        }
                    }
                    needed
                }
                Supply::Health(amount) => {
                    let wounded = !health.is_full();
                    if wounded {
                        heals.write(Heal {
                            target: player,
                            amount,
                        });
                    }
                    wounded
                }
            },
            (None, None) => false,
        };
        if picked {
            taken.push(hit.entity);
            commands.entity(hit.entity).despawn();
        }
    }
}

fn throw_items(
    arena: Res<Arena>,
    mut players: Query<(
        &JustPressed,
        &ActionState<PlayerInput>,
        &Position,
        &Stance,
        &Motion,
        &SelectedSlot,
        &mut Inventory,
        &Life,
    )>,
    mut commands: Commands,
) {
    for (pressed, input, feet, stance, motion, selected, mut inventory, life) in &mut players {
        // Likewise, throwing nothing doesn't access the inventory mutably.
        if !pressed.contains(Actions::THROW)
            || inventory.get(selected.0).is_none()
            || !life.is_alive()
        {
            continue;
        }
        // Crouched, a player drops a whole stack; on its feet, one of it.
        let whole = *stance == Stance::Crouching;
        let Some(carried) = inventory.take(selected.0, whole) else {
            continue;
        };
        let direction = input.0.aim().direction();
        let eye = player::eye_position(feet.0, *stance);
        let from = throw_origin(&arena, eye, direction);
        commands.spawn((
            PropSpawn {
                orientation: input.0.aim().heading().to_quat(),
                velocity: motion.velocity + direction * THROW_SPEED,
                angular_velocity: input.0.aim().heading().to_quat() * Vec3::NEG_X * THROW_SPIN,
                ..prop_spawn(&arena, PropKind::Item(carried.item), from)
            }
            .bundle(),
            Loaded(carried.loaded),
        ));
    }
}

/// What was hit goes off as in a hand, the way it lay: a gun fires, a flashlight turns off or on. On the next
/// tick, for [`crate::combat`] to apply it with the others: a gun shot may shoot another in turn.
pub(crate) fn set_off(
    timeline: Res<LocalTimeline>,
    mut struck: MessageReader<Struck>,
    items: Query<(&PropKind, &Orientation, Option<&Loaded>, Option<&LastUse>)>,
    mut commands: Commands,
) {
    for &Struck { item, by } in struck.read() {
        let Ok((kind, turned, loaded, last)) = items.get(item) else {
            continue;
        };
        let Some(carried) = kind.item().map(|item| Carried::lying(item, loaded)) else {
            continue;
        };
        let aim = Aim::from_direction(turned.0 * Vec3::NEG_Z);
        let last = last.copied().unwrap_or_default();
        if let Some(used) = last.set_off(carried, aim, timeline.tick() + 1) {
            let left = Loaded(carried.used().loaded);
            // Someone may be picking it up on this very tick.
            (commands.entity(item)).try_insert((LastUse(Some(used)), left, SetOffBy(by)));
        }
    }
}

/// Where a thrown item appears: in front of the player, but not inside a wall.
fn throw_origin(arena: &Arena, eye: Vec3, direction: Vec3) -> Vec3 {
    let distance = arena
        .raycast(eye, direction, THROW_DISTANCE + THROW_CLEARANCE)
        .map_or(THROW_DISTANCE, |wall| (wall - THROW_CLEARANCE).max(0.0));
    eye + direction * distance - Vec3::Y * THROW_DROP
}

/// How hard a hit pushes a prop, so that light ones don't fly away at absurd speeds.
pub(crate) fn hit_impulse(impulse: f32, mass: f32) -> f32 {
    impulse.min(mass * MAX_HIT_SPEED)
}

/// Puts the items of `inventory` back in the world, spread around feet at `feet`.
pub(crate) fn scatter_items(
    commands: &mut Commands,
    arena: &Arena,
    inventory: &Inventory,
    feet: Vec3,
) {
    let count = inventory.items().count().max(1) as f32;
    for (index, carried) in inventory.items().enumerate() {
        let (sin, cos) = ops::sin_cos(index as f32 / count * TAU);
        let outwards = Vec3::new(cos, 0.0, sin);
        let from = feet + outwards * player::RADIUS + Vec3::Y * player::HEIGHT / 2.0;
        commands.spawn((
            PropSpawn {
                velocity: outwards * SCATTER_SPEED,
                ..prop_spawn(arena, PropKind::Item(carried.item), from)
            }
            .bundle(),
            Loaded(carried.loaded),
        ));
    }
}

/// A prop appearing around `position`, inside the city and above the ground.
pub(crate) fn prop_spawn(arena: &Arena, kind: PropKind, position: Vec3) -> PropSpawn {
    let radius = kind.definition().shape.bounding_radius();
    let limit = arena.half_extent() - Vec2::splat(radius);
    let position = Vec3::new(
        position.x.clamp(-limit.x, limit.x),
        position.y,
        position.z.clamp(-limit.y, limit.y),
    );
    let lowest = arena.ground(position) + radius;
    PropSpawn::new(kind, position.with_y(position.y.max(lowest)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sukid_shared::items::ItemKind;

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
            let arena = crate::town_square();
            let spawn = prop_spawn(arena, PropKind::Item(item), Vec3::new(1e3, -5.0, -1e3));
            let radius = spawn.kind.definition().shape.bounding_radius();
            assert!(spawn.position.x + radius <= arena.half_extent().x);
            assert!(spawn.position.z - radius >= -arena.half_extent().y);
            assert!(spawn.position.y >= radius);
        }
    }

    #[test]
    fn items_are_not_thrown_into_walls() {
        let throw_length = |eye: Vec3, direction: Vec3| {
            (throw_origin(crate::town_square(), eye, direction) + Vec3::Y * THROW_DROP)
                .distance(eye)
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
