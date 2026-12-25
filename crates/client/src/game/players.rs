//! How players look, and how their simulation state is turned into
//! a `Transform` and animations. The dead are hidden: their body is a ragdoll now (see
//! [`super::corpses`]). Zombies are made of the same character (see [`super::npcs`]).
//!
//! Replicated players arrive in one of two flavors:
//! - our own player is `Predicted`: simulated locally ahead of the server, and smoothed between
//!   fixed ticks with frame interpolation;
//! - other players are `Interpolated`: shown slightly in the past, between two server updates.
//!
//! Either way the networked components ([`FramePosition`], [`Heading`]) hold the value to display
//! by the end of the frame, so a single system turns them into the `Transform`: in the car's frame
//! for a passenger.

use super::PresentationSystems;
use super::draw_distance::DrawDistance;
use super::render::{Lighting, RetroMaterial, RetroWorld, Stands};
use super::trains::ridden;
use bevy::ecs::system::SystemParam;
use bevy::gltf::GltfMaterialName;
use bevy::math::ops;
use bevy::prelude::*;
use bevy::world_serialization::{WorldAssetRoot, WorldInstanceReady};
use core::f32::consts::PI;
use core::time::Duration;
use lightyear::prelude::{Controlled, FrameInterpolate, PeerId, Predicted};
use std::collections::{HashMap, VecDeque};
use sukid_shared::arena::Arena;
use sukid_shared::config::TICK_DURATION;
use sukid_shared::life::Life;
use sukid_shared::npc::{Npc, NpcKind};
use sukid_shared::player::{self, GET_UP_TICKS};
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{
    FramePosition, Heading, PlayerId, Position, Stance, Traversal, VerticalVelocity,
};
use sukid_shared::ragdoll::{Corpse, Remains};
use sukid_shared::train::{Car, CarPlace};

const CHARACTER_MODEL: &str = "models/characters/character.glb";
/// The players' robot, on the character's skeleton (`tools/blender/robot.py`).
const ROBOT_MODEL: &str = "models/characters/robot.glb";
/// The Listener, on the character's skeleton too (`tools/blender/listener.py`).
const LISTENER_MODEL: &str = "models/characters/listener.glb";
/// The bones of the character's right arm, from the shoulder to the hand that holds items.
const ARM_BONES: [&str; 4] = [
    "mixamorig:RightShoulder",
    "mixamorig:RightArm",
    "mixamorig:RightForeArm",
    "mixamorig:RightHand",
];
/// The bones of the other arm, which only gestures move.
const LEFT_ARM_BONES: [&str; 4] = [
    "mixamorig:LeftShoulder",
    "mixamorig:LeftArm",
    "mixamorig:LeftForeArm",
    "mixamorig:LeftHand",
];
/// The bones gestures turn the upper body and the head with.
const SPINE_BONES: [&str; 3] = ["mixamorig:Spine", "mixamorig:Neck", "mixamorig:Head"];
/// The glTF animation names of the character's clips, in the order of [`Clip`].
const CLIPS: [&str; 9] = [
    "idle",
    "walk",
    "run",
    "jump",
    "crouch_idle",
    "crouch_walk",
    "slide",
    "climb",
    "get_up",
];
/// A player moving away from where it faces (aiming while walking backwards) plays its walk
/// backwards: this is how far from facing its movement must be, as the cosine of the angle.
const BACKWARDS: f32 = -0.3;
/// How long a dead player's body stays shown when its ragdoll doesn't come, in seconds.
const MAX_DEATH_GAP: f32 = 0.5;
/// Where the jump clip is when the feet leave the ground, in seconds: before that, the character
/// crouches to push off, but the simulation lifts the player at once. The clip's own takeoff and
/// touchdown (read from its knee bending) are 0.65 s and 1.35 s, as long as a jump on flat ground.
const JUMP_CLIP_TAKEOFF: f32 = 0.65;
/// How long a player must be on the ground before the jump clip gives way: when jump is held,
/// players touch the ground for a tick or two between jumps, and the clip must go on, to restart.
const LANDING_GRACE: f32 = 0.08;
/// How fast the camera reaches its new height when crouching or standing up, per second: the
/// stance changes at once in the simulation, but snapping the view would look jarring.
const STANCE_SMOOTHING: f32 = 18.0;
/// The speed that picks the clip is the distance covered over this many seconds. Frames don't
/// cover equal distances (the simulation ticks at a fixed rate, whatever the frame rate), so a
/// per-frame estimate swings by tens of percent at low frame rates; the distance over a window
/// doesn't depend on how it was split between frames.
const SPEED_WINDOW: f32 = 0.25;
/// Half-width of the speed band around the walk/run midpoint where the clip doesn't change: a
/// player running at full speed keeps running through the estimate's remaining noise, instead
/// of restarting the run cycle every few frames.
const RUN_HYSTERESIS: f32 = 0.7;
/// Below this speed a walking player stops; above [`WALK_START_SPEED`] an idle one starts walking.
const WALK_STOP_SPEED: f32 = 0.6;
const WALK_START_SPEED: f32 = 1.0;
/// How far above the ground a player still counts as on it, in meters.
const GROUND_MARGIN: f32 = 0.01;
/// A player is going up when it rises by more than this in a frame, in meters.
const RISE_THRESHOLD: f32 = 0.001;
/// How long one clip takes to give way to the next.
const CLIP_BLEND: Duration = Duration::from_millis(200);
/// Slides and climbs are quick: their clips take over faster.
const QUICK_BLEND: Duration = Duration::from_millis(80);

