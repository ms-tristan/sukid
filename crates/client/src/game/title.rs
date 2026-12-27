//! What is behind the main menu: a car of the players' train, nobody aboard, running for ever round a ring
//! of the game's own tunnels, two lamps swaying from its ceiling, the far one failing. Zombies climb onto it
//! now and then, and beat on its side windows until they fall off.
//!
//! The ring is a map, loaded as a server's is: everything draws it as it draws the game. No server runs and
//! nothing is sent. The track never ends, so the scene has no start to come back to.
//!
//! It is there while the menu waits. Once a server's map takes its place, only its last picture stays, until
//! the game starts, or the scene again if the connection fails (see [`keep`]).

use super::atmosphere::Depth;
use super::beam::Beam;
use super::camera::Viewer;
use super::carried_lamps::Carries;
use super::city::CityBuilt;
use super::models::{self, Finish, Look, ModelStyle, Part, PartShape};
use super::print::{Zone, press};
use super::render::Lamp;
use crate::AppState;
use crate::audio::TITLE_AMBIENCE;
use crate::connection::ConnectionStatus;
use crate::screen::Pictures;
use crate::settings::{AudioSettings, Settings};
use crate::ui::{self, palette};
use bevy::audio::Volume;
use bevy::camera::RenderTarget;
use bevy::math::ops;
use bevy::prelude::*;
use bevy::render::view::{DebandDither, NoIndirectDrawing, Tonemapping};
use core::f32::consts::{PI, TAU};
use sukid_shared::arena::Arena;
use sukid_shared::battery::Supply;
use sukid_shared::city::tunnel::{ModuleKind, Portal};
use sukid_shared::city::{Element, LampKind, Module};
use sukid_shared::map::{LoadMap, Map};
use sukid_shared::npc::{Activity, Npc, NpcKind};
use sukid_shared::protocol::{Heading, Position};
use sukid_shared::train::rail::{self, RailPlace, Track};
use sukid_shared::train::{Car, CarDoors};
use sukid_shared::uses::SwitchedOff;

/// How fast the car runs, in meters per second: a lap takes a minute and a half.
const SPEED: f32 = 5.0;
/// Where the lamps hang, in the car's frame: between the round ones of its ceiling, which are out;
/// how bright they are; and the power left to each, the far one's failing (see `carried_lamps`).
const HOOKS: [(Vec3, f32, f32); 2] = [
    (Vec3::new(0.7, 3.3, 0.0), 3_000.0, 1.0),
    (Vec3::new(4.8, 3.3, 0.0), 2_000.0, 0.2),
];
/// How far under its hook the light of a lamp comes from, in meters.
const BULB: f32 = 0.4;
/// Where zombies hang on outside, in the car's frame, at the side windows the camera sees, and how long
/// after the menu opened the first comes.
const HOLDS: [(Vec3, f32); 3] = [
    (Vec3::new(3.9, 1.1, 1.92), 5.0),
    (Vec3::new(4.3, 1.1, -1.92), 9.0),
    (Vec3::new(4.8, 1.1, 1.92), 14.0),
];
/// How often one climbs there and how long it holds on, in seconds; how far down it comes from and falls to,
/// out of sight, in meters.
const RETURNS: f32 = 38.0;
const HOLDS_ON: f32 = 13.0;
const OUT_OF_SIGHT: f32 = 2.2;
/// The lamps of the ways out, on the tunnel's wall, just higher than the windows let see: where one is as the car
/// passes it, in the car's frame, when it passes the first, and how often. The first finds the car empty, the next a
/// zombie at every hold, the third nobody left; and so on, as they come back.
const EXIT: Vec3 = Vec3::new(0.0, 3.7, 3.3);
const PASSES: f32 = 4.5;
const PASSES_AGAIN: f32 = RETURNS / 3.0;
/// Their light: cold against the car's lamps, and far stronger, it is what the scene is lit by.
const DAYLIGHT: Vec3 = Vec3::new(0.2, 0.27, 0.29);
/// How much slower zombies beat here than in game: each blow has the time to ring.
pub(super) const SLOWER: f32 = 2.2;
/// How long the ambience takes to rise, in seconds.
const RISES: f32 = 5.0;
/// How long a picture of the scene stays, in seconds, just under a thirtieth: it costs nearly what the game's do, and
/// is slow enough for half of them. The interface over it is drawn at every frame.
const PICTURE: f32 = 0.032;
/// How long the scene takes to come out of the ink once it is all there, in seconds.
const FADE: f32 = 2.0;

