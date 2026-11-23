//! How players look, and how their simulation state is turned into a `Transform`.
//!
//! Replicated players arrive in one of two flavors:
//! - our own player is `Predicted`: simulated locally ahead of the server, and smoothed between
//!   fixed ticks with frame interpolation;
//! - other players are `Interpolated`: shown slightly in the past, between two server updates.
//!
//! Either way the networked components ([`Position`], [`Heading`]) hold the value to display by
//! the end of the frame, so a single system copies them into the `Transform`.

use super::PresentationSystems;
use bevy::prelude::*;
use lightyear::prelude::{Controlled, FrameInterpolate, Predicted};
use sukid_shared::player;
use sukid_shared::protocol::{Heading, PlayerId, Position};

/// Height of the visor showing where a player looks.
const VISOR_HEIGHT: f32 = 1.45;

/// Marks the player entities whose visuals were spawned.
#[derive(Component)]
pub(super) struct PlayerVisuals;

/// Filter matching the player controlled by this client.
pub(super) type LocalPlayer = (With<PlayerVisuals>, With<Controlled>);

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<PlayerAssets>();
    app.add_systems(Update, (spawn_visuals, enable_frame_interpolation));
    app.add_systems(PostUpdate, sync_transforms.in_set(PresentationSystems::SyncTransforms));
}

#[derive(Resource)]
struct PlayerAssets {
    body: Handle<Mesh>,
    visor: Handle<Mesh>,
    visor_material: Handle<StandardMaterial>,
}

impl FromWorld for PlayerAssets {
    fn from_world(world: &mut World) -> Self {
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        let body = meshes.add(Capsule3d::new(player::RADIUS, player::HEIGHT - 2.0 * player::RADIUS));
        let visor = meshes.add(Cuboid::new(0.5, 0.14, 0.12));
        let visor_material = world
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                base_color: Color::srgb(0.05, 0.07, 0.1),
                perceptual_roughness: 0.2,
                ..default()
            });
        Self {
            body,
            visor,
            visor_material,
        }
    }
}

/// Gives players a body once their state is known (interpolated players get their first state a
/// little after being spawned, when the interpolation timeline reaches it).
fn spawn_visuals(
    players: Query<(Entity, &PlayerId, &Position, &Heading), Without<PlayerVisuals>>,
    assets: Res<PlayerAssets>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut commands: Commands,
) {
    for (entity, id, position, heading) in &players {
        let body_material = materials.add(StandardMaterial {
            base_color: player_color(*id),
            perceptual_roughness: 0.6,
            ..default()
        });
        commands.entity(entity).insert((
            PlayerVisuals,
            Transform::from_translation(position.0).with_rotation(heading.to_quat()),
            Visibility::default(),
            children![
                (
                    Mesh3d(assets.body.clone()),
                    MeshMaterial3d(body_material),
                    Transform::from_xyz(0.0, player::HEIGHT / 2.0, 0.0),
                ),
                (
                    Mesh3d(assets.visor.clone()),
                    MeshMaterial3d(assets.visor_material.clone()),
                    // On the front (-Z) of the body.
                    Transform::from_xyz(0.0, VISOR_HEIGHT, 0.04 - player::RADIUS),
                ),
            ],
        ));
    }
}

/// Our predicted player is simulated at the tick rate: interpolate it between ticks.
fn enable_frame_interpolation(
    players: Query<Entity, (With<PlayerId>, With<Predicted>, Without<FrameInterpolate>)>,
    mut commands: Commands,
) {
    for player in &players {
        commands.entity(player).insert(FrameInterpolate);
    }
}

fn sync_transforms(
    mut players: Query<
        (&Position, &Heading, &mut Transform),
        (With<PlayerVisuals>, Or<(Changed<Position>, Changed<Heading>)>),
    >,
) {
    for (position, heading, mut transform) in &mut players {
        transform.translation = position.0;
        transform.rotation = heading.to_quat();
    }
}

/// A distinct, stable color per player.
fn player_color(id: PlayerId) -> Color {
    // Fibonacci hashing spreads any kind of id evenly around the color wheel.
    let hue = (id.0.to_bits().wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 40) as f32 / (1 << 24) as f32;
    Color::hsl(hue * 360.0, 0.65, 0.55)
}
