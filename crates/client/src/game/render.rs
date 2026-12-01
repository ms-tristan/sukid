//! The PS2-era look. Every surface of the world is drawn by one material, [`RetroMaterial`]
//! (retro.wesl), lit the way the hardware of the time did it:
//! - the static city is prelit: its light (sun, ambient, lamps) is baked into vertex colors once,
//!   when it's built (see [`bake_light`]);
//! - what moves (players, props, items) gets Gouraud shading: the light is computed per vertex,
//!   from the same sun, ambient and lamps;
//! - the haze is computed per vertex too.
//!
//! Bevy's lights, shadow maps and PBR shading aren't used: the sun, the ambient light and the
//! lamps sit in one small storage buffer ([`RetroWorld`]) that every material shares. Shadows are
//! blobs (see `blob_shadows`).

use super::atmosphere::{ATMOSPHERE, Atmosphere, lamp_color};
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::render::storage::ShaderBuffer;
use bevy::shader::ShaderRef;
use sukid_shared::city::{self, Canvas, LampKind};
use sukid_shared::map::{Climate, Map};

const SHADER: &str = "shaders/retro.wesl";
/// The brightness of the city's street lamps, which other lamps are compared to.
const STREET_LAMP_INTENSITY: f32 = 350_000.0;
/// The most light a surface can receive: twice its own color, like the vertex colors of the PS2,
/// where 0x80 meant 1.0.
pub(super) const MAX_LIGHT: f32 = 2.0;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Air>()
        .add_plugins(MaterialPlugin::<RetroMaterial>::default())
        .init_resource::<RetroWorld>()
        .add_systems(
            Update,
            // In the menu, the air is set before any map has come.
            light_the_map.run_if(
                resource_exists::<Map>
                    .and_then(resource_changed::<Map>.or_else(resource_changed::<Air>)),
            ),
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
    /// The atmosphere of `climate` as this air shows it.
    pub(super) fn atmosphere(self, climate: Climate) -> Atmosphere {
        let atmosphere = Atmosphere::of(climate);
        match self {
            Self::Hazy => Atmosphere { ..*atmosphere },
            // Clear, and lit enough to work in, whatever the hour.
            Self::Clear => Atmosphere {
                fog_start: 2_000.0,
                fog_end: 6_000.0,
                ambient: brightest(atmosphere.ambient, ATMOSPHERE.ambient * 0.8),
                ..*atmosphere
            },
        }
    }
}

/// Where a surface's light comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub(super) enum Lighting {
    /// Computed per vertex, from the sun, the ambient light and the lamps.
    Dynamic = 0,
    /// Baked in the vertex colors.
    Prelit = 1,
    /// A light source: always at full brightness.
    Fullbright = 2,
    /// A glow (corona): at full brightness, and out of the haze.
    Glow = 3,
}

/// The material of everything in the world: a texture times a tint times the light (see the
/// module's documentation), in the haze.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub(super) struct RetroMaterial {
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
    #[texture(1)]
    #[sampler(2)]
    pub texture: Option<Handle<Image>>,
    /// See [`RetroWorld`].
    #[storage(3, read_only)]
    world: Handle<ShaderBuffer>,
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

    pub fn with_scroll(self, scroll: Vec2) -> Self {
        Self { scroll, ..self }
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

    fn enable_shadows() -> bool {
        false
    }
}

/// A lamp of the city.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Lamp {
    pub position: Vec3,
    /// Beyond this distance, it lights nothing.
    pub range: f32,
    /// Compared to a street lamp.
    pub brightness: f32,
    pub kind: LampKind,
}

impl Lamp {
    pub fn new(transform: &Transform, intensity: f32, range: f32, kind: LampKind) -> Self {
        Self {
            position: transform.translation,
            range,
            brightness: intensity / STREET_LAMP_INTENSITY,
            kind,
        }
    }

