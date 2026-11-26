//! The physics simulation of the props, with Avian. It only runs on the server.
//!
//! Avian keeps its own position and rotation components. They're copied to the replicated ones after
//! each step, so that the network protocol doesn't depend on the physics engine.
//!
//! Players aren't rigid bodies: they follow their own rules (see [`sukid_shared::player::step`]),
//! which clients must be able to predict without simulating the physics.

use avian3d::prelude::{
    Friction, Gravity, PhysicsInterpolationPlugin, PhysicsPlugins, PhysicsSystems,
    Position as BodyPosition, RigidBody, Rotation as BodyRotation,
};
use bevy::prelude::*;
use sukid_shared::arena;
use sukid_shared::player::GRAVITY;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Orientation, Position};

/// Two bodies in contact rub with the average of their frictions.
const CITY_FRICTION: f32 = 0.6;

pub(crate) fn plugin(app: &mut App) {
    // Nothing is rendered: there are no transforms to smooth between steps.
    app.add_plugins(
        PhysicsPlugins::default()
            .build()
            .disable::<PhysicsInterpolationPlugin>(),
    );
    // The same gravity as the players', so that thrown items and jumping players match.
    app.insert_resource(Gravity(Vec3::NEG_Y * GRAVITY));
    app.add_systems(Startup, spawn_city);
    app.add_systems(FixedPostUpdate, publish_poses.in_set(PhysicsSystems::Last));
}

fn spawn_city(mut commands: Commands) {
    commands.spawn((
        Name::new("City"),
        RigidBody::Static,
        arena::collider().clone(),
        Friction::new(CITY_FRICTION),
        BodyPosition(Vec3::ZERO),
    ));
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
