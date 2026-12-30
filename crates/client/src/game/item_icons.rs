//! Pictures of the items, for the hotbar.
//!
//! They're renders of the items' [models](super::models): a new item gets its icon for free. All are
//! drawn side by side in one image, when the game starts, by a small studio that nothing else sees
//! (it has its own render layer). It's dismantled once the image is complete.

use super::carried_lamps::Carries;
use super::models::{ModelStyle, Models};
use super::render::Lamp;
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{RenderTarget, ScalingMode};
use bevy::prelude::*;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::render_resource::{TextureFormat, TextureUsages};
use bevy::render::view::{DebandDither, Tonemapping};
use core::f32::consts::{FRAC_PI_2, FRAC_PI_4};
use core::time::Duration;
use sukid_shared::city::LampKind;
use sukid_shared::items::ItemKind;
use sukid_shared::props::PropKind;

/// Width and height of an icon, in pixels: small, like the textures of the era, and smoothed when
/// shown bigger.
const ICON_SIZE: u32 = 64;
/// How much of its icon an item fills.
const FILL: f32 = 0.84;
/// The render layer of the studio.
const LAYER: usize = 1;
/// The world's lamps light everything near them: the studio is out of their reach.
pub(super) const STUDIO: Vec3 = Vec3::new(0.0, -1_000.0, 0.0);
/// The studio's lamp, from the camera's left, over it: how bright and how far, for the light to be about
/// the same on every item.
const LAMP: (Vec3, f32, f32) = (Vec3::new(-9.0, 12.0, 7.0), 1_300_000.0, 60.0);
/// The materials of some parts may be drawn a little after the others, as their shaders are
/// compiled separately.
const SETTLING_TIME: Duration = Duration::from_secs(2);

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Startup, build_studio);
}

/// The image holding every icon.
#[derive(Resource)]
pub(super) struct ItemIcons(Handle<Image>);

impl ItemIcons {
    pub fn image(&self) -> Handle<Image> {
        self.0.clone()
    }

    /// Where the icon of an item is in the image.
    pub fn rect(item: ItemKind) -> Rect {
        let index = ItemKind::ALL
            .iter()
            .position(|candidate| *candidate == item)
            .unwrap_or_default();
        let size = ICON_SIZE as f32;
        Rect::from_corners(
            Vec2::new(index as f32 * size, 0.0),
            Vec2::new((index + 1) as f32 * size, size),
        )
    }
}

/// Everything in the studio.
#[derive(Component)]
struct StudioPart;

fn build_studio(models: Res<Models>, mut images: ResMut<Assets<Image>>, mut commands: Commands) {
    let count = ItemKind::ALL.len();
    let mut image = Image::new_target_texture(
        ICON_SIZE * count as u32,
        ICON_SIZE,
        TextureFormat::Rgba8UnormSrgb,
        None,
    );
    // To check that it's complete.
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let image = images.add(image);
    commands.insert_resource(ItemIcons(image.clone()));

    let layers = RenderLayers::layer(LAYER);
    commands.spawn((
        Name::new("Icon camera"),
        StudioPart,
        Camera3d::default(),
        Camera {
            clear_color: ClearColorConfig::Custom(Color::NONE),
            ..default()
        },
        RenderTarget::Image(image.clone().into()),
        Projection::Orthographic(OrthographicProjection {
            // Each icon shows one meter.
            scaling_mode: ScalingMode::Fixed {
                width: count as f32,
                height: 1.0,
            },
            ..OrthographicProjection::default_3d()
        }),
        // As in the game: the items are lit by the world's sun (see `render`).
        Tonemapping::None,
        DebandDither::Disabled,
        Msaa::Off,
        Transform::from_translation(STUDIO + Vec3::Z * 5.0),
        layers.clone(),
    ));
    let (at, intensity, range) = LAMP;
    commands.spawn((
        Name::new("Icon lamp"),
        StudioPart,
        Transform::from_translation(STUDIO),
        Carries(vec![Lamp {
            glow: None,
            aim: -at.normalize(),
            // Whatever the time of day.
            underground: true,
            ..Lamp::new(
                &Transform::from_translation(at),
                intensity,
                range,
                LampKind::Tube,
            )
        }]),
    ));
    for (index, item) in ItemKind::ALL.into_iter().enumerate() {
        let x = index as f32 - (count as f32 - 1.0) / 2.0;
        let model = commands
            .spawn((
                Name::new("Icon model"),
                StudioPart,
                fitted(item).with_translation(STUDIO + Vec3::X * x),
                Visibility::default(),
            ))
            .id();
        let style = ModelStyle {
            layers: layers.clone(),
        };
        models.attach(&mut commands, model, PropKind::Item(item), &style);
    }
    commands
        .spawn((StudioPart, Readback::texture(image)))
        .observe(dismantle_when_complete);
}

