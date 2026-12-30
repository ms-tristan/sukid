//! What the map editor borrows from the game: the way it draws a map and what stands on it, without
//! the network, the players or the interface.
//!
//! [`ScenePlugin`] draws the [`Map`](sukid_shared::map::Map) resource: its city, its terrain and
//! the sky, in the same retro look as the game (see [`super::render`]). [`Looks`] gives props and
//! creatures their models, so that what an editor places looks like what players will meet.

pub use super::atmosphere::Depth;
use super::atmosphere::{Atmosphere, levels, snow_cover};
pub use super::camera::Viewer;
use super::city;
pub use super::city::{CityBuilt, ShowMarks};
use super::doors;
pub use super::hall::HallLight;
use super::item_icons;
use super::mirrors;
use super::models::{self, Look, ModelStyle, Models, Part, PartAssets, PartShape};
use super::npcs::CreatureModels;
use super::print;
pub use super::print::{Zone, press};
use super::props::standing;
use super::reflections;
pub use super::render::Air;
use super::render::{self, Stands};
use super::textures;
use super::world;
use super::{
    carried_lamps, coronas, decals, driving, effects, flames, spray, swings, switches, trains,
    vehicles,
};
use crate::AppState;
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{RenderTarget, ScalingMode};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::{DebandDither, Tonemapping};
use core::time::Duration;
use sukid_shared::arena::Arena;
use sukid_shared::doors::{Door, DoorSwing};
use sukid_shared::npc::{Npc, NpcKind};
use sukid_shared::props::PropKind;
use sukid_shared::ragdoll::Skeleton;
use sukid_shared::sky::MapSky;
use sukid_shared::train::{Car, CarDoors, rail};

/// Draws the map resource and its sky. The app needs `DefaultPlugins`, the game's assets folder
/// (see [`crate::assets::directory`]) and a [`Camera3d`].
#[derive(Clone, Copy, Debug, Default)]
pub struct ScenePlugin {
    /// How far one sees at first: change it later through the [`Air`] resource.
    pub air: Air,
}

impl Plugin for ScenePlugin {
    fn build(&self, app: &mut App) {
        // Before the materials read it.
        app.insert_resource(self.air);
        // The city and the sky are drawn "in game": there's no other state here.
        app.insert_state(AppState::InGame);
        app.add_plugins((
            print::plugin,
            render::plugin,
            textures::plugin,
            city::plugin,
            world::plugin,
            doors::plugin,
            (coronas::plugin, carried_lamps::plugin),
            // The spray of falling water: sprites of the effects, on marks of their own.
            decals::plugin,
            effects::sprites,
            flames::plugin,
            spray::plugin,
            (swings::plugin, mirrors::plugin, reflections::plugin),
            vehicles::plugin,
            (trains::plugin, driving::plugin),
            switches::plugin,
        ));
        // What the game hides, an editor shows.
        app.insert_resource(ShowMarks(true));
        app.add_systems(
            PreUpdate,
            (preview_doors, preview_trains).run_if(resource_exists_and_changed::<Arena>),
        );
        app.init_resource::<Models>()
            .init_resource::<CreatureModels>()
            .init_resource::<ZombieLook>();
        app.init_resource::<SkyPreview>();
        app.add_systems(Update, show_the_sky.run_if(resource_changed::<SkyPreview>));
        app.add_systems(Startup, build_studio);
        app.add_systems(Update, dismantle_studio);
    }
}

/// A door of the map shown closed: in an editor, no server swings them.
#[derive(Component)]
struct DoorPreview;

fn preview_doors(
    arena: Res<Arena>,
    previews: Query<Entity, With<DoorPreview>>,
    mut commands: Commands,
) {
    for preview in &previews {
        commands.entity(preview).despawn();
    }
    for index in 0..arena.doors().len() {
        let Ok(index) = u16::try_from(index) else {
            break;
        };
        commands.spawn((Name::new("Door"), DoorPreview, Door(index), DoorSwing(0.0)));
    }
}

/// A car of a map's train shown where it stands, its doors shut: in an editor, no server puts
/// them there.
#[derive(Component)]
struct TrainPreview;

fn preview_trains(
    arena: Res<Arena>,
    previews: Query<Entity, With<TrainPreview>>,
    mut commands: Commands,
) {
    for preview in &previews {
        commands.entity(preview).despawn();
    }
    for (train, standing) in arena.trains().iter().enumerate() {
        let Ok(train) = u16::try_from(train) else {
            break;
        };
        let cars = vec![standing.kind; usize::from(standing.cars)];
        let places = rail::train_places(arena.rails(), standing.middle, &cars);
        for (index, place) in (0..=u8::MAX).zip(places) {
            commands.spawn((
                Name::new("Car"),
                TrainPreview,
                Car { train, index },
                place,
                CarDoors::default(),
            ));
        }
    }
}

