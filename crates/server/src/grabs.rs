//! Players with empty hands hold props at a distance, and pull them towards where they aim.
//!
//! A player pulls with a limited force, so a prop follows its crosshair the slower the heavier it
//! is. It pulls the point it grabbed, not the middle: a prop held by a corner hangs from it, and a
//! crate dragged by one turns as a real one would, which is how a big one is turned to go through
//! a doorway. The grabbed prop says who grabs it and where ([`Grabbed`]): that's the only state
//! there is.
//!
//! A player on foot grabs a train's car the same way, by the point it aims at (see
//! [`crate::trains`], which pulls it along the track).

use crate::players::{JustPressed, PlayerActionSystems};
use crate::trains::has_pump;
use avian3d::prelude::{
    Collider, ComputedAngularInertia, ComputedMass, Forces, ReadRigidBodyForces,
    WriteRigidBodyForces,
};
use bevy::prelude::*;
use lightyear::prelude::PeerId;
use lightyear::prelude::input::native::ActionState;
use sukid_shared::inventory::{Inventory, SelectedSlot};
use sukid_shared::life::Life;
use sukid_shared::npc::{NpcCaster, petted};
use sukid_shared::obstacles::{self, Obstacle};
use sukid_shared::player::{self, GRAVITY, REACH};
use sukid_shared::props::{Grabbed, PropCaster, PropKind};
use sukid_shared::protocol::{
    Actions, FramePosition, Orientation, PlayerId, PlayerInput, Position, Stance,
};
use sukid_shared::train::{self, Bolted, Car, CarDoors, CarPlace, pump};
use sukid_shared::upgrades::Upgrades;

/// How far from the player's eyes props are held: not against its face, and within reach.
const HOLD_DISTANCE_RANGE: (f32, f32) = (1.6, REACH);
/// A prop that gets further than this from the player's eyes slips out of its hold.
pub(crate) const SLIP_DISTANCE: f32 = REACH + 2.0;
/// How eagerly props move towards where they're held: meters per second, per meter away.
const FOLLOW_RATE: f32 = 10.0;
const MAX_FOLLOW_SPEED: f32 = 9.0;
/// How long props take to reach that speed, if the player is strong enough, in seconds.
const RESPONSE_TIME: f32 = 0.06;
/// The share of its weight a player heaves up of a prop too heavy to be lifted, and the most it can,
/// in its strength: enough to raise the end it holds over a curb, never the whole.
const HEAVED: f32 = 0.55;
const MAX_HEAVE: f32 = 1.5;
/// How long held props keep swinging about the point they're held by, in seconds.
const SPIN_TIME: f32 = 0.5;

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(
        FixedUpdate,
        (start_grabs, pull_grabbed_props)
            .chain()
            .in_set(PlayerActionSystems),
    );
}

