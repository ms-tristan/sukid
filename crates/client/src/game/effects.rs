//! Effects, the way the games of the time drew them: sprites turned to the camera (smoke, fire,
//! flashes, sparks), streaks along a line (the trail of a bullet), flying debris and marks on the
//! ground. Gunfire, explosions ([`explosions`]) and the mist of spray cans are made of them. What burns
//! for a moment lights the place for as long ([`Blink`]).
//!
//! They're only looks, from what the client sees: shots (the replicated uses of guns, see
//! [`super::held_items`]) and explosions (the server's [`Explosion`] messages). As on the hardware
//! of the time, sprites fade in steps: each one takes one of a few materials of decreasing opacity.

mod explosions;
mod shards;

pub(super) use shards::{Shard, crack, with_edges};

use super::PresentationSystems;
use super::camera::Viewer;
use super::carried_lamps::Carries;
use super::decals::DecalMesh;
use super::render::{Lamp, Lighting, RetroMaterial, RetroWorld};
use super::textures::{Texture, TextureLibrary};
use crate::AppState;
use bevy::ecs::system::SystemParam;
use bevy::math::ops;
use bevy::prelude::*;
use bevy::transform::TransformSystems;
use core::f32::consts::TAU;
use sukid_shared::arena::Arena;
use sukid_shared::city::LampKind;
use sukid_shared::city::rng::Rng;
use sukid_shared::paint::{Paint, REACH};
use sukid_shared::player::GRAVITY;

/// How many materials of decreasing opacity each look has.
const FADE_STEPS: usize = 8;
/// How fast a bullet's trail goes, in meters per second (slower than a bullet, to be seen), and how
/// long it is, in meters.
const TRACER_SPEED: f32 = 220.0;
const TRACER_LENGTH: f32 = 2.2;
const TRACER_WIDTH: f32 = 0.03;
/// How long smoke keeps coming out of a barrel after a shot, in seconds, and how often.
const BARREL_SMOKE: f32 = 0.9;
const BARREL_SMOKE_INTERVAL: f32 = 0.06;

pub(super) fn plugin(app: &mut App) {
    sprites(app);
    app.add_message::<explosions::Collapsed>();
    app.add_observer(explosions::tell_collapses);
    app.add_systems(
        Update,
        (
            explosions::receive_explosions,
            explosions::show_collapses,
            emit_barrel_smoke,
            blink,
        )
            .chain()
            .before(animate)
            .run_if(in_state(AppState::InGame)),
    );
}

/// The sprites alone, without what a server sends them: for a scene with none (an editor's).
pub(super) fn sprites(app: &mut App) {
    app.init_resource::<EffectAssets>();
    app.add_systems(
        Update,
        (animate, fly_streaks, shards::fall)
            .chain()
            .run_if(in_state(AppState::InGame)),
    );
    app.add_systems(
        PostUpdate,
        face_camera
            .after(PresentationSystems::Camera)
            .before(TransformSystems::Propagate)
            .run_if(in_state(AppState::InGame)),
    );
}

/// What a sprite looks like: each look has its own materials.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Look {
    /// Light gray, out of a barrel.
    GunSmoke,
    /// Dark, out of a blast.
    Soot,
    /// Brown, kicked up where a bullet hits.
    Dust,
    /// Orange, added to the picture.
    Fire,
    /// White-hot, added to the picture.
    Flash,
    /// Yellow, added to the picture.
    Spark,
    /// The pale gray trail of a bullet.
    Tracer,
    /// White spray rising where water falls.
    Mist,
    /// A glint of glass dust.
    Shard,
    /// The red mist out of a wound.
    Blood,
    /// The mist out of a can of paint, of its colour.
    Paint(Paint),
}

impl Look {
    const FIXED: [Self; 10] = [
        Self::GunSmoke,
        Self::Soot,
        Self::Dust,
        Self::Fire,
        Self::Flash,
        Self::Spark,
        Self::Tracer,
        Self::Mist,
        Self::Shard,
        Self::Blood,
    ];

    /// Every look, in the order of [`EffectAssets::looks`].
    fn all() -> impl Iterator<Item = Self> {
        Self::FIXED.into_iter().chain(Paint::ALL.map(Self::Paint))
    }

