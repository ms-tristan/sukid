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

use super::atmosphere::{ATMOSPHERE, Atmosphere, Depth, UNDERGROUND_SKY, lamp_color};
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::render::storage::ShaderBuffer;
use bevy::shader::ShaderRef;
use sukid_shared::city::{self, Canvas, LampKind};
use sukid_shared::map::Map;

const SHADER: &str = "shaders/retro.wesl";
/// The brightness of the city's street lamps, which other lamps are compared to.
const STREET_LAMP_INTENSITY: f32 = 350_000.0;
/// The most light a surface can receive: twice its own color, like the vertex colors of the PS2,
/// where 0x80 meant 1.0.
pub(super) const MAX_LIGHT: f32 = 2.0;
/// Added to the baked alpha (the share of the light from lamps, 0 to 1) of what's under a roof: the
/// snow doesn't settle there (see retro.wesl).
const SHELTERED: f32 = 2.0;
/// Added to the baked alpha of what is underground, over [`SHELTERED`]: the time of day doesn't
/// change its light (see retro.wesl).
const UNDERGROUND: f32 = 4.0;
/// Where the first lamp starts in the buffer: after the light, the haze and the prelit scales.
const FIRST_LAMP: usize = 7;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Air>()
        .init_resource::<Atmosphere>()
        .init_resource::<Depth>()
        .add_plugins(MaterialPlugin::<RetroMaterial>::default())
        .init_resource::<RetroWorld>()
        .init_resource::<CarriedLamps>()
        .init_resource::<LampPower>()
        .add_systems(
            Update,
            light_the_map.run_if(
                resource_exists_and_changed::<Map>
                    .or_else(resource_changed::<Air>)
                    .or_else(resource_changed::<Atmosphere>)
                    .or_else(resource_changed::<Depth>)
                    .or_else(resource_changed::<CarriedLamps>)
                    .or_else(resource_changed::<LampPower>),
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
    /// Where its light comes from.
    pub position: Vec3,
    /// Where it is seen to shine, its bulb (see [`Canvas::glow`]), if it is.
    pub glow: Option<Vec3>,
    /// Beyond this distance, it lights nothing.
    pub range: f32,
    /// Compared to a street lamp.
    pub brightness: f32,
    pub kind: LampKind,
    /// Failing: its light comes and goes (see [`flicker`]), so it isn't baked.
    pub flicker: bool,
    /// In a tunnel: lit whatever the time of day.
    pub underground: bool,
    /// What its flicker comes from, if not from where it is: a lamp a train's car carries
    /// flickers the same wherever the car goes. Such a lamp moves: it isn't baked.
    pub key: Option<u32>,
}

impl Lamp {
    pub fn new(transform: &Transform, intensity: f32, range: f32, kind: LampKind) -> Self {
        Self {
            position: transform.translation,
            glow: Some(transform.translation),
            range,
            brightness: intensity / STREET_LAMP_INTENSITY,
            kind,
            flicker: false,
            underground: false,
            key: None,
        }
    }

    /// How lit it is at a moment whose lamps are `gain` times as lit as the afternoon's: the
    /// lamps of the tunnels burn day and night.
    pub fn gain(&self, gain: f32) -> f32 {
        if self.underground { 1.0 } else { gain }
    }

    /// What its flicker comes from (see [`flicker`]), if it flickers: where it is, so the shader
    /// and its corona agree whatever the order of the lamps.
    pub fn flicker_seed(&self) -> Option<u32> {
        self.flicker.then(|| {
            let p = self.position;
            let mixed = self.key.map_or_else(
                || hash(p.x.to_bits() ^ hash(p.y.to_bits() ^ hash(p.z.to_bits()))),
                hash,
            );
            // Within what a float holds exactly: the buffer carries it as one.
            (mixed & 0x00ff_ffff) | 1
        })
    }

    /// Whether the static city has its light baked in (see [`bake_light`]): the failing lamps and
    /// those a car carries are added by the shader instead.
    pub fn is_baked(&self) -> bool {
        !self.flicker && self.key.is_none()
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

/// Collects the lamps of the city.
#[derive(Default)]
struct LampCanvas {
    lamps: Vec<Lamp>,
    glows: Vec<Vec3>,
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

    fn glow(&mut self, at: Vec3) {
        self.glows.push(at);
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

/// The lamps of the city of `map` (where they are depends on nothing else).
pub(super) fn city_lamps(map: &Map) -> Vec<Lamp> {
    let mut canvas = LampCanvas::default();
    city::build(map, &mut canvas);
    for lamp in &mut canvas.lamps {
        let distance = |glow: &Vec3| glow.distance_squared(lamp.position);
        lamp.glow = (canvas.glows.iter().copied())
            .filter(|glow| distance(glow) < GLOW_REACH * GLOW_REACH)
            .min_by(|a, b| distance(a).total_cmp(&distance(b)));
    }
    canvas.lamps
}

/// The light every material reads, in one storage buffer of `vec4`s (see retro.wesl):
/// sun direction, sun color, ambient, fog color, `(fog start, fog end, lamp count, fog max)`, how
/// much the sun and the ambient light (then the lamps) light the prelit city compared to when it was
/// baked (see [`prelit_scale`]) with how many lamps aren't baked, then two per lamp:
/// `(position, range)` and `(color, flicker seed or 0)`, those that aren't baked first, failing or
/// carried by a car (the prelit city adds them itself, see [`Lamp::is_baked`]).
///
/// It changes with the map and the time of day ([`light_the_map`]): the lamps are known before the
/// city is drawn.
#[derive(Resource)]
pub(super) struct RetroWorld {
    buffer: Handle<ShaderBuffer>,
    /// The lamps of the map, so that the time of day doesn't build the city again.
    lamps: Vec<Lamp>,
}

impl FromWorld for RetroWorld {
    fn from_world(world: &mut World) -> Self {
        // No map yet before joining a game: no lamps.
        let lamps = world
            .get_resource::<Map>()
            .map(city_lamps)
            .unwrap_or_default();
        let air = world.get_resource::<Air>().copied().unwrap_or_default();
        let now = world
            .get_resource::<Atmosphere>()
            .copied()
            .unwrap_or_default();
        let data = world_data(&air.atmosphere(&now), Depth::default(), &lamps);
        let buffer = world
            .resource_mut::<Assets<ShaderBuffer>>()
            .add(ShaderBuffer::new(data, RenderAssetUsages::RENDER_WORLD));
        Self { buffer, lamps }
    }
}

/// Puts the light of the moment and the lamps of a new or edited map in the buffer every material
/// reads. Bevy rebinds the materials if its size changes.
fn light_the_map(
    mut world: ResMut<RetroWorld>,
    map: Option<Res<Map>>,
    air: Res<Air>,
    now: Res<Atmosphere>,
    depth: Res<Depth>,
    carried: Res<CarriedLamps>,
    power: Res<LampPower>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    if let Some(map) = map.filter(|map| map.is_changed()) {
        world.lamps = city_lamps(&map);
    }
    let powered = |lamp: &Lamp| Lamp {
        brightness: lamp.brightness * power.0,
        ..*lamp
    };
    let city = world.lamps.iter().map(powered);
    let lamps: Vec<Lamp> = city.chain(carried.0.iter().copied()).collect();
    let mut data = world_data(&air.atmosphere(&now), *depth, &lamps);
    // The baked ones' light, the shader scales.
    data[6][3] = power.0;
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

/// The buffer's data for the sky's `atmosphere` seen from `depth`: what moves and the haze take
/// the air down there, the prelit city outside keeps the sky's light.
fn world_data(atmosphere: &Atmosphere, depth: Depth, lamps: &[Lamp]) -> Vec<[f32; 4]> {
    let seen = atmosphere.seen_from(depth);
    let fog = LinearRgba::from(seen.fog);
    let unbaked = lamps.iter().filter(|lamp| !lamp.is_baked()).count();
    let mut data = vec![
        seen.sun_direction().extend(0.0).to_array(),
        seen.sun.to_f32_array(),
        seen.ambient.to_f32_array(),
        [fog.red, fog.green, fog.blue, seen.snow_cover],
        [
            seen.fog_start,
            seen.fog_end,
            lamps.len() as f32,
            seen.fog_max,
        ],
        prelit_scale(atmosphere).0.extend(unbaked as f32).to_array(),
        prelit_scale(atmosphere).1.extend(1.0).to_array(),
    ];
    debug_assert_eq!(data.len(), FIRST_LAMP);
    let (unbaked, baked): (Vec<&Lamp>, Vec<&Lamp>) =
        lamps.iter().partition(|lamp| !lamp.is_baked());
    for lamp in unbaked.into_iter().chain(baked) {
        data.push(lamp.position.extend(lamp.range).to_array());
        let gain = lamp.gain(atmosphere.lamp_gain());
        let color = rgb(lamp_color(lamp.kind)) * (gain * lamp.brightness);
        let seed = lamp.flicker_seed().unwrap_or(0) as f32;
        data.push(color.extend(seed).to_array());
    }
    data
}

/// How much more or less light the static city gets than when its light was baked, for what the sun
/// and the ambient light give it, then for what the lamps give it.
///
/// shortcut: the sun's light is taken as hitting every surface at a half, whatever its side and
/// wherever the sun is; upgrade to a second set of vertex colors (like the PS2's day and night
/// ones) if facades should change sides with the sun.
fn prelit_scale(atmosphere: &Atmosphere) -> (Vec3, Vec3) {
    let light = |a: &Atmosphere| rgb(a.ambient) + rgb(a.sun) * 0.5;
    let (now, baked) = (light(atmosphere), light(&ATMOSPHERE));
    (now / baked, rgb(atmosphere.lamp) / rgb(ATMOSPHERE.lamp))
}

fn rgb(color: LinearRgba) -> Vec3 {
    Vec3::new(color.red, color.green, color.blue)
}

/// The light at a point of the static city facing `normal`: what the shader computes for
/// [`Lighting::Dynamic`] surfaces, plus the darkening at the foot of walls that baked lighting
/// had (a cheap ambient occlusion). The fourth component is how much of it comes from the lamps,
/// which the shader lights apart from the rest.
pub(super) fn bake_light<'a>(
    atmosphere: &Atmosphere,
    position: Vec3,
    normal: Vec3,
    lamps: impl IntoIterator<Item = &'a Lamp>,
) -> Vec4 {
    let sun = normal.dot(atmosphere.sun_direction()).max(0.0);
    let mut light = rgb(atmosphere.ambient) + rgb(atmosphere.sun) * sun;
    let sky = light;
    for lamp in lamps {
        light += lamp.light(position, normal);
    }
    let lamp_share = 1.0 - sky.element_sum() / light.element_sum().max(1e-4);
    if normal.y.abs() < 0.5 {
        let height = position.y.clamp(0.0, 3.0) / 3.0;
        light *= 0.72 + 0.28 * height * height * (3.0 - 2.0 * height);
    }
    light.min(Vec3::splat(MAX_LIGHT)).extend(lamp_share)
}

/// Baked `light` (see [`bake_light`]) underground: the share from the lamps stays, the sun and the
/// sky hardly get there. It is marked under a roof and underground: no snow settles, and the time
/// of day changes nothing of it.
pub(super) fn below_ground(light: Vec4) -> Vec4 {
    let total = light.truncate();
    let lamps = total * light.w;
    let sky = total - lamps;
    let dimmed = lamps + sky * UNDERGROUND_SKY;
    let share = lamps.element_sum() / dimmed.element_sum().max(1e-4);
    dimmed.extend(share + SHELTERED + UNDERGROUND)
}

/// Marks baked `light` as under a roof unless `open_sky`: a floor indoors stays bare when the snow
/// whitens what faces up outside.
pub(super) fn shelter(light: Vec4, open_sky: bool) -> Vec4 {
    if open_sky {
        light
    } else {
        light + Vec4::W * SHELTERED
    }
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
            position,
            range: 10.0,
            brightness: 1.0,
            kind: LampKind::Lantern,
            flicker: false,
            underground: false,
            key: None,
        }
    }

    #[test]
    fn surfaces_facing_the_sun_are_brighter() {
        let up = Vec3::Y * 10.0;
        let towards = bake_light(&ATMOSPHERE, up, ATMOSPHERE.sun_direction(), []).truncate();
        let away = bake_light(&ATMOSPHERE, up, -ATMOSPHERE.sun_direction(), []).truncate();
        assert!(towards.element_sum() > away.element_sum() + 0.5);
        // In the shade, the ambient light is left.
        assert!(away.min_element() > 0.0);
    }

    #[test]
    fn the_baked_city_is_unchanged_at_the_reference_time() {
        let (sky, lamps) = prelit_scale(&ATMOSPHERE);
        assert!((sky - Vec3::ONE).length() < 1e-5 && (lamps - Vec3::ONE).length() < 1e-5);
        let (night_sky, night_lamps) = prelit_scale(&Atmosphere::at(0.0));
        assert!(night_sky.max_element() < 0.6 && night_lamps.min_element() > 1.0);
    }

    #[test]
    fn only_lamps_count_as_lamp_light() {
        let lamps = [lamp_at(Vec3::Y * 2.0)];
        assert_eq!(bake_light(&ATMOSPHERE, Vec3::ZERO, Vec3::Y, []).w, 0.0);
        assert!(bake_light(&ATMOSPHERE, Vec3::ZERO, Vec3::Y, &lamps).w > 0.1);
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
        assert!(light.truncate().max_element() <= MAX_LIGHT);
    }

    #[test]
    fn underground_only_the_lamps_light_fully() {
        let lamps = [lamp_at(Vec3::new(0.0, 3.0, 0.0))];
        let unlit = below_ground(bake_light(&ATMOSPHERE, Vec3::ZERO, Vec3::Y, []));
        let open = bake_light(&ATMOSPHERE, Vec3::ZERO, Vec3::Y, []);
        assert!(unlit.truncate().element_sum() < open.truncate().element_sum() * 0.2);
        let lit = bake_light(&ATMOSPHERE, Vec3::ZERO, Vec3::Y, &lamps);
        let lit_below = below_ground(lit);
        // Marked under a roof and underground, over the lamps' share.
        let share = lit_below.w - SHELTERED - UNDERGROUND;
        assert!((0.0..=1.0).contains(&share));
        // What the lamp gives stays, and it is most of the light there.
        let lamp_part = |l: Vec4, share: f32| l.truncate() * share;
        assert!((lamp_part(lit, lit.w) - lamp_part(lit_below, share)).length() < 1e-4);
        assert!(share > lit.w);
    }

    #[test]
    fn lamps_a_car_carries_light_the_prelit_city_as_failing_ones_do() {
        let steady = lamp_at(Vec3::ZERO);
        let carried = Lamp {
            key: Some(3),
            ..lamp_at(Vec3::X)
        };
        assert!(steady.is_baked() && !carried.is_baked());
        let data = world_data(&ATMOSPHERE, Depth::default(), &[steady, carried]);
        // One lamp the prelit city adds itself, the first in the buffer.
        assert_eq!(data[5][3], 1.0);
        assert_eq!(data[FIRST_LAMP][0], 1.0);
        assert_eq!(data[4][2], 2.0);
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
        // A lamp a car carries flickers the same wherever the car is.
        let carried = |at| Lamp {
            flicker: true,
            key: Some(7),
            ..lamp_at(at)
        };
        assert_eq!(
            carried(Vec3::ZERO).flicker_seed(),
            carried(Vec3::new(40.0, 1.0, -3.0)).flicker_seed()
        );
        assert_ne!(carried(Vec3::ZERO).flicker_seed(), Some(seed));
        let samples: Vec<f32> = (0..6000).map(|i| flicker(seed, i as f32 / 60.0)).collect();
        let dark = samples.iter().filter(|&&f| f < 0.5).count();
        // Mostly lit, dark now and then.
        assert!(dark > 100 && dark < 2000, "{dark} dark frames of 6000");
    }

    #[test]
    fn the_lamps_of_the_tunnels_burn_at_noon() {
        let street = lamp_at(Vec3::ZERO);
        let tunnel = Lamp {
            underground: true,
            ..street
        };
        assert_eq!(street.gain(0.05), 0.05);
        assert_eq!(tunnel.gain(0.05), 1.0);
    }

    #[test]
    fn the_foot_of_walls_is_darker() {
        let wall = Vec3::X;
        let foot = bake_light(&ATMOSPHERE, Vec3::ZERO, wall, []).truncate();
        let top = bake_light(&ATMOSPHERE, Vec3::Y * 5.0, wall, []).truncate();
        assert!(foot.element_sum() < top.element_sum());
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
        let outpost = Map::load(&maps.join("outpost.ron")).unwrap();
        fixtures
            .chain(modules)
            .chain([
                ("kedrovy".to_owned(), kedrovy),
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
        // The shop's fridge, there and in Kedrovy, and the day through the hole over the grave.
        let expected =
            ["shop", "Introduction", "kedrovy"].map(|name| (name.to_owned(), LampKind::Tube));
        assert_eq!(dark, expected);
    }

    #[test]
    fn what_shines_in_the_models_of_parts_is_known() {
        let models = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/models/fixtures");
        for &kind in FixtureKind::ALL {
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

    #[test]
    fn the_world_buffer_has_two_entries_per_lamp() {
        let lamps = city_lamps(&Map::town_square());
        assert!(!lamps.is_empty());
        let data = world_data(&ATMOSPHERE, Depth::default(), &lamps);
        assert_eq!(data[3][3], 0.0, "bare ground, by default");
        let snowy = Atmosphere {
            snow_cover: 1.0,
            ..ATMOSPHERE
        };
        assert_eq!(world_data(&snowy, Depth::default(), &lamps)[3][3], 1.0);
        assert_eq!(data.len(), FIRST_LAMP + 2 * lamps.len());
        assert_eq!(data[4][2] as usize, lamps.len());
    }

    #[test]
    fn underground_the_sun_goes_but_the_city_outside_keeps_its_light() {
        let open = world_data(&ATMOSPHERE, Depth(0.0), &[]);
        let below = world_data(&ATMOSPHERE, Depth(1.0), &[]);
        assert_eq!(below[1][..3], [0.0; 3], "no sun");
        assert!(below[4][1] < open[4][1], "a closer haze");
        assert_eq!(below[5..7], open[5..7], "the prelit scales");
    }
}