/// The sky an editor shows: the time of day and the weather of the map being edited, as the game
/// will start with them. Nothing runs the clock here.
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq)]
pub struct SkyPreview(pub MapSky);

fn show_the_sky(preview: Res<SkyPreview>, mut atmosphere: ResMut<Atmosphere>) {
    let cover = snow_cover(preview.0.weather, preview.0.permanent_snow);
    *atmosphere = Atmosphere::at(preview.0.time).weathered(levels(preview.0.weather), cover);
}

/// How zombies are shown where there's no character to dress: a stooped figure with its arms out.
#[derive(Resource)]
struct ZombieLook(Vec<PartAssets>);

impl FromWorld for ZombieLook {
    fn from_world(world: &mut World) -> Self {
        let skin = Look::flat(Color::srgb(0.52, 0.62, 0.46));
        let rags = Look::flat(Color::srgb(0.34, 0.3, 0.26));
        let parts = vec![
            Part::cuboid(Vec3::new(0.4, 0.8, 0.22), Vec3::Y * 0.4, rags),
            Part::cuboid(
                Vec3::new(0.46, 0.62, 0.26),
                Vec3::new(0.0, 1.1, -0.04),
                skin,
            ),
            Part::new(
                PartShape::Sphere { radius: 0.13 },
                Vec3::new(0.0, 1.55, -0.1),
                skin,
            ),
            Part::cuboid(
                Vec3::new(0.11, 0.11, 0.62),
                Vec3::new(-0.3, 1.3, -0.4),
                skin,
            ),
            Part::cuboid(Vec3::new(0.11, 0.11, 0.62), Vec3::new(0.3, 1.3, -0.4), skin),
        ];
        Self(models::prepare(parts, world))
    }
}

/// The models of props and creatures.
#[derive(SystemParam)]
pub struct Looks<'w> {
    props: Res<'w, Models>,
    creatures: Res<'w, CreatureModels>,
    zombie: Res<'w, ZombieLook>,
}

impl Looks<'_> {
    /// Adds the model of a prop to `parent`, which needs a `Transform` and a `Visibility`.
    pub fn prop(&self, commands: &mut Commands, parent: Entity, kind: PropKind) {
        commands.entity(parent).insert(standing(kind, 1.0));
        if let PropKind::Vehicle(vehicle) = kind {
            commands
                .entity(parent)
                .insert(vehicles::VehicleLook(vehicle));
            return;
        }
        self.props
            .attach(commands, parent, kind, &ModelStyle::default());
    }

    /// Adds the model of a creature to `parent`, which needs a `Transform` and a `Visibility`:
    /// feet at its origin, facing `-Z`, like the creatures of the game.
    pub fn creature(&self, commands: &mut Commands, parent: Entity, npc: Npc) {
        let body = npc.kind.definition().body;
        commands.entity(parent).insert(Stands {
            radius: body.radius,
            height: body.height,
            middle: 0.0,
        });
        self.creature_styled(commands, parent, npc, &ModelStyle::default());
    }

    fn creature_styled(
        &self,
        commands: &mut Commands,
        parent: Entity,
        npc: Npc,
        style: &ModelStyle,
    ) {
        let definition = npc.kind.definition();
        if definition.skeleton == Skeleton::Human {
            models::attach(commands, parent, &self.zombie.0, style);
            return;
        }
        for &part in definition.skeleton.parts() {
            let rest = part.rest();
            let segment = commands
                .spawn((
                    ChildOf(parent),
                    Transform::from_translation(rest.translation.into())
                        .with_rotation(rest.rotation),
                    Visibility::default(),
                ))
                .id();
            self.creatures
                .attach_styled(commands, segment, part, npc, style);
        }
    }
}

/// What a thumbnail shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Subject {
    Prop(PropKind),
    Creature(NpcKind),
}

impl Subject {
    /// Every prop and creature.
    pub fn all() -> Vec<Self> {
        PropKind::all()
            .map(Self::Prop)
            .chain(NpcKind::ALL.map(Self::Creature))
            .collect()
    }
}

/// Small pictures of the props and creatures, made once when the editor starts: renders of their
/// models, side by side in one image.
#[derive(Resource)]
pub struct Thumbnails {
    image: Handle<Image>,
    subjects: Vec<Subject>,
}

impl Thumbnails {
    /// The width and height of a thumbnail, in pixels.
    pub const SIZE: u32 = 64;

