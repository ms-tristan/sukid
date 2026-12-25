//! The picture as a PS2 put it on a TV, menus included.
//!
//! The world and the interface are each drawn in a small image, 448 lines high like the console's
//! usual output (or as big as the window, in the settings). One pass (screen.wesl) then puts them
//! on the window, stretched smoothly:
//! - the world through the colour filter (the picture plus itself tinted, for a warm, washed-out
//!   haze), the interface over it, untouched by the filter, as consoles drew their HUD last;
//! - both, optionally, through the softness of a composite video signal;
//! - the world, in game, drained of its colors when the player dies, and flushed red when it's
//!   hurt (see [`ScreenEffects`]).
//!
//! Underground, the picture of the world is painted over first, by a pass of its own (brush.wesl,
//! see [`Easel`]): it works on the 448 lines, not on the window's pixels, which are many more.
//!
//! The interface is laid out on a canvas of [`INTERFACE_LINES`] logical pixels in height,
//! whatever the window's size: it's as big on screen as it was on a TV. As it isn't drawn in the
//! window, the mouse reaches it through a virtual pointer (see [`drive_interface_pointer`]).

use crate::game::atmosphere::{ATMOSPHERE, Atmosphere, Depth};
use crate::settings::{Resolution, ScreenFilter, Settings};
use bevy::camera::{ImageRenderTarget, NormalizedRenderTarget, RenderTarget};
use bevy::input::ButtonState;
use bevy::input::mouse::{MouseButtonInput, MouseWheel};
use bevy::input::touch::TouchPhase;
use bevy::picking::backend::prelude::PointerLocation;
use bevy::picking::input::PointerInputSettings;
use bevy::picking::pointer::{Location, PointerAction, PointerButton, PointerId, PointerInput};
use bevy::picking::{Pickable, PickingSystems};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, TextureFormat};
use bevy::render::view::Tonemapping;
use bevy::shader::ShaderRef;
use bevy::ui_render::prelude::{MaterialNode, UiMaterial, UiMaterialPlugin};
use bevy::window::PrimaryWindow;

/// The height of the picture at the authentic resolution, in lines.
const AUTHENTIC_LINES: u32 = 448;
/// The height of the interface's canvas, in logical pixels: sizes in the interface are counted in
/// lines of a PS2 picture.
pub(crate) const INTERFACE_LINES: f32 = 448.0;
/// The mouse, as seen by the interface. It is Bevy's own mouse pointer, driven by
/// [`drive_interface_pointer`] instead of Bevy's input, because Bevy only sets `Hovered` for it.
const INTERFACE_POINTER: PointerId = PointerId::Mouse;

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<ScreenEffects>();
    app.add_plugins((
        UiMaterialPlugin::<ScreenMaterial>::default(),
        UiMaterialPlugin::<BrushMaterial>::default(),
    ));
    app.add_systems(Startup, spawn_screen);
    app.add_systems(PostUpdate, (fit_pictures, grade_the_world).chain());
    app.add_systems(First, drive_interface_pointer.in_set(PickingSystems::Input));
    // Bevy would drive the mouse pointer from the window, where it sees nothing but the window
    // itself: each click would take the focus away from the field just clicked.
    app.insert_resource(PointerInputSettings {
        is_mouse_enabled: false,
        ..default()
    });
}

/// What happens to the picture of the world, each from 0 (nothing) to 1.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct ScreenEffects {
    /// The player is dead: the world loses its colors and darkens.
    pub death: f32,
    /// The player was just hurt: the world flushes red.
    pub hurt: f32,
    /// The player's eyes are shut, asleep: the world is black.
    pub dark: f32,
}

/// The images the world and the interface are drawn in. The game's camera draws in `world`.
#[derive(Resource, Debug)]
pub(crate) struct Pictures {
    pub world: Handle<Image>,
    /// The world's, painted over (see [`Easel`]).
    painted: Handle<Image>,
    interface: Handle<Image>,
    size: UVec2,
}

impl Pictures {
    /// How a camera draws in `image`, at `size` pixels: one logical pixel per line of a PS2
    /// picture.
    fn target(image: &Handle<Image>, size: UVec2) -> RenderTarget {
        RenderTarget::Image(ImageRenderTarget {
            handle: image.clone(),
            scale_factor: size.y as f32 / INTERFACE_LINES,
        })
    }

