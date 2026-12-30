//! Light coronas: the glow sprites of the era, around lamps and the sun. Each is a quad turned to
//! the camera, added to the picture (like light), out of the haze. Walls in front of a lamp hide
//! its corona: it's depth tested, a little in front of the lamp.

use super::PresentationSystems;
use super::atmosphere::{Atmosphere, lamp_color};
use super::camera::Viewer;
use super::gate::GateLight;
use super::hall::HallLight;
use super::render::{Lamp, LampPower, Lighting, RetroMaterial, RetroWorld, flicker};
use super::textures::{Texture, TextureLibrary};
use crate::AppState;
use bevy::prelude::*;
use bevy::transform::TransformSystems;
use sukid_shared::city::LampKind;
use sukid_shared::gate::Circuit;
use sukid_shared::hall::needs_power;

/// How far the sun's corona is: inside the sky dome, beyond the farthest scenery.
const SUN_DISTANCE: f32 = 2000.0;
/// Coronas are drawn this far towards the camera from their light, so that the lamp's own glass
/// doesn't hide them.
const LIFT: f32 = 0.45;

#[derive(Component, Clone, Copy, Debug)]
#[require(Transform, Visibility)]
pub(super) struct Corona {
    kind: CoronaKind,
    /// Its width at the light, in meters.
    size: f32,
}

#[derive(Clone, Copy, Debug)]
enum CoronaKind {
    Lamp {
        position: Vec3,
        kind: LampKind,
        /// A tunnel's: lit day and night.
        underground: bool,
        /// A great hall's which waits for its power (see [`super::hall`]).
        in_a_hall: bool,
        /// The city's, which may lose power: a train's cars have their own.
        powered: bool,
        /// A failing lamp's: it comes and goes with its light (see [`flicker`]).
        flicker: Option<u32>,
        /// Fed by a fuse, this far (see [`super::gate`]).
        circuit: Option<(Circuit, f32)>,
        is_out: bool,
    },
    Sun,
}

impl Corona {
    /// The glow of `lamp` where it shines, as big as it is bright. Light that comes from nothing to
    /// be seen (the day, through a hole) has none.
    pub fn lamp(lamp: &Lamp) -> Option<Self> {
        Some(Self {
            kind: CoronaKind::Lamp {
                position: lamp.glow?,
                kind: lamp.kind,
                underground: lamp.underground,
                in_a_hall: lamp.in_a_hall && needs_power(lamp.kind),
                powered: !lamp.carried,
                flicker: lamp.flicker_seed(),
                circuit: lamp.circuit,
                is_out: false,
            },
            // The air glows by itself around it (see retro.wesl): this is only its glint.
            size: 0.4 * lamp.brightness.sqrt().clamp(0.5, 1.5),
        })
    }

    /// Moves a lamp's glow with its lamp, which something carries (a train's car), or puts it out.
    pub fn follow(&mut self, lamp: Option<Vec3>) {
        if let CoronaKind::Lamp {
            position, is_out, ..
        } = &mut self.kind
        {
            *is_out = lamp.is_none();
            *position = lamp.unwrap_or(*position);
        }
    }

    fn sun() -> Self {
        Self {
            kind: CoronaKind::Sun,
            size: 300.0,
        }
    }
}

/// The quad and the materials coronas share.
#[derive(Resource)]
struct CoronaAssets {
    quad: Handle<Mesh>,
    /// One per kind of lamp, in the order of [`LampKind::ALL`].
    lamps: Vec<Handle<RetroMaterial>>,
    sun: Handle<RetroMaterial>,
}

impl FromWorld for CoronaAssets {
    fn from_world(world: &mut World) -> Self {
        let glow = world.resource::<TextureLibrary>().get(Texture::Glow);
        let quad = world
            .resource_mut::<Assets<Mesh>>()
            .add(Rectangle::new(1.0, 1.0));
        let material = |color: Color| {
            world
                .resource::<RetroWorld>()
                .material(color, Lighting::Glow)
                .with_texture(Some(glow.clone()))
                .with_alpha_mode(AlphaMode::Add)
        };
        let lamps: Vec<RetroMaterial> = LampKind::ALL
            .iter()
            .map(|&kind| material((lamp_color(kind) * 0.8).into()))
            .collect();
        let sun = material(Color::srgb(1.0, 0.86, 0.62));
        let mut materials = world.resource_mut::<Assets<RetroMaterial>>();
        Self {
            quad,
            lamps: lamps.into_iter().map(|lamp| materials.add(lamp)).collect(),
            sun: materials.add(sun),
        }
    }
}

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<CoronaAssets>();
    app.add_observer(draw_corona);
    app.add_systems(OnEnter(AppState::InGame), spawn_sun);
    app.add_systems(Update, tint_the_sun.run_if(resource_changed::<Atmosphere>));
    app.add_systems(
        PostUpdate,
        face_camera
            .after(PresentationSystems::Camera)
            .before(TransformSystems::Propagate),
    );
}

