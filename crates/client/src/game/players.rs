//! How players look, and how their simulation state is turned into
//! a `Transform` and animations.
//!
//! Replicated players arrive in one of two flavors:
//! - our own player is `Predicted`: simulated locally ahead of the server, and smoothed between
//!   fixed ticks with frame interpolation;
//! - other players are `Interpolated`: shown slightly in the past, between two server updates.
//!
//! Either way the networked components ([`Position`], [`Heading`]) hold the value to display by
//! the end of the frame, so a single system copies them into the `Transform`.

use super::PresentationSystems;
use super::render::{INK, ToonMaterial, flat};
use bevy::gltf::GltfMaterialName;
use bevy::math::ops;
use bevy::prelude::*;
use bevy::world_serialization::{WorldAssetRoot, WorldInstanceReady};
use bevy_mod_outline::{OutlineMode, OutlineVolume};
use core::f32::consts::PI;
use core::time::Duration;
use lightyear::prelude::{Controlled, FrameInterpolate, Predicted};
use sukid_shared::protocol::{Heading, PlayerId, Position, Stance, VerticalVelocity};
use sukid_shared::{arena, player};

const CHARACTER_MODEL: &str = "models/characters/character.glb";
/// The bone of the character's skeleton that holds items.
const HAND_BONE: &str = "mixamorig:RightHand";
/// The glTF animation names of the character's clips, in the order of [`Clip`].
const CLIPS: [&str; 4] = ["idle", "walk", "run", "jump"];
/// How fast the body reaches its new height when crouching or standing up, per second: the
/// stance changes at once in the simulation, but snapping the body would look jarring.
const STANCE_SMOOTHING: f32 = 18.0;
/// How fast the displayed speed follows the real one, per second: positions arrive in steps.
const SPEED_SMOOTHING: f32 = 12.0;

/// Marks the player entities whose visuals were spawned.
#[derive(Component)]
pub(super) struct PlayerVisuals;

/// The displayed height of a player's body: it follows its stance, smoothly.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(super) struct BodyHeight(pub f32);

/// The character's model, a child of the player entity.
#[derive(Component)]
struct Body {
    /// The player's color, on the character's cape.
    color: Color,
}

/// How fast a player moves on the ground, measured from its displayed position.
#[derive(Component, Default)]
struct Motion {
    last: Option<Vec3>,
    speed: f32,
}

/// The entity playing a player's animations, inside its model.
#[derive(Component)]
struct Rig(Entity);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Clip {
    Idle,
    Walk,
    Run,
    Jump,
}

/// The right hand of a player, where what it holds is shown.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct Hand {
    /// A child of the player entity.
    pub entity: Entity,
    /// Where the skeleton has it, relative to the player.
    pub position: Vec3,
}

impl Hand {
    /// Until the model is loaded.
    const DEFAULT_POSITION: Vec3 = Vec3::new(0.4, 0.9, -0.1);
}

/// The bone of a player's skeleton that its [`Hand`] follows.
#[derive(Component, Clone, Copy, Debug)]
struct HandBone(Entity);

/// Filter matching the player controlled by this client.
pub(super) type LocalPlayer = (With<PlayerVisuals>, With<Controlled>);

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Startup, load_character);
    app.add_systems(
        Update,
        (
            spawn_visuals,
            enable_frame_interpolation,
            animate,
            follow_hand_bones,
        ),
    );
    app.add_systems(
        PostUpdate,
        (sync_transforms, animate_stance).in_set(PresentationSystems::SyncTransforms),
    );
    app.add_observer(setup_character);
}

/// The character's model and clips, and the graph that plays them (once the model is loaded).
#[derive(Resource)]
struct CharacterAssets {
    scene: Handle<WorldAsset>,
    gltf: Handle<Gltf>,
    graph: Handle<AnimationGraph>,
    nodes: Vec<AnimationNodeIndex>,
}