/// How an item is turned in its icon, to be recognized at a glance.
fn pose(item: ItemKind) -> Quat {
    match item {
        // Across the icon, the head up.
        ItemKind::Bat | ItemKind::Hammer => {
            Quat::from_rotation_z(-FRAC_PI_4) * Quat::from_rotation_y(0.5)
        }
        // From the side, pointing to the left, seen a little from above.
        ItemKind::Pistol
        | ItemKind::Rifle
        | ItemKind::Throat
        | ItemKind::Camera
        | ItemKind::Flashlight => {
            Quat::from_rotation_x(0.35) * Quat::from_rotation_y(FRAC_PI_2 - 0.35)
        }
        // Its wheels to the front, seen from over them.
        ItemKind::Part => Quat::from_rotation_x(0.45) * Quat::from_rotation_y(2.5),
        // Upright, its nozzle to the left, seen a little from above.
        ItemKind::Spray(_) => Quat::from_rotation_x(0.3) * Quat::from_rotation_y(-FRAC_PI_4),
    }
}

/// An item turned and scaled to fill its icon.
pub(super) fn fitted(item: ItemKind) -> Transform {
    let rotation = pose(item);
    let size = item.definition().prop.shape.size();
    // The size of the box around the turned item.
    let turned = Mat3::from_quat(rotation).abs() * size;
    Transform::from_rotation(rotation).with_scale(Vec3::splat(FILL / turned.x.max(turned.y)))
}

fn dismantle_when_complete(
    readback: On<ReadbackComplete>,
    parts: Query<Entity, With<StudioPart>>,
    time: Res<Time<Real>>,
    mut complete_since: Local<Option<Duration>>,
    mut commands: Commands,
) {
    if !is_complete(&readback.data) {
        return;
    }
    let since = *complete_since.get_or_insert(time.elapsed());
    if time.elapsed().saturating_sub(since) >= SETTLING_TIME {
        for part in &parts {
            // Several readbacks may complete before these despawns are applied.
            commands.entity(part).try_despawn();
        }
    }
}

/// Whether something is drawn in every icon of the image (4 bytes per pixel, the last one opacity).
fn is_complete(pixels: &[u8]) -> bool {
    let icon_row = ICON_SIZE as usize * 4;
    (0..ItemKind::ALL.len()).all(|index| {
        pixels
            .chunks_exact(icon_row)
            .skip(index)
            .step_by(ItemKind::ALL.len())
            .flat_map(|row| row.iter().skip(3).step_by(4))
            .any(|opacity| *opacity > 0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_item_has_its_own_icon() {
        let width = (ICON_SIZE as usize * ItemKind::ALL.len()) as f32;
        for (index, item) in ItemKind::ALL.into_iter().enumerate() {
            let rect = ItemIcons::rect(item);
            assert_eq!(rect.size(), Vec2::splat(ICON_SIZE as f32));
            assert!(rect.min.x >= 0.0 && rect.max.x <= width);
            for other in &ItemKind::ALL[..index] {
                assert!(rect.intersect(ItemIcons::rect(*other)).is_empty());
            }
        }
    }

    #[test]
    fn items_fill_their_icon_without_leaving_it() {
        for item in ItemKind::ALL {
            let transform = fitted(item);
            let half = item.definition().prop.shape.size() / 2.0;
            let mut reach = 0.0_f32;
            for corner in 0..8 {
                let sign = |bit: u32| if corner & bit == 0 { -1.0 } else { 1.0 };
                let corner = half * Vec3::new(sign(1), sign(2), sign(4));
                let shown = transform.transform_point(corner);
                reach = reach.max(shown.x.abs()).max(shown.y.abs());
            }
            assert!((reach - FILL / 2.0).abs() < 1e-3, "{item:?}: {reach}");
        }
    }

    #[test]
    fn the_image_is_complete_once_every_icon_is_drawn() {
        let icons = ItemKind::ALL.len();
        let row = ICON_SIZE as usize * 4 * icons;
        let mut pixels = vec![0; row * ICON_SIZE as usize];
        assert!(!is_complete(&pixels));
        for index in 0..icons {
            assert!(!is_complete(&pixels), "{index} icons");
            // A pixel in the middle of the icon.
            let x = ICON_SIZE as usize * index + ICON_SIZE as usize / 2;
            pixels[row * (ICON_SIZE as usize / 2) + x * 4 + 3] = 255;
        }
        assert!(is_complete(&pixels));
    }
}