fn spawn_sun(mut commands: Commands) {
    commands.spawn((
        Name::new("Sun"),
        DespawnOnExit(AppState::InGame),
        Corona::sun(),
    ));
}

/// The sun's corona takes the color of the light of the sky: warm by day, pale and blue for the
/// moon, which lights the night from the same place.
fn tint_the_sun(
    atmosphere: Res<Atmosphere>,
    assets: Res<CoronaAssets>,
    mut materials: ResMut<Assets<RetroMaterial>>,
) {
    let light = Vec3::new(
        atmosphere.sun.red,
        atmosphere.sun.green,
        atmosphere.sun.blue,
    );
    let tint = (light / light.max_element().max(1e-3)).lerp(Vec3::ONE, 0.35);
    if let Some(mut material) = materials.get_mut(&assets.sun) {
        material.tint = LinearRgba::rgb(tint.x, tint.y, tint.z);
    }
}

fn draw_corona(
    add: On<Add<Corona>>,
    coronas: Query<&Corona>,
    assets: Res<CoronaAssets>,
    mut commands: Commands,
) {
    let Ok(corona) = coronas.get(add.entity) else {
        return;
    };
    let material = match corona.kind {
        CoronaKind::Lamp { kind, .. } => assets.lamps[kind as usize].clone(),
        CoronaKind::Sun => assets.sun.clone(),
    };
    commands
        .entity(add.entity)
        .insert((Mesh3d(assets.quad.clone()), MeshMaterial3d(material)));
}

fn face_camera(
    camera: Option<Single<&Transform, (With<Viewer>, Without<Corona>)>>,
    atmosphere: Res<Atmosphere>,
    time: Res<Time>,
    (power, hall, gate): (Res<LampPower>, Res<HallLight>, Res<GateLight>),
    mut coronas: Query<(&Corona, &mut Transform, &mut Visibility)>,
) {
    let Some(camera) = camera else {
        return;
    };
    let eye = camera.translation;
    for (corona, mut transform, mut visibility) in &mut coronas {
        let (position, scale) = match corona.kind {
            CoronaKind::Lamp { is_out: true, .. } => (Vec3::ZERO, 0.0),
            CoronaKind::Lamp {
                position,
                underground,
                in_a_hall,
                powered,
                flicker: seed,
                circuit,
                ..
            } => {
                let distance = position.distance(eye);
                let lifted = position + (eye - position).normalize_or_zero() * LIFT;
                let lit = if underground {
                    1.0
                } else if in_a_hall {
                    hall.at(position)
                } else {
                    (atmosphere.lamp_gain() - 0.2).clamp(0.0, 1.0)
                };
                let lit = if powered { lit * power.0 } else { lit };
                let lit = lit * circuit.map_or(1.0, |(of, away)| gate.at(of, away));
                // With the shaders' clock, as their light flickers.
                let lit = lit * seed.map_or(1.0, |seed| flicker(seed, time.elapsed_secs_wrapped()));
                (
                    lifted,
                    corona.size * lamp_scale(distance, atmosphere.fog_end) * lit,
                )
            }
            // Hidden behind a ceiling of clouds.
            CoronaKind::Sun => (
                eye + atmosphere.sun_direction() * SUN_DISTANCE,
                corona.size * (1.0 - atmosphere.cloud_cover),
            ),
        };
        // Lamps by day and in the haze have no corona: hidden, they cost nothing to draw.
        if scale <= 0.0 {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        visibility.set_if_neq(Visibility::Inherited);
        transform.set_if_neq(
            Transform::from_translation(position)
                .with_rotation(camera.rotation)
                .with_scale(Vec3::splat(scale)),
        );
    }
}

/// How much bigger than its size a lamp's corona is drawn at `distance`: it grows with the distance
/// (so it stays visible on screen), fades out close by (where it would blind) and in the haze.
fn lamp_scale(distance: f32, fog_end: f32) -> f32 {
    let near = (distance / 3.0).clamp(0.0, 1.0);
    let far = 1.0 - ((distance - fog_end * 0.4) / (fog_end * 0.4)).clamp(0.0, 1.0);
    (1.0 + distance / 30.0) * near * far
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::atmosphere::ATMOSPHERE;

    #[test]
    fn lamp_coronas_fade_close_by_and_far_away() {
        let fog_end = ATMOSPHERE.fog_end;
        assert_eq!(lamp_scale(0.0, fog_end), 0.0);
        assert!(lamp_scale(10.0, fog_end) > 1.0);
        assert!(lamp_scale(60.0, fog_end) > lamp_scale(10.0, fog_end));
        assert_eq!(lamp_scale(fog_end, fog_end), 0.0);
        // In the rain's short view, they vanish sooner.
        assert_eq!(lamp_scale(150.0, 150.0), 0.0);
    }
}
