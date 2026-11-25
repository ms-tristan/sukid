//! The physics simulation of the props, with Avian. It only runs on the server.
//!
//! Avian keeps its own position and rotation components. They're copied to the replicated ones after
//! each step, so that the network protocol doesn't depend on the physics engine.
//!
//! Players aren't rigid bodies: they follow their own rules (see [`sukid_shared::player::step`]),
//! which clients must be able to predict without simulating the physics.

use avian3d::prelude::{
    Collider, Friction, Gravity, PhysicsInterpolationPlugin, PhysicsPlugins, PhysicsSystems,
    Position as BodyPosition, RigidBody, Rotation as BodyRotation,
};
use bevy::prelude::*;
use sukid_shared::arena::HALF_EXTENT;
use sukid_shared::player::GRAVITY;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Orientation, Position};

/// How thick the floor and the walls are: enough that nothing goes through them.
const THICKNESS: f32 = 10.0;
/// How high the (invisible) walls keep the props inside the arena. Props can't fly higher, as their
/// speed is limited.
const WALL_HEIGHT: f32 = 40.0;

/// Two bodies in contact rub with the average of their frictions.
const FLOOR_FRICTION: f32 = 0.6;

pub(crate) fn plugin(app: &mut App) {
    // Nothing is rendered: there are no transforms to smooth between steps.
    app.add_plugins(
        PhysicsPlugins::default()
            .build()
            .disable::<PhysicsInterpolationPlugin>(),
    );
    // The same gravity as the players', so that thrown items and jumping players match.
    app.insert_resource(Gravity(Vec3::NEG_Y * GRAVITY));
    app.add_systems(Startup, spawn_arena);
    app.add_systems(FixedPostUpdate, publish_poses.in_set(PhysicsSystems::Last));
}

fn spawn_arena(mut commands: Commands) {
    let width = 2.0 * (HALF_EXTENT + THICKNESS);
    let floor = (
        Vec3::NEG_Y * THICKNESS / 2.0,
        Vec3::new(width, THICKNESS, width),
    );
    let walls = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z].map(|outwards| {
        let center = outwards * (HALF_EXTENT + THICKNESS / 2.0) + Vec3::Y * WALL_HEIGHT / 2.0;
        let size = if outwards.x == 0.0 {
            Vec3::new(width, WALL_HEIGHT, THICKNESS)
        } else {
            Vec3::new(THICKNESS, WALL_HEIGHT, width)
        };
        (center, size)
    });
    for (center, size) in core::iter::once(floor).chain(walls) {
        commands.spawn((
            Name::new("Arena boundary"),
            RigidBody::Static,
            Collider::cuboid(size.x, size.y, size.z),
            Friction::new(FLOOR_FRICTION),
            BodyPosition(center),
        ));
    }
}

/// Replicates where the simulation put the props. Those at rest aren't re-sent.
fn publish_poses(
    mut props: Query<
        (
            &BodyPosition,
            &BodyRotation,
            &mut Position,
            &mut Orientation,
        ),
        With<PropKind>,
    >,
) {
    for (body_position, body_rotation, mut position, mut orientation) in &mut props {
        position.set_if_neq(Position(body_position.0));
        orientation.set_if_neq(Orientation(body_rotation.0));
    }
}
