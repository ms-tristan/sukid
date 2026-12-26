//! Spray paint, as clients see it (see [`sukid_shared::paint`]): the splats the server makes, and
//! the paint on the screen of a player sprayed in the eyes.
//!
//! A splat is painted onto what is drawn where it landed (see [`surface`]): the triangles of the
//! city, a car's, a prop's or a body's model that it covers, cut to its square, wearing its
//! texture, a hair off them. Nothing drawn there, nothing painted: no splat hangs in the air. The
//! pieces go into one mesh per colour and per thing (per zone of the world, per mesh of a model,
//! per bone of a body), a child of it: they go where it goes, a car's sliding doors and a body's
//! limbs included.

mod surface;

use super::GameState;
use super::city::CityPart;
use super::coronas::Corona;
use super::glass::PaneVisual;
use super::mirrors::Reflected;
use super::render::{Lighting, RetroMaterial, RetroWorld};
use super::textures::{Texture, TextureLibrary};
use crate::AppState;
use crate::ui;
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::{NoFrustumCulling, VisibilityRange};
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::mesh::{PrimitiveTopology, VertexAttributeValues};
use bevy::picking::Pickable;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use core::f32::consts::TAU;
use lightyear::prelude::{Client, MessageReceiver};
use sukid_shared::paint::{Canvas, Paint, PaintedEyes, SPLAT_SIZE, Splat};
pub(super) use surface::Spray;
use surface::{Corner, Drawn};

/// How far off its surface a splat is drawn, in meters, against z-fighting.
// shortcut: splats of two colours on the same place fight; lift the later ones if it shows.
const LIFT: f32 = 0.008;
/// How wide a zone of the world's paint is, in meters: its own mesh.
const ZONE: f32 = 32.0;
/// At most this many splats are painted a frame: a newcomer gets every splat at once.
const PER_FRAME: usize = 64;
/// A splat on what isn't drawn yet (a model still loading) is tried again, this many frames.
const TRIES: u16 = 600;
/// How long paint in the eyes stays on the screen, in seconds, and for how long of it it fades.
const BLINDED: f32 = 4.0;
const FADE: f32 = 1.5;
/// In how many steps it fades: the picture has few colours.
const FADE_STEPS: f32 = 6.0;
/// The splats on a blinded screen: where their middle is, in fractions of its width and height,
/// and how wide they are, in lines of the picture.
const SCREEN_SPLATS: [(f32, f32, f32); 5] = [
    (0.5, 0.48, 420.0),
    (0.3, 0.35, 260.0),
    (0.72, 0.4, 300.0),
    (0.38, 0.7, 240.0),
    (0.66, 0.72, 280.0),
];

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<SplatMaterials>()
        .init_resource::<Layers>();
    app.add_systems(OnEnter(GameState::Playing), spawn_screen);
    app.add_systems(OnExit(AppState::InGame), |mut layers: ResMut<Layers>| {
        *layers = Layers::default();
    });
    app.add_systems(
        Update,
        (stretch_canvas, draw_splats, wipe_splats)
            .chain()
            .run_if(in_state(AppState::InGame)),
    );
    app.add_systems(
        Update,
        (receive, fade).chain().run_if(in_state(GameState::Playing)),
    );
}

/// The colour of a can, and of its splats, in daylight.
pub(super) fn color(paint: Paint) -> Color {
    match paint {
        Paint::Red => Color::srgb(0.78, 0.1, 0.08),
        Paint::Yellow => Color::srgb(0.95, 0.78, 0.1),
        Paint::Green => Color::srgb(0.18, 0.62, 0.2),
        Paint::Blue => Color::srgb(0.12, 0.3, 0.78),
        Paint::White => Color::srgb(0.92, 0.92, 0.9),
        Paint::Black => Color::srgb(0.06, 0.06, 0.07),
    }
}

/// The material of each colour's splats, in the order of [`Paint::ALL`]: cut out where the paint
/// is thin, so that it stays a spray's speckled edge.
#[derive(Resource)]
struct SplatMaterials(Vec<Handle<RetroMaterial>>);

impl FromWorld for SplatMaterials {
    fn from_world(world: &mut World) -> Self {
        let texture = world.resource::<TextureLibrary>().get(Texture::Spray);
        let materials: Vec<_> = Paint::ALL
            .map(|paint| {
                world
                    .resource::<RetroWorld>()
                    .material(color(paint), Lighting::Moving)
                    .with_texture(Some(texture.clone()))
                    .with_alpha_mode(AlphaMode::Mask(0.25))
            })
            .into();
        let mut assets = world.resource_mut::<Assets<RetroMaterial>>();
        Self(materials.into_iter().map(|m| assets.add(m)).collect())
    }
}

