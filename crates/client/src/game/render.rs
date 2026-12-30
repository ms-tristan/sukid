//! The look of the world. Every surface, still or moving, is drawn by one material,
//! [`RetroMaterial`] (retro.wesl), and lit by one rule, per pixel:
//! - an ambient light, from above and from below, which a body standing near takes away;
//! - the sun or the moon, with a shadow map of everything around the camera;
//! - the lamps, each a cone with a soft edge, stopped by the walls (each lamp has its own small
//!   shadow map, drawn once: see `lamp_shadows`) and by who stands in its light ([`Stands`]);
//! - the glow of the air around the lamps.
//!
//! What every material reads sits in storage buffers they share ([`RetroWorld`]): the lamps are
//! found through a grid of the ground, a few for each cell, so a map may have hundreds.

use super::atmosphere::{Atmosphere, Depth, lamp_color};
use super::beam::{self, Beam};
use super::camera::Viewer;
use super::gate::GateLight;
use super::hall::{HallLight, closed};
use super::item_icons::STUDIO;
use super::lamp_shadows;
use super::materials::material_look;
use super::print::Zone;
use super::reflections::{self, Reflections};
use super::textures::Texture;
use crate::AppState;
use crate::settings::Settings;
use bevy::asset::{AssetMut, RenderAssetUsages};
use bevy::light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap, NotShadowCaster};
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, BlendComponent, BlendFactor, BlendOperation, RenderPipelineDescriptor,
    SpecializedMeshPipelineError, TextureDimension, TextureFormat,
};
use bevy::render::storage::ShaderBuffer;
use bevy::shader::ShaderRef;
use bevy::transform::TransformSystems;
use sukid_shared::arena::Arena;
use sukid_shared::city::{self, Canvas, LampKind};
use sukid_shared::gate::{Circuit, Site};
use sukid_shared::hall::needs_power;
use sukid_shared::map::Map;

const SHADER: &str = "shaders/retro.wesl";
/// The brightness of the city's street lamps, which other lamps are compared to.
const STREET_LAMP_INTENSITY: f32 = 350_000.0;
/// How polished glass is, and nothing else: it shows what is before it (see retro.wesl's `before_glass`).
pub(super) const GLASS: f32 = 1.0;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Air>()
        .init_resource::<Atmosphere>()
        .init_resource::<Depth>()
        .insert_resource(DirectionalLightShadowMap { size: 2048 })
        .init_resource::<HallLight>()
        .init_resource::<GateLight>()
        .add_plugins(MaterialPlugin::<RetroMaterial>::default())
        .init_resource::<RetroWorld>()
        .init_resource::<CarriedLamps>()
        .init_resource::<LampPower>()
        .add_systems(OnEnter(AppState::InGame), hang_the_sun)
        .add_systems(
            Update,
            (
                shade_nothing_seen_through,
                light_the_map
                    .run_if(resource_exists_and_changed::<Map>.and_then(resource_exists::<Arena>)),
                move_the_sun.run_if(in_state(AppState::InGame)),
            ),
        )
        .add_systems(
            PostUpdate,
            light_the_moment.after(TransformSystems::Propagate),
        );
}

/// How far one sees: the game's haze, or clear air for whoever needs to see the whole map (an
/// editor). The haze is part of the look of the game: only tools change it.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Air {
    /// The late-afternoon haze of the game (see [`super::atmosphere`]).
    #[default]
    Hazy,
    /// No haze within the sky dome.
    Clear,
}

impl Air {
    /// The atmosphere as this air shows `now`.
    fn atmosphere(self, now: &Atmosphere) -> Atmosphere {
        match self {
            Self::Hazy => *now,
            Self::Clear => Atmosphere {
                fog_start: 2_000.0,
                fog_end: 6_000.0,
                ..*now
            },
        }
    }
}

/// Where a surface's light comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub(super) enum Lighting {
    /// What moves: it doesn't stand in its own light (see [`Stands`]).
    Moving = 0,
    /// The scenery, which the years have dirtied and which the weather covers.
    Still = 1,
    /// A light source: always at full brightness.
    Fullbright = 2,
    /// A glow (corona): at full brightness, and out of the haze.
    Glow = 3,
    /// What floats: smoke, snow, dust. Lit by all that is around it, whatever way it faces.
    Airborne = 4,
    /// A mirror: its texture is what it shows, lit and hazy already (see `mirrors`).
    Mirror = 5,
}

/// The material of everything in the world: a texture times a tint times the light (see the
/// module's documentation), in the haze.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub(crate) struct RetroMaterial {
    #[uniform(0)]
    pub tint: LinearRgba,
    /// A [`Lighting`].
    #[uniform(0)]
    lighting: u32,
    /// With a masked alpha mode, the opacity below which a pixel isn't drawn.
    #[uniform(0)]
    alpha_cutoff: f32,
    /// How fast the texture slides, in texture widths per second (water).
    #[uniform(0)]
    pub scroll: Vec2,
    /// How polished it is, from 0 to 1, and how much its texture stands out as relief.
    #[uniform(0)]
    gloss: f32,
    #[uniform(0)]
    relief: f32,
    #[texture(1)]
    #[sampler(2)]
    pub texture: Option<Handle<Image>>,
    /// See [`RetroWorld`].
    #[storage(3, read_only)]
    world: Handle<ShaderBuffer>,
    #[storage(4, read_only)]
    map: Handle<ShaderBuffer>,
    #[texture(5, filterable = false)]
    lamp_shadows: Handle<Image>,
    /// What the nearest panes of glass show (see [`Reflections`]).
    #[texture(6)]
    #[sampler(8)]
    first_reflection: Handle<Image>,
    #[texture(7)]
    second_reflection: Handle<Image>,
    alpha_mode: AlphaMode,
}

