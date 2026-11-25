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
use bevy::math::ops;
use bevy::prelude::*;
use lightyear::prelude::{Controlled, FrameInterpolate, Predicted};
use sukid_shared::player;
use sukid_shared::protocol::{Heading, PlayerId, Position, Stance};

/// Height of the visor showing where a player looks, when standing.
const VISOR_HEIGHT: f32 = 1.45;
/// How fast the body reaches its new height when crouching or standing up, per second: the
/// stance changes at once in the simulation, but snapping the body would look jarring.
const STANCE_SMOOTHING: f32 = 18.0;

/// Marks the player entities whose visuals were spawned.
#[derive(Component)]
pub(super) struct PlayerVisuals;

/// The displayed height of a player's body: it follows its stance, smoothly.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(super) struct BodyHeight(pub f32);

#[derive(Component)]
struct Body;

#[derive(Component)]
struct Visor;

/// The hand of a player: what it holds is shown there.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct Hand(pub Entity);

impl Hand {
    /// Where the hand of a standing player is: on its right, in front of it.
    pub const OFFSET: Vec3 = Vec3::new(0.48, 1.05, -0.32);
}

/// Marks the entity of a [`Hand`].
#[derive(Component)]
struct HandPart;

/// Filter matching the player controlled by this client.
pub(super) type LocalPlayer = (With<PlayerVisuals>, With<Controlled>);

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<PlayerAssets>();
    app.add_systems(Update, (spawn_visuals, enable_frame_interpolation));
    app.add_systems(
        PostUpdate,
        (sync_transforms, animate_stance).in_set(PresentationSystems::SyncTransforms),
    );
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
        let body = meshes.add(Capsule3d::new(
            player::RADIUS,
            player::HEIGHT - 2.0 * player::RADIUS,
        ));
        let visor = meshes.add(Cuboid::new(0.5, 0.14, 0.12));
        let visor_material =
            world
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
            BodyHeight(player::HEIGHT),
            Transform::from_translation(position.0).with_rotation(heading.to_quat()),
            Visibility::default(),
            children![
                (
                    Body,
                    Mesh3d(assets.body.clone()),
                    MeshMaterial3d(body_material),
                    Transform::from_xyz(0.0, player::HEIGHT / 2.0, 0.0),
                ),
                (
                    Visor,
                    Mesh3d(assets.visor.clone()),
                    MeshMaterial3d(assets.visor_material.clone()),
                    // On the front (-Z) of the body.
                    Transform::from_xyz(0.0, VISOR_HEIGHT, 0.04 - player::RADIUS),
                ),
            ],
        ));
        // After the other parts: inserting `children!` replaces the existing children.
        let hand = commands
            .spawn((
                Name::new("Hand"),
                ChildOf(entity),
                HandPart,
                Transform::from_translation(Hand::OFFSET),
                Visibility::default(),
            ))
            .id();
        commands.entity(entity).insert(Hand(hand));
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
        (
            With<PlayerVisuals>,
            Or<(Changed<Position>, Changed<Heading>)>,
        ),
    >,
) {
    for (position, heading, mut transform) in &mut players {
        transform.translation = position.0;
        transform.rotation = heading.to_quat();
    }
}

/// Lowers the body of crouching players: it's scaled down vertically, feet on the floor.
fn animate_stance(
    time: Res<Time>,
    mut players: Query<(&Stance, &mut BodyHeight, &Children)>,
    mut parts: Query<
        (&mut Transform, Has<Visor>, Has<HandPart>),
        Or<(With<Body>, With<Visor>, With<HandPart>)>,
    >,
) {
    for (stance, mut height, children) in &mut players {
        let target = player::body_height(*stance);
        if height.0 == target {
            continue;
        }
        // Exponential smoothing, independent of the frame rate.
        let remaining = (height.0 - target) * ops::exp(-STANCE_SMOOTHING * time.delta_secs());
        height.0 = if remaining.abs() < 1e-3 {
            target
        } else {
            target + remaining
        };
        for child in children.iter() {
            let Ok((mut transform, is_visor, is_hand)) = parts.get_mut(child) else {
                continue;
            };
            let lowered = player::HEIGHT - height.0;
            if is_visor {
                transform.translation.y = VISOR_HEIGHT - lowered;
            } else if is_hand {
                transform.translation.y = Hand::OFFSET.y - lowered;
            } else {
                transform.translation.y = height.0 / 2.0;
                transform.scale.y = height.0 / player::HEIGHT;
            }
        }
    }
}

/// A distinct, stable color per player.
fn player_color(id: PlayerId) -> Color {
    // Fibonacci hashing spreads any kind of id evenly around the color wheel.
    let hue = (id.0.to_bits().wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 40) as f32 / (1 << 24) as f32;
    Color::hsl(hue * 360.0, 0.65, 0.55)
}
