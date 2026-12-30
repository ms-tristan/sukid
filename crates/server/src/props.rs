//! Spawns the props, and what happens to them besides the physics simulation.

use crate::players::{Motion, PlayerActionSystems};
use avian3d::prelude::{
    AngularDamping, AngularVelocity, CoefficientCombine, Collider, ColliderDensity, ComputedMass,
    Forces, Friction, LinearDamping, LinearVelocity, MaxAngularSpeed, MaxLinearSpeed,
    Position as BodyPosition, ReadRigidBodyForces, Restitution, RigidBody,
    Rotation as BodyRotation, WriteRigidBodyForces,
};
use bevy::prelude::*;
use lightyear::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::life::Life;
use sukid_shared::map::Placement;
use sukid_shared::obstacles::Obstacle;
use sukid_shared::player::{HEIGHT, STRENGTH};
use sukid_shared::props::{Grabbed, PlayerContact, PropKind, PropScale, collider_radius};
use sukid_shared::protocol::{Orientation, PlayerId, Position, Stance};

/// Speed limits keep the simulation stable, whatever happens to the props.
const MAX_SPEED: f32 = 25.0;
const MAX_ANGULAR_SPEED: f32 = 25.0;
/// Lets rolling props stop: those at rest cost neither simulation nor bandwidth.
const LINEAR_DAMPING: f32 = 0.1;
const ANGULAR_DAMPING: f32 = 2.0;

/// How fast players push away props that overlap them, per meter of overlap.
const SEPARATION_RATE: f32 = 8.0;

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(
        FixedUpdate,
        (push_props, rescue_lost_props).in_set(PlayerActionSystems),
    );
}

/// A prop to add to the world.
pub(crate) struct PropSpawn {
    pub kind: PropKind,
    pub position: Vec3,
    pub orientation: Quat,
    pub velocity: Vec3,
    pub angular_velocity: Vec3,
    /// How many times bigger than its definition it is.
    pub scale: f32,
}

impl PropSpawn {
    /// A prop of the map, as its pose and its scale say, at rest: the one way a placement becomes
    /// a body, so that no part of it is forgotten.
    pub fn of(placement: &Placement) -> Self {
        Self {
            orientation: placement.orientation(),
            scale: placement.pose.scale,
            ..Self::new(placement.kind, placement.pose.position)
        }
    }

    /// A prop at rest.
    pub fn new(kind: PropKind, position: Vec3) -> Self {
        Self {
            kind,
            position,
            orientation: Quat::IDENTITY,
            velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
            scale: 1.0,
        }
    }

    pub fn bundle(self) -> impl Bundle {
        let definition = self.kind.definition();
        (
            Name::new(definition.label),
            self.kind,
            PropScale(self.scale),
            (
                Position(self.position),
                Orientation(self.orientation),
                Replicate::to_clients(NetworkTarget::All),
                InterpolationTarget::to_clients(NetworkTarget::All),
            ),
            // The collider itself is added by `PropPlugin`, on both sides.
            (
                match self.kind.is_fixed() {
                    true => RigidBody::Static,
                    false => RigidBody::Dynamic,
                },
                BodyPosition(self.position),
                BodyRotation(self.orientation),
                LinearVelocity(self.velocity),
                AngularVelocity(self.angular_velocity),
                // Unlike an explicit mass, the density also gives the right angular inertia, and
                // it keeps a scaled prop as dense as it was: bigger means heavier.
                ColliderDensity(definition.mass / definition.shape.volume()),
                match self.kind {
                    // On wheels: nothing it stands on holds it back.
                    PropKind::Trolley => Friction::new(definition.friction)
                        .with_combine_rule(CoefficientCombine::Min),
                    _ => Friction::new(definition.friction),
                },
                Restitution::new(definition.restitution),
                (
                    LinearDamping(LINEAR_DAMPING),
                    AngularDamping(ANGULAR_DAMPING),
                    MaxLinearSpeed(MAX_SPEED),
                    MaxAngularSpeed(MAX_ANGULAR_SPEED),
                ),
            ),
        )
    }
}