    /// The target of the camera drawing the world.
    pub fn world_target(&self) -> RenderTarget {
        Self::target(&self.world, self.size)
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct ScreenMaterial {
    /// The colour filter: color and strength (alpha).
    #[uniform(0)]
    colour_filter: LinearRgba,
    /// The size of the pictures, in pixels.
    #[uniform(0)]
    source_size: Vec2,
    /// Whether to imitate a composite video signal.
    #[uniform(0)]
    composite: u32,
    /// Whether the world is drawn (only in game).
    #[uniform(0)]
    show_world: u32,
    /// See [`ScreenEffects`].
    #[uniform(0)]
    death: f32,
    #[uniform(0)]
    hurt: f32,
    #[uniform(0)]
    dark: f32,
    /// How painted the world is, from 0 to 1.
    #[uniform(0)]
    painted: f32,
    #[texture(1)]
    #[sampler(2)]
    world: Handle<Image>,
    #[texture(3)]
    #[sampler(4)]
    interface: Handle<Image>,
}

impl ScreenMaterial {
    fn new(world: Handle<Image>, interface: Handle<Image>, size: UVec2) -> Self {
        Self {
            colour_filter: ATMOSPHERE.colour_filter,
            source_size: size.as_vec2(),
            composite: 0,
            show_world: 0,
            death: 0.0,
            hurt: 0.0,
            dark: 0.0,
            painted: 0.0,
            world,
            interface,
        }
    }
}

impl UiMaterial for ScreenMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/screen.wesl".into()
    }
}

/// Paints the picture of the world over (brush.wesl).
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct BrushMaterial {
    #[uniform(0)]
    source_size: Vec2,
    #[uniform(0)]
    strength: f32,
    #[texture(1)]
    #[sampler(2)]
    world: Handle<Image>,
}

impl UiMaterial for BrushMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/brush.wesl".into()
    }
}

/// The camera of the pass that paints the world over: it works only while the camera of the game
/// is underground, and costs nothing elsewhere.
#[derive(Component)]
struct Easel;

/// Draws the interface.
#[derive(Component)]
struct InterfaceCamera;

/// Shows the pictures in the window.
#[derive(Component)]
struct Screen;

/// The size of the pictures for a window of `window` pixels.
fn picture_size(window: UVec2, resolution: Resolution) -> UVec2 {
    let window = window.max(UVec2::ONE);
    match resolution {
        Resolution::Native => window,
        Resolution::Authentic if window.y <= AUTHENTIC_LINES => window,
        Resolution::Authentic => {
            // The window's shape, as a PS2 game in widescreen kept 448 lines.
            let width = (window.x as f32 * AUTHENTIC_LINES as f32 / window.y as f32).round();
            UVec2::new((width as u32).max(1), AUTHENTIC_LINES)
        }
    }
}

fn picture(size: UVec2) -> Image {
    Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None)
}

/// A camera that shows a full-screen pass, drawn after the cameras of a lower `order`.
fn picture_camera(order: isize) -> impl Bundle {
    (
        Camera2d,
        Camera {
            order,
            clear_color: ClearColorConfig::Custom(Color::BLACK),
            ..default()
        },
        Tonemapping::None,
        Msaa::Off,
    )
}

/// A node over all of what `camera` draws.
fn whole_picture(camera: Entity) -> impl Bundle {
    (
        UiTargetCamera(camera),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
        Pickable::IGNORE,
    )
}

fn spawn_easel(
    commands: &mut Commands,
    brushes: &mut Assets<BrushMaterial>,
    world: &Handle<Image>,
    painted: &Handle<Image>,
    size: UVec2,
) -> Entity {
    let (camera, target) = (picture_camera(1), Pictures::target(painted, size));
    let easel = commands.spawn((Name::new("Easel"), camera, target)).id();
    let brush = brushes.add(BrushMaterial {
        source_size: size.as_vec2(),
        strength: 0.0,
        world: world.clone(),
    });
    commands.spawn((MaterialNode(brush), whole_picture(easel)));
    easel
}

