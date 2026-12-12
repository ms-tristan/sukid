//! Blob shadows: a soft dark disc on the ground under players and props, as in the games of the
//! era (there are no shadow maps). The disc shrinks as its owner rises above the ground.
//! Static scenery casts no shadow at all: its shading is baked (see `render`).

use super::PresentationSystems;
use super::render::{Lighting, RetroMaterial, RetroWorld};
use super::textures::{Texture, TextureLibrary};
use crate::settings::Settings;
use bevy::camera::visibility::VisibilityRange;
use bevy::prelude::*;
use bevy::transform::TransformSystems;
use sukid_shared::arena::Arena;

/// The disc is drawn this far above the ground, against z-fighting.
const LIFT: f32 = 0.03;
/// Above this height, an entity casts no shadow.
const MAX_HEIGHT: f32 = 8.0;
/// Beyond this distance from the camera, shadows aren't drawn.
const DRAW_DISTANCE: f32 = 60.0;

/// Gives the entity a blob shadow of this radius, in meters.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct BlobShadow {
    pub radius: f32,
}

/// The shadow of an entity: despawned with it.
#[derive(Component)]
#[relationship(relationship_target = Shadows)]
struct ShadowOf(Entity);

#[derive(Component)]
#[relationship_target(relationship = ShadowOf, linked_spawn)]
struct Shadows(Vec<Entity>);

#[derive(Resource)]
struct ShadowAssets {
    quad: Handle<Mesh>,
    material: Handle<RetroMaterial>,
}

impl FromWorld for ShadowAssets {
    fn from_world(world: &mut World) -> Self {
        let blob = world.resource::<TextureLibrary>().get(Texture::Blob);
        let quad = world
            .resource_mut::<Assets<Mesh>>()
            .add(Plane3d::new(Vec3::Y, Vec2::splat(0.5)));
        // Multiplied with the ground: the texture is white (no effect) around a dark middle.
        let material = world
            .resource::<RetroWorld>()
            .material(Color::WHITE, Lighting::Fullbright)
            .with_texture(Some(blob))
            .with_alpha_mode(AlphaMode::Multiply);
        let material = world.resource_mut::<Assets<RetroMaterial>>().add(material);
        Self { quad, material }
    }
}

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<ShadowAssets>();
    app.add_observer(cast_shadow);
    app.add_systems(
        PostUpdate,
        follow_owners
            .run_if(resource_exists::<Arena>)
            .after(PresentationSystems::SyncTransforms)
            .before(TransformSystems::Propagate),
    );
}

fn cast_shadow(add: On<Add<BlobShadow>>, assets: Res<ShadowAssets>, mut commands: Commands) {
    commands.spawn((
        Name::new("Blob shadow"),
        ShadowOf(add.entity),
        Mesh3d(assets.quad.clone()),
        MeshMaterial3d(assets.material.clone()),
        VisibilityRange::abrupt(0.0, DRAW_DISTANCE),
        Transform::default(),
        Visibility::Hidden,
    ));
}

fn follow_owners(
    settings: Res<Settings>,
    arena: Res<Arena>,
    owners: Query<(&BlobShadow, &Transform), Without<ShadowOf>>,
    mut shadows: Query<(&ShadowOf, &mut Transform, &mut Visibility)>,
) {
    for (&ShadowOf(owner), mut transform, mut visibility) in &mut shadows {
        let Ok((shadow, owner)) = owners.get(owner) else {
            continue;
        };
        let size = settings
            .video
            .shadows
            .then(|| shadow_size(&arena, shadow.radius, owner.translation))
            .flatten();
        let Some((ground, diameter)) = size else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        // Most owners stand still: an unchanged shadow isn't propagated nor extracted again.
        transform.set_if_neq(
            Transform::from_xyz(owner.translation.x, ground + LIFT, owner.translation.z)
                .with_scale(Vec3::new(diameter, 1.0, diameter)),
        );
    }
}

/// The height of the ground under an entity at `position`, and the diameter of its shadow there;
/// none if it's too high above the ground.
fn shadow_size(arena: &Arena, radius: f32, position: Vec3) -> Option<(f32, f32)> {
    let ground = arena.ground(position + Vec3::Y * 0.05);
    let height = position.y - ground;
    (height < MAX_HEIGHT).then(|| {
        let shrink = 1.0 - (height.max(0.0) / MAX_HEIGHT) * 0.7;
        (ground, radius * 2.0 * shrink)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadows_shrink_with_height_then_vanish() {
        let arena = Arena::new(&sukid_shared::map::Map::empty(Vec2::splat(100.0)));
        let open_ground = Vec3::new(0.0, 0.0, 0.0);
        let (_, on_ground) = shadow_size(&arena, 0.5, open_ground).unwrap();
        let (_, jumping) = shadow_size(&arena, 0.5, open_ground + Vec3::Y * 2.0).unwrap();
        assert!((on_ground - 1.0).abs() < 1e-2);
        assert!(jumping < on_ground);
        assert!(shadow_size(&arena, 0.5, open_ground + Vec3::Y * 20.0).is_none());
    }
}