fn load_character(mut commands: Commands, assets: Res<AssetServer>) {
    commands.insert_resource(CharacterAssets {
        scene: assets.load(GltfAssetLabel::Scene(0).from_asset(CHARACTER_MODEL)),
        gltf: assets.load(CHARACTER_MODEL),
        graph: default(),
        nodes: Vec::new(),
    });
}

/// Gives players a body once their state is known (interpolated players get their first state a
/// little after being spawned, when the interpolation timeline reaches it).
fn spawn_visuals(
    players: Query<(Entity, &PlayerId, &Position, &Heading), Without<PlayerVisuals>>,
    character: Res<CharacterAssets>,
    mut commands: Commands,
) {
    for (entity, id, position, heading) in &players {
        commands.entity(entity).insert((
            PlayerVisuals,
            BodyHeight(player::HEIGHT),
            Motion::default(),
            Transform::from_translation(position.0).with_rotation(heading.to_quat()),
            Visibility::default(),
            children![(
                Body {
                    color: player_color(*id)
                },
                WorldAssetRoot(character.scene.clone()),
                // The model faces +Z, players face -Z.
                Transform::from_rotation(Quat::from_rotation_y(PI)),
            )],
        ));
        // After the body: inserting `children!` replaces the existing children.
        let hand = commands
            .spawn((
                Name::new("Hand"),
                ChildOf(entity),
                Transform::from_translation(Hand::DEFAULT_POSITION),
                Visibility::default(),
            ))
            .id();
        commands.entity(entity).insert(Hand {
            entity: hand,
            position: Hand::DEFAULT_POSITION,
        });
    }
}

/// Once a model is spawned: cel-shaded colors and ink outline on its meshes, and its clips on its
/// animation player.
fn setup_character(
    ready: On<WorldInstanceReady>,
    bodies: Query<(&Body, &ChildOf)>,
    children: Query<&Children>,
    names: Query<&Name>,
    zones: Query<&GltfMaterialName, With<Mesh3d>>,
    drawn: Query<&MeshMaterial3d<StandardMaterial>>,
    animation_players: Query<(), With<AnimationPlayer>>,
    gltfs: Res<Assets<Gltf>>,
    mut character: ResMut<CharacterAssets>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
    mut standard_materials: ResMut<Assets<StandardMaterial>>,
    mut materials: ResMut<Assets<ToonMaterial>>,
    mut commands: Commands,
) {
    let Ok((body, &ChildOf(player))) = bodies.get(ready.entity) else {
        return;
    };
    if character.nodes.is_empty()
        && let Some(gltf) = gltfs.get(&character.gltf)
        && CLIPS
            .iter()
            .all(|name| gltf.named_animations.contains_key(*name))
    {
        let clips = CLIPS.map(|name| gltf.named_animations[name].clone());
        let (graph, nodes) = AnimationGraph::from_clips(clips);
        character.graph = graphs.add(graph);
        character.nodes = nodes;
    }
    for entity in children.iter_descendants(ready.entity) {
        if let Ok(zone) = zones.get(entity) {
            // The face keeps its drawing, unshaded like an anime face, cut out along its transparency.
            if matches!(zone.0.as_str(), "eyes" | "mouth") {
                if let Ok(face) = drawn.get(entity)
                    && let Some(mut face) = standard_materials.get_mut(face)
                {
                    face.unlit = true;
                    face.alpha_mode = AlphaMode::Mask(0.5);
                }
                continue;
            }
            let color = if zone.0 == "cape" {
                body.color
            } else {
                zone_color(&zone.0)
            };
            commands
                .entity(entity)
                .remove::<MeshMaterial3d<StandardMaterial>>()
                .insert((
                    MeshMaterial3d(materials.add(flat(color))),
                    OutlineVolume {
                        visible: true,
                        width: 2.0,
                        colour: INK,
                    },
                    OutlineMode::FloodFlat,
                ));
        }
        if names
            .get(entity)
            .is_ok_and(|name| name.as_str() == HAND_BONE)
        {
            commands.entity(player).insert(HandBone(entity));
        }
        if animation_players.contains(entity) {
            commands.entity(entity).insert((
                AnimationGraphHandle(character.graph.clone()),
                AnimationTransitions::new(),
            ));
            commands.entity(player).insert(Rig(entity));
        }
    }
}