impl RetroMaterial {
    pub fn with_texture(self, texture: Option<Handle<Image>>) -> Self {
        Self { texture, ..self }
    }

    pub fn with_alpha_mode(self, alpha_mode: AlphaMode) -> Self {
        let alpha_cutoff = match alpha_mode {
            AlphaMode::Mask(cutoff) => cutoff,
            _ => 0.0,
        };
        Self {
            alpha_mode,
            alpha_cutoff,
            ..self
        }
    }

    /// Polished and in relief as what `texture` pictures.
    pub(super) fn with_finish_of(self, texture: Option<Texture>) -> Self {
        let (gloss, relief) = texture.map_or((0.2, 0.0), Texture::finish);
        Self {
            gloss,
            relief,
            ..self
        }
    }

    pub fn with_scroll(self, scroll: Vec2) -> Self {
        Self { scroll, ..self }
    }

    /// Whether it is glass, and shows what is before it.
    pub(super) fn is_glass(&self) -> bool {
        self.gloss >= GLASS && self.lighting <= Lighting::Still as u32
    }
}

impl Material for RetroMaterial {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        self.alpha_mode
    }

    fn enable_prepass() -> bool {
        false
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        let Some(fragment) = &mut descriptor.fragment else {
            return Ok(());
        };
        if key.mesh_key.target_format() == TextureFormat::Rgba16Float {
            fragment.shader_defs.push("FILM".into());
            // The film's alpha says how far what is opaque is: what is seen through leaves it.
            for blend in (fragment.targets.iter_mut().flatten()).filter_map(|t| t.blend.as_mut()) {
                blend.alpha = BlendComponent {
                    src_factor: BlendFactor::Zero,
                    dst_factor: BlendFactor::One,
                    operation: BlendOperation::Add,
                };
            }
        }
        Ok(())
    }
}

/// A lamp of the city.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Lamp {
    /// Where its light comes from.
    pub position: Vec3,
    /// Where it is seen to shine, its bulb (see [`Canvas::glow`]), if it is.
    pub glow: Option<Vec3>,
    /// The way it points: from its bulb to where its light comes from.
    pub aim: Vec3,
    /// Beyond this distance, it lights nothing.
    pub range: f32,
    /// Compared to a street lamp.
    pub brightness: f32,
    pub kind: LampKind,
    /// Its kind's, or what its zone makes of it (see [`Mood::gel`](super::print::Mood::gel)).
    pub color: Vec3,
    /// Failing: its light comes and goes (see [`flicker`]).
    pub flicker: bool,
    /// In a tunnel: lit whatever the time of day.
    pub underground: bool,
    /// In a great hall: lit by its breaker, whatever the time of day (see [`super::hall`]).
    pub in_a_hall: bool,
    /// Its colour is its neon's, whatever the zone.
    pub neon: bool,
    /// By something that moves (a train's car): it has no shadow map, and its own power.
    pub carried: bool,
    /// Fed by one of the fuses of the sealed gate, and how far from it (see [`super::gate`]).
    pub circuit: Option<(Circuit, f32)>,
    /// A flashlight's: a narrow cone, which stops this far ahead, at a wall.
    pub beam: Option<f32>,
}

impl Lamp {
    pub fn new(transform: &Transform, intensity: f32, range: f32, kind: LampKind) -> Self {
        Self {
            position: transform.translation,
            glow: Some(transform.translation),
            aim: Vec3::NEG_Y,
            range,
            brightness: intensity / STREET_LAMP_INTENSITY,
            kind,
            color: rgb(lamp_color(kind)),
            flicker: false,
            underground: false,
            in_a_hall: false,
            neon: false,
            carried: false,
            circuit: None,
            beam: None,
        }
    }

    /// What its flicker comes from (see [`flicker`]), if it flickers: where it is, so the shader
    /// and its corona agree whatever the order of the lamps.
    pub fn flicker_seed(&self) -> Option<u32> {
        self.flicker.then(|| {
            let p = self.position;
            let mixed = hash(p.x.to_bits() ^ hash(p.y.to_bits() ^ hash(p.z.to_bits())));
            // Within what a float holds exactly: the buffer carries it as one.
            (mixed & 0x00ff_ffff) | 1
        })
    }

    /// The angles from the way it points where its light starts to fade and where it ends, in
    /// degrees: a street lamp's hood makes a cone, a lantern shines all around.
    const fn cone(kind: LampKind) -> (f32, f32) {
        match kind {
            LampKind::Sodium => (32.0, 68.0),
            LampKind::Bulb => (45.0, 98.0),
            LampKind::Tube => (40.0, 88.0),
            LampKind::Signal => (30.0, 96.0),
            LampKind::Lantern | LampKind::Flame => (150.0, 180.0),
        }
    }

