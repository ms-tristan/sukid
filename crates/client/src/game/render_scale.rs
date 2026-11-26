//! Renders the world with fewer pixels than the window, following the settings.
//!
//! On a high-resolution screen, most of the rendering time goes into filling pixels. Below 100%, the
//! world is drawn in a smaller image, which is stretched behind the interface: the HUD and the menus
//! keep the resolution of the window. At 100%, the world is drawn directly in the window.

use super::camera::OrbitCamera;
use crate::AppState;
use crate::settings::Settings;
use bevy::camera::{ImageRenderTarget, RenderTarget};
use bevy::picking::Pickable;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::window::{PrimaryWindow, WindowRef};

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        apply_render_scale.run_if(in_state(AppState::InGame)),
    );
}

/// Marks what shows the world when it isn't drawn directly in the window.
#[derive(Component)]
struct ScaledView;

/// Shows the image the world is drawn in.
#[derive(Component)]
struct ScaledImage;

fn apply_render_scale(
    settings: Res<Settings>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<&mut RenderTarget, With<OrbitCamera>>,
    views: Query<Entity, With<ScaledView>>,
    shown: Option<Single<&mut ImageNode, With<ScaledImage>>>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
) {
    let mut target = camera.into_inner();
    let scale = settings.video.render_scale;
    let Some(size) = scaled_size(window.physical_size(), scale) else {
        if target.as_image().is_some() {
            *target = RenderTarget::Window(WindowRef::Primary);
            for view in &views {
                commands.entity(view).despawn();
            }
        }
        return;
    };
    let current = target.as_image().and_then(|image| images.get(image));
    if current.is_some_and(|image| image.size() == size) {
        return;
    }
    let image = images.add(Image::new_target_texture(
        size.x,
        size.y,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    *target = RenderTarget::Image(ImageRenderTarget {
        handle: image.clone(),
        // Sizes in logical pixels, like the width of outlines, stay the same on screen.
        scale_factor: window.scale_factor() * scale,
    });
    match shown {
        Some(shown) => shown.into_inner().image = image,
        None => spawn_view(&mut commands, image),
    }
}

/// How many pixels the world is drawn with, if it's fewer than the window has.
fn scaled_size(window: UVec2, scale: f32) -> Option<UVec2> {
    let size = (window.as_vec2() * scale)
        .round()
        .as_uvec2()
        .max(UVec2::ONE);
    (size.x < window.x || size.y < window.y).then_some(size)
}

fn spawn_view(commands: &mut Commands, image: Handle<Image>) {
    commands.spawn((
        Name::new("Interface camera"),
        DespawnOnExit(AppState::InGame),
        ScaledView,
        Camera2d,
        Camera {
            // After the world, which the interface covers.
            order: 1,
            ..default()
        },
        IsDefaultUiCamera,
        // There is nothing to smooth: the interface is already.
        Msaa::Off,
    ));
    commands.spawn((
        Name::new("World"),
        DespawnOnExit(AppState::InGame),
        ScaledView,
        ScaledImage,
        ImageNode::new(image),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
        // Behind the whole interface.
        GlobalZIndex(i32::MIN),
        Pickable::IGNORE,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_world_is_drawn_with_fewer_pixels_below_full_scale() {
        let window = UVec2::new(2560, 1600);
        assert_eq!(scaled_size(window, 1.0), None);
        assert_eq!(scaled_size(window, 0.75), Some(UVec2::new(1920, 1200)));
        assert_eq!(scaled_size(window, 0.5), Some(UVec2::new(1280, 800)));
    }

    #[test]
    fn tiny_windows_still_have_pixels() {
        assert_eq!(scaled_size(UVec2::ONE, 0.5), None);
        assert_eq!(scaled_size(UVec2::new(2, 1), 0.5), Some(UVec2::ONE));
        // As when the window is minimized.
        assert_eq!(scaled_size(UVec2::ZERO, 0.5), None);
    }

    #[test]
    fn the_scale_can_change_while_playing() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<Settings>()
            .add_systems(Update, apply_render_scale);
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        let camera = app
            .world_mut()
            .spawn((OrbitCamera::default(), RenderTarget::default()))
            .id();
        let window = Window::default().physical_size();
        // The size the world is drawn with, and how many entities show it.
        let mut state_at = |scale: f32| {
            let mut settings = app.world_mut().resource_mut::<Settings>();
            settings.video.render_scale = scale;
            app.update();
            app.update();
            let world = app.world_mut();
            let views = world.query::<&ScaledView>().iter(world).count();
            let target = world.get::<RenderTarget>(camera).unwrap();
            let size = target.as_image().map(|image| {
                let image = world.resource::<Assets<Image>>().get(image).unwrap();
                image.size()
            });
            (size, views)
        };
        assert_eq!(state_at(1.0), (None, 0));
        assert_eq!(state_at(0.75), (scaled_size(window, 0.75), 2));
        assert_eq!(state_at(0.5), (scaled_size(window, 0.5), 2));
        assert_eq!(state_at(1.0), (None, 0));
        assert_eq!(state_at(0.5), (scaled_size(window, 0.5), 2));
    }
}