    /// The light it gives to a point at `position` facing `normal`.
    pub fn light(&self, position: Vec3, normal: Vec3) -> Vec3 {
        let to_lamp = self.position - position;
        let distance = to_lamp.length();
        if distance >= self.range {
            return Vec3::ZERO;
        }
        let falloff = 1.0 - distance / self.range;
        // Half-wrapped: lamps light the sides of what they're close to as well.
        let facing = if distance > 1e-4 {
            normal.dot(to_lamp / distance).max(0.0) * 0.6 + 0.4
        } else {
            1.0
        };
        rgb(lamp_color(self.kind)) * (self.brightness * falloff * falloff * facing)
    }
}

/// Collects the lamps of the city.
#[derive(Default)]
struct LampCanvas(Vec<Lamp>);

impl Canvas for LampCanvas {
    fn light(&mut self, transform: Transform, intensity: f32, range: f32, kind: LampKind) {
        self.0.push(Lamp::new(&transform, intensity, range, kind));
    }
}

/// The lamps of the city of `map` (where they are depends on nothing else).
pub(super) fn city_lamps(map: &Map) -> Vec<Lamp> {
    let mut canvas = LampCanvas::default();
    city::build(map, &mut canvas);
    canvas.0
}

/// The light every material reads, in one storage buffer of `vec4`s (see retro.wesl):
/// sun direction, sun color, ambient, fog color, `(fog start, fog end, lamp count, fog max)`, then
/// two per lamp: `(position, range)` and `(color, 0)`.
///
/// It changes with the map only ([`light_the_map`]): the lamps are known before the city is
/// drawn.
#[derive(Resource)]
pub(super) struct RetroWorld {
    buffer: Handle<ShaderBuffer>,
}

impl FromWorld for RetroWorld {
    fn from_world(world: &mut World) -> Self {
        // No map yet before joining a game: no lamps.
        let map = world.get_resource::<Map>();
        let lamps = map.map(city_lamps).unwrap_or_default();
        let climate = map.map_or(Climate::default(), |map| map.climate);
        let air = world.get_resource::<Air>().copied().unwrap_or_default();
        let data = world_data(&air.atmosphere(climate), &lamps);
        let buffer = world
            .resource_mut::<Assets<ShaderBuffer>>()
            .add(ShaderBuffer::new(data, RenderAssetUsages::RENDER_WORLD));
        Self { buffer }
    }
}

/// Puts the lamps of a new or edited map in the buffer every material reads. Bevy rebinds the
/// materials if its size changes.
fn light_the_map(
    world: Res<RetroWorld>,
    map: Res<Map>,
    air: Res<Air>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    let data = world_data(&air.atmosphere(map.climate), &city_lamps(&map));
    if let Some(mut buffer) = buffers.get_mut(&world.buffer) {
        *buffer = ShaderBuffer::new(data, RenderAssetUsages::RENDER_WORLD);
    }
}

impl RetroWorld {
    pub fn material(&self, tint: Color, lighting: Lighting) -> RetroMaterial {
        RetroMaterial {
            tint: tint.into(),
            lighting: lighting as u32,
            alpha_cutoff: 0.0,
            scroll: Vec2::ZERO,
            texture: None,
            world: self.buffer.clone(),
            alpha_mode: AlphaMode::Opaque,
        }
    }
}

fn world_data(atmosphere: &Atmosphere, lamps: &[Lamp]) -> Vec<[f32; 4]> {
    let fog = LinearRgba::from(atmosphere.fog);
    let mut data = vec![
        atmosphere.sun_direction().extend(0.0).to_array(),
        atmosphere.sun.to_f32_array(),
        atmosphere.ambient.to_f32_array(),
        fog.to_f32_array(),
        [
            atmosphere.fog_start,
            atmosphere.fog_end,
            lamps.len() as f32,
            atmosphere.fog_max,
        ],
    ];
    for lamp in lamps {
        data.push(lamp.position.extend(lamp.range).to_array());
        let color = rgb(lamp_color(lamp.kind)) * lamp.brightness;
        data.push(color.extend(0.0).to_array());
    }
    data
}