    /// Its color and opacity at the full step, its texture, and whether it's added to the picture
    /// (light) rather than blended over it.
    fn paint(self) -> (Color, Option<Texture>, bool) {
        match self {
            Self::GunSmoke => (
                Color::srgba(0.86, 0.85, 0.82, 0.6),
                Some(Texture::Smoke),
                false,
            ),
            Self::Soot => (
                Color::srgba(0.2, 0.19, 0.18, 0.85),
                Some(Texture::Smoke),
                false,
            ),
            Self::Dust => (
                Color::srgba(0.7, 0.66, 0.58, 0.5),
                Some(Texture::Smoke),
                false,
            ),
            Self::Fire => (Color::srgb(1.0, 0.55, 0.18), Some(Texture::Flash), true),
            Self::Flash => (Color::srgb(1.0, 0.9, 0.6), Some(Texture::Flash), true),
            // Hotter than white: a few centimetres of it must be seen from across a station.
            Self::Spark => (Color::linear_rgb(5.0, 2.7, 0.7), Some(Texture::Glow), true),
            Self::Tracer => (Color::srgba(0.82, 0.82, 0.8, 0.8), None, false),
            Self::Shard => (Color::srgb(0.75, 0.85, 0.95), Some(Texture::Glow), true),
            Self::Mist => (
                Color::srgba(0.88, 0.92, 0.95, 0.45),
                Some(Texture::Smoke),
                false,
            ),
            Self::Blood => (
                Color::srgba(0.5, 0.02, 0.02, 0.8),
                Some(Texture::Smoke),
                false,
            ),
            Self::Paint(paint) => (
                super::paint::color(paint).with_alpha(0.5),
                Some(Texture::Smoke),
                false,
            ),
        }
    }
}

/// The meshes and materials of every effect.
#[derive(Resource)]
struct EffectAssets {
    quad: Handle<Mesh>,
    chunk: Handle<Mesh>,
    /// Per [`Look`], from opaque to faint.
    looks: Vec<[Handle<RetroMaterial>; FADE_STEPS]>,
    /// Pieces of a barrel: painted wood and its iron hoops.
    debris: [Handle<RetroMaterial>; 2],
    /// A chip of what a bullet hits, and a spent case.
    chip: (Handle<Mesh>, Handle<RetroMaterial>),
    case: (Handle<Mesh>, Handle<RetroMaterial>),
    /// A piece of glass (see [`shards`]).
    shard: (Handle<Mesh>, Handle<RetroMaterial>),
    scorch: Handle<RetroMaterial>,
}

impl FromWorld for EffectAssets {
    fn from_world(world: &mut World) -> Self {
        let textures = world.resource::<TextureLibrary>();
        let texture = |texture: Option<Texture>| texture.map(|texture| textures.get(texture));
        let painted = |look: Look| -> [RetroMaterial; FADE_STEPS] {
            let (color, image, additive) = look.paint();
            let world = world.resource::<RetroWorld>();
            core::array::from_fn(|step| {
                let strength = 1.0 - step as f32 / FADE_STEPS as f32;
                let tint = color.with_alpha(color.alpha() * strength);
                let (lighting, alpha) = match look {
                    _ if additive => (Lighting::Glow, AlphaMode::Add),
                    Look::Tracer => (Lighting::Fullbright, AlphaMode::Blend),
                    _ => (Lighting::Airborne, AlphaMode::Blend),
                };
                world
                    .material(tint, lighting)
                    .with_texture(texture(image))
                    .with_alpha_mode(alpha)
            })
        };
        let looks: Vec<_> = Look::all().map(painted).collect();
        let world_materials = world.resource::<RetroWorld>();
        let wood = world_materials
            .material(Color::srgb(0.9, 0.36, 0.28), Lighting::Moving)
            .with_texture(texture(Some(Texture::Planks)));
        let iron = world_materials
            .material(Color::srgb(0.5, 0.5, 0.54), Lighting::Moving)
            .with_texture(texture(Some(Texture::Iron)));
        let scorch = world_materials
            .material(Color::WHITE, Lighting::Moving)
            .with_texture(texture(Some(Texture::Scorch)))
            .with_alpha_mode(AlphaMode::Mask(0.5));
        let rubble = world_materials
            .material(Color::srgb(0.62, 0.58, 0.52), Lighting::Moving)
            .with_texture(texture(Some(Texture::Plaster)));
        let brass = world_materials
            .material(Color::linear_rgb(3.4, 2.3, 0.9), Lighting::Moving)
            .with_texture(texture(Some(Texture::Iron)))
            .with_finish_of(Some(Texture::Iron));
        let glass = world_materials.glass(Color::srgba(0.62, 0.72, 0.78, 0.4), Lighting::Moving);
        let mut materials = world.resource_mut::<Assets<RetroMaterial>>();
        let looks = looks
            .into_iter()
            .map(|steps| steps.map(|material| materials.add(material)))
            .collect();
        let debris = [materials.add(wood), materials.add(iron)];
        let scorch = materials.add(scorch);
        let (rubble, brass) = (materials.add(rubble), materials.add(brass));
        let glass = materials.add(glass);
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        Self {
            quad: meshes.add(Rectangle::new(1.0, 1.0)),
            chunk: meshes.add(Cuboid::new(0.14, 0.05, 0.09)),
            looks,
            debris,
            chip: (meshes.add(Cuboid::new(0.022, 0.012, 0.017)), rubble),
            case: (
                meshes.add(Cylinder::new(0.0045, 0.024).mesh().resolution(6)),
                brass,
            ),
            shard: (meshes.add(shards::piece_mesh()), glass),
            scorch,
        }
    }
}