/// Players push away the light props they walk into, as hard as their strength allows.
fn push_props(
    time: Res<Time<Fixed>>,
    players: Query<(&PlayerId, &Position, &Stance, &Motion, &Life)>,
    mut props: Query<(
        &PropKind,
        &Position,
        &Orientation,
        &Collider,
        Option<&Grabbed>,
        Forces,
        &ComputedMass,
    )>,
) {
    for (kind, position, orientation, collider, grabbed, mut forces, mass) in &mut props {
        if kind.player_contact() != PlayerContact::Pushed {
            continue;
        }
        let reach = collider_radius(collider) + HEIGHT;
        let obstacle = Obstacle {
            collider,
            position: position.0,
            orientation: orientation.0,
        };
        // The dead are a body now: their own body pushes props.
        for (id, feet, stance, motion, _) in players.iter().filter(|(.., life)| life.is_alive()) {
            let is_near = feet.distance_squared(position.0) < reach * reach;
            if !is_near || grabbed.is_some_and(|grabbed| grabbed.by == id.0) {
                continue;
            }
            let Some(contact) = obstacle.contact(feet.0, *stance, 0.0) else {
                continue;
            };
            // Along the floor: stepping on a prop doesn't squash it, nor lift it.
            let away = Vec3::new(-contact.normal.x, 0.0, -contact.normal.z).normalize_or_zero();
            let speed = motion.velocity.dot(away).max(0.0) + contact.penetration * SEPARATION_RATE;
            let missing = speed - forces.linear_velocity().dot(away);
            if missing > 0.0 {
                let impulse = (missing * mass.value()).min(STRENGTH * time.delta_secs());
                forces.apply_linear_impulse(away * impulse);
            }
        }
    }
}

/// Props can't leave the city, short of a bug in the physics simulation. Bring back those that
/// would to the closest spawn point: an item lost under the ground is lost for the whole game.
fn rescue_lost_props(
    arena: Res<Arena>,
    mut props: Query<
        (
            &PropKind,
            &mut BodyPosition,
            &mut LinearVelocity,
            &mut AngularVelocity,
        ),
        With<RigidBody>,
    >,
) {
    for (kind, mut position, mut velocity, mut angular_velocity) in &mut props {
        if is_inside(&arena, position.0) {
            continue;
        }
        warn!("{kind:?} left the city at {}: bringing it back", position.0);
        // Positions may not even be numbers anymore: any spawn point does, then.
        let closest = arena
            .spawn_points()
            .min_by(|a, b| {
                let distance = |spawn: &Vec3| spawn.distance_squared(position.0);
                distance(a).total_cmp(&distance(b))
            })
            .unwrap_or_default();
        position.0 = closest + Vec3::Y * HEIGHT;
        velocity.0 = Vec3::ZERO;
        angular_velocity.0 = Vec3::ZERO;
    }
}

/// Whether a prop centered at `position` is in the city, or down in its tunnels. False for NaN.
fn is_inside(arena: &Arena, position: Vec3) -> bool {
    let half_extent = arena.half_extent();
    position.x.abs() <= half_extent.x
        && position.z.abs() <= half_extent.y
        && position.y.is_finite()
        && (position.y >= -0.5 || arena.is_underground(position))
}

#[cfg(test)]
mod tests {
    use super::*;
    use avian3d::prelude::Sleeping;
    use bevy::state::app::StatesPlugin;
    use bevy::time::TimeUpdateStrategy;
    use core::f32::consts::FRAC_PI_2;
    use sukid_shared::config::TICK_DURATION;
    use sukid_shared::map::{LoadMap, Map};
    use sukid_shared::props::PropPlugin;