/// The world's splats are in its frame.
fn stretch_canvas(canvases: Query<Entity, Added<Canvas>>, mut commands: Commands) {
    for canvas in &canvases {
        commands
            .entity(canvas)
            .insert((Transform::IDENTITY, Visibility::default()));
    }
}

/// What a layer of paint is on, and of which colour: a thing (or one of its bones), and a zone of it
/// for the world.
type LayerKey = (Entity, Paint, IVec2);

/// One mesh of paint, of one colour, on one thing: its splats' pieces, in its frame.
#[derive(Default)]
struct Layer {
    entity: Option<Entity>,
    mesh: Handle<Mesh>,
    /// Each splat on it, and how many corners of the mesh are its.
    splats: Vec<(Entity, usize)>,
    corners: Vec<Corner>,
}

impl Layer {
    fn mesh(&self) -> Mesh {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, Default::default());
        let attribute = |f: fn(&Corner) -> [f32; 3]| self.corners.iter().map(f).collect::<Vec<_>>();
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, attribute(|c| c.position.into()));
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, attribute(|c| c.normal.into()));
        let uvs: Vec<[f32; 2]> = self.corners.iter().map(|c| c.uv.into()).collect();
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
        mesh
    }
}

/// Every layer of paint, and which one each splat is in.
#[derive(Resource, Default)]
struct Layers {
    layers: HashMap<LayerKey, Layer>,
    splats: HashMap<Entity, LayerKey>,
}

/// A splat painted (or that will never be): it isn't tried again.
#[derive(Component)]
struct Painted;

/// How many frames a splat waited for what it's on to be drawn.
#[derive(Component, Default)]
struct Waited(u16);

/// What may be painted on the world: the city's meshes, near (the far ones are cut coarser), but
/// its glass, which breaks, and its lamps' coronas, which turn.
type Scenery<'a> = (
    &'a Mesh3d,
    &'a GlobalTransform,
    &'a Aabb,
    Option<&'a VisibilityRange>,
);

/// Paints the splats that came, on what is drawn where they landed.
#[allow(clippy::too_many_arguments)]
fn draw_splats(
    mut splats: Query<(Entity, &Splat, Option<&mut Waited>), Without<Painted>>,
    canvases: Query<(), With<Canvas>>,
    scenery: Query<Scenery, (With<CityPart>, Without<PaneVisual>, Without<Corona>)>,
    models: Query<
        (&Mesh3d, &GlobalTransform, Option<&SkinnedMesh>),
        (Without<Corona>, Without<Reflected>),
    >,
    children: Query<&Children>,
    globals: Query<&GlobalTransform>,
    mut meshes: ResMut<Assets<Mesh>>,
    bindposes: Res<Assets<SkinnedMeshInverseBindposes>>,
    materials: Res<SplatMaterials>,
    mut layers: ResMut<Layers>,
    mut commands: Commands,
) {
    for (entity, splat, waited) in splats.iter_mut().take(PER_FRAME) {
        let Ok(on) = globals.get(splat.on) else {
            continue;
        };
        // Turned at random, though the same everywhere: by where it is.
        let spin = splat.at.dot(Vec3::new(37.1, 91.7, 53.3)).fract() * TAU;
        let spray = Spray::new(
            on.transform_point(splat.at),
            on.rotation() * splat.direction,
            SPLAT_SIZE,
            spin,
        );
        let reach = SPLAT_SIZE + surface::DEPTH;
        let world = canvases.contains(splat.on);
        let mut drawn: Vec<Drawn<Option<Entity>>> = Vec::new();
        if world {
            for (mesh, global, aabb, range) in &scenery {
                let far = range.is_some_and(|range| range.start_margin.start > 0.0);
                let middle = global.transform_point(aabb.center.into());
                let radius = Vec3::from(aabb.half_extents).length() * global.scale().max_element();
                if far || middle.distance(spray.center) > radius + reach {
                    continue;
                }
                if let Some(mesh) = meshes.get(&mesh.0) {
                    triangles(mesh, |_, p| global.transform_point(p), |_| None, &mut drawn);
                }
            }
        } else {
            for model in children.iter_descendants(splat.on) {
                let Ok((mesh, global, skin)) = models.get(model) else {
                    continue;
                };
                let Some(mesh) = meshes.get(&mesh.0) else {
                    continue;
                };
                match skin.and_then(|skin| Some((skin, bindposes.get(&skin.inverse_bindposes)?))) {
                    Some((skin, poses)) => skinned(mesh, skin, poses, &globals, &mut drawn),
                    // A rigid mesh's paint rides it: a door's leaf slides with its own.
                    None => triangles(
                        mesh,
                        |_, p| global.transform_point(p),
                        |_| Some(model),
                        &mut drawn,
                    ),
                }
            }
        }
        if drawn.is_empty() {
            // Not drawn yet: it is, soon, or never.
            match waited {
                Some(mut waited) if waited.0 < TRIES => waited.0 += 1,
                Some(_) => {
                    commands.entity(entity).insert(Painted);
                }
                None => {
                    commands.entity(entity).insert(Waited::default());
                }
            }
            continue;
        }
        commands.entity(entity).insert(Painted);
        let Some((depth, bone)) = surface::first_surface(&spray, &drawn) else {
            continue;
        };
        let pieces = surface::covered(&spray, &drawn, depth, bone, LIFT);
        let parent = bone.unwrap_or(splat.on);
        let Ok(frame) = globals.get(parent) else {
            continue;
        };
        let to_frame = frame.affine().inverse();
        let zone = if world {
            (spray.center.xz() / ZONE).floor().as_ivec2()
        } else {
            IVec2::ZERO
        };
        let key = (parent, splat.paint, zone);
        let layer = layers.layers.entry(key).or_default();
        let count = pieces.len() * 3;
        layer
            .corners
            .extend(pieces.into_iter().flatten().map(|corner| {
                Corner {
                    position: to_frame.transform_point3(corner.position),
                    normal: to_frame
                        .transform_vector3(corner.normal)
                        .normalize_or_zero(),
                    uv: corner.uv,
                }
            }));
        layer.splats.push((entity, count));
        if layer.entity.is_none() {
            layer.mesh = meshes.add(layer.mesh());
            layer.entity = Some(
                commands
                    .spawn((
                        Name::new("Paint"),
                        Mesh3d(layer.mesh.clone()),
                        MeshMaterial3d(materials.0[splat.paint as usize].clone()),
                        Transform::IDENTITY,
                        Visibility::default(),
                        // Its bounds grow with each splat.
                        NoFrustumCulling,
                        ChildOf(parent),
                    ))
                    .id(),
            );
        } else {
            if let Some(mut mesh) = meshes.get_mut(&layer.mesh) {
                *mesh = layer.mesh();
            }
        }
        layers.splats.insert(entity, key);
    }
}

