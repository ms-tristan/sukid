//! Marks: stains of blood and oil and scorch marks on the ground (see [`super::wounds`] and [`super::effects`]),
//! the holes of bullets and what is thrown on whatever is drawn (see [`super::marks`]). Each stays a
//! while, then shrinks away; the oldest go first when there are too many.

use super::render::RetroMaterial;
use crate::AppState;
use bevy::prelude::*;
use sukid_shared::arena::Arena;

/// At most this many marks: the oldest go first.
const MAX_DECALS: usize = 160;
/// How long a mark takes to shrink away at the end of its life, in seconds.
const FADE: f32 = 3.0;
/// Marks are drawn this far above the ground, against z-fighting.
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

/// A mark.
#[derive(Component, Debug)]
pub(super) struct Decal {
    age: f32,
    /// In meters.
    size: f32,
    /// In seconds.
    lifetime: f32,
    /// How long it takes to spread to its size, in seconds.
    spreading: f32,
}

impl Decal {
    /// A mark drawn at `size` times its mesh, for `lifetime` seconds.
    pub fn new(size: f32, lifetime: f32) -> Self {
        Self {
            age: 0.0,
            size,
            lifetime,
            spreading: 0.0,
        }
    }

    /// A pool, which takes `seconds` to spread.
    pub fn spreading(self, seconds: f32) -> Self {
        Self {
            spreading: seconds,
            ..self
        }
    }

    /// How big it is now.
    fn scale(&self) -> f32 {
        let gone = ((self.lifetime - self.age) / FADE).clamp(0.0, 1.0);
        let spread = if self.spreading > 0.0 {
            0.25 + 0.75 * (self.age / self.spreading).min(1.0).sqrt()
        } else {
            1.0
        };
        self.size * gone * spread
    }
}

impl DecalMesh {
    pub fn mesh(&self) -> Handle<Mesh> {
        self.0.clone()
    }

    /// A mark of `material` turned by `yaw`, on the ground under `at`.
    pub fn decal(
        &self,
        arena: &Arena,
        material: Handle<RetroMaterial>,
        at: Vec3,
        yaw: f32,
        decal: Decal,
    ) -> impl Bundle {
        let on_ground = at.with_y(arena.ground(at + Vec3::Y * 0.05) + LIFT);
        (
            Name::new("Decal"),
            Mesh3d(self.0.clone()),
            MeshMaterial3d(material),
            Transform::from_translation(on_ground)
                .with_rotation(Quat::from_rotation_y(yaw))
                .with_scale(Vec3::splat(decal.scale())),
            decal,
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
        if decal.age >= decal.lifetime {
            // Gone already with what it was on, maybe.
            commands.entity(entity).try_despawn();
            continue;
        }
        let scale = Vec3::splat(decal.scale());
        if transform.scale != scale {
            transform.scale = scale;
        }
        by_age.push((entity, decal.age));
    }
    if by_age.len() > MAX_DECALS {
        by_age.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (entity, _) in &by_age[..by_age.len() - MAX_DECALS] {
            commands.entity(*entity).try_despawn();
        }
    }
}