    /// The image holding every thumbnail.
    pub fn image(&self) -> Handle<Image> {
        self.image.clone()
    }

    /// The size of the image, in pixels.
    pub fn image_size(&self) -> Vec2 {
        Vec2::new(
            (Self::SIZE as usize * self.subjects.len()) as f32,
            Self::SIZE as f32,
        )
    }

    /// Where the thumbnail of a subject is in the image, in pixels.
    pub fn rect(&self, subject: Subject) -> Option<Rect> {
        let index = self.subjects.iter().position(|s| *s == subject)?;
        let size = Self::SIZE as f32;
        Some(Rect::from_corners(
            Vec2::new(index as f32 * size, 0.0),
            Vec2::new((index + 1) as f32 * size, size),
        ))
    }
}

/// The render layer of the studio, which nothing else sees.
const STUDIO_LAYER: usize = 2;
/// The world's lamps light everything near them: the studio is out of their reach.
const STUDIO: Vec3 = Vec3::new(0.0, -2_000.0, 0.0);
/// How much of its thumbnail a model fills.
const FILL: f32 = 0.84;
/// How long the studio stays, in seconds: shaders are compiled as they are needed, and the first
/// pictures may miss some parts.
const STUDIO_TIME: Duration = Duration::from_secs(4);

#[derive(Component)]
struct StudioPart;

/// How a subject is placed to fill its thumbnail.
fn fitted(subject: Subject) -> Transform {
    match subject {
        Subject::Prop(PropKind::Item(item)) => item_icons::fitted(item),
        Subject::Prop(kind) => {
            let radius = kind.definition().shape.bounding_radius();
            Transform::from_rotation(Quat::from_rotation_x(0.5) * Quat::from_rotation_y(0.7))
                .with_scale(Vec3::splat(FILL / (2.0 * radius)))
        }
        Subject::Creature(kind) => {
            let body = kind.definition().body;
            let size = body.height.max(2.0 * body.radius);
            let scale = FILL / size;
            // Facing the viewer a little from the side, its feet at the bottom.
            Transform::from_rotation(
                Quat::from_rotation_x(0.25) * Quat::from_rotation_y(-0.5 + core::f32::consts::PI),
            )
            .with_scale(Vec3::splat(scale))
            .with_translation(Vec3::NEG_Y * body.height * scale / 2.0)
        }
    }
}

fn build_studio(looks: Looks, mut images: ResMut<Assets<Image>>, mut commands: Commands) {
    let subjects = Subject::all();
    let count = subjects.len();
    let image = images.add(Image::new_target_texture(
        Thumbnails::SIZE * count as u32,
        Thumbnails::SIZE,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    let layers = RenderLayers::layer(STUDIO_LAYER);
    commands.spawn((
        Name::new("Thumbnail camera"),
        StudioPart,
        Camera3d::default(),
        Camera {
            clear_color: ClearColorConfig::Custom(Color::NONE),
            // Before the editor's own camera.
            order: -1,
            ..default()
        },
        RenderTarget::Image(image.clone().into()),
        Projection::Orthographic(OrthographicProjection {
            // Each thumbnail shows one meter.
            scaling_mode: ScalingMode::Fixed {
                width: count as f32,
                height: 1.0,
            },
            ..OrthographicProjection::default_3d()
        }),
        Tonemapping::None,
        DebandDither::Disabled,
        Msaa::Off,
        Transform::from_translation(STUDIO + Vec3::Z * 5.0),
        layers.clone(),
    ));
    let style = ModelStyle {
        layers: layers.clone(),
    };
    for (index, subject) in subjects.iter().enumerate() {
        let x = index as f32 - (count as f32 - 1.0) / 2.0;
        let fit = fitted(*subject);
        let model = commands
            .spawn((
                Name::new("Thumbnail model"),
                StudioPart,
                fit.with_translation(STUDIO + Vec3::X * x + fit.translation),
                Visibility::default(),
            ))
            .id();
        match *subject {
            Subject::Prop(kind) => looks.props.attach(&mut commands, model, kind, &style),
            Subject::Creature(kind) => {
                let npc = Npc { kind, variant: 0 };
                looks.creature_styled(&mut commands, model, npc, &style);
            }
        }
    }
    commands.insert_resource(Thumbnails { image, subjects });
}

/// Takes the studio down once the pictures are done.
fn dismantle_studio(
    time: Res<Time<Real>>,
    parts: Query<Entity, With<StudioPart>>,
    mut commands: Commands,
) {
    if time.elapsed() > STUDIO_TIME {
        for part in &parts {
            commands.entity(part).try_despawn();
        }
    }
}