impl EffectAssets {
    fn material(&self, look: Look, step: usize) -> Handle<RetroMaterial> {
        let index = Look::all().position(|other| other == look).unwrap_or(0);
        self.looks[index][step.min(FADE_STEPS - 1)].clone()
    }
}

/// How a sprite is turned.
#[derive(Clone, Copy, Debug)]
enum Facing {
    /// Towards the camera, spun by its angle.
    Camera,
    /// Stretched along this direction, its face as close to the camera as it can be.
    Axis(Vec3),
}

/// A sprite: it moves, grows and fades away.
#[derive(Component, Debug)]
struct Sprite {
    look: Look,
    facing: Facing,
    velocity: Vec3,
    /// Gravity pulls sparks down; smoke rises.
    acceleration: Vec3,
    /// How fast it loses its speed, per second.
    drag: f32,
    /// Its width at its birth and at its death, in meters. Along its axis, it's `stretch` times
    /// longer.
    size: (f32, f32),
    stretch: f32,
    spin: f32,
    spin_speed: f32,
    age: f32,
    lifetime: f32,
}

impl Sprite {
    fn new(look: Look, size: (f32, f32), lifetime: f32) -> Self {
        Self {
            look,
            facing: Facing::Camera,
            velocity: Vec3::ZERO,
            acceleration: Vec3::ZERO,
            drag: 0.0,
            size,
            stretch: 1.0,
            spin: 0.0,
            spin_speed: 0.0,
            age: 0.0,
            lifetime,
        }
    }

    fn progress(&self) -> f32 {
        (self.age / self.lifetime).clamp(0.0, 1.0)
    }

    /// Its fade step: full at once (a flash) or quickly, then fading out to the end.
    fn step(&self) -> usize {
        let fade = self.progress();
        (fade * fade * FADE_STEPS as f32) as usize
    }

    fn width(&self) -> f32 {
        let grown = 1.0 - (1.0 - self.progress()).powi(3);
        self.size.0 + (self.size.1 - self.size.0) * grown
    }
}

/// A piece of something blown up, tumbling until it lands.
#[derive(Component, Debug)]
struct Debris {
    velocity: Vec3,
    spin: Vec3,
    age: f32,
}

/// Something that burns for a moment lights the place, and dies down.
#[derive(Component, Debug)]
pub(super) struct Blink {
    glare: Glare,
    age: f32,
    /// The hand holding the gun whose fire it is.
    pub hand: Option<Entity>,
}

impl Blink {
    /// Burns again: the next round of a burst.
    pub fn renew(&mut self) {
        self.age = 0.0;
    }
}

/// The colour of an electric arc.
const WHITE: Vec3 = Vec3::new(0.82, 0.92, 1.15);
/// And a shot's.
const FIRE: Vec3 = Vec3::new(1.0, 0.66, 0.3);

/// How something lights the place for a moment.
#[derive(Clone, Copy, Debug)]
pub(super) struct Glare {
    /// How many times as much as a street lamp, and how far, in meters.
    pub brightness: f32,
    pub range: f32,
    /// How long it burns before it dies down, and how long that takes, in seconds.
    pub burns: f32,
    pub dies: f32,
    /// An arc's or a flash's, not a fire's.
    pub white: bool,
}

/// How long debris stays where it landed, in seconds.
const DEBRIS_LIFETIME: f32 = 4.0;
/// How fast it falls to bounce off the ground, in meters per second.
const BOUNCES_FROM: f32 = 1.2;

/// The trail of a bullet, flying from where it was fired to where it hit.
#[derive(Component, Debug)]
struct Streak {
    from: Vec3,
    to: Vec3,
    /// How far its head went, in meters.
    travelled: f32,
}

/// A barrel smoking after a shot: puffs come out of its muzzle, wherever the gun goes. On the hand holding it.
#[derive(Component, Debug)]
struct BarrelSmoke {
    /// Where the muzzle is in the hand's space.
    muzzle: Vec3,
    left: f32,
    until_next: f32,
}

/// Spawns effects.
#[derive(SystemParam)]
pub(super) struct Effects<'w, 's> {
    assets: Res<'w, EffectAssets>,
    decals: Res<'w, DecalMesh>,
    arena: Res<'w, Arena>,
    viewer: Option<Single<'w, 's, &'static GlobalTransform, With<Viewer>>>,
    rng: Local<'s, Option<Rng>>,
    pub(super) commands: Commands<'w, 's>,
}

