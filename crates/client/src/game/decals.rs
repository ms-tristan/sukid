//! Marks on the ground: blood stains (see [`super::wounds`]), scorch marks (see
//! [`super::effects`]). Each stays a while, then shrinks away; the oldest go first when there are
//! too many.

use super::render::RetroMaterial;
use crate::AppState;
use bevy::prelude::*;
use sukid_shared::arena::Arena;

/// At most this many marks: the oldest go first.
const MAX_DECALS: usize = 64;
/// How long a mark takes to shrink away at the end of its life, in seconds.
const FADE: f32 = 3.0;
/// Marks are drawn this far above the ground, below blob shadows, against z-fighting.
const LIFT: f32 = 0.02;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<DecalMesh>();
    app.add_systems(Update, age.run_if(in_state(AppState::InGame)));
}

/// The square every mark is drawn on, flat on the ground.
#[derive(Resource)]
pub(super) struct DecalMesh(Handle<Mesh>);

impl FromWorld for DecalMesh {
    fn from_world(world: &mut World) -> Self {
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        Self(meshes.add(Plane3d::new(Vec3::Y, Vec2::splat(0.5))))
    }
}

/// A mark on the ground.
#[derive(Component, Debug)]
pub(super) struct Decal {
    age: f32,
    /// In meters.
    size: f32,
    /// In seconds.
    lifetime: f32,
}

impl DecalMesh {
    /// A mark of `material`, `size` meters wide, turned by `yaw`, on the ground under `at`, for
    /// `lifetime` seconds.
    pub fn decal(
        &self,
        arena: &Arena,
        material: Handle<RetroMaterial>,
        at: Vec3,
        size: f32,
        yaw: f32,
        lifetime: f32,
    ) -> impl Bundle {
        let on_ground = at.with_y(arena.ground(at + Vec3::Y * 0.05) + LIFT);
        (
            Name::new("Decal"),
            Decal {
                age: 0.0,
                size,
                lifetime,
            },
            Mesh3d(self.0.clone()),
            MeshMaterial3d(material),
            Transform::from_translation(on_ground)
                .with_rotation(Quat::from_rotation_y(yaw))
                .with_scale(Vec3::splat(size)),
            DespawnOnExit(AppState::InGame),
        )
    }
}

/// Marks shrink away at the end of their life, and the oldest go when there are too many.
fn age(
    time: Res<Time>,
    mut decals: Query<(Entity, &mut Decal, &mut Transform)>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    let mut by_age: Vec<(Entity, f32)> = Vec::new();
    for (entity, mut decal, mut transform) in &mut decals {
        decal.age += dt;
        let left = decal.lifetime - decal.age;
        if left <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        transform.scale = Vec3::splat(decal.size * (left / FADE).min(1.0));
        by_age.push((entity, decal.age));
    }
    if by_age.len() > MAX_DECALS {
        by_age.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (entity, _) in &by_age[..by_age.len() - MAX_DECALS] {
            commands.entity(*entity).despawn();
        }
    }
}
