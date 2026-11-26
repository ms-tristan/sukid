//! Pictures of the items, for the hotbar.
//!
//! They're renders of the items' [models](super::models): a new item gets its icon for free. All are
//! drawn side by side in one image, when the game starts, by a small studio that nothing else sees
//! (it has its own render layer). It's dismantled once the image is complete.

use super::models::{ModelStyle, Models};
use super::render::{EV100, SUN_ILLUMINANCE};
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{Exposure, Hdr, RenderTarget, ScalingMode};
use bevy::prelude::*;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::render_resource::{TextureFormat, TextureUsages};
use bevy::render::view::Tonemapping;
use core::f32::consts::{FRAC_PI_2, FRAC_PI_4};
use core::time::Duration;
use sukid_shared::items::ItemKind;
use sukid_shared::props::PropKind;

/// Width and height of an icon, in pixels: sharp on large screens, with a scaled interface.
const ICON_SIZE: u32 = 256;
/// How much of its icon an item fills.
const FILL: f32 = 0.84;
/// Icons are shown several times smaller than they're drawn, and so are their outlines.
const OUTLINE_WIDTH: f32 = 6.0;
/// The render layer of the studio.
const LAYER: usize = 1;
/// Lamps light every layer: the studio is out of reach of the city's.
const STUDIO: Vec3 = Vec3::new(0.0, -1_000.0, 0.0);
/// Outlines may be drawn a little after the items, as they're compiled separately.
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
        // As in the game: the materials are tuned for it.
        (Hdr, Tonemapping::TonyMcMapface, Exposure { ev100: EV100 }),
        AmbientLight {
            brightness: 1_500.0,
            ..default()
        },
        Transform::from_translation(STUDIO + Vec3::Z * 5.0),
        layers.clone(),
    ));
    commands.spawn((
        Name::new("Icon light"),
        StudioPart,
        DirectionalLight {
            illuminance: SUN_ILLUMINANCE,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_xyz(-0.5, 1.0, 1.2).looking_at(Vec3::ZERO, Vec3::Y),
        layers.clone(),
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
            outline_pixels: Some(OUTLINE_WIDTH),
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
        ItemKind::Blaster => Quat::from_rotation_x(0.35) * Quat::from_rotation_y(FRAC_PI_2 - 0.35),
    }
}

/// An item turned and scaled to fill its icon.
fn fitted(item: ItemKind) -> Transform {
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