impl Effects<'_, '_> {
    fn rng(&mut self) -> &mut Rng {
        self.rng.get_or_insert_with(|| Rng::new(0x5e1f_ec75))
    }

    fn spawn_sprite(&mut self, at: Vec3, sprite: Sprite) {
        let material = self.assets.material(sprite.look, 0);
        self.commands.spawn((
            Name::new("Sprite"),
            Mesh3d(self.assets.quad.clone()),
            MeshMaterial3d(material),
            Transform::from_translation(at).with_scale(Vec3::ZERO),
            sprite,
            DespawnOnExit(AppState::InGame),
        ));
    }

    /// A direction around `direction`, spread by up to `spread` (a fraction of its length).
    fn scatter(&mut self, direction: Vec3, spread: f32) -> Vec3 {
        let rng = self.rng();
        let noise = Vec3::new(
            rng.range(-1.0, 1.0),
            rng.range(-1.0, 1.0),
            rng.range(-1.0, 1.0),
        );
        (direction + noise * spread).normalize_or(Vec3::Y)
    }

    /// Lights the place around `at` for a moment: the fire of the gun in `hand`, if it's one.
    pub fn light(&mut self, at: Vec3, glare: Glare, hand: Option<Entity>) {
        let lamp = Lamp {
            brightness: glare.brightness,
            color: if glare.white { WHITE } else { FIRE },
            // Its own light, day and night, and no bulb to see.
            glow: None,
            underground: true,
            carried: true,
            ..Lamp::new(&Transform::IDENTITY, 1.0, glare.range, LampKind::Flame)
        };
        self.commands.spawn((
            Name::new("Light of a flash"),
            Carries(vec![lamp]),
            Transform::from_translation(at),
            Blink {
                glare,
                age: 0.0,
                hand,
            },
            DespawnOnExit(AppState::InGame),
        ));
    }

    /// The fire of a shot at the muzzle `at` of a gun firing along `direction`: a star seen from
    /// the front, and a tongue of fire along the barrel seen from the side. `size` is its width.
    pub fn muzzle_flash(&mut self, at: Vec3, direction: Vec3, size: f32) {
        let lifetime = 0.055;
        for (ahead, look, width) in [(0.15, Look::Fire, 1.35), (0.25, Look::Flash, 0.85)] {
            let (spin, width) = (
                self.rng().range(0.0, TAU),
                size * width * self.rng().range(0.8, 1.2),
            );
            self.spawn_sprite(
                at + direction * size * ahead,
                Sprite {
                    spin,
                    ..Sprite::new(look, (width, width * 0.85), lifetime)
                },
            );
        }
        self.spawn_sprite(
            at + direction * size * 0.75,
            Sprite {
                facing: Facing::Axis(direction),
                stretch: 2.6,
                ..Sprite::new(Look::Fire, (size * 0.6, size * 0.45), lifetime)
            },
        );
        for _ in 0..3 {
            let velocity = self.scatter(direction, 0.3) * self.rng().range(5.0, 11.0);
            let lifetime = self.rng().range(0.05, 0.12);
            self.spawn_sprite(
                at,
                Sprite {
                    velocity,
                    ..Sprite::new(Look::Spark, (0.045, 0.02), lifetime)
                },
            );
        }
    }

    /// Smoke blown out of the muzzle at `at` along `direction`, then trickling out of it for a
    /// moment, wherever the gun attached to `hand` goes (`muzzle` is where it is in its space).
    pub fn gun_smoke(&mut self, at: Vec3, direction: Vec3, hand: Entity, muzzle: Vec3) {
        for index in 0..3 {
            let velocity = self.scatter(direction, 0.3) * (1.4 + index as f32 * 1.6);
            let rng = self.rng();
            let (lifetime, spin, size) = (
                rng.range(0.9, 1.7),
                rng.range(0.0, TAU),
                rng.range(0.5, 0.85),
            );
            self.spawn_sprite(
                at,
                Sprite {
                    velocity,
                    acceleration: Vec3::Y * 0.5,
                    drag: 3.2,
                    spin,
                    spin_speed: 0.8,
                    ..Sprite::new(Look::GunSmoke, (0.1, size), lifetime)
                },
            );
        }
        // Instead of the last shot's: a burst doesn't smoke more than its last round.
        self.commands.entity(hand).try_insert(BarrelSmoke {
            muzzle,
            left: BARREL_SMOKE,
            until_next: BARREL_SMOKE_INTERVAL,
        });
    }