#[allow(clippy::type_complexity)]
fn start_grabs(
    players: Query<(
        &PlayerId,
        &JustPressed,
        &ActionState<PlayerInput>,
        (&Position, &FramePosition),
        &Stance,
        &Inventory,
        &SelectedSlot,
        &Life,
    )>,
    caster: PropCaster,
    creatures: NpcCaster,
    props: Query<(&Position, &Orientation, &Collider, Has<Grabbed>), With<PropKind>>,
    parts: Query<(&PropKind, &Position)>,
    held: Query<(), With<Bolted>>,
    cars: Query<(Entity, &CarPlace, &CarDoors, Has<Grabbed>)>,
    rides: Query<(&Car, &CarPlace)>,
    mut commands: Commands,
) {
    let mut grabbed_now = Vec::new();
    for (id, pressed, input, (feet, frame), stance, inventory, selected, life) in &players {
        let empty_hands = inventory.get(selected.0).is_none();
        if !pressed.contains(Actions::USE) || !empty_hands || !life.is_alive() {
            continue;
        }
        let eye = player::eye_position(feet.0, *stance);
        let prop = caster.target(eye, input.0.aim());
        // A car nearer than any prop, by the point aimed at; not the one it rides: it would pull
        // itself along.
        let direction = input.0.aim().direction();
        // Its hands are for the pump it stands at.
        let ride = rides.iter().find(|(car, _)| frame.car == Some(**car));
        if ride.is_some_and(|(_, place)| {
            pump::pushes(place, frame.feet, eye, direction).is_some()
                && has_pump(place, parts.iter())
        }) {
            continue;
        }
        let car = frame
            .car
            .is_none()
            .then(|| {
                let near = (cars.iter())
                    .filter(|(_, place, ..)| place.kind.is_pulled())
                    .map(|(entity, place, doors, _)| (entity, place, doors));
                train::nearest(near, eye, direction, REACH)
            })
            .flatten()
            .filter(|&(_, distance)| prop.is_none_or(|hit| distance < hit.distance));
        if let Some((entity, distance)) = car {
            let Ok((_, place, _, already_grabbed)) = cars.get(entity) else {
                continue;
            };
            if already_grabbed || grabbed_now.contains(&entity) {
                continue;
            }
            grabbed_now.push(entity);
            commands.entity(entity).try_insert(Grabbed {
                by: id.0,
                distance,
                grip: place.to_local(eye + direction * distance),
            });
            continue;
        }
        let Some(hit) = prop.filter(|hit| !hit.kind.is_fixed() && !held.contains(hit.entity))
        else {
            continue;
        };
        // A click on a cat pets it (see `crate::npcs`).
        if petted(creatures.target(eye, input.0.aim()), Some(hit)).is_some() {
            continue;
        }
        let Ok((position, orientation, collider, already_grabbed)) = props.get(hit.entity) else {
            continue;
        };
        // Held props don't support their holder: it would fall through what it stands on.
        let obstacle = Obstacle {
            collider,
            position: position.0,
            orientation: orientation.0,
        };
        let stands_on_it = obstacles::supports(core::iter::once(obstacle), feet.0, *stance);
        // First come, first served.
        if already_grabbed || grabbed_now.contains(&hit.entity) || stands_on_it {
            continue;
        }
        grabbed_now.push(hit.entity);
        let (min, max) = HOLD_DISTANCE_RANGE;
        let point = eye + direction * hit.distance;
        commands.entity(hit.entity).try_insert(Grabbed {
            by: id.0,
            distance: hit.distance.clamp(min, max),
            grip: orientation.0.inverse() * (point - position.0),
        });
    }
}

/// What decides where, and whether, players pull the props they grabbed.
pub(crate) type Holders<'w, 's> = Query<
    'w,
    's,
    (
        &'static PlayerId,
        &'static ActionState<PlayerInput>,
        &'static Position,
        &'static Stance,
        &'static Inventory,
        &'static SelectedSlot,
        &'static Life,
        &'static Upgrades,
    ),
>;

#[allow(clippy::type_complexity)]
fn pull_grabbed_props(
    mut props: Query<
        (
            Entity,
            &Grabbed,
            Forces,
            &ComputedMass,
            &ComputedAngularInertia,
        ),
        Without<Car>,
    >,
    players: Holders,
    mut commands: Commands,
) {
    for (entity, grabbed, mut forces, mass, inertia) in &mut props {
        let turn = forces.rotation();
        let arm = turn * grabbed.grip;
        let point = forces.position() + arm;
        let holder = held_by(grabbed.by, &players);
        let Some((eye, direction, strength)) =
            holder.filter(|(eye, ..)| eye.distance(point) <= SLIP_DISTANCE)
        else {
            commands.entity(entity).try_remove::<Grabbed>();
            continue;
        };
        let offset = eye + direction * grabbed.distance - point;
        let moved = point_mass(
            mass.inverse(),
            inertia.rotated(turn).inverse().to_mat3(),
            arm,
        );
        let velocity = forces.velocity_at_point(point);
        let force = pull_force(mass.value(), moved, offset, velocity, strength);
        forces.apply_force_at_point(force, point);
        let slowdown = -forces.angular_velocity() / SPIN_TIME;
        forces.apply_angular_acceleration(slowdown);
    }
}