    /// It as retro.wesl's `Lamp`, its shadows in the `tile` of the atlas, if it has some.
    fn data(&self, tile: Option<usize>) -> [Vec4; LAMP] {
        let (heart, edge) = match self.beam {
            Some(_) => BEAM,
            None => Self::cone(self.kind),
        };
        let seed = self.flicker_seed().unwrap_or(0) as f32;
        let hours = match (self.underground, self.in_a_hall) {
            (true, _) => 0.0,
            (false, true) if needs_power(self.kind) => 2.0,
            (false, true) => 0.0,
            (false, false) => 1.0,
        };
        [
            self.position.extend(self.range),
            (self.color * self.brightness).extend(seed),
            self.aim.extend(edge.to_radians().cos()),
            Vec4::new(
                heart.to_radians().cos(),
                // Without shadows: how far it goes, if something stops it.
                tile.map_or(-1.0 - self.beam.unwrap_or(0.0), |tile| tile as f32),
                hours,
                (self.circuit).map_or(0.0, |(of, away)| CIRCUIT * (of as u32 + 1) as f32 + away),
            ),
        ]
    }
}

/// What a lamp's circuit is told by, times its number, before how far it is from its fuse (see retro.wesl).
const CIRCUIT: f32 = 1000.0;
/// The cone of a flashlight, as [`Lamp::cone`] gives those of the others.
const BEAM: (f32, f32) = (4.0, 21.0);

/// A hash of 32 bits (Chris Wellons' `lowbias32`), the same as retro.wesl's.
pub(super) fn hash(n: u32) -> u32 {
    let mut x = n;
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

/// How lit a failing lamp is at `time` (seconds, as the shaders' clock wraps them): steady most of
/// the time, it stutters on and off one window of two seconds in three. retro.wesl computes the
/// same, from the same integers.
pub(super) fn flicker(seed: u32, time: f32) -> f32 {
    let window = (time * 0.5) as u32;
    if !hash(window ^ seed).is_multiple_of(3) {
        return 1.0;
    }
    let step = (time * 15.0) as u32;
    if hash(step ^ seed.wrapping_mul(0x9e37_79b9)) & 1 == 1 {
        1.0
    } else {
        0.1
    }
}

/// Whether lamps short of power are out at `time` seconds: they stutter in `often` windows of two seconds
/// out of sixteen. Everything they light flashes with them: under three times a second, for photosensitive
/// players.
pub(super) fn falters(seed: u32, often: u32, time: f32) -> bool {
    let (window, step) = ((time * 0.5) as u32, (time * 5.0) as u32);
    hash(window ^ seed) % 16 < often && hash(step ^ hash(seed)) & 1 == 1
}

/// Collects the lamps of the city.
#[derive(Default)]
struct LampCanvas {
    lamps: Vec<Lamp>,
    glows: Vec<(Vec3, city::Material)>,
    underground: bool,
}

impl Canvas for LampCanvas {
    fn light(&mut self, transform: Transform, intensity: f32, range: f32, kind: LampKind) {
        self.lamps.push(Lamp {
            underground: self.underground,
            ..Lamp::new(&transform, intensity, range, kind)
        });
    }

    fn flickering_light(
        &mut self,
        transform: Transform,
        intensity: f32,
        range: f32,
        kind: LampKind,
    ) {
        self.lamps.push(Lamp {
            underground: self.underground,
            flicker: true,
            ..Lamp::new(&transform, intensity, range, kind)
        });
    }

    fn glow(&mut self, at: Vec3, of: city::Material) {
        self.glows.push((at, of));
    }

    fn underground(&mut self, below: bool) {
        self.underground = below;
    }
}

/// The lamps that move with what carries them (a train's cars), where they are now: they join the
/// city's in the buffer every material reads.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub(super) struct CarriedLamps(pub Vec<Lamp>);

/// How much power the city's lamps get, from 0 to 1: a train's cars have their own.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub(super) struct LampPower(pub f32);

impl Default for LampPower {
    fn default() -> Self {
        Self(1.0)
    }
}

/// How far from its bulb a lamp's light may come from, in meters: the great lamps over the tunnel's
/// mouth light it from nearly two.
const GLOW_REACH: f32 = 2.0;

/// How far from the middle of its bulb a lamp's light comes from, in meters: just out of it.
const OUT_OF_THE_BULB: f32 = 0.08;

/// What a lamp of this neon throws, whatever lamp it is: its own colour, deeper than its tube.
fn neon(material: city::Material) -> Option<Vec3> {
    use city::Material::{NeonCyan, NeonGold, NeonGreen, NeonPink};
    let (tube, ..) = matches!(material, NeonCyan | NeonGold | NeonGreen | NeonPink)
        .then(|| material_look(material.name()))
        .flatten()?;
    Some(rgb(tube.to_linear()) * 1.5)
}

/// The lamps of the city of `map` (where they are depends on nothing else).
pub(super) fn city_lamps(map: &Map) -> Vec<Lamp> {
    let halls = city::halls(map);
    let gate = Site::of(map);
    let mut canvas = LampCanvas::default();
    city::build(map, &mut canvas);
    for lamp in &mut canvas.lamps {
        let distance = |glow: &Vec3| glow.distance_squared(lamp.position);
        let bulb = (canvas.glows.iter())
            .filter(|(glow, _)| distance(glow) < GLOW_REACH * GLOW_REACH)
            .min_by(|(a, _), (b, _)| distance(a).total_cmp(&distance(b)));
        lamp.glow = bulb.map(|(glow, _)| *glow);
        if let Some(color) = bulb.and_then(|(_, of)| neon(*of)) {
            lamp.color = color;
            lamp.neon = true;
        }
        // One whose light comes from its very bulb hangs.
        let forward = lamp.glow.map(|glow| lamp.position - glow);
        lamp.aim = forward
            .and_then(|way| way.try_normalize())
            .unwrap_or(Vec3::NEG_Y);
        // What the fixture gives only says which way it shines: the light comes from the bulb.
        if let Some(glow) = lamp.glow {
            lamp.position = glow + lamp.aim * glow.distance(lamp.position).min(OUT_OF_THE_BULB);
        }
        lamp.in_a_hall = halls.iter().any(|hall| hall.contains(lamp.position));
        lamp.circuit = gate.and_then(|site| {
            let circuit = site.circuit(lamp.position, lamp.kind)?;
            Some((circuit, site.source(circuit).distance(lamp.position)))
        });
    }
    canvas.lamps
}

/// How many of each the shader has room for (see retro.wesl): the bodies standing in the light, the
/// lamps something carries, the lamps whose glow is seen in the air, and those lighting a cell.
const BODIES: usize = 16;
/// How many of them the shader rules out at once.
const GROUP: usize = 4;
const MOVING: usize = 24;
const GLOWING: usize = 16;
const LAMPS_PER_CELL: usize = 12;
/// How many `vec4`s a lamp takes.
const LAMP: usize = 4;
/// The side of a cell of the ground, which has its list of lamps, in meters, and how high it is: a store's floors
/// have each their own.
const CELL: f32 = 6.0;
const STOREY: f32 = 5.5;
/// How far the glow of a lamp is seen, in meters.
const GLOW_DISTANCE: f32 = 70.0;
/// What the sun and the sky without it are worth to the film: strong light, deep shade.
const SUN_GAIN: f32 = 2.6;
const AMBIENT_GAIN: f32 = 0.8;
const NIGHT: Vec3 = Vec3::new(0.11, 0.15, 0.26);
/// How far the sun's shadows are drawn, in meters, and where the finer half of them ends.
const SUN_SHADOWS: f32 = 70.0;
const FINE_SUN_SHADOWS: f32 = 16.0;

/// Something that stands in the light, `height` tall on its place: it stops the lamps' light as an
/// upright capsule would, softly (see retro.wesl's `past_bodies`), and shades the ground it is near.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct Stands {
    pub radius: f32,
    pub height: f32,
    /// How far its place is over its foot: a prop's is its middle.
    pub middle: f32,
}