/// Marks the player entities whose visuals were spawned.
#[derive(Component)]
pub(super) struct PlayerVisuals;

/// The height the camera follows a player's body at: it follows its stance, smoothly.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(super) struct BodyHeight(pub f32);

/// The character's model, a child of the player (or zombie) entity.
#[derive(Component)]
pub(super) struct Body {
    pub outfit: Outfit,
}

/// How a character is dressed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Outfit {
    /// A player: its color is on the cape.
    Player(Color),
    /// A zombie, in one of its looks.
    Zombie(u8),
    /// The Listener, as it is.
    Listener,
}

impl Outfit {
    /// The outfit of whoever left a body.
    pub fn of(remains: Remains) -> Self {
        match remains {
            Remains::Player(peer) => Self::Player(player_color(peer)),
            Remains::Npc(npc) => Self::of_creature(npc),
        }
    }

    /// The outfit of a creature drawn as a character.
    pub fn of_creature(npc: Npc) -> Self {
        match npc.kind {
            NpcKind::Listener => Self::Listener,
            _ => Self::Zombie(npc.variant),
        }
    }

    /// Tells outfits apart as a key: a `Color` can't be one.
    fn key(self) -> (u8, [u8; 4]) {
        match self {
            Self::Player(cape) => (0, cape.to_srgba().to_u8_array()),
            Self::Zombie(variant) => (1, [variant, 0, 0, 0]),
            Self::Listener => (2, [0; 4]),
        }
    }

    /// The color of a zone of the character's model.
    fn color(self, zone: &str) -> Color {
        match self {
            Self::Player(cape) if zone == "cape" => cape,
            Self::Player(_) => zone_color(zone),
            Self::Zombie(variant) => zombie_color(zone, variant),
            Self::Listener => listener_color(zone),
        }
    }

    /// What the face's drawing is multiplied by.
    fn face(self) -> Color {
        match self {
            Self::Player(_) | Self::Listener => Color::WHITE,
            // Sunken, bloodshot eyes.
            Self::Zombie(_) => Color::srgb(0.85, 0.7, 0.62),
        }
    }
}

/// How fast a player moves on the ground, measured from its displayed position in its frame: a
/// passenger standing in a moving car stands still.
#[derive(Component, Default)]
pub(super) struct Motion {
    last: Option<FramePosition>,
    /// The `(frame duration, distance)` of the last frames, spanning about [`SPEED_WINDOW`].
    recent: VecDeque<(f32, f32)>,
    /// Their totals.
    window: (f32, f32),
    /// The clip playing, to apply hysteresis to the next choice.
    clip: Clip,
    /// Whether the player was going up at the last frame: a jump starts when it begins to.
    rising: bool,
    /// Which way it moved during the last frame, on the ground plane.
    heading_towards: Vec2,
    /// How long the player has been on the ground, in seconds.
    grounded_for: f32,
    /// Where the climb the clip plays started, to restart it for the next one.
    climb_from: Option<Vec3>,
}

impl Motion {
    /// The clip the player's body plays.
    pub fn clip(&self) -> Clip {
        self.clip
    }

    /// Records a frame and returns the speed over the last [`SPEED_WINDOW`] seconds.
    fn observe(&mut self, dt: f32, moved: f32) -> f32 {
        self.recent.push_back((dt, moved));
        self.window.0 += dt;
        self.window.1 += moved;
        // Keep the newest frames that fill the window, and no more.
        while let Some(&(oldest_dt, oldest_moved)) = self.recent.front()
            && self.window.0 - oldest_dt >= SPEED_WINDOW
        {
            self.recent.pop_front();
            self.window.0 -= oldest_dt;
            self.window.1 -= oldest_moved;
        }
        // Until a full window has been seen, the missing time counts as standing still.
        self.window.1 / self.window.0.max(SPEED_WINDOW)
    }

    /// Records whether a frame ends on the ground, and whether the player went up during it.
    fn footing(&mut self, dt: f32, on_ground: bool, lifted: bool) -> Footing {
        self.grounded_for = if on_ground {
            self.grounded_for + dt
        } else {
            0.0
        };
        // Only the jump clip waits before giving way: other clips react at once.
        let grounded = self.grounded_for >= LANDING_GRACE || (on_ground && self.clip != Clip::Jump);
        let jump_started = lifted && !self.rising;
        self.rising = lifted;
        Footing {
            grounded,
            jump_started,
        }
    }
}

/// How far a player moved since `last` in its frame: nothing when it changed frames, the same
/// place being somewhere else in the next one.
fn frame_step(last: Option<FramePosition>, now: FramePosition) -> Vec3 {
    last.filter(|last| last.car == now.car)
        .map_or(Vec3::ZERO, |last| now.feet - last.feet)
}

