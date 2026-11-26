//! Light coronas: the glow sprites of the era, around lamps and the sun. Each is a quad turned to
//! the camera, added to the picture (like light), out of the haze. Walls in front of a lamp hide
//! its corona: it's depth tested, a little in front of the lamp.

use super::PresentationSystems;
use super::atmosphere::ATMOSPHERE;
use super::camera::OrbitCamera;
use super::render::{Lighting, RetroMaterial, RetroWorld};
use super::textures::{Texture, TextureLibrary};
use crate::AppState;
use bevy::prelude::*;
use bevy::transform::TransformSystems;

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
    Lamp { position: Vec3 },
    Sun,
}

impl Corona {
    /// The glow of a lamp at `position`, `brightness` times as bright as a street lamp.
    pub fn lamp(position: Vec3, brightness: f32) -> Self {
        Self {
            kind: CoronaKind::Lamp { position },
            size: 1.4 * brightness.sqrt().clamp(0.5, 2.0),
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
    lamp: Handle<RetroMaterial>,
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
        let (lamp, sun) = (
            material((ATMOSPHERE.lamp * 0.8).into()),
            material(Color::srgb(1.0, 0.86, 0.62)),
        );
        let mut materials = world.resource_mut::<Assets<RetroMaterial>>();
        Self {
            quad,
            lamp: materials.add(lamp),
            sun: materials.add(sun),
        }
    }
}

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<CoronaAssets>();
    app.add_observer(draw_corona);
    app.add_systems(OnEnter(AppState::InGame), spawn_sun);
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
        CoronaKind::Lamp { .. } => assets.lamp.clone(),
        CoronaKind::Sun => assets.sun.clone(),
    };
    commands
        .entity(add.entity)
        .insert((Mesh3d(assets.quad.clone()), MeshMaterial3d(material)));
}

fn face_camera(
    camera: Single<&Transform, (With<OrbitCamera>, Without<Corona>)>,
    mut coronas: Query<(&Corona, &mut Transform)>,
) {
    let eye = camera.translation;
    for (corona, mut transform) in &mut coronas {
        let (position, scale) = match corona.kind {
            CoronaKind::Lamp { position } => {
                let distance = position.distance(eye);
                let lifted = position + (eye - position).normalize_or_zero() * LIFT;
                (lifted, corona.size * lamp_scale(distance))
            }
            CoronaKind::Sun => (eye + ATMOSPHERE.sun_direction() * SUN_DISTANCE, corona.size),
        };
        *transform = Transform::from_translation(position)
            .with_rotation(camera.rotation)
            .with_scale(Vec3::splat(scale));
    }
}

/// How much bigger than its size a lamp's corona is drawn at `distance`: it grows with the distance
/// (so it stays visible on screen), fades out close by (where it would blind) and in the haze.
fn lamp_scale(distance: f32) -> f32 {
    let near = (distance / 3.0).clamp(0.0, 1.0);
    let far =
        1.0 - ((distance - ATMOSPHERE.fog_end * 0.4) / (ATMOSPHERE.fog_end * 0.4)).clamp(0.0, 1.0);
    (1.0 + distance / 30.0) * near * far
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lamp_coronas_fade_close_by_and_far_away() {
        assert_eq!(lamp_scale(0.0), 0.0);
        assert!(lamp_scale(10.0) > 1.0);
        assert!(lamp_scale(60.0) > lamp_scale(10.0));
        assert_eq!(lamp_scale(ATMOSPHERE.fog_end), 0.0);
    }
}