/// The light every material reads (see retro.wesl): one buffer changes from frame to frame (the
/// sun, the air, who stands and what glows near the camera), the other and the lamps' shadows only
/// with the map.
#[derive(Resource)]
pub(super) struct RetroWorld {
    buffer: Handle<ShaderBuffer>,
    map_buffer: Handle<ShaderBuffer>,
    lamp_shadows: Handle<Image>,
    /// What the panes of two planes show (see [`Reflections`]).
    pub reflections: [Handle<Image>; 2],
    /// The lamps of the map, in the order of the shadows' tiles.
    lamps: Vec<Lamp>,
}

impl FromWorld for RetroWorld {
    fn from_world(world: &mut World) -> Self {
        let mut buffers = world.resource_mut::<Assets<ShaderBuffer>>();
        let usage = RenderAssetUsages::RENDER_WORLD;
        let empty = world_data(
            &Atmosphere::default(),
            Depth::default(),
            &HallLight::default(),
            &Zone::default(),
            1.0,
            &[],
            &[],
            &[],
            &told(
                &Reflections::default(),
                Vec3::ZERO,
                None,
                &HallLight::default(),
                &GateLight::default(),
            ),
        );
        let buffer = buffers.add(ShaderBuffer::new(empty, usage));
        // No map yet before joining a game: no lamps.
        let map_buffer = buffers.add(ShaderBuffer::new(map_data(&[]), usage));
        let lamp_shadows = world.resource_mut::<Assets<Image>>().add(Image::new_fill(
            default(),
            TextureDimension::D2,
            &1.0f32.to_le_bytes(),
            TextureFormat::R32Float,
            usage,
        ));
        let mut images = world.resource_mut::<Assets<Image>>();
        let reflections = core::array::from_fn(|_| images.add(reflections::picture()));
        Self {
            buffer,
            map_buffer,
            lamp_shadows,
            reflections,
            lamps: Vec::new(),
        }
    }
}

/// Finds the lamps of a new or edited map, and how far the light of each goes.
fn light_the_map(
    mut world: ResMut<RetroWorld>,
    map: Res<Map>,
    arena: Res<Arena>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<RetroMaterial>>,
) {
    world.lamps = city_lamps(&map);
    let known = world.lamps.len();
    if known > lamp_shadows::MOST {
        warn!("{known} lamps: only the first {} light", lamp_shadows::MOST);
        world.lamps.truncate(lamp_shadows::MOST);
    }
    let zoned = |lamp: &&mut Lamp| (lamp.underground || lamp.in_a_hall) && !lamp.neon;
    for lamp in world.lamps.iter_mut().filter(zoned) {
        let there = Zone::at(&map, &arena, lamp.position);
        lamp.color = there.0.gel(lamp.kind).unwrap_or(lamp.color);
    }
    let start = std::time::Instant::now();
    let atlas = lamp_shadows::atlas(&world.lamps, &arena);
    info!("the shadows of {known} lamps took {:?}", start.elapsed());
    let _ = images.insert(&world.lamp_shadows, atlas);
    let data = ShaderBuffer::new(map_data(&world.lamps), RenderAssetUsages::RENDER_WORLD);
    let _ = buffers.insert(&world.map_buffer, data);
    // Bound to what they replace until they change.
    let bound: Vec<_> = materials.ids().collect();
    for id in bound {
        let _ = materials.get_mut(id).map(AssetMut::into_inner);
    }
}