/// Where the holder of a prop pulls it, as a line from its eyes, and how hard at most; or `None` if it let the prop go: it
/// released the button, has something in its hands, died or left the game.
pub(crate) fn held_by(holder: PeerId, players: &Holders) -> Option<(Vec3, Vec3, f32)> {
    let (_, input, feet, stance, inventory, selected, life, upgrades) =
        players.iter().find(|(id, ..)| id.0 == holder)?;
    let pulls = input.0.actions().contains(Actions::USE)
        && inventory.get(selected.0).is_none()
        && life.is_alive();
    pulls.then(|| {
        (
            player::eye_position(feet.0, *stance),
            input.0.aim().direction(),
            upgrades.strength(),
        )
    })
}

/// How a point of a body `arm` away from its middle resists a force there: the mass a hand feels.
/// It is the body's mass in line with the middle, less off to its side, where the body turns
/// instead; pulling as hard there as on the middle would make it overshoot and shake.
fn point_mass(inverse_mass: f32, inverse_inertia: Mat3, arm: Vec3) -> Mat3 {
    // `cross * v` is `arm × v`.
    let cross = Mat3::from_cols(
        Vec3::new(0.0, arm.z, -arm.y),
        Vec3::new(-arm.z, 0.0, arm.x),
        Vec3::new(arm.y, -arm.x, 0.0),
    );
    (Mat3::IDENTITY * inverse_mass - cross * inverse_inertia * cross).inverse()
}

/// The force that moves the held point of a prop of `mass` by `offset`, within the `strength` of a
/// player, the point resisting as `moved` says (see [`point_mass`]).
fn pull_force(mass: f32, moved: Mat3, offset: Vec3, velocity: Vec3, strength: f32) -> Vec3 {
    let weight = mass * GRAVITY;
    let acceleration =
        ((offset * FOLLOW_RATE).clamp_length_max(MAX_FOLLOW_SPEED) - velocity) / RESPONSE_TIME;
    let mut force = moved * acceleration;
    if weight < strength {
        force.y += weight;
        return force.clamp_length_max(strength);
    }
    // Too heavy to be lifted: dragged with all its strength, and heaved up by the end it holds if it
    // aims higher.
    let heave = match offset.y > 0.0 {
        true => force
            .y
            .clamp(0.0, (HEAVED * weight).min(MAX_HEAVE * strength)),
        false => 0.0,
    };
    force.with_y(0.0).clamp_length_max(strength) + Vec3::Y * heave
}

#[cfg(test)]
mod tests {
    use super::*;
    use sukid_shared::player::STRENGTH;
    use sukid_shared::upgrades::Upgrade;

    const DT: f32 = 1.0 / 64.0;

    /// Height of a prop pulled 2 m up for a while, starting on the floor.
    fn lifted_height(mass: f32, seconds: f32) -> f32 {
        lifted_by(STRENGTH, mass, seconds)
    }

    /// The same, by who pulls with `strength`.
    fn lifted_by(strength: f32, mass: f32, seconds: f32) -> f32 {
        let (mut height, mut speed) = (0.0_f32, 0.0_f32);
        for _ in 0..(seconds / DT) as usize {
            let force = pull_force(
                mass,
                Mat3::IDENTITY * mass,
                Vec3::Y * (2.0 - height),
                Vec3::Y * speed,
                strength,
            );
            speed += (force.y / mass - GRAVITY) * DT;
            // The floor.
            if height <= 0.0 {
                speed = speed.max(0.0);
            }
            height += speed * DT;
        }
        height
    }