/// What the animation makes of a player's relation to the ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Footing {
    /// Whether to play a clip of the ground rather than the jump.
    grounded: bool,
    /// Whether the player just began to go up.
    jump_started: bool,
}

/// The clip for a player moving at `speed`; `previous` is the clip it was playing. Changing clip
/// restarts the animation, so the thresholds are different to enter and to leave a clip.
fn choose_clip(previous: Clip, speed: f32, grounded: bool, stance: Stance) -> Clip {
    // Sliding is on the ground, whatever the bumps.
    if stance == Stance::Sliding {
        return Clip::Slide;
    }
    if !grounded {
        return Clip::Jump;
    }
    if stance == Stance::Crouching {
        let walk_above = if previous == Clip::CrouchWalk {
            WALK_STOP_SPEED
        } else {
            WALK_START_SPEED
        };
        return if speed > walk_above {
            Clip::CrouchWalk
        } else {
            Clip::CrouchIdle
        };
    }
    let middle = (player::WALK_SPEED + player::RUN_SPEED) / 2.0;
    let run_above = match previous {
        Clip::Run => middle - RUN_HYSTERESIS,
        _ => middle + RUN_HYSTERESIS,
    };
    let walk_above = match previous {
        Clip::Walk | Clip::Run | Clip::CrouchWalk => WALK_STOP_SPEED,
        _ => WALK_START_SPEED,
    };
    if speed > run_above {
        Clip::Run
    } else if speed > walk_above {
        Clip::Walk
    } else {
        Clip::Idle
    }
}

/// The entity playing a character's animations, inside its model.
#[derive(Component)]
pub(super) struct Rig(pub Entity);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Clip {
    #[default]
    Idle,
    Walk,
    Run,
    Jump,
    CrouchIdle,
    CrouchWalk,
    Slide,
    Climb,
    GetUp,
}

impl Clip {
    /// Whether it's a walk the legs can play backwards.
    fn is_gait(self) -> bool {
        matches!(self, Clip::Walk | Clip::Run | Clip::CrouchWalk)
    }

    /// How long it takes to replace the previous one.
    fn blend(self) -> Duration {
        match self {
            Clip::Slide | Clip::Climb => QUICK_BLEND,
            _ => CLIP_BLEND,
        }
    }
}

/// The right hand of a player, where what it holds is shown: a child of the player entity,
/// following the hand of its skeleton (see [`super::held_items`]).
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct Hand(pub Entity);

impl Hand {
    /// Until the model is loaded.
    const DEFAULT_POSITION: Vec3 = Vec3::new(0.4, 0.9, -0.1);
}

/// The bones of a player's right arm, which aims and swings what it holds.
#[derive(Component, Clone, Debug)]
pub(super) struct ArmBones {
    /// From the character's model (a child of the player) down to the shoulder, which the arm
    /// hangs from.
    pub chain: Vec<Entity>,
    pub upper_arm: Entity,
    pub forearm: Entity,
    pub hand: Entity,
}

/// A bone, and the bones it hangs from, from the character's model (a child of the player) down
/// to its parent.
#[derive(Clone, Debug)]
pub(super) struct Bone {
    pub parents: Vec<Entity>,
    pub bone: Entity,
}

/// The other bones that gestures move (the right arm is [`ArmBones`]).
#[derive(Component, Clone, Debug)]
pub(super) struct GestureBones {
    pub left_arm: ArmBones,
    /// Turns the upper body.
    pub spine: Bone,
    pub neck: Bone,
    pub head: Entity,
}

/// Filter matching the player controlled by this client.
pub(super) type LocalPlayer = (With<PlayerVisuals>, With<Controlled>);

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Looks>();
    app.add_systems(Startup, load_character);
    app.add_systems(
        Update,
        (
            spawn_visuals,
            enable_frame_interpolation,
            animate.run_if(resource_exists::<Arena>),
            hide_the_dead,
        ),
    );
    app.add_systems(
        PostUpdate,
        (sync_transforms, follow_stance).in_set(PresentationSystems::SyncTransforms),
    );
    app.add_observer(setup_character);
}

/// The character's model and clips, and the graph that plays them (once the model is loaded).
#[derive(Resource)]
pub(super) struct CharacterAssets {
    /// The human: the zombies, and the clips every model plays.
    scene: Handle<WorldAsset>,
    /// The players' robot.
    robot: Handle<WorldAsset>,
    listener: Handle<WorldAsset>,
    gltf: Handle<Gltf>,
    graph: Handle<AnimationGraph>,
    nodes: Vec<AnimationNodeIndex>,
    /// The clips, in the order of [`Clip`].
    clips: Vec<Handle<AnimationClip>>,
}

impl CharacterAssets {
    /// The model of whoever wears `outfit`: players are robots, zombies were people.
    pub fn scene(&self, outfit: Outfit) -> Handle<WorldAsset> {
        match outfit {
            Outfit::Player(_) => self.robot.clone(),
            Outfit::Zombie(_) => self.scene.clone(),
            Outfit::Listener => self.listener.clone(),
        }
    }

    /// The node of a clip in the graph, once the model is loaded.
    pub fn node(&self, clip: Clip) -> Option<AnimationNodeIndex> {
        self.nodes.get(clip as usize).copied()
    }