    /// The case of a round fired, thrown out of the gun at `at` along `out`.
    pub fn spent_case(&mut self, at: Vec3, out: Vec3) {
        let velocity = self.scatter(out + Vec3::Y * 0.5, 0.2) * self.rng().range(2.6, 3.8);
        let case = self.assets.case.clone();
        self.throw(at, velocity, 22.0, case);
    }

    /// Throws a piece of something, tumbling at most `spin` radians per second.
    fn throw(
        &mut self,
        at: Vec3,
        velocity: Vec3,
        spin: f32,
        (mesh, material): (Handle<Mesh>, Handle<RetroMaterial>),
    ) {
        let spin = self.scatter(Vec3::ZERO, 1.0) * spin;
        self.commands.spawn((
            Name::new("Debris"),
            Debris {
                velocity,
                spin,
                age: 0.0,
            },
            Mesh3d(mesh),
            MeshMaterial3d(material),
            Transform::from_translation(at),
            DespawnOnExit(AppState::InGame),
        ));
    }

    /// The trail of a bullet from `from` to `to`.
    pub fn tracer(&mut self, from: Vec3, to: Vec3) {
        let Some(direction) = (to - from).try_normalize() else {
            return;
        };
        self.commands.spawn((
            Name::new("Tracer"),
            Mesh3d(self.assets.quad.clone()),
            MeshMaterial3d(self.assets.material(Look::Tracer, 0)),
            Transform::from_translation(from).with_scale(Vec3::ZERO),
            // Its first frame already shows it, out of the muzzle.
            Streak {
                from,
                to,
                travelled: TRACER_LENGTH.min(from.distance(to)),
            },
            Sprite {
                facing: Facing::Axis(direction),
                ..Sprite::new(Look::Tracer, (TRACER_WIDTH, TRACER_WIDTH), f32::INFINITY)
            },
            DespawnOnExit(AppState::InGame),
        ));
    }

    /// A bullet hitting at `at` a surface facing `normal`: off a wall, a burst of dust and chips; off
    /// `metal`, a shower of sparks.
    pub fn impact(&mut self, at: Vec3, normal: Vec3, metal: bool) {
        self.dust(at, -normal);
        let sparks = if metal {
            9
        } else {
            for _ in 0..5 {
                let velocity = self.scatter(normal, 0.7) * self.rng().range(1.5, 4.5);
                let chip = self.assets.chip.clone();
                self.throw(at + normal * 0.03, velocity, 25.0, chip);
            }
            // The plaster hangs in the air, a jet of it straight out of the wall.
            let velocity = self.scatter(normal, 0.15) * 3.5;
            let spin = self.rng().range(0.0, TAU);
            self.spawn_sprite(
                at + normal * 0.05,
                Sprite {
                    velocity,
                    acceleration: Vec3::NEG_Y * 0.25,
                    drag: 5.0,
                    spin,
                    ..Sprite::new(Look::Dust, (0.06, 0.45), 1.0)
                },
            );
            3
        };
        for _ in 0..sparks {
            let velocity = self.scatter(normal, 0.8) * self.rng().range(3.0, 7.5);
            let lifetime = self.rng().range(0.1, 0.28);
            self.spawn_sprite(
                at + normal * 0.03,
                Sprite {
                    velocity,
                    acceleration: Vec3::NEG_Y * GRAVITY,
                    ..Sprite::new(Look::Spark, (0.06, 0.03), lifetime)
                },
            );
        }
    }

    /// Blood bursting out of a wound at `at`, along `direction`.
    pub fn blood(&mut self, at: Vec3, direction: Vec3) {
        for (speed, size) in [(0.6, 0.34), (2.2, 0.5)] {
            let velocity = self.scatter(direction, 0.25) * speed;
            let rng = self.rng();
            let (spin, lifetime) = (rng.range(0.0, TAU), rng.range(0.3, 0.5));
            self.spawn_sprite(
                at,
                Sprite {
                    velocity,
                    acceleration: Vec3::NEG_Y * 1.5,
                    drag: 3.0,
                    spin,
                    ..Sprite::new(Look::Blood, (0.08, size), lifetime)
                },
            );
        }
    }

    /// A puff of dust off what is struck at `at` along `direction`.
    pub fn dust(&mut self, at: Vec3, direction: Vec3) {
        let back = -direction;
        let lifetime = self.rng().range(0.5, 0.8);
        let velocity = self.scatter(back, 0.4) * 1.2;
        self.spawn_sprite(
            at + back * 0.05,
            Sprite {
                velocity,
                acceleration: Vec3::Y * 0.3,
                drag: 2.5,
                ..Sprite::new(Look::Dust, (0.1, 0.55), lifetime)
            },
        );
    }