/// The ring, half running tunnel, half drowned: two straights, and eight bends of 45°.
fn ring() -> Map {
    use ModuleKind::{GentleLeft, GentleLeftWorn, StraightLong, StraightWorn};
    let kinds = [StraightLong]
        .into_iter()
        .chain([GentleLeft; 4])
        .chain([StraightWorn; 2])
        .chain([GentleLeftWorn; 4]);
    let mut map = Map::empty(Vec2::splat(200.0));
    let mut end = Portal {
        at: Vec3::ZERO,
        yaw: 0.0,
    };
    for kind in kinds {
        let module = Module::joined_to(kind, end);
        end = module.portals()[1];
        map.elements.push(Element::Module(module));
    }
    map
}

/// The scene, while it runs: its track, where the middle of the car is on it, since when, and since its last picture.
#[derive(Resource)]
pub(super) struct Title {
    track: Track,
    middle: RailPlace,
    seconds: f32,
    undrawn: f32,
}

/// What the scene spawned.
#[derive(Component)]
struct TitlePart;

/// A lamp hanging in the car, from there, and how far ahead of the others it swings, in seconds.
#[derive(Component)]
struct Hanging {
    hook: Vec3,
    ahead: f32,
}

/// A zombie that beats on the car's windows, from its place among [`HOLDS`].
#[derive(Component)]
struct Clinging(usize);

/// The ink over the scene until it is all there.
#[derive(Component)]
struct Cover;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (run, uncover, rise).run_if(resource_exists::<Title>),
    );
    app.add_systems(Last, keep);
    app.add_systems(OnEnter(AppState::InGame), clear);
}

/// The scene is there while the menu waits, however it was opened, and gone once a server's map is: not a
/// matter of states, as that comes while the menu is still open, and a connection may then fail.
fn keep(
    state: Res<State<AppState>>,
    status: Res<ConnectionStatus>,
    title: Option<Res<Title>>,
    mut commands: Commands,
) {
    let joining = matches!(
        *status,
        ConnectionStatus::Connecting | ConnectionStatus::Connected
    );
    let wanted = *state == AppState::Menu && !joining;
    if wanted && title.is_none() {
        commands.queue(start);
    } else if !wanted && title.is_some() {
        commands.queue(stop);
    }
}

fn clear(parts: Query<Entity, With<TitlePart>>, mut commands: Commands) {
    for part in &parts {
        commands.entity(part).despawn();
    }
}

fn start(world: &mut World) {
    // What the last one left, if a connection has just failed.
    let _ = world.run_system_cached(clear);
    LoadMap(ring()).apply(world);
    let arena = world.resource::<Arena>();
    let title = Title {
        track: arena.rails().clone(),
        middle: RailPlace {
            stretch: 0,
            along: 0.0,
        },
        seconds: 0.0,
        undrawn: 0.0,
    };
    let place = rail::car_place(&title.track, title.middle);
    let eye = place.to_world(view(0.0).translation);
    let (depth, zone) = (
        Depth::at(arena, eye),
        Zone::at(world.resource::<Map>(), arena, eye),
    );
    world.insert_resource(depth);
    world.insert_resource(zone);
    world.insert_resource(title);

    world.spawn((
        Name::new("Title car"),
        TitlePart,
        Car { train: 0, index: 0 },
        place,
        CarDoors::default(),
        // Those that hang light it.
        SwitchedOff,
    ));
    let ambience = world.resource::<AssetServer>().load(TITLE_AMBIENCE);
    world.spawn((
        Name::new("Title ambience"),
        TitlePart,
        AudioPlayer::<AudioSource>(ambience),
        // Silent until `rise` sets it.
        PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
    ));
    let model = models::prepare(hanging_lamp(), world);
    for (hook, intensity, supply) in HOOKS {
        let lamp = Lamp {
            color: Vec3::new(1.5, 0.86, 0.4),
            underground: true,
            carried: true,
            ..Lamp::new(
                &Transform::from_translation(Vec3::NEG_Y * BULB),
                intensity,
                5.0,
                LampKind::Lantern,
            )
        };
        let hanging = Hanging {
            hook,
            ahead: 0.3 * hook.x,
        };
        let entity = world
            .spawn((
                Name::new("Hanging lamp"),
                TitlePart,
                hanging,
                Carries(vec![lamp]),
                Supply(supply),
                Transform::default(),
                Visibility::default(),
            ))
            .id();
        models::attach(
            &mut world.commands(),
            entity,
            &model,
            &ModelStyle::default(),
        );
    }
    for hold in 0..HOLDS.len() {
        world.spawn((
            TitlePart,
            Clinging(hold),
            Npc {
                kind: NpcKind::Zombie,
                variant: hold as u8,
            },
            Position::default(),
            Heading::default(),
            Activity::default(),
        ));
    }
    world.flush();

    let target = world.resource::<Pictures>().world_target();
    world.spawn((
        Name::new("Title camera"),
        TitlePart,
        Viewer,
        target,
        Camera3d::default(),
        // As the game's (see `camera`).
        (Tonemapping::None, DebandDither::Disabled, Msaa::Off),
        (NoIndirectDrawing, press()),
        Projection::Perspective(PerspectiveProjection {
            fov: 42f32.to_radians(),
            near: 0.04,
            ..default()
        }),
        SpatialListener::new(0.3),
        Transform::default(),
    ));
    world.spawn((
        Name::new("Title cover"),
        TitlePart,
        Cover,
        ui::screen(),
        GlobalZIndex(-1),
        BackgroundColor(palette::INK),
    ));
}