/// The character's colors per zone.
fn zone_color(zone: &str) -> Color {
    match zone {
        "skin" => Color::srgb(0.65, 0.51, 0.44),
        "hair" => Color::srgb(0.12, 0.11, 0.10),
        "cape" => Color::srgb(0.19, 0.25, 0.25),
        "leather" => Color::srgb(0.29, 0.24, 0.21),
        "wraps" => Color::srgb(0.22, 0.18, 0.17),
        "trousers" => Color::srgb(0.17, 0.16, 0.15),
        "boots" => Color::srgb(0.26, 0.21, 0.19),
        _ => Color::srgb(0.19, 0.17, 0.16), // the gambison
    }
}

/// Idle, walk, run or jump, from how the player moves.
fn animate(
    time: Res<Time>,
    character: Res<CharacterAssets>,
    mut players: Query<(&Transform, &VerticalVelocity, &mut Motion, &Rig)>,
    mut animation_players: Query<(&mut AnimationPlayer, &mut AnimationTransitions)>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 || character.nodes.is_empty() {
        return;
    }
    for (transform, vertical_velocity, mut motion, &Rig(rig)) in &mut players {
        let position = transform.translation;
        let moved = motion
            .last
            .map_or(0.0, |last| (position - last).xz().length());
        motion.last = Some(position);
        motion.speed += (moved / dt - motion.speed) * (SPEED_SMOOTHING * dt).min(1.0);

        // Players also stand on props, which aren't part of the ground.
        let grounded = vertical_velocity.0 == 0.0 || position.y <= arena::ground(position) + 0.01;
        let clip = if !grounded {
            Clip::Jump
        } else if motion.speed > (player::WALK_SPEED + player::RUN_SPEED) / 2.0 {
            Clip::Run
        } else if motion.speed > 0.5 {
            Clip::Walk
        } else {
            Clip::Idle
        };
        let node = character.nodes[clip as usize];
        let Ok((mut animation_player, mut transitions)) = animation_players.get_mut(rig) else {
            continue;
        };
        if !animation_player.is_playing_animation(node) {
            let active = transitions.play(&mut animation_player, node, Duration::from_millis(200));
            if clip != Clip::Jump {
                active.repeat();
            }
        }
    }
}

/// Keeps the hands of players where their animated skeleton has them.
///
/// Only their position: items stay pointed where the player faces, whatever the arm does. Both
/// transforms are those of the last frame, so the hand is consistent with the body.
fn follow_hand_bones(
    mut players: Query<(&GlobalTransform, &HandBone, &mut Hand)>,
    bones: Query<&GlobalTransform>,
) {
    for (player, bone, mut hand) in &mut players {
        if let Ok(bone) = bones.get(bone.0) {
            let world_to_player = player.affine().inverse();
            hand.position = world_to_player.transform_point3(bone.translation());
        }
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

/// Lowers the body of crouching players: it's scaled down vertically, feet on the ground.
/// shortcut: the character has no crouch clip; squash the model until one is exported from Blender.
fn animate_stance(
    time: Res<Time>,
    mut players: Query<(&Stance, &mut BodyHeight, &Children)>,
    mut bodies: Query<&mut Transform, With<Body>>,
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
            if let Ok(mut transform) = bodies.get_mut(child) {
                transform.scale.y = height.0 / player::HEIGHT;
            }
        }
    }
}

/// A distinct, stable color per player.
fn player_color(id: PlayerId) -> Color {
    // Fibonacci hashing spreads any kind of id evenly around the color wheel.
    let hue = (id.0.to_bits().wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 40) as f32 / (1 << 24) as f32;
    Color::hsl(hue * 360.0, 0.55, 0.35)
}