/// The pieces of a mesh drawn at `place` that a mark thrown on it covers (see [`surface`]), from its
/// middle, `lift` meters off it; `None` if it meets nothing there.
pub(super) fn cut(mesh: &Mesh, place: &GlobalTransform, mark: &Spray, lift: f32) -> Option<Mesh> {
    let mut drawn = Vec::new();
    triangles(mesh, |_, p| place.transform_point(p), |_| None, &mut drawn);
    let (depth, on) = surface::first_surface(mark, &drawn)?;
    let corners = (surface::covered(mark, &drawn, depth, on, lift)
        .into_iter()
        .flatten())
    .map(|corner| Corner {
        position: corner.position - mark.center,
        ..corner
    })
    .collect();
    let layer = Layer {
        corners,
        ..Layer::default()
    };
    Some(layer.mesh())
}

/// The triangles of a mesh in the world (`place` puts each vertex there), each moving with what
/// `with` says of its first corner.
fn triangles(
    mesh: &Mesh,
    place: impl Fn(usize, Vec3) -> Vec3,
    with: impl Fn(usize) -> Option<Entity>,
    drawn: &mut Vec<Drawn<Option<Entity>>>,
) {
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return;
    };
    let placed: Vec<Vec3> = (positions.iter().enumerate())
        .map(|(i, &p)| place(i, p.into()))
        .collect();
    let indices: Vec<usize> = match mesh.indices() {
        Some(indices) => indices.iter().collect(),
        None => (0..placed.len()).collect(),
    };
    for &[a, b, c] in indices.as_chunks::<3>().0 {
        if let (Some(&pa), Some(&pb), Some(&pc)) = (placed.get(a), placed.get(b), placed.get(c)) {
            drawn.push(Drawn {
                corners: [pa, pb, pc],
                with: with(a),
            });
        }
    }
}