/// Leaves the last picture on the screen, and nothing that runs.
fn stop(world: &mut World) {
    world.remove_resource::<Title>();
    world.remove_resource::<Beam>();
    world.insert_resource(Depth::default());
    world.insert_resource(Zone::default());
    let mut parts =
        world.query_filtered::<(Entity, Option<&mut Camera>, Has<Cover>), With<TitlePart>>();
    let mut gone = Vec::new();
    for (part, camera, is_cover) in parts.iter_mut(world) {
        match camera {
            Some(mut camera) => camera.is_active = false,
            None if !is_cover => gone.push(part),
            None => {}
        }
    }
    for part in gone {
        world.despawn(part);
    }
}

/// A bare bulb hanging from its origin by its cord: it shines all around, on who is at the windows too.
fn hanging_lamp() -> Vec<Part> {
    let black = Look::flat(Color::srgb(0.12, 0.12, 0.125));
    let light = Look::flat(Color::srgb(1.0, 0.85, 0.55));
    vec![
        Part::cylinder(0.05, 0.03, Vec3::Y * -0.015, black),
        Part::cylinder(0.008, 0.3, Vec3::Y * -0.15, black),
        Part::cylinder(0.022, 0.07, Vec3::Y * -0.33, black),
        Part::new(PartShape::Sphere { radius: 0.05 }, Vec3::Y * -0.4, light)
            .finish(Finish::Glowing),
    ]
}

/// Slow waves, from -1 to 1, one every `period` seconds.
fn wave(seconds: f32, period: f32) -> f32 {
    ops::sin(seconds * TAU / period)
}

/// How a lamp hangs: swung along the car and across it, never twice the same way.
fn swing(seconds: f32) -> Quat {
    let along = 0.1 * wave(seconds, 2.3) + 0.05 * wave(seconds, 7.1);
    let across = 0.07 * wave(seconds, 2.9) + 0.05 * wave(seconds, 11.0);
    Quat::from_euler(EulerRot::XYZ, across, 0.0, along)
}

/// Where the camera is in the car: it drifts along the aisle, as high as who sits there. The menu covers the
/// left of the picture: it looks to the left of the car's end, which is on the right then.
fn view(seconds: f32) -> Transform {
    let at = Vec3::new(
        -2.6 + 1.2 * wave(seconds, 53.0),
        2.35 + 0.06 * wave(seconds, 37.0),
        -0.55 + 0.15 * wave(seconds, 41.0),
    );
    let left = 0.1 + 0.04 * wave(seconds, 47.0);
    Transform::from_translation(at).looking_to(Quat::from_rotation_y(left) * Vec3::X, Vec3::Y)
}

/// How far up on the car a zombie is, from 0 (out of sight) to 1, `seconds` after the first time it came.
fn climbed(seconds: f32) -> f32 {
    if seconds < 0.0 {
        return 0.0;
    }
    let since = seconds % RETURNS;
    // It pulls itself up, and lets go at once.
    let up = (since / 1.4).min(1.0);
    let down = ((since - HOLDS_ON) / 0.5).clamp(0.0, 1.0);
    up * (2.0 - up) * (1.0 - down * down)
}

/// How far ahead of the car's middle the nearest way out is, in meters.
fn exit_ahead(seconds: f32) -> f32 {
    let half = PASSES_AGAIN / 2.0;
    (half - (seconds - PASSES + half).rem_euclid(PASSES_AGAIN)) * SPEED
}

/// How loud a zombie's `nth` blow is, from 0: the first is the hardest, then no two in a row are alike.
pub(super) fn blow(nth: i32) -> f32 {
    [1.0, 0.6, 0.85, 0.5, 0.95, 0.7][nth.rem_euclid(6) as usize]
}