    /// The asset of a clip, once the model is loaded.
    pub fn clip(&self, clip: Clip) -> Option<&Handle<AnimationClip>> {
        self.clips.get(clip as usize)
    }
}

fn load_character(mut commands: Commands, assets: Res<AssetServer>) {
    commands.insert_resource(CharacterAssets {
        scene: assets.load(GltfAssetLabel::Scene(0).from_asset(CHARACTER_MODEL)),
        robot: assets.load(GltfAssetLabel::Scene(0).from_asset(ROBOT_MODEL)),
        listener: assets.load(GltfAssetLabel::Scene(0).from_asset(LISTENER_MODEL)),
        gltf: assets.load(CHARACTER_MODEL),
        graph: default(),
        nodes: Vec::new(),
        clips: Vec::new(),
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
        let outfit = Outfit::Player(player_color(id.0));
        commands.entity(entity).insert((
            PlayerVisuals,
            LeavesABody,
            DrawDistance::of_size(player::HEIGHT),
            Stands {
                radius: 0.32 * player::SIZE,
                height: player::HEIGHT,
                middle: 0.0,
            },
            BodyHeight(player::HEIGHT),
            Motion::default(),
            Transform::from_translation(position.0).with_rotation(heading.to_quat()),
            Visibility::default(),
            children![(
                Body { outfit },
                WorldAssetRoot(character.scene(outfit)),
                // The model faces +Z, players face -Z.
                Transform::from_rotation(Quat::from_rotation_y(PI))
                    .with_scale(Vec3::splat(player::SIZE)),
            )],
        ));
        // After the body: inserting `children!` replaces the existing children.
        let hand = commands
            .spawn((
                Name::new("Hand"),
                ChildOf(entity),
                Transform::from_translation(Hand::DEFAULT_POSITION * player::SIZE),
                Visibility::default(),
            ))
            .id();
        commands.entity(entity).insert(Hand(hand));
    }
}

/// Once a model is spawned: the game's material on its meshes (the colors of its zones, the face's
/// drawing), and its clips on its animation player.
fn setup_character(
    ready: On<WorldInstanceReady>,
    bodies: Query<(&Body, &ChildOf)>,
    children: Query<&Children>,
    parents: Query<&ChildOf>,
    names: Query<&Name>,
    animation_players: Query<(), With<AnimationPlayer>>,
    gltfs: Res<Assets<Gltf>>,
    mut character: ResMut<CharacterAssets>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
    mut wardrobe: Wardrobe,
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
        character.clips = clips.to_vec();
        let (graph, nodes) = AnimationGraph::from_clips(clips);
        character.graph = graphs.add(graph);
        character.nodes = nodes;
    }
    wardrobe.dress(ready.entity, body.outfit, &mut commands);
    for entity in children.iter_descendants(ready.entity) {
        if animation_players.contains(entity) {
            commands.entity(entity).insert((
                AnimationGraphHandle(character.graph.clone()),
                AnimationTransitions::new(),
            ));
            commands.entity(player).insert(Rig(entity));
        }
    }
    let bone = |name: &str| {
        children
            .iter_descendants(ready.entity)
            .find(|entity| names.get(*entity).is_ok_and(|n| n.as_str() == name))
    };
    // From a bone up to the model, then the other way around.
    let path = |bone: Entity| {
        let mut chain = vec![bone];
        while let Some(&last) = chain.last()
            && last != ready.entity
            && let Ok(&ChildOf(parent)) = parents.get(last)
        {
            chain.push(parent);
        }
        chain.reverse();
        chain
    };
    let arm = |names: [&str; 4]| match names.map(bone) {
        [Some(shoulder), Some(upper_arm), Some(forearm), Some(hand)] => Some(ArmBones {
            chain: path(shoulder),
            upper_arm,
            forearm,
            hand,
        }),
        _ => None,
    };
    let right_arm = arm(ARM_BONES);
    let left_arm = arm(LEFT_ARM_BONES);
    if let Some(right_arm) = right_arm {
        commands.entity(player).insert(right_arm);
    }
    let hanging = |bone: Entity| {
        let mut parents = path(bone);
        parents.pop();
        Bone { parents, bone }
    };
    if let (Some(left_arm), [Some(spine), Some(neck), Some(head)]) =
        (left_arm, SPINE_BONES.map(bone))
    {
        commands.entity(player).insert(GestureBones {
            left_arm,
            spine: hanging(spine),
            neck: hanging(neck),
            head,
        });
    }
}

/// Puts the game's material on the meshes of a character's model: the colors of its zones (the
/// player's color on its cape), and the face's drawing.
#[derive(SystemParam)]
pub(super) struct Wardrobe<'w, 's> {
    children: Query<'w, 's, &'static Children>,
    zones: Query<'w, 's, &'static GltfMaterialName, With<Mesh3d>>,
    drawn: Query<'w, 's, &'static MeshMaterial3d<StandardMaterial>>,
    standard_materials: Res<'w, Assets<StandardMaterial>>,
    world: Res<'w, RetroWorld>,
    materials: ResMut<'w, Assets<RetroMaterial>>,
    looks: ResMut<'w, Looks>,
}