/// The brighter of two colors, channel by channel.
fn brightest(a: LinearRgba, b: LinearRgba) -> LinearRgba {
    LinearRgba::rgb(a.red.max(b.red), a.green.max(b.green), a.blue.max(b.blue))
}

fn rgb(color: LinearRgba) -> Vec3 {
    Vec3::new(color.red, color.green, color.blue)
}

/// The light at a point of the static city facing `normal`: what the shader computes for
/// [`Lighting::Dynamic`] surfaces, plus the darkening at the foot of walls that baked lighting
/// had (a cheap ambient occlusion).
pub(super) fn bake_light<'a>(
    atmosphere: &Atmosphere,
    position: Vec3,
    normal: Vec3,
    lamps: impl IntoIterator<Item = &'a Lamp>,
) -> Vec3 {
    let sun = normal.dot(atmosphere.sun_direction()).max(0.0);
    let mut light = rgb(atmosphere.ambient) + rgb(atmosphere.sun) * sun;
    for lamp in lamps {
        light += lamp.light(position, normal);
    }
    if normal.y.abs() < 0.5 {
        let height = position.y.clamp(0.0, 3.0) / 3.0;
        light *= 0.72 + 0.28 * height * height * (3.0 - 2.0 * height);
    }
    light.min(Vec3::splat(MAX_LIGHT))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lamp_at(position: Vec3) -> Lamp {
        Lamp {
            position,
            range: 10.0,
            brightness: 1.0,
            kind: LampKind::Lantern,
        }
    }

    #[test]
    fn surfaces_facing_the_sun_are_brighter() {
        let up = Vec3::Y * 10.0;
        let towards = bake_light(&ATMOSPHERE, up, ATMOSPHERE.sun_direction(), []);
        let away = bake_light(&ATMOSPHERE, up, -ATMOSPHERE.sun_direction(), []);
        assert!(towards.element_sum() > away.element_sum() + 0.5);
        // In the shade, the ambient light is left.
        assert!(away.min_element() > 0.0);
    }

    #[test]
    fn lamps_light_what_is_close() {
        let lamp = lamp_at(Vec3::new(0.0, 4.0, 0.0));
        let near = lamp.light(Vec3::new(0.0, 0.0, 1.0), Vec3::Y);
        let far = lamp.light(Vec3::new(0.0, 0.0, 8.0), Vec3::Y);
        let out_of_range = lamp.light(Vec3::new(0.0, 0.0, 20.0), Vec3::Y);
        assert!(near.element_sum() > far.element_sum());
        assert!(far.element_sum() > 0.0);
        assert_eq!(out_of_range, Vec3::ZERO);
    }

    #[test]
    fn light_is_capped() {
        let lamps = vec![lamp_at(Vec3::ZERO); 20];
        let light = bake_light(&ATMOSPHERE, Vec3::Y * 0.1, Vec3::Y, &lamps);
        assert!(light.max_element() <= MAX_LIGHT);
    }

    #[test]
    fn the_foot_of_walls_is_darker() {
        let wall = Vec3::X;
        let foot = bake_light(&ATMOSPHERE, Vec3::ZERO, wall, []);
        let top = bake_light(&ATMOSPHERE, Vec3::Y * 5.0, wall, []);
        assert!(foot.element_sum() < top.element_sum());
    }

    #[test]
    fn the_world_buffer_has_two_entries_per_lamp() {
        let lamps = city_lamps(&Map::town_square());
        assert!(!lamps.is_empty());
        let data = world_data(&ATMOSPHERE, &lamps);
        assert_eq!(data.len(), 5 + 2 * lamps.len());
        assert_eq!(data[4][2] as usize, lamps.len());
    }
}