    #[test]
    fn strength_is_limited() {
        for mass in [1.0, 20.0, 49.0, 90.0, 400.0] {
            let pull = |up: f32| {
                let offset = Vec3::new(50.0, up, 3.0);
                pull_force(
                    mass,
                    Mat3::IDENTITY * mass,
                    offset,
                    Vec3::X * -30.0,
                    STRENGTH,
                )
            };
            assert!(pull(-20.0).length() <= STRENGTH * 1.001, "{mass} kg");
            let heaved = pull(20.0);
            assert!(heaved.xz().length() <= STRENGTH * 1.001, "{mass} kg");
            assert!(heaved.y <= MAX_HEAVE * STRENGTH, "{mass} kg");
        }
    }

    #[test]
    fn light_props_reach_where_they_are_held() {
        assert!((lifted_height(4.0, 1.0) - 2.0).abs() < 0.05);
        assert!((lifted_height(18.0, 1.0) - 2.0).abs() < 0.05);
    }

    #[test]
    fn heavier_props_are_lifted_slower() {
        let heights = [18.0, 42.0, 47.0, 49.0].map(|mass| lifted_height(mass, 0.3));
        assert!(heights.is_sorted_by(|a, b| a > b), "{heights:?}");
        assert!(heights[3] > 0.0, "{heights:?}");
    }

    #[test]
    fn too_heavy_props_are_dragged_not_lifted() {
        assert!(lifted_height(90.0, 1.0) <= 0.0);
        let force = pull_force(
            90.0,
            Mat3::IDENTITY * 90.0,
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::ZERO,
            STRENGTH,
        );
        assert_eq!(force.y, 0.0);
        assert!((force.x - STRENGTH).abs() < 1.0);
        // Aimed up, more than half its weight: the end held comes up, not the whole.
        let heave = |mass: f32| {
            let up = Vec3::new(1.0, 2.0, 0.0);
            pull_force(mass, Mat3::IDENTITY * mass, up, Vec3::ZERO, STRENGTH).y / (mass * GRAVITY)
        };
        assert!(heave(90.0) > 0.5 && heave(90.0) < 1.0);
        assert!(heave(400.0) < 0.5);
    }

    #[test]
    fn strong_arms_lift_and_drag_more() {
        let mut upgrades = Upgrades::default();
        assert_eq!(upgrades.strength(), STRENGTH);
        upgrades.add(Upgrade::StrongArms);
        let strong = upgrades.strength();
        assert!(lifted_height(65.0, 1.0) <= 0.0);
        assert!(lifted_by(strong, 65.0, 1.0) > 0.3);
        let drags = |strength| {
            let mass = Mat3::IDENTITY * 400.0;
            pull_force(400.0, mass, Vec3::X, Vec3::ZERO, strength).x
        };
        assert!((drags(strong) / drags(STRENGTH) - 1.5).abs() < 1e-3);
    }

    #[test]
    fn a_body_held_off_its_middle_gives_way_sideways_not_in_line() {
        // A 1 m cube of 6 kg: its angular inertia is 1 kg m² on every axis.
        let moved = |arm| point_mass(1.0 / 6.0, Mat3::IDENTITY, arm);
        assert!((moved(Vec3::ZERO) - Mat3::IDENTITY * 6.0).abs_diff_eq(Mat3::ZERO, 1e-4));
        let corner = Vec3::splat(0.5);
        assert!((moved(corner) * corner.normalize()).distance(corner.normalize() * 6.0) < 1e-3);
        let side = Vec3::new(1.0, -1.0, 0.0).normalize();
        assert!((moved(corner) * side).length() < 3.0);
    }

    #[test]
    fn held_props_at_rest_only_have_their_weight_compensated() {
        let force = pull_force(
            10.0,
            Mat3::IDENTITY * 10.0,
            Vec3::ZERO,
            Vec3::ZERO,
            STRENGTH,
        );
        assert!(force.distance(Vec3::Y * 10.0 * GRAVITY) < 1e-3);
    }
}