fn spawn_screen(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<ScreenMaterial>>,
    mut brushes: ResMut<Assets<BrushMaterial>>,
) {
    // Replaced by `fit_pictures` once the window's size is known.
    let size = UVec2::ONE;
    let pictures = Pictures {
        world: images.add(picture(size)),
        painted: images.add(picture(size)),
        interface: images.add(picture(size)),
        size,
    };
    commands.spawn((
        Name::new("Interface camera"),
        InterfaceCamera,
        Camera2d,
        Camera {
            // After the world.
            order: 1,
            clear_color: ClearColorConfig::Custom(Color::NONE),
            ..default()
        },
        Pictures::target(&pictures.interface, size),
        IsDefaultUiCamera,
        Tonemapping::None,
        Msaa::Off,
    ));
    let window_camera = commands
        .spawn((Name::new("Window camera"), picture_camera(2)))
        .id();
    commands.spawn((
        Name::new("Screen"),
        Screen,
        MaterialNode(materials.add(ScreenMaterial::new(
            pictures.world.clone(),
            pictures.interface.clone(),
            size,
        ))),
        whole_picture(window_camera),
    ));
    let (world, painted) = (&pictures.world, &pictures.painted);
    let easel = spawn_easel(&mut commands, &mut brushes, world, painted, size);
    commands.entity(easel).insert(Easel);
    commands.insert_resource(pictures);
}

/// Keeps the pictures at the right size, and the screen's settings up to date.
fn fit_pictures(
    settings: Res<Settings>,
    effects: Res<ScreenEffects>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut pictures: ResMut<Pictures>,
    mut interface_camera: Single<&mut RenderTarget, With<InterfaceCamera>>,
    mut easel: Single<&mut RenderTarget, (With<Easel>, Without<InterfaceCamera>)>,
    world_cameras: Query<&RenderTarget, (With<Camera3d>, Without<InterfaceCamera>, Without<Easel>)>,
    screen: Single<&MaterialNode<ScreenMaterial>, With<Screen>>,
    brush: Single<&MaterialNode<BrushMaterial>>,
    depth: Res<Depth>,
    mut materials: ResMut<Assets<ScreenMaterial>>,
    mut brushes: ResMut<Assets<BrushMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let video = &settings.video;
    let size = picture_size(window.physical_size(), video.resolution);
    if pictures.size != size {
        pictures.size = size;
        pictures.world = images.add(picture(size));
        // The brush always works on the console's lines, whatever the resolution: its strokes are
        // counted in them, and it reads some 70 pixels for each it paints.
        let lines = picture_size(window.physical_size(), Resolution::Authentic);
        pictures.painted = images.add(picture(lines));
        pictures.interface = images.add(picture(size));
        **easel = Pictures::target(&pictures.painted, lines);
        **interface_camera = Pictures::target(&pictures.interface, size);
        if let Some(mut brush) = brushes.get_mut(&brush.0) {
            brush.world = pictures.world.clone();
            brush.source_size = lines.as_vec2();
        }
    }
    let shown = if depth.0 > 0.0 {
        &pictures.painted
    } else {
        &pictures.world
    };
    let show_world = world_cameras
        .iter()
        .any(|target| target.as_image() == Some(&pictures.world));
    let composite = u32::from(video.screen_filter == ScreenFilter::Composite);
    let source_size = size.as_vec2();
    let changed = materials.get(&screen.0).is_some_and(|material| {
        material.world != *shown
            || material.interface != pictures.interface
            || material.source_size != source_size
            || material.composite != composite
            || material.show_world != u32::from(show_world)
            || material.death != effects.death
            || material.hurt != effects.hurt
            || material.dark != effects.dark
    });
    // Only touched when it changes: a modified material is sent to the GPU again.
    if changed && let Some(mut material) = materials.get_mut(&screen.0) {
        material.world = shown.clone();
        material.interface = pictures.interface.clone();
        material.source_size = source_size;
        material.composite = composite;
        material.show_world = u32::from(show_world);
        material.death = effects.death;
        material.hurt = effects.hurt;
        material.dark = effects.dark;
    }
}

/// Gives the picture of the world the colours of the air the camera is in, and paints it over as
/// much as it is underground.
fn grade_the_world(
    atmosphere: Res<Atmosphere>,
    depth: Res<Depth>,
    screens: Query<&MaterialNode<ScreenMaterial>>,
    brushes: Query<&MaterialNode<BrushMaterial>>,
    mut easels: Query<&mut Camera, With<Easel>>,
    mut materials: ResMut<Assets<ScreenMaterial>>,
    mut brush_materials: ResMut<Assets<BrushMaterial>>,
) {
    for mut easel in &mut easels {
        let works = depth.0 > 0.0;
        if easel.is_active != works {
            easel.is_active = works;
        }
    }
    for brush in &brushes {
        let changed = brush_materials
            .get(&brush.0)
            .is_some_and(|material| material.strength != depth.0);
        if changed && let Some(mut material) = brush_materials.get_mut(&brush.0) {
            material.strength = depth.0;
        }
    }
    let colour_filter = atmosphere.seen_from(*depth).colour_filter;
    for screen in &screens {
        let changed = materials.get(&screen.0).is_some_and(|material| {
            material.colour_filter != colour_filter || material.painted != depth.0
        });
        if changed && let Some(mut material) = materials.get_mut(&screen.0) {
            material.colour_filter = colour_filter;
            material.painted = depth.0;
        }
    }
}