/// Runs the car on, and what goes with it.
fn run(
    time: Res<Time>,
    pictures: Res<Pictures>,
    mut title: ResMut<Title>,
    mut car: Single<&mut sukid_shared::train::CarPlace, With<TitlePart>>,
    mut lamps: Query<(&Hanging, &mut Transform)>,
    mut zombies: Query<(&Clinging, &mut Position, &mut Heading, &mut Activity)>,
    view_from: Single<
        (&mut Transform, &mut Camera, &mut RenderTarget),
        (With<Viewer>, Without<Hanging>),
    >,
    mut commands: Commands,
) {
    title.middle = rail::moved(&title.track, title.middle, SPEED * time.delta_secs());
    **car = rail::car_place(&title.track, title.middle);
    let (frame, seconds) = (car.transform(), time.elapsed_secs());
    for (lamp, mut transform) in &mut lamps {
        let hangs =
            Transform::from_translation(lamp.hook).with_rotation(swing(seconds + lamp.ahead));
        *transform = frame * hangs;
    }
    title.seconds += time.delta_secs();
    for (&Clinging(hold), mut position, mut heading, mut activity) in &mut zombies {
        let (at, first) = HOLDS[hold];
        let up = climbed(title.seconds - first);
        position.0 = car.to_world(at - Vec3::Y * (1.0 - up) * OUT_OF_SIGHT);
        // Facing the window.
        *heading = Heading::new(car.yaw + if at.z < 0.0 { PI } else { 0.0 });
        activity.set_if_neq(if up == 1.0 {
            Activity::Pound
        } else {
            Activity::Idle
        });
    }
    commands.insert_resource(Beam {
        car: **car,
        at: EXIT.with_x(exit_ahead(title.seconds)),
        color: DAYLIGHT,
        spread: 0.7,
        mist: 0.18,
    });
    let (mut transform, mut camera, mut target) = view_from.into_inner();
    *transform = frame * view(seconds);
    title.undrawn += time.delta_secs();
    camera.is_active = title.undrawn > PICTURE;
    if camera.is_active {
        title.undrawn = 0.0;
    }
    // Another picture when the window's size changes.
    if target.as_image() != Some(&pictures.world) {
        *target = pictures.world_target();
    }
}

/// The ambience comes with the picture, swells as a way out passes, and follows the settings.
fn rise(
    title: Res<Title>,
    settings: Res<Settings>,
    master: Res<GlobalVolume>,
    mut sinks: Query<&mut AudioSink, With<TitlePart>>,
) {
    let risen = (title.seconds / RISES).min(1.0);
    let away = exit_ahead(title.seconds).abs() / (PASSES_AGAIN / 2.0 * SPEED);
    let swell = 0.55 + 0.45 * (1.0 - away) * (1.0 - away);
    let volume = master.volume.to_linear() * AudioSettings::gain(settings.audio.ambience_volume);
    for mut sink in &mut sinks {
        sink.set_volume(Volume::Linear(volume * swell * risen * risen));
    }
}

/// Takes the ink off once the tunnel and the car are drawn.
fn uncover(
    time: Res<Time>,
    built: Option<Res<CityBuilt>>,
    cars: Query<(), (With<TitlePart>, With<Car>, With<Children>)>,
    mut covers: Query<(Entity, &mut BackgroundColor), With<Cover>>,
    mut commands: Commands,
) {
    if built.is_none() || cars.is_empty() {
        return;
    }
    for (cover, mut ink) in &mut covers {
        let left = ink.0.alpha() - time.delta_secs() / FADE;
        ink.0.set_alpha(left.max(0.0));
        if left <= 0.0 {
            commands.entity(cover).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ring_has_no_end() {
        let map = ring();
        let arena = Arena::new(&map);
        let track = arena.rails();
        let mut middle = RailPlace {
            stretch: 0,
            along: 0.0,
        };
        let start = rail::car_place(track, middle);
        // Twice round, a little over 450 m each time.
        let mut nearest = f32::MAX;
        for step in 1..=1000 {
            let before = rail::car_place(track, middle);
            middle = rail::moved(track, middle, 1.0);
            let place = rail::car_place(track, middle);
            let moved = before.position.distance(place.position);
            assert!((0.95..1.01).contains(&moved), "{moved} m at step {step}");
            let eye = place.to_world(view(step as f32).translation);
            assert!(
                arena.is_underground(eye),
                "out of the tunnel at step {step}"
            );
            if step > 100 {
                nearest = nearest.min(start.position.distance(place.position));
            }
        }
        assert!(nearest < 1.0, "it never came back: {nearest} m");
    }
}