/// The triangles of a skinned mesh where its skeleton holds them now, each moving with the bone
/// that weighs most on its first corner.
fn skinned(
    mesh: &Mesh,
    skin: &SkinnedMesh,
    poses: &SkinnedMeshInverseBindposes,
    globals: &Query<&GlobalTransform>,
    drawn: &mut Vec<Drawn<Option<Entity>>>,
) {
    let (
        Some(VertexAttributeValues::Uint16x4(joints)),
        Some(VertexAttributeValues::Float32x4(weights)),
    ) = (
        mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX),
        mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT),
    )
    else {
        return;
    };
    let matrices: Vec<Mat4> = (skin.joints.iter().zip(poses.iter()))
        .map(|(joint, pose)| {
            globals
                .get(*joint)
                .map_or(Mat4::IDENTITY, |global| global.to_matrix() * *pose)
        })
        .collect();
    let place = |vertex: usize, p: Vec3| {
        let (Some(joint), Some(weight)) = (joints.get(vertex), weights.get(vertex)) else {
            return p;
        };
        (0..4)
            .filter_map(|k| Some(*matrices.get(usize::from(joint[k]))? * weight[k]))
            .fold(Mat4::ZERO, |sum, m| sum + m)
            .transform_point3(p)
    };
    let heaviest = |vertex: usize| {
        let (joint, weight) = (joints.get(vertex)?, weights.get(vertex)?);
        let k = (0..4).max_by(|a, b| weight[*a].total_cmp(&weight[*b]))?;
        skin.joints.get(usize::from(joint[k])).copied()
    };
    triangles(mesh, place, heaviest, drawn);
}

/// A splat gone (the oldest, past what the server keeps) takes its pieces with it.
fn wipe_splats(
    mut gone: RemovedComponents<Splat>,
    mut layers: ResMut<Layers>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
) {
    for splat in gone.read() {
        let Some(key) = layers.splats.remove(&splat) else {
            continue;
        };
        let Some(layer) = layers.layers.get_mut(&key) else {
            continue;
        };
        let Some(index) = layer.splats.iter().position(|(other, _)| *other == splat) else {
            continue;
        };
        let start: usize = layer.splats[..index].iter().map(|(_, count)| count).sum();
        let (_, count) = layer.splats.remove(index);
        layer.corners.drain(start..start + count);
        if layer.splats.is_empty() {
            if let Some(entity) = layer.entity {
                commands.entity(entity).try_despawn();
            }
            layers.layers.remove(&key);
        } else {
            if let Some(mut mesh) = meshes.get_mut(&layer.mesh) {
                *mesh = layer.mesh();
            }
        }
    }
}

/// The paint on the screen: how long ago it came.
#[derive(Component, Debug)]
struct Blinded {
    age: f32,
}

/// A splat on the screen.
#[derive(Component, Debug)]
struct ScreenSplat;

fn spawn_screen(mut commands: Commands, textures: Res<TextureLibrary>) {
    let image = textures.get(Texture::Spray);
    let splats: Vec<_> = SCREEN_SPLATS
        .into_iter()
        .map(|(x, y, size)| {
            (
                ScreenSplat,
                ImageNode::new(image.clone()),
                Node {
                    position_type: PositionType::Absolute,
                    left: percent(x * 100.0),
                    top: percent(y * 100.0),
                    width: px(size),
                    height: px(size),
                    margin: UiRect::all(px(-size / 2.0)),
                    ..default()
                },
            )
        })
        .collect();
    commands.spawn((
        Name::new("Paint in the eyes"),
        Blinded { age: BLINDED },
        DespawnOnExit(GameState::Playing),
        ui::screen(),
        Visibility::Hidden,
        Pickable::IGNORE,
        Children::spawn(SpawnIter(splats.into_iter())),
    ));
}

/// Paint in the eyes covers the screen in its colour, again if it already did.
fn receive(
    mut receivers: Query<&mut MessageReceiver<PaintedEyes>, With<Client>>,
    mut screen: Single<&mut Blinded>,
    mut splats: Query<&mut ImageNode, With<ScreenSplat>>,
) {
    for mut receiver in &mut receivers {
        for PaintedEyes { paint } in receiver.receive() {
            screen.age = 0.0;
            for mut image in &mut splats {
                image.color = color(paint);
            }
        }
    }
}

/// The paint stays, then fades in steps.
fn fade(
    time: Res<Time>,
    screen: Single<(&mut Blinded, &mut Visibility)>,
    mut splats: Query<&mut ImageNode, With<ScreenSplat>>,
) {
    let (mut blinded, mut visibility) = screen.into_inner();
    blinded.age = (blinded.age + time.delta_secs()).min(BLINDED);
    let left = ((BLINDED - blinded.age) / FADE).min(1.0);
    let alpha = (left * FADE_STEPS).ceil() / FADE_STEPS;
    visibility.set_if_neq(if alpha > 0.0 {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    for mut image in &mut splats {
        let faded = image.color.with_alpha(alpha);
        if image.color != faded {
            image.color = faded;
        }
    }
}