/// The materials of the characters' zones, by outfit and zone: those dressed alike (zombies, the
/// bodies of the dead) share them. Each would otherwise be a new asset, drawn on its own.
#[derive(Resource, Default)]
pub(super) struct Looks(HashMap<((u8, [u8; 4]), String), Handle<RetroMaterial>>);

impl Wardrobe<'_, '_> {
    /// Dresses the model spawned under `model`.
    pub fn dress(&mut self, model: Entity, outfit: Outfit, commands: &mut Commands) {
        for entity in self.children.iter_descendants(model) {
            let Ok(zone) = self.zones.get(entity) else {
                continue;
            };
            let key = (outfit.key(), zone.0.clone());
            let handle = match self.looks.0.get(&key) {
                Some(handle) => handle.clone(),
                None => {
                    let look = self.look(entity, &zone.0, outfit);
                    let handle = self.materials.add(look);
                    self.looks.0.insert(key, handle.clone());
                    handle
                }
            };
            commands
                .entity(entity)
                .remove::<MeshMaterial3d<StandardMaterial>>()
                .insert(MeshMaterial3d(handle));
        }
    }

    /// The material of the mesh `entity`, a `zone` of the model, in `outfit`.
    fn look(&self, entity: Entity, zone: &str, outfit: Outfit) -> RetroMaterial {
        if matches!(zone, "eyes" | "mouth") {
            // The face keeps its drawing, cut out along its transparency.
            let face = self
                .drawn
                .get(entity)
                .ok()
                .and_then(|face| self.standard_materials.get(face));
            let drawing = LinearRgba::from(face.map_or(Color::WHITE, |face| face.base_color));
            let tint = LinearRgba::from(outfit.face()).to_vec4() * drawing.to_vec4();
            self.world
                .material(LinearRgba::from_vec4(tint).into(), Lighting::Dynamic)
                .with_texture(face.and_then(|face| face.base_color_texture.clone()))
                .with_alpha_mode(AlphaMode::Mask(0.5))
        } else {
            self.world.material(outfit.color(zone), Lighting::Dynamic)
        }
    }
}