/// Smoke, glows, glass: what is seen through casts no shadow.
fn shade_nothing_seen_through(
    new: Query<(Entity, &MeshMaterial3d<RetroMaterial>), Added<MeshMaterial3d<RetroMaterial>>>,
    materials: Res<Assets<RetroMaterial>>,
    mut commands: Commands,
) {
    for (entity, material) in &new {
        let is_solid =
            |m: &RetroMaterial| matches!(m.alpha_mode, AlphaMode::Opaque | AlphaMode::Mask(_));
        if !materials.get(&material.0).is_none_or(is_solid) {
            commands.entity(entity).try_insert(NotShadowCaster);
        }
    }
}

/// Puts the light of the moment in the buffer every material reads.
fn light_the_moment(
    world: Res<RetroWorld>,
    air: Res<Air>,
    now: Res<Atmosphere>,
    depth: Res<Depth>,
    zone: Res<Zone>,
    carried: Res<CarriedLamps>,
    (power, reflections, beam): (Res<LampPower>, Res<Reflections>, Option<Res<Beam>>),
    (hall, gate): (Res<HallLight>, Res<GateLight>),
    settings: Option<Res<Settings>>,
    eye: Option<Single<&GlobalTransform, With<Viewer>>>,
    standing: Query<(&Stands, &GlobalTransform)>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    let eye = eye.map(|eye| eye.translation()).unwrap_or_default();
    let is_shaded = settings.is_none_or(|settings| settings.video.shadows);
    let mut bodies: Vec<(f32, [Vec4; 2])> = standing
        .iter()
        .filter(|_| is_shaded)
        .map(|(stands, place)| {
            let foot = place.translation() - Vec3::Y * stands.middle;
            let tall = Vec4::new(stands.height, 0.0, 0.0, 0.0);
            (
                foot.distance_squared(eye),
                [foot.extend(stands.radius), tall],
            )
        })
        .collect();
    bodies.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let mut bodies: Vec<[Vec4; 2]> = bodies.into_iter().map(|(_, b)| b).take(BODIES).collect();
    gather(&mut bodies);
    // The carried ones, the brightest nearest to the camera first.
    let mut moving: Vec<&Lamp> = carried.0.iter().filter(|l| l.brightness > 0.0).collect();
    // The icons' studio is as far as can be, and only lit until they are drawn: first.
    let far = |lamp: &Lamp| match lamp.position.y < STUDIO.y / 2.0 {
        true => 0.0,
        false => lamp.position.distance(eye),
    };
    moving.sort_by(|a, b| far(a).total_cmp(&far(b)));
    moving.truncate(MOVING);
    // Not a flashlight's: before the very eyes, it would light all the air between them and what they see.
    let lit_air = moving.iter().filter(|lamp| lamp.beam.is_none());
    let lit_air: Vec<[Vec4; LAMP]> = lit_air.map(|lamp| lamp.data(None)).collect();
    let moving: Vec<[Vec4; LAMP]> = moving.into_iter().map(|l| l.data(None)).collect();
    let mut glowing: Vec<(f32, [Vec4; LAMP])> = (world.lamps.iter().enumerate())
        .map(|(tile, lamp)| (far(lamp), lamp.data(Some(tile))))
        .chain((lit_air.iter()).map(|lamp| (lamp[0].truncate().distance(eye), *lamp)))
        .filter(|(distance, _)| *distance < GLOW_DISTANCE)
        .collect();
    glowing.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let glowing: Vec<[Vec4; LAMP]> = (glowing.into_iter().map(|(_, l)| l).take(GLOWING)).collect();
    let data = world_data(
        &air.atmosphere(&now),
        *depth,
        &hall,
        &zone,
        power.0,
        &bodies,
        &moving,
        &glowing,
        &told(&reflections, eye, beam.as_deref(), &hall, &gate),
    );
    if let Some(mut buffer) = buffers.get_mut(&world.buffer) {
        *buffer = ShaderBuffer::new(data, RenderAssetUsages::RENDER_WORLD);
    }
}

impl RetroWorld {
    /// The lamps of the map.
    pub fn lamps(&self) -> &[Lamp] {
        &self.lamps
    }

    pub fn material(&self, tint: Color, lighting: Lighting) -> RetroMaterial {
        RetroMaterial {
            tint: tint.into(),
            lighting: lighting as u32,
            alpha_cutoff: 0.0,
            scroll: Vec2::ZERO,
            gloss: 0.0,
            relief: 0.0,
            texture: None,
            world: self.buffer.clone(),
            map: self.map_buffer.clone(),
            lamp_shadows: self.lamp_shadows.clone(),
            first_reflection: self.reflections[0].clone(),
            second_reflection: self.reflections[1].clone(),
            alpha_mode: AlphaMode::Opaque,
        }
    }

    /// Glass, seen through as much as its `tint` is.
    pub fn glass(&self, tint: Color, lighting: Lighting) -> RetroMaterial {
        let clear = tint.alpha() < 1.0;
        RetroMaterial {
            gloss: GLASS,
            ..self.material(tint, lighting)
        }
        .with_alpha_mode(if clear {
            AlphaMode::Blend
        } else {
            AlphaMode::Opaque
        })
    }
}

/// The last members of retro.wesl's `World`, for a camera at `eye`.
fn told(
    reflections: &Reflections,
    eye: Vec3,
    beam: Option<&Beam>,
    hall: &HallLight,
    gate: &GateLight,
) -> Vec<Vec4> {
    let mut data = reflections.data(eye);
    data.extend(beam::data(beam));
    data.extend(hall.gap());
    data.extend(gate.data());
    data
}