    /// A puff of `paint` out of the nozzle of a can at `at`, spraying along `direction`: it
    /// spreads as it flies, slows down, and is gone within the can's reach.
    pub fn spray(&mut self, at: Vec3, direction: Vec3, paint: Paint) {
        for _ in 0..2 {
            let velocity = self.scatter(direction, 0.12) * REACH * 2.5;
            let lifetime = self.rng().range(0.25, 0.4);
            self.spawn_sprite(
                at + direction * 0.05,
                Sprite {
                    velocity,
                    drag: 4.0,
                    ..Sprite::new(Look::Paint(paint), (0.05, 0.45), lifetime)
                },
            );
        }
    }

    /// `count` sparks thrown out of `at`, steel grinding on steel: under a braking train's wheels,
    /// between two cars coupling.
    pub fn sparks(&mut self, at: Vec3, count: usize) {
        for _ in 0..count {
            let velocity = self.scatter(Vec3::Y, 1.2) * self.rng().range(2.0, 5.0);
            let lifetime = self.rng().range(0.15, 0.35);
            self.spawn_sprite(
                at,
                Sprite {
                    velocity,
                    acceleration: Vec3::NEG_Y * GRAVITY,
                    ..Sprite::new(Look::Spark, (0.05, 0.03), lifetime)
                },
            );
        }
    }

    /// A spark jumping from `from` to `to`, crooked, never twice the same way, and what it throws off there.
    pub fn arc(&mut self, from: Vec3, to: Vec3) {
        const KINKS: usize = 5;
        let astray = 0.09 * from.distance(to).min(1.5);
        let mut start = from;
        for kink in 1..=KINKS {
            let mut end = from.lerp(to, kink as f32 / KINKS as f32);
            if kink < KINKS {
                end += self.scatter(Vec3::ZERO, 1.0) * astray;
            }
            let Some(way) = (end - start).try_normalize() else {
                continue;
            };
            let width = self.rng().range(0.05, 0.09);
            self.spawn_sprite(
                (start + end) / 2.0,
                Sprite {
                    facing: Facing::Axis(way),
                    // Its glow fades towards its ends: they overlap.
                    stretch: 1.5 * start.distance(end) / width,
                    ..Sprite::new(Look::Spark, (width, width), 0.07)
                },
            );
            start = end;
        }
        self.sparks(to, 1);
    }

    /// `count` sparks streaming `back` (a unit vector) out of `at`, low over the rail, white-hot where they
    /// leave it: a wheel its brake locked, thrown behind it the harder the faster the train still goes,
    /// `speed` meters per second.
    pub fn grind(&mut self, at: Vec3, back: Vec3, speed: f32, count: usize) {
        for _ in 0..count {
            let way = self.scatter(back + Vec3::Y * 0.3, 0.35);
            let (thrown, lifetime, width) = (
                self.rng().range(0.3, 1.0) * (5.0 + speed),
                self.rng().range(0.2, 0.65),
                // Its glow fades towards its edges: what is seen of it is a third as wide.
                self.rng().range(0.06, 0.12),
            );
            self.spawn_sprite(
                at,
                Sprite {
                    // Drawn as long as the eye sees it go.
                    facing: Facing::Axis(way),
                    stretch: (thrown * 0.12 / width).max(2.0),
                    velocity: way * thrown,
                    acceleration: Vec3::NEG_Y * GRAVITY * 0.3,
                    ..Sprite::new(Look::Spark, (width, width * 0.4), lifetime)
                },
            );
        }
        let (size, spin) = (self.rng().range(0.4, 0.8), self.rng().range(0.0, TAU));
        self.spawn_sprite(
            at,
            Sprite {
                spin,
                ..Sprite::new(Look::Flash, (size, size * 0.3), 0.07)
            },
        );
    }

    /// A tongue of fire out of a burning wreck whose middle is `at`, as big as `strength` (1 when
    /// the fire starts), and now and then soot rising from it.
    pub fn flame(&mut self, at: Vec3, strength: f32) {
        let rng = self.rng();
        let offset = Vec3::new(
            rng.range(-0.6, 0.6),
            rng.range(0.2, 0.8),
            rng.range(-1.3, 1.3),
        );
        let (lifetime, size, spin) = (
            rng.range(0.35, 0.7),
            rng.range(0.6, 1.1) * (0.4 + 0.6 * strength),
            rng.range(0.0, TAU),
        );
        let soot = rng.range(0.0, 1.0) < 0.3;
        self.spawn_sprite(
            at + offset,
            Sprite {
                velocity: Vec3::Y * 2.2,
                drag: 1.0,
                spin,
                spin_speed: 1.2,
                ..Sprite::new(Look::Fire, (size, size * 0.35), lifetime)
            },
        );
        if soot {
            let rng = self.rng();
            let (lifetime, size, spin) = (
                rng.range(2.5, 4.0),
                rng.range(1.0, 1.8),
                rng.range(0.0, TAU),
            );
            self.spawn_sprite(
                at + offset + Vec3::Y * 0.6,
                Sprite {
                    velocity: Vec3::Y * 1.4,
                    acceleration: Vec3::Y * 0.5,
                    drag: 0.6,
                    spin,
                    spin_speed: 0.3,
                    ..Sprite::new(Look::Soot, (size, size * 2.4), lifetime)
                },
            );
        }
    }