/// The pictures of a tool without a window: a camera draws the world in `world`, and what a player
/// would have on screen is in `developed`.
#[derive(Resource, Debug)]
pub struct Film {
    pub world: Handle<Image>,
    pub developed: Handle<Image>,
}

/// Makes a [`Film`] of this size, in pixels, put through the screen pass at each frame.
#[derive(Clone, Copy, Debug)]
pub struct FilmPlugin(pub UVec2);

impl Plugin for FilmPlugin {
    fn build(&self, app: &mut App) {
        let size = self.0;
        app.add_plugins((
            UiMaterialPlugin::<ScreenMaterial>::default(),
            UiMaterialPlugin::<BrushMaterial>::default(),
        ));
        app.add_systems(PostUpdate, grade_the_world);
        app.add_systems(
            PreStartup,
            move |mut commands: Commands,
                  mut images: ResMut<Assets<Image>>,
                  mut materials: ResMut<Assets<ScreenMaterial>>,
                  mut brushes: ResMut<Assets<BrushMaterial>>| {
                let film = Film {
                    world: images.add(picture(size)),
                    developed: images.add(picture(size)),
                };
                // Not an `Easel`: its pass always works, and leaves the picture as it is above ground.
                let painted = images.add(picture(size));
                spawn_easel(&mut commands, &mut brushes, &film.world, &painted, size);
                let screen = materials.add(ScreenMaterial {
                    show_world: 1,
                    // As the settings have it at first.
                    composite: 1,
                    ..ScreenMaterial::new(painted, images.add(picture(UVec2::ONE)), size)
                });
                let target = Pictures::target(&film.developed, size);
                let camera = commands.spawn((picture_camera(2), target)).id();
                commands.spawn((MaterialNode(screen), whole_picture(camera)));
                commands.insert_resource(film);
            },
        );
    }
}