/// The data of retro.wesl's `World`: the sky's `atmosphere` seen from `depth` in `zone`, whose light
/// and air are its own underground.
fn world_data(
    atmosphere: &Atmosphere,
    depth: Depth,
    hall: &HallLight,
    zone: &Zone,
    power: f32,
    bodies: &[[Vec4; 2]],
    moving: &[[Vec4; LAMP]],
    glowing: &[[Vec4; LAMP]],
    reflections: &[Vec4],
) -> Vec<[f32; 4]> {
    let mood = &zone.0;
    // In a hall, the light and the air are its own too, but the moon comes in.
    let below = closed(depth, hall);
    let power_there = hall.power();
    // The darkest night still shows where the walls are.
    let ambient = (rgb(atmosphere.ambient) * AMBIENT_GAIN).max(NIGHT);
    // The sky lights from above, what it lights throws some of it back up, warmer.
    let sky = (ambient * Vec3::new(1.0, 1.05, 1.2)).lerp(mood.sky, below);
    let ground = (ambient * Vec3::new(0.62, 0.52, 0.5)).lerp(mood.ground, below);
    let fog = rgb(atmosphere.fog.into()).lerp(mood.air, below);
    let haze = Vec3::new(atmosphere.fog_start, atmosphere.fog_end, atmosphere.fog_max)
        .lerp(Vec3::new(4.0, mood.haze.x, 1.0), below);
    let count = |n: usize| n as f32;
    let mut data = vec![
        atmosphere.sun_direction().extend(atmosphere.rain),
        (rgb(atmosphere.sun) * SUN_GAIN * (1.0 - depth.0)).extend(1.0 - below),
        sky.extend(power_there.x),
        ground.extend(power_there.y),
        mood.sky.extend(power_there.z),
        mood.ground.extend(power_there.w),
        fog.extend(atmosphere.snow_cover),
        haze.extend(mood.haze.y),
        Vec4::new(
            count(moving.len()),
            count(glowing.len()),
            count(bodies.len()),
            atmosphere.lamp_gain() * power,
        ),
    ];
    let mut list = |items: Vec<Vec4>, most: usize| {
        let full = data.len() + most;
        data.extend(items);
        data.resize(full, Vec4::ZERO);
    };
    list(bodies.concat(), BODIES * 2);
    list(bodies.chunks(GROUP).map(around).collect(), BODIES / GROUP);
    list(moving.concat(), MOVING * LAMP);
    list(glowing.concat(), GLOWING * LAMP);
    data.extend(reflections);
    data.into_iter().map(|v| v.to_array()).collect()
}

/// Puts bodies near one another in the same group.
fn gather(bodies: &mut [[Vec4; 2]]) {
    bodies.sort_unstable_by(|[a, _], [b, _]| a.x.total_cmp(&b.x));
    for half in bodies.chunks_mut(BODIES / 2) {
        half.sort_unstable_by(|[a, _], [b, _]| a.z.total_cmp(&b.z));
    }
}

/// What stands around a group of bodies, their shadows' soft edges included (see retro.wesl's `groups`).
fn around(bodies: &[[Vec4; 2]]) -> Vec4 {
    let middle = bodies.iter().map(|[foot, _]| foot.xz()).sum::<Vec2>() / bodies.len() as f32;
    bodies.iter().fold(
        middle.extend(0.0).extend(f32::MIN),
        |group, [foot, tall]| {
            let radius = foot.xz().distance(middle) + foot.w * 1.35;
            let top = foot.y + tall.x.max(2.0 * foot.w) - foot.w;
            middle.extend(group.z.max(radius)).extend(group.w.max(top))
        },
    )
}

/// The data of retro.wesl's `Lamps`: the lamps of the map, and for each cell of the ground those
/// that light it, the brightest there first.
fn map_data(lamps: &[Lamp]) -> Vec<[u32; 4]> {
    let reach = |f: fn(f32, f32) -> f32, side: f32, start: f32| {
        lamps.iter().fold(Vec2::splat(start), |edge, lamp| {
            let p = lamp.position.xz() + side * lamp.range;
            Vec2::new(f(edge.x, p.x), f(edge.y, p.y))
        })
    };
    let (west, east) = (
        reach(f32::min, -1.0, f32::MAX),
        reach(f32::max, 1.0, f32::MIN),
    );
    let cells = if lamps.is_empty() {
        UVec2::ZERO
    } else {
        ((east - west) / CELL).ceil().as_uvec2()
    };
    let west = if lamps.is_empty() { Vec2::ZERO } else { west };
    let height = |f: fn(f32, f32) -> f32, side: f32, start: f32| {
        lamps.iter().fold(start, |edge, lamp| {
            f(edge, lamp.position.y + side * lamp.range)
        })
    };
    let (bottom, top) = match lamps {
        [] => (0.0, 0.0),
        _ => (
            height(f32::min, -1.0, f32::MAX),
            height(f32::max, 1.0, f32::MIN),
        ),
    };
    let storeys = ((top - bottom) / STOREY).ceil().max(1.0) as u32;
    let mut lists = vec![Vec::<(f32, u32)>::new(); (cells.x * cells.y * storeys) as usize];
    for (index, lamp) in lamps.iter().enumerate() {
        let near = ((lamp.position.xz() - lamp.range - west) / CELL).as_uvec2();
        let far = ((lamp.position.xz() + lamp.range - west) / CELL).as_uvec2();
        for storey in 0..storeys {
            let middle = bottom + (storey as f32 + 0.5) * STOREY;
            let above = ((lamp.position.y - middle).abs() - STOREY / 2.0).max(0.0);
            if above >= lamp.range {
                continue;
            }
            for z in near.y..=far.y.min(cells.y - 1) {
                for x in near.x..=far.x.min(cells.x - 1) {
                    let middle = west + (Vec2::new(x as f32, z as f32) + 0.5) * CELL;
                    let away = middle.distance(lamp.position.xz()).hypot(above) / lamp.range;
                    let weight = lamp.brightness * (1.5 - away).max(0.0);
                    let cell = (storey * cells.y + z) * cells.x + x;
                    lists[cell as usize].push((weight, index as u32 + 1));
                }
            }
        }
    }
    let bits = |v: Vec4| v.to_array().map(f32::to_bits);
    let mut data = vec![
        bits(west.extend(CELL).extend(cells.x as f32)),
        bits(Vec4::new(cells.y as f32, bottom, STOREY, storeys as f32)),
    ];
    for (tile, lamp) in lamps.iter().enumerate() {
        data.extend(lamp.data(Some(tile)).map(bits));
    }
    data.resize(2 + lamp_shadows::MOST * LAMP, [0; 4]);
    for mut list in lists {
        list.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        list.resize(LAMPS_PER_CELL, (0.0, 0));
        data.extend(
            list.as_chunks::<4>()
                .0
                .iter()
                .map(|four| four.map(|(_, i)| i)),
        );
    }
    // A buffer's list may not be empty.
    data.push([0; 4]);
    data
}