    /// A spark carried up out of a fire burning at `at`, swaying as it cools.
    pub fn ember(&mut self, at: Vec3) {
        let velocity = self.scatter(Vec3::Y, 0.35) * self.rng().range(0.5, 1.1);
        let lifetime = self.rng().range(0.7, 1.4);
        self.spawn_sprite(
            at,
            Sprite {
                velocity,
                acceleration: Vec3::Y * 0.4,
                drag: 0.5,
                ..Sprite::new(Look::Spark, (0.035, 0.015), lifetime)
            },
        );
    }

    /// A puff of spray thrown up where water falls, `across` meters either side of `at` along
    /// `side`: it rises, swells and fades.
    pub fn mist(&mut self, at: Vec3, side: Vec3, across: f32) {
        let rng = self.rng();
        let (offset, lifetime, size, spin) = (
            rng.range(-across, across),
            rng.range(1.6, 2.8),
            rng.range(2.0, 3.5),
            rng.range(0.0, TAU),
        );
        let velocity = self.scatter(Vec3::Y, 0.8) * self.rng().range(1.0, 2.6);
        self.spawn_sprite(
            at + side * offset,
            Sprite {
                velocity,
                acceleration: Vec3::Y * 0.4,
                drag: 0.9,
                spin,
                spin_speed: 0.3,
                ..Sprite::new(Look::Mist, (size, size * 2.2), lifetime)
            },
        );
    }

    /// The air a horn blows out of `at`, along `ahead` (a unit vector).
    pub fn breath(&mut self, at: Vec3, ahead: Vec3) {
        let velocity = self.scatter(ahead, 0.18) * self.rng().range(3.0, 5.0);
        let (lifetime, spin) = (self.rng().range(0.25, 0.45), self.rng().range(0.0, TAU));
        self.spawn_sprite(
            at,
            Sprite {
                velocity,
                drag: 4.0,
                spin,
                spin_speed: 1.0,
                ..Sprite::new(Look::Mist, (0.05, 0.4), lifetime)
            },
        );
    }

    /// A puff of steam from what boils.
    pub fn steam(&mut self, at: Vec3) {
        let rng = self.rng();
        let (lifetime, size, spin) = (
            rng.range(1.2, 2.0),
            rng.range(0.12, 0.2),
            rng.range(0.0, TAU),
        );
        let velocity = self.scatter(Vec3::Y, 0.3) * 0.45;
        self.spawn_sprite(
            at,
            Sprite {
                velocity,
                acceleration: Vec3::Y * 0.2,
                drag: 0.6,
                spin,
                spin_speed: 0.4,
                ..Sprite::new(Look::Mist, (size, size * 3.0), lifetime)
            },
        );
    }
}

/// Puffs of smoke trickle out of the muzzles of guns that just fired.
fn emit_barrel_smoke(
    time: Res<Time>,
    mut hands: Query<(Entity, &GlobalTransform, &mut BarrelSmoke)>,
    mut effects: Effects,
) {
    let dt = time.delta_secs();
    for (entity, hand, mut smoke) in &mut hands {
        smoke.left -= dt;
        smoke.until_next -= dt;
        if smoke.left <= 0.0 {
            effects.commands.entity(entity).remove::<BarrelSmoke>();
            continue;
        }
        if smoke.until_next > 0.0 {
            continue;
        }
        smoke.until_next += BARREL_SMOKE_INTERVAL;
        // Thinner as the barrel cools down.
        let strength = smoke.left / BARREL_SMOKE;
        let at = hand.transform_point(smoke.muzzle);
        let velocity = effects.scatter(Vec3::Y, 0.3) * 0.5;
        let lifetime = effects.rng().range(0.5, 0.9);
        let spin = effects.rng().range(0.0, TAU);
        effects.spawn_sprite(
            at,
            Sprite {
                velocity,
                acceleration: Vec3::Y * 0.4,
                drag: 1.0,
                spin,
                spin_speed: 1.5,
                ..Sprite::new(Look::GunSmoke, (0.03, 0.12 + 0.22 * strength), lifetime)
            },
        );
    }
}