    /// Runs the physics simulation alone, tick by tick.
    fn simulation() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin));
        app.insert_resource(TimeUpdateStrategy::ManualDuration(TICK_DURATION));
        app.insert_resource(Time::<Fixed>::from_duration(TICK_DURATION));
        app.add_plugins((crate::physics::plugin, PropPlugin));
        LoadMap(Map::town_square()).apply(app.world_mut());
        app.finish();
        app.cleanup();
        app
    }

    /// Houses, pillars and limits stop props, however fast.
    #[test]
    fn props_do_not_go_through_the_city() {
        let mut app = simulation();
        let arena = crate::town_square();
        let props: Vec<_> = arena
            .spawn_points()
            .flat_map(|spawn| {
                [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z].map(|direction| PropSpawn {
                    velocity: direction * MAX_SPEED,
                    ..PropSpawn::new(PropKind::Ball, spawn + Vec3::Y)
                })
            })
            .map(|spawn| {
                let (start, direction) = (spawn.position, spawn.velocity.normalize());
                let wall = arena.raycast(start, direction, 1_000.0).expect("a wall");
                (
                    app.world_mut().spawn(spawn.bundle()).id(),
                    start,
                    direction,
                    wall,
                )
            })
            .collect();
        for _ in 0..64 * 6 {
            app.update();
            for &(prop, start, direction, wall) in &props {
                let position = app.world().get::<Position>(prop).unwrap().0;
                let travelled = (position - start).dot(direction);
                assert!(
                    travelled < wall + 0.1,
                    "{start} towards {direction}: {position}"
                );
                assert!(position.y > 0.0, "{start} towards {direction}: {position}");
            }
        }
    }

    /// Props at rest sleep: they cost neither simulation nor bandwidth.
    #[test]
    fn shoved_props_come_to_rest() {
        let arena = crate::town_square();
        let mut app = simulation();
        // Side by side, each as wide as it is, on an avenue with room to roll along it: from where none meets
        // its lanterns.
        let mut x = -28.0;
        let props: Vec<_> = PropKind::all()
            .filter(|kind| !kind.is_fixed())
            .map(|kind| {
                let radius = kind.definition().shape.bounding_radius();
                x += 2.0 * radius + 0.3;
                (kind, x - radius)
            })
            .collect::<Vec<_>>()
            .into_iter()
            .flat_map(|(kind, x)| {
                // Upright, and fallen, which is how round props roll.
                [Quat::IDENTITY, Quat::from_rotation_x(-FRAC_PI_2)]
                    .into_iter()
                    .enumerate()
                    .map(move |(side, orientation)| {
                        let radius = kind.definition().shape.bounding_radius();
                        let z = 110.0 + side as f32 * 30.0;
                        let position = Vec3::new(x, radius, z);
                        PropSpawn {
                            orientation,
                            velocity: Vec3::Z * 3.0,
                            ..PropSpawn::new(kind, position)
                        }
                    })
            })
            .map(|spawn| {
                let start = spawn.position;
                (app.world_mut().spawn(spawn.bundle()).id(), start)
            })
            .collect();
        for _ in 0..64 * 12 {
            app.update();
        }
        for (prop, start) in props {
            let prop = app.world().entity(prop);
            let kind = prop.get::<PropKind>().unwrap();
            let position = prop.get::<Position>().unwrap();
            assert!(
                prop.contains::<Sleeping>(),
                "{kind:?} still moves at {position:?}"
            );
            assert!(
                position.z > start.z,
                "{kind:?} didn't move from {start}: {position:?}"
            );
            assert!(is_inside(arena, position.0), "{kind:?} at {position:?}");
        }
    }

    #[test]
    fn props_outside_of_the_city_are_lost() {
        let arena = crate::town_square();
        assert!(is_inside(arena, Vec3::new(1.0, 0.5, -3.0)));
        assert!(is_inside(
            arena,
            Vec3::new(-arena.half_extent().x + 0.5, 30.0, 0.0)
        ));
        assert!(!is_inside(
            arena,
            Vec3::new(arena.half_extent().x + 0.5, 1.0, 0.0)
        ));
        assert!(!is_inside(
            arena,
            Vec3::new(0.0, 1.0, -arena.half_extent().y - 0.5)
        ));
        assert!(!is_inside(arena, Vec3::NEG_Y));
        assert!(!is_inside(arena, Vec3::NAN));
        assert!(!is_inside(arena, Vec3::INFINITY));
    }

    #[test]
    fn props_down_in_a_station_are_not_lost() {
        use sukid_shared::pack::MapPack;
        let kedrovy = include_bytes!("../../shared/maps/kedrovy.sukmap");
        let map = MapPack::from_bytes(kedrovy).unwrap().map;
        let arena = Arena::new(&map);
        let stop = arena.stops()[0];
        let at = sukid_shared::train::rail::point(arena.rails(), stop) + Vec3::Y * 0.4;
        assert!(at.y < -0.5, "{at}: not underground, this tests nothing");
        assert!(is_inside(&arena, at));
        // Fallen out of the station.
        assert!(!is_inside(&arena, at - Vec3::Y * 20.0));
    }

    #[test]
    fn a_placement_becomes_a_body_with_all_it_says() {
        let mut placement = Placement::new(PropKind::Crate, Vec3::new(1.0, 2.0, 3.0), 0.7);
        placement.pose.pitch = 0.3;
        placement.pose.roll = -0.2;
        placement.pose.scale = 2.5;
        let spawn = PropSpawn::of(&placement);
        assert_eq!(spawn.kind, PropKind::Crate);
        assert_eq!(spawn.position, placement.pose.position);
        assert!(spawn.orientation.angle_between(placement.orientation()) < 1e-6);
        assert_eq!(spawn.scale, 2.5);
    }
}