/// The sun, or the moon: its light is retro.wesl's, Bevy draws its shadows.
#[derive(Component)]
struct Sun;

fn hang_the_sun(mut commands: Commands) {
    commands.spawn((
        Name::new("Sun and moon"),
        Sun,
        DespawnOnExit(AppState::InGame),
        DirectionalLight {
            shadow_maps_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: 2,
            maximum_distance: SUN_SHADOWS,
            first_cascade_far_bound: FINE_SUN_SHADOWS,
            ..default()
        }
        .build(),
    ));
}

fn move_the_sun(
    now: Res<Atmosphere>,
    depth: Res<Depth>,
    settings: Option<Res<Settings>>,
    mut sun: Single<(&mut Transform, &mut DirectionalLight), With<Sun>>,
) {
    let (place, light) = &mut *sun;
    let turned = Transform::default().looking_to(-now.sun_direction(), Vec3::Y);
    place.set_if_neq(turned);
    // Down in a tunnel, nothing is in the sun: its shadows needn't be drawn.
    let is_drawn = depth.0 < 1.0 && settings.is_none_or(|settings| settings.video.shadows);
    if light.shadow_maps_enabled != is_drawn {
        light.shadow_maps_enabled = is_drawn;
    }
}

fn rgb(color: LinearRgba) -> Vec3 {
    Vec3::new(color.red, color.green, color.blue)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use sukid_shared::city::tunnel::ModuleKind;
    use sukid_shared::city::{Element, Fixture, FixtureKind, Material, Module};
    use sukid_shared::pack::MapPack;

    fn lamp_at(position: Vec3) -> Lamp {
        Lamp {
            glow: None,
            brightness: 1.0,
            color: Vec3::ONE,
            ..Lamp::new(
                &Transform::from_translation(position),
                0.0,
                10.0,
                LampKind::Lantern,
            )
        }
    }

    fn sky_data(depth: f32, atmosphere: &Atmosphere) -> Vec<[f32; 4]> {
        let zone = Zone::default();
        let hall = HallLight::default();
        world_data(
            atmosphere,
            Depth(depth),
            &hall,
            &zone,
            1.0,
            &[],
            &[],
            &[],
            &[],
        )
    }

    #[test]
    fn underground_the_sun_goes_and_the_air_is_the_zone_s() {
        let now = Atmosphere {
            snow_cover: 1.0,
            ..Atmosphere::at(12.0)
        };
        let (open, below) = (sky_data(0.0, &now), sky_data(1.0, &now));
        assert!(open[1][0] > 0.0);
        assert_eq!(below[1][..3], [0.0; 3], "no sun");
        assert_eq!(below[2], open[4], "the sky underground is the zone's");
        assert_eq!(open[6][3], 1.0, "the snow is told");
        assert_eq!(
            open.len(),
            9 + BODIES * 2 + BODIES / GROUP + (MOVING + GLOWING) * LAMP
        );
    }

    #[test]
    fn a_group_holds_the_bodies_near_one_another() {
        let body = |x: f32, z: f32| [Vec4::new(x, 1.0, z, 0.3), Vec4::new(1.8, 0.0, 0.0, 0.0)];
        // Two crowds, listed in turn.
        let mut bodies: Vec<_> = (0..8)
            .map(|i| body((i % 2) as f32 * 20.0 + i as f32 * 0.1, 0.0))
            .collect();
        gather(&mut bodies);
        for group in bodies.chunks(GROUP) {
            let bounds = around(group);
            assert!(bounds.z < 1.0, "{bounds}");
            for [foot, _] in group {
                assert!(foot.xz().distance(bounds.xy()) + foot.w < bounds.z);
                assert!((bounds.w - 2.5).abs() < 1e-5, "its axis's top: {bounds}");
            }
        }
    }

    #[test]
    fn a_lamp_is_listed_in_the_cells_its_light_reaches() {
        let far = Vec3::new(90.0, 4.0, 30.0);
        let data = map_data(&[lamp_at(Vec3::Y * 4.0), lamp_at(far)]);
        let grid = data[0].map(f32::from_bits);
        let listed = |at: Vec3| {
            let cell = ((at.xz() - Vec2::new(grid[0], grid[1])) / grid[2]).as_uvec2();
            let index = (cell.y * grid[3] as u32 + cell.x) as usize;
            let start = 2 + lamp_shadows::MOST * LAMP + index * LAMPS_PER_CELL / 4;
            data[start..start + LAMPS_PER_CELL / 4].concat()
        };
        assert!(listed(Vec3::new(8.0, 0.0, -5.0)).contains(&1));
        assert!(listed(far).contains(&2) && !listed(far).contains(&1));
        assert!(
            listed(Vec3::new(45.0, 0.0, 10.0))
                .iter()
                .all(|&lamp| lamp == 0)
        );
        // No lamps, no cells: the shader reads none.
        assert_eq!(map_data(&[])[0].map(f32::from_bits)[3], 0.0);
    }

    #[test]
    fn a_lamp_points_from_its_bulb_to_its_light() {
        let lamps = city_lamps(&Map::town_square());
        assert!(!lamps.is_empty() && lamps.len() < lamp_shadows::MOST);
        assert!(lamps.iter().all(|lamp| lamp.aim.is_normalized()));
        for (name, map) in everything_with_lamps() {
            for lamp in city_lamps(&map) {
                let away = lamp.glow.map_or(0.0, |bulb| bulb.distance(lamp.position));
                assert!(
                    away < OUT_OF_THE_BULB + 1e-3,
                    "{name}: {away} m from its bulb"
                );
            }
        }
    }

    #[test]
    fn a_failing_lamp_stutters_now_and_then_and_its_seed_is_its_place() {
        let lamp = Lamp {
            flicker: true,
            ..lamp_at(Vec3::new(3.0, 2.5, -7.0))
        };
        let seed = lamp.flicker_seed().unwrap();
        assert_eq!(lamp.flicker_seed(), Some(seed));
        assert!(seed < 1 << 24, "a float carries it exactly");
        assert_eq!(lamp_at(Vec3::ZERO).flicker_seed(), None);
        let samples: Vec<f32> = (0..6000).map(|i| flicker(seed, i as f32 / 60.0)).collect();
        let dark = samples.iter().filter(|&&f| f < 0.5).count();
        // Mostly lit, dark now and then.
        assert!(dark > 100 && dark < 2000, "{dark} dark frames of 6000");
    }

    /// Every fixture and tunnel module alone, and the maps of the game.
    fn everything_with_lamps() -> Vec<(String, Map)> {
        let maps = Path::new(env!("CARGO_MANIFEST_DIR")).join("../shared/maps");
        let with = |element| {
            let mut map = Map::empty(Vec2::splat(200.0));
            map.elements.push(element);
            map
        };
        let (at, yaw, height) = (Vec2::ZERO, 0.0, 0.0);
        let fixtures = FixtureKind::ALL.iter().map(|&kind| {
            let map = with(Element::Fixture(Fixture {
                kind,
                at,
                yaw,
                height,
            }));
            (kind.name().to_owned(), map)
        });
        let modules = ModuleKind::ALL.iter().map(|&kind| {
            let map = with(Element::Module(Module {
                kind,
                at,
                yaw,
                height,
            }));
            (format!("{kind:?}"), map)
        });
        let kedrovy = MapPack::load(&maps.join("kedrovy.sukmap")).unwrap().map;
        let mall = MapPack::load(&maps.join("mall.sukmap")).unwrap().map;
        let outpost = Map::load(&maps.join("outpost.ron")).unwrap();
        fixtures
            .chain(modules)
            .chain([
                ("kedrovy".to_owned(), kedrovy),
                ("mall".to_owned(), mall),
                ("outpost".to_owned(), outpost),
                ("town square".to_owned(), Map::town_square()),
            ])
            .collect()
    }

    #[test]
    fn every_lamp_glows_at_a_bulb() {
        let mut dark = Vec::new();
        for (name, map) in everything_with_lamps() {
            let lamps = city_lamps(&map);
            dark.extend(
                (lamps.iter().filter(|lamp| lamp.glow.is_none()))
                    .map(|lamp| (name.clone(), lamp.kind)),
            );
        }
        // The shop's fridge, there and in Kedrovy.
        let expected = ["shop", "kedrovy"].map(|name| (name.to_owned(), LampKind::Tube));
        assert_eq!(dark, expected);
    }

    #[test]
    fn what_shines_in_the_models_of_parts_is_known() {
        let models = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/models/fixtures");
        for &kind in FixtureKind::ALL {
            // Its signs, its garlands and its tree shine without lighting anything: its lamps have bulbs of their own.
            if kind == FixtureKind::Univermag {
                continue;
            }
            let Ok(file) = std::fs::read(models.join(format!("{}.parts.glb", kind.name()))) else {
                continue;
            };
            let gltf = bevy::gltf::gltf::Gltf::from_slice(&file).unwrap();
            let shining: Vec<u16> = (gltf.meshes())
                .filter(|mesh| {
                    mesh.primitives().any(|primitive| {
                        let name = primitive.material().name().unwrap_or_default();
                        Material::named(name).is_some_and(Material::shines)
                    })
                })
                .filter_map(|mesh| mesh.name()?.strip_prefix("part")?.parse().ok())
                .collect();
            let known: Vec<u16> = kind.shining_model().into_iter().collect();
            assert_eq!(shining, known, "{kind:?}");
        }
    }
}