/// Lights of a moment die down.
fn blink(
    time: Res<Time>,
    mut lights: Query<(Entity, &mut Blink, &mut Carries)>,
    mut commands: Commands,
) {
    for (entity, mut blink, mut lamps) in &mut lights {
        let left = (blink.glare.burns + blink.glare.dies - blink.age) / blink.glare.dies;
        if left <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        for lamp in &mut lamps.0 {
            lamp.brightness = blink.glare.brightness * left.min(1.0).powi(2);
        }
        // Seen for a frame at least, however slow.
        blink.age += time.delta_secs();
    }
}

/// Moves sprites and debris, and fades sprites away.
fn animate(
    time: Res<Time>,
    arena: Res<Arena>,
    assets: Res<EffectAssets>,
    mut sprites: Query<
        (
            Entity,
            &mut Sprite,
            &mut Transform,
            &mut MeshMaterial3d<RetroMaterial>,
        ),
        Without<Streak>,
    >,
    mut debris: Query<(Entity, &mut Debris, &mut Transform), Without<Sprite>>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    for (entity, mut sprite, mut transform, mut material) in &mut sprites {
        sprite.age += dt;
        if sprite.age >= sprite.lifetime {
            commands.entity(entity).despawn();
            continue;
        }
        let acceleration = sprite.acceleration;
        let drag = ops::exp(-sprite.drag * dt);
        sprite.velocity = (sprite.velocity + acceleration * dt) * drag;
        transform.translation += sprite.velocity * dt;
        sprite.spin += sprite.spin_speed * dt;
        let wanted = assets.material(sprite.look, sprite.step());
        if material.0 != wanted {
            material.0 = wanted;
        }
    }
    for (entity, mut piece, mut transform) in &mut debris {
        piece.age += dt;
        if piece.age > DEBRIS_LIFETIME {
            commands.entity(entity).despawn();
            continue;
        }
        let ground = arena.ground(transform.translation + Vec3::Y * 0.05);
        if transform.translation.y <= ground && piece.velocity.y <= 0.0 {
            transform.translation.y = ground;
            if piece.velocity.y > -BOUNCES_FROM {
                continue; // Landed: it lies there.
            }
            piece.velocity *= Vec3::new(0.5, -0.3, 0.5);
            piece.spin *= 0.6;
        }
        piece.velocity.y -= GRAVITY * dt;
        transform.translation += piece.velocity * dt;
        let spin = piece.spin * dt;
        transform.rotate(Quat::from_euler(EulerRot::XYZ, spin.x, spin.y, spin.z));
    }
}

/// Bullet trails race from the muzzle to what they hit, then vanish into it.
fn fly_streaks(
    time: Res<Time>,
    mut streaks: Query<(Entity, &mut Streak, &mut Transform, &mut Sprite)>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    for (entity, mut streak, mut transform, mut sprite) in &mut streaks {
        let length = streak.from.distance(streak.to);
        let head = streak.travelled.min(length);
        let tail = (streak.travelled - TRACER_LENGTH).clamp(0.0, length);
        streak.travelled += TRACER_SPEED * dt;
        if tail >= length {
            commands.entity(entity).despawn();
            continue;
        }
        let direction = (streak.to - streak.from) / length.max(f32::MIN_POSITIVE);
        transform.translation = streak.from + direction * (head + tail) / 2.0;
        sprite.stretch = (head - tail).max(TRACER_WIDTH) / TRACER_WIDTH;
    }
}

/// Turns sprites to the camera, after it has moved.
fn face_camera(
    camera: Single<&Transform, (With<Viewer>, Without<Sprite>)>,
    mut sprites: Query<(&Sprite, &mut Transform)>,
) {
    let eye = camera.translation;
    for (sprite, mut transform) in &mut sprites {
        let width = sprite.width();
        match sprite.facing {
            Facing::Camera => {
                transform.rotation = camera.rotation * Quat::from_rotation_z(sprite.spin);
                transform.scale = Vec3::new(width, width, 1.0);
            }
            Facing::Axis(axis) => {
                let to_camera = eye - transform.translation;
                let normal = (to_camera - axis * to_camera.dot(axis))
                    .normalize_or(axis.any_orthonormal_vector());
                let up = normal.cross(axis);
                transform.rotation = Quat::from_mat3(&Mat3::from_cols(axis, up, normal));
                transform.scale = Vec3::new(width * sprite.stretch, width, 1.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sprites_grow_and_fade_to_their_end() {
        let mut sprite = Sprite::new(Look::GunSmoke, (0.1, 0.5), 1.0);
        assert_eq!(sprite.step(), 0);
        assert!((sprite.width() - 0.1).abs() < 1e-6);
        sprite.age = 0.5;
        let middle = sprite.width();
        assert!(middle > 0.3 && middle < 0.5, "{middle}");
        sprite.age = 0.99;
        assert_eq!(sprite.step(), FADE_STEPS - 1);
        assert!((sprite.width() - 0.5).abs() < 1e-3);
    }
}