/// The colors per zone of a player's robot (its plates, `cape`, are the player's color), and of
/// the human it was modelled on.
fn zone_color(zone: &str) -> Color {
    match zone {
        "metal" => Color::srgb(0.46, 0.47, 0.5),
        "joint" => Color::srgb(0.13, 0.13, 0.14),
        "visor" => Color::srgb(1.0, 0.82, 0.35),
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

/// A zombie's colors per zone: grey-green skin, and rags whose colors are faded and soiled.
fn zombie_color(zone: &str, variant: u8) -> Color {
    let rags = [
        Color::srgb(0.24, 0.22, 0.17),
        Color::srgb(0.27, 0.16, 0.14),
        Color::srgb(0.17, 0.2, 0.22),
    ];
    let rag = rags[usize::from(variant) % rags.len()];
    match zone {
        "skin" => Color::srgb(0.43, 0.49, 0.37),
        "hair" => Color::srgb(0.16, 0.15, 0.12),
        "cape" | "wraps" => rag.mix(&Color::srgb(0.3, 0.27, 0.2), 0.3),
        "leather" | "boots" => Color::srgb(0.2, 0.17, 0.14),
        "trousers" => Color::srgb(0.14, 0.13, 0.12),
        _ => rag,
    }
}

/// The Listener's colors per zone: a corpse's skin, bone, and the rags of a coat.
fn listener_color(zone: &str) -> Color {
    match zone {
        "bone" => Color::srgb(0.72, 0.68, 0.58),
        "ear" => Color::srgb(0.96, 0.86, 0.78),
        "maw" => Color::srgb(0.1, 0.04, 0.05),
        "cloth" => Color::srgb(0.17, 0.18, 0.21),
        _ => Color::srgb(0.4, 0.4, 0.42), // the skin
    }
}

/// Idle, walk, run or jump, standing or crouching, slide or climb, from how the player moves.
fn animate(
    time: Res<Time>,
    arena: Res<Arena>,
    character: Res<CharacterAssets>,
    clips: Res<Assets<AnimationClip>>,
    cars: Query<(&Car, &CarPlace)>,
    mut players: Query<(
        &Transform,
        &FramePosition,
        &VerticalVelocity,
        &Stance,
        &Traversal,
        &mut Motion,
        &Rig,
    )>,
    mut animation_players: Query<(&mut AnimationPlayer, &mut AnimationTransitions)>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 || character.nodes.is_empty() {
        return;
    }
    for (transform, frame, vertical_velocity, stance, traversal, mut motion, &Rig(rig)) in
        &mut players
    {
        let position = transform.translation;
        let step = frame_step(motion.last, *frame);
        let moved = step.xz().length();
        if moved > 0.0 {
            // Facing is in the world: so is the way it walks.
            let turn = ridden(frame, &cars).map_or(Quat::IDENTITY, |place| place.rotation());
            motion.heading_towards = (turn * step).xz().normalize_or_zero();
        }
        let lifted = step.y > RISE_THRESHOLD;
        motion.last = Some(*frame);
        let speed = motion.observe(dt, moved);

        // Players also stand on props, which aren't part of the ground.
        let on_ground =
            vertical_velocity.0 == 0.0 || position.y <= arena.ground(position) + GROUND_MARGIN;
        let Footing {
            grounded,
            jump_started,
        } = motion.footing(dt, on_ground, lifted);
        let climb = match traversal {
            Traversal::Climb(climb) => Some(*climb),
            Traversal::Free | Traversal::Asleep | Traversal::Waking(_) => None,
        };
        // On the floor: how far up it got, and whether it's getting up.
        let waking = match traversal {
            Traversal::Asleep => Some((0.0, false)),
            Traversal::Waking(ticks) => Some((f32::from(*ticks) / f32::from(GET_UP_TICKS), true)),
            Traversal::Free | Traversal::Climb(_) => None,
        };
        let clip = if climb.is_some() {
            Clip::Climb
        } else if waking.is_some() {
            Clip::GetUp
        } else {
            choose_clip(motion.clip, speed, grounded, *stance)
        };
        let node = character.nodes[clip as usize];
        // Walking away from where it faces: the legs walk backwards.
        let facing = (transform.rotation * Vec3::NEG_Z).xz();
        let backwards = clip.is_gait() && facing.dot(motion.heading_towards) < BACKWARDS;
        let Ok((mut animation_player, mut transitions)) = animation_players.get_mut(rig) else {
            continue;
        };
        // Only recorded once it can be played: the next choice depends on the clip playing.
        motion.clip = clip;
        let new_climb = climb.is_some_and(|climb| motion.climb_from != Some(climb.from));
        motion.climb_from = climb.map(|climb| climb.from);
        if let Some(climb) = climb {
            if new_climb || !animation_player.is_playing_animation(node) {
                // The clip lasts as long as the climb, from where the climb is (others see it
                // arrive a little late, and a climb may follow another one at once).
                let length = character
                    .clip(Clip::Climb)
                    .and_then(|climb| clips.get(climb))
                    .map_or(1.0, |clip| clip.duration());
                let seconds = f32::from(climb.duration()) * TICK_DURATION.as_secs_f32();
                let active = transitions.play(&mut animation_player, node, clip.blend());
                active.replay();
                active
                    .set_speed(length / seconds)
                    .seek_to(climb.progress() * length);
            }
        } else if let Some((progress, getting_up)) = waking {
            // As long as getting up lasts, from where it is (others see it a little late); held
            // on its first frame while asleep.
            let length = character
                .clip(Clip::GetUp)
                .and_then(|clip| clips.get(clip))
                .map_or(1.0, |clip| clip.duration());
            let speed = if getting_up {
                length / (f32::from(GET_UP_TICKS) * TICK_DURATION.as_secs_f32())
            } else {
                0.0
            };
            if !animation_player.is_playing_animation(node) {
                transitions
                    .play(&mut animation_player, node, Duration::ZERO)
                    .set_speed(speed)
                    .seek_to(progress * length);
            } else if let Some(active) = animation_player.animation_mut(node)
                && active.speed() != speed
            {
                active.set_speed(speed);
            }
        } else if !animation_player.is_playing_animation(node) {
            let active = transitions.play(&mut animation_player, node, clip.blend());
            if clip == Clip::Jump {
                active.seek_to(JUMP_CLIP_TAKEOFF);
            } else {
                active.set_speed(1.0).repeat();
            }
        } else if let Some(active) = animation_player.animation_mut(node)
            && clip.is_gait()
        {
            let speed = if backwards { -1.0 } else { 1.0 };
            if active.speed() != speed {
                active.set_speed(speed);
            }
        }
        if clip == Clip::Jump
            && jump_started
            && animation_player.is_playing_animation(node)
            && let Some(active) = animation_player.animation_mut(node)
        {
            // Another jump, in a row: the clip starts again.
            active.replay();
            active.seek_to(JUMP_CLIP_TAKEOFF);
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

/// Puts players where they stand in their frame (corrections eased, see the protocol): a passenger
/// in its car wherever the car is this frame, so that it moves with it, smoothly, however late the
/// car is seen. The downed are where their body is, wherever it's carried: their voice comes from
/// there, and their name floats over it.
pub(super) fn sync_transforms(
    mut players: Query<(&FramePosition, &Heading, &Life, &mut Transform), With<PlayerVisuals>>,
    cars: Query<(&Car, &CarPlace)>,
    parts: Query<(&Corpse, &PropKind, &Position), Without<PlayerVisuals>>,
) {
    for (frame, heading, life, mut transform) in &mut players {
        let body = life.down().and_then(|down| {
            parts.iter().find(|(corpse, kind, _)| {
                corpse.id == down.corpse && **kind == PropKind::Body(corpse.of.skeleton().root())
            })
        });
        // A car not seen yet: its passenger stays where it was.
        let at = match (body, frame.car) {
            (Some((.., body)), _) => body.0,
            (None, None) => frame.feet,
            (None, Some(_)) => match ridden(frame, &cars) {
                Some(place) => place.to_world(frame.feet),
                None => continue,
            },
        };
        transform.set_if_neq(
            Transform::from_translation(at)
                .with_rotation(heading.to_quat())
                .with_scale(transform.scale),
        );
    }
}

/// Follows the height of crouching players' bodies, smoothly: the camera looks from there. The
/// body itself crouches with its own clips.
fn follow_stance(time: Res<Time>, mut players: Query<(&Stance, &mut BodyHeight)>) {
    for (stance, mut height) in &mut players {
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
    }
}

/// When a player or a creature was last seen dying, in seconds of the clock.
#[derive(Component)]
struct SeenDying(f32);

/// Marks what is hidden once dead, for its body to take its place: players and creatures.
#[derive(Component)]
pub(super) struct LeavesABody;

/// Hides the dead and the downed: their body is the ragdoll they left. A dead player or creature stays shown until
/// its ragdoll appears (it's interpolated, a little later than the news of the death reaches the
/// owner), and a player shows again when it comes back.
fn hide_the_dead(
    time: Res<Time>,
    mut players: Query<(Entity, &Life, &mut Visibility, Option<&SeenDying>), With<LeavesABody>>,
    corpses: Query<&Corpse, With<Transform>>,
    mut commands: Commands,
) {
    let now = time.elapsed_secs();
    for (entity, life, mut visibility, seen) in &mut players {
        match (life.corpse(), seen) {
            (None, seen) => {
                visibility.set_if_neq(Visibility::Inherited);
                if seen.is_some() {
                    commands.entity(entity).remove::<SeenDying>();
                }
            }
            (Some(_), None) => {
                commands.entity(entity).insert(SeenDying(now));
            }
            (Some(body), Some(seen)) => {
                let body_shown = corpses.iter().any(|corpse| corpse.id == body);
                if body_shown || now - seen.0 > MAX_DEATH_GAP {
                    visibility.set_if_neq(Visibility::Hidden);
                }
            }
        }
    }
}

/// A distinct, stable color per player.
pub(super) fn player_color(peer: PeerId) -> Color {
    Color::hsl(player_hue(peer), 0.55, 0.35)
}

/// The player's color, light enough for its name to stand out in the interface.
pub(super) fn name_color(peer: PeerId) -> Color {
    Color::hsl(player_hue(peer), 0.8, 0.7)
}

fn player_hue(peer: PeerId) -> f32 {
    // Fibonacci hashing spreads any kind of id evenly around the color wheel.
    let hue = (peer.to_bits().wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 40) as f32 / (1 << 24) as f32;
    hue * 360.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Feeds `seconds` of steady motion at `speed`, with frames lasting `frame_times` in turn.
    fn run(motion: &mut Motion, speed: f32, seconds: f32, frame_times: &[f32]) -> Vec<f32> {
        let (mut elapsed, mut i, mut estimates) = (0.0, 0, Vec::new());
        while elapsed < seconds {
            let dt = frame_times[i % frame_times.len()];
            estimates.push(motion.observe(dt, speed * dt));
            elapsed += dt;
            i += 1;
        }
        estimates
    }

    #[test]
    fn steady_run_keeps_running_whatever_the_frame_pacing() {
        // Uneven frames, like a 64 Hz simulation shown at ~30 fps: a few slow ones among them.
        for frame_times in [
            vec![1.0 / 30.0],
            vec![1.0 / 30.0, 1.0 / 30.0, 1.0 / 20.0, 1.0 / 60.0, 1.0 / 14.0],
            vec![1.0 / 144.0, 1.0 / 144.0, 1.0 / 40.0],
        ] {
            let mut motion = Motion::default();
            let mut clip = Clip::Idle;
            let mut changes = 0;
            for speed in run(&mut motion, player::RUN_SPEED, 6.0, &frame_times) {
                let next = choose_clip(clip, speed, true, Stance::Standing);
                changes += usize::from(next != clip);
                clip = next;
            }
            // Idle -> Walk -> Run while accelerating from standing still, then no more changes.
            assert!(
                changes <= 2,
                "{changes} clip changes with frames {frame_times:?}"
            );
            assert_eq!(clip, Clip::Run);
        }
    }

    #[test]
    fn a_passenger_standing_in_a_moving_car_stands_still_and_changing_frames_is_no_step() {
        let car = Some(Car { train: 1, index: 0 });
        let at = |car, x| FramePosition {
            car,
            feet: Vec3::new(x, 1.1, 0.0),
        };
        // The car moved 2 m in the world; the passenger stood where it was in it.
        assert_eq!(frame_step(Some(at(car, 3.0)), at(car, 3.0)), Vec3::ZERO);
        assert_eq!(frame_step(Some(at(car, 3.0)), at(car, 3.5)), Vec3::X * 0.5);
        // Getting off: its feet in the world are far from where they were in the car.
        assert_eq!(frame_step(Some(at(car, 3.0)), at(None, 40.0)), Vec3::ZERO);
        assert_eq!(frame_step(None, at(None, 40.0)), Vec3::ZERO);
    }

    #[test]
    fn steady_walk_stays_walking() {
        let mut motion = Motion::default();
        let mut clip = Clip::Idle;
        let frames = [1.0 / 30.0, 1.0 / 14.0, 1.0 / 60.0];
        for speed in run(&mut motion, player::WALK_SPEED, 6.0, &frames) {
            clip = choose_clip(clip, speed, true, Stance::Standing);
        }
        assert_eq!(clip, Clip::Walk);
    }

    #[test]
    fn stopping_and_jumping_still_react() {
        let mut motion = Motion::default();
        run(&mut motion, player::RUN_SPEED, 2.0, &[1.0 / 60.0]);
        let speeds = run(&mut motion, 0.0, 0.6, &[1.0 / 60.0]);
        assert_eq!(
            choose_clip(Clip::Run, *speeds.last().unwrap(), true, Stance::Standing),
            Clip::Idle
        );
        assert_eq!(
            choose_clip(Clip::Run, player::RUN_SPEED, false, Stance::Standing),
            Clip::Jump
        );
    }

    #[test]
    fn crouching_players_crouch_whatever_their_speed() {
        let crouch = |previous, speed| choose_clip(previous, speed, true, Stance::Crouching);
        assert_eq!(crouch(Clip::Run, 0.0), Clip::CrouchIdle);
        assert_eq!(crouch(Clip::Idle, player::CROUCH_SPEED), Clip::CrouchWalk);
        assert_eq!(
            crouch(Clip::CrouchWalk, player::RUN_SPEED),
            Clip::CrouchWalk
        );
        // Jumping out of a crouch jumps.
        let airborne = choose_clip(Clip::CrouchIdle, 0.0, false, Stance::Crouching);
        assert_eq!(airborne, Clip::Jump);
    }

    #[test]
    fn sliding_players_slide_whatever_their_speed_and_footing() {
        for (speed, grounded) in [(player::RUN_SPEED, true), (0.0, true), (2.0, false)] {
            let clip = choose_clip(Clip::Run, speed, grounded, Stance::Sliding);
            assert_eq!(clip, Clip::Slide);
            assert!(!clip.is_gait(), "a slide never plays backwards");
        }
    }

    #[test]
    fn run_and_walk_do_not_flip_inside_the_hysteresis_band() {
        let middle = (player::WALK_SPEED + player::RUN_SPEED) / 2.0;
        assert_eq!(
            choose_clip(Clip::Run, middle, true, Stance::Standing),
            Clip::Run
        );
        assert_eq!(
            choose_clip(Clip::Walk, middle, true, Stance::Standing),
            Clip::Walk
        );
    }

    const FRAME: f32 = 1.0 / 60.0;

    /// Plays frames of `(on the ground, going up)` and returns the clip of each, standing still,
    /// along with whether a jump started on it.
    fn jumps(motion: &mut Motion, frames: &[(bool, bool)]) -> Vec<(Clip, bool)> {
        frames
            .iter()
            .map(|&(on_ground, lifted)| {
                let footing = motion.footing(FRAME, on_ground, lifted);
                motion.clip = choose_clip(motion.clip, 0.0, footing.grounded, Stance::Standing);
                (motion.clip, footing.jump_started)
            })
            .collect()
    }

    const STANDING: (bool, bool) = (true, false);
    const GOING_UP: (bool, bool) = (false, true);
    const FALLING: (bool, bool) = (false, false);

    #[test]
    fn each_jump_starts_once() {
        let mut motion = Motion::default();
        let mut frames = vec![STANDING; 10];
        frames.extend([GOING_UP; 20]);
        frames.extend([FALLING; 20]);
        let played = jumps(&mut motion, &frames);
        let starts: Vec<usize> = (0..played.len()).filter(|&i| played[i].1).collect();
        assert_eq!(starts, [10]);
        assert!(played[10..].iter().all(|&(clip, _)| clip == Clip::Jump));
    }

    #[test]
    fn jumps_in_a_row_keep_the_jump_clip_and_each_one_starts() {
        let mut motion = Motion::default();
        let mut frames = Vec::new();
        for _ in 0..3 {
            frames.extend([GOING_UP; 20]);
            frames.extend([FALLING; 20]);
            // Jump is held: the player barely touches the ground.
            frames.push(STANDING);
        }
        let played = jumps(&mut motion, &frames);
        assert_eq!(played.iter().filter(|&&(_, started)| started).count(), 3);
        assert!(played.iter().all(|&(clip, _)| clip == Clip::Jump));
    }

    #[test]
    fn the_jump_clip_gives_way_once_the_player_has_landed_for_a_moment() {
        let mut motion = Motion::default();
        jumps(&mut motion, &[GOING_UP; 10]);
        let landed = jumps(&mut motion, &[STANDING; 12]);
        let first_idle = landed.iter().position(|&(clip, _)| clip == Clip::Idle);
        // The first frame at which the time on the ground reaches the grace period.
        let expected = (LANDING_GRACE / FRAME).ceil() as usize - 1;
        assert_eq!(first_idle, Some(expected), "{landed:?}");
    }

    #[test]
    fn players_who_are_not_jumping_are_on_the_ground_at_once() {
        let mut motion = Motion::default();
        assert!(motion.footing(FRAME, true, false).grounded);
        // Going up a step or a ramp doesn't start the jump clip.
        assert!(motion.footing(FRAME, true, true).grounded);
    }
}