/// Moves the interface's pointer with the mouse, and presses its buttons: where the cursor is in
/// the window is where it is in the interface's picture, which covers the window.
fn drive_interface_pointer(
    window: Single<&Window, With<PrimaryWindow>>,
    pictures: Res<Pictures>,
    pointer: Query<&PointerLocation>,
    mut buttons: MessageReader<MouseButtonInput>,
    mut wheel: MessageReader<MouseWheel>,
    mut inputs: MessageWriter<PointerInput>,
) {
    let target = NormalizedRenderTarget::Image(ImageRenderTarget {
        handle: pictures.interface.clone(),
        scale_factor: pictures.size.y as f32 / INTERFACE_LINES,
    });
    let last = pointer
        .iter()
        .find_map(|location| location.location.as_ref())
        .filter(|location| location.target == target)
        .map(|location| location.position);
    let position = window.physical_cursor_position().map(|cursor| {
        cursor * pictures.size.as_vec2() / window.physical_size().max(UVec2::ONE).as_vec2()
    });
    let location = |position: Vec2| Location {
        target: target.clone(),
        position,
    };
    if let Some(position) = position
        && last != Some(position)
    {
        inputs.write(PointerInput::new(
            INTERFACE_POINTER,
            location(position),
            PointerAction::Move {
                delta: position - last.unwrap_or(position),
            },
        ));
    }
    let Some(position) = position.or(last) else {
        buttons.clear();
        wheel.clear();
        return;
    };
    for input in buttons.read() {
        let button = match input.button {
            MouseButton::Left => PointerButton::Primary,
            MouseButton::Right => PointerButton::Secondary,
            MouseButton::Middle => PointerButton::Middle,
            _ => continue,
        };
        let action = match input.state {
            ButtonState::Pressed => PointerAction::Press(button),
            ButtonState::Released => PointerAction::Release(button),
        };
        inputs.write(PointerInput::new(
            INTERFACE_POINTER,
            location(position),
            action,
        ));
    }
    for scroll in wheel.read() {
        inputs.write(PointerInput::new(
            INTERFACE_POINTER,
            location(position),
            PointerAction::Scroll {
                unit: scroll.unit,
                x: scroll.x,
                y: scroll.y,
                phase: TouchPhase::Moved,
            },
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_authentic_picture_has_448_lines_and_the_window_s_shape() {
        let size = picture_size(UVec2::new(2560, 1600), Resolution::Authentic);
        assert_eq!(size, UVec2::new(717, 448));
        let size = picture_size(UVec2::new(1920, 1080), Resolution::Authentic);
        assert_eq!(size, UVec2::new(796, 448));
    }

    #[test]
    fn small_windows_and_native_resolution_keep_their_pixels() {
        let small = UVec2::new(640, 400);
        assert_eq!(picture_size(small, Resolution::Authentic), small);
        let big = UVec2::new(2560, 1600);
        assert_eq!(picture_size(big, Resolution::Native), big);
        // As when the window is minimized.
        assert_eq!(picture_size(UVec2::ZERO, Resolution::Authentic), UVec2::ONE);
    }

    #[test]
    fn the_interface_canvas_is_always_448_lines_high() {
        for (window, resolution) in [
            (UVec2::new(2560, 1600), Resolution::Authentic),
            (UVec2::new(2560, 1600), Resolution::Native),
            (UVec2::new(640, 400), Resolution::Authentic),
        ] {
            let size = picture_size(window, resolution);
            let RenderTarget::Image(target) = Pictures::target(&Handle::default(), size) else {
                panic!("the interface is drawn in an image");
            };
            let logical_height = size.y as f32 / target.scale_factor;
            assert!((logical_height - INTERFACE_LINES).abs() < 1e-3);
        }
    }

    #[test]
    fn settings_apply_while_running() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<Assets<ScreenMaterial>>()
            .init_resource::<Assets<BrushMaterial>>()
            .init_resource::<Settings>()
            .init_resource::<ScreenEffects>()
            .init_resource::<Atmosphere>()
            .init_resource::<Depth>()
            .init_resource::<bevy::picking::pointer::PointerMap>()
            .add_systems(Startup, spawn_screen)
            .add_systems(Update, (fit_pictures, grade_the_world).chain());
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        let window = Window::default().physical_size();
        let mut state_with = |resolution: Resolution, filter: ScreenFilter| {
            let mut settings = app.world_mut().resource_mut::<Settings>();
            settings.video.resolution = resolution;
            settings.video.screen_filter = filter;
            app.update();
            let world = app.world_mut();
            let pictures = world.resource::<Pictures>();
            let (world_picture, size) = (pictures.world.clone(), pictures.size);
            let image = world
                .resource::<Assets<Image>>()
                .get(&world_picture)
                .unwrap();
            assert_eq!(image.size(), size);
            let material = world
                .query::<&MaterialNode<ScreenMaterial>>()
                .single(world)
                .unwrap();
            let material = world
                .resource::<Assets<ScreenMaterial>>()
                .get(&material.0)
                .unwrap();
            assert_eq!(material.world, world_picture);
            assert_eq!(material.source_size, size.as_vec2());
            // The brush keeps to the console's lines.
            let painted = world.resource::<Pictures>().painted.clone();
            let painted = world.resource::<Assets<Image>>().get(&painted).unwrap();
            let lines = picture_size(window, Resolution::Authentic);
            assert_eq!(painted.size(), lines);
            let brushes = world.resource::<Assets<BrushMaterial>>();
            assert!(
                brushes
                    .iter()
                    .all(|(_, brush)| brush.source_size == lines.as_vec2())
            );
            (size, material.composite)
        };
        let authentic = picture_size(window, Resolution::Authentic);
        assert_eq!(
            state_with(Resolution::Authentic, ScreenFilter::Composite),
            (authentic, 1)
        );
        assert_eq!(
            state_with(Resolution::Native, ScreenFilter::Off),
            (window, 0)
        );
        assert_eq!(
            state_with(Resolution::Authentic, ScreenFilter::Off),
            (authentic, 0)
        );

        // Underground, the painted picture is shown, and only there is it painted.
        for (depth, underground) in [(1.0, true), (0.0, false)] {
            app.insert_resource(Depth(depth));
            app.update();
            let world = app.world_mut();
            let pictures = world.resource::<Pictures>();
            let shown = if underground {
                pictures.painted.clone()
            } else {
                pictures.world.clone()
            };
            let materials = world.resource::<Assets<ScreenMaterial>>();
            assert!(materials.iter().all(|(_, screen)| screen.world == shown));
            let mut easel = world.query_filtered::<&Camera, With<Easel>>();
            assert_eq!(easel.single(world).unwrap().is_active, underground);
        }
    }
}
