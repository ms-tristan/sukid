//! Plays a scene of the real game without a window, and takes pictures of what the player sees, its
//! interface included: to look at hands, weapons, creatures, effects and the HUD without playing.
//!
//! ```sh
//! cargo run -p sukid_client --example play -- scene.ron out/
//! ```
//!
//! A server of its own runs beside the client (nothing is saved), and the scene says what happens, one
//! step after another:
//!
//! ```ron
//! (map: "crates/shared/maps/kedrovy.sukmap", steps: [
//!     To((0.0, 4.0, 20.0)), Look((0.0, 5.0, 0.0)), Give([(Pistol, 12)]), Creature(Zombie, (3.0, 4.0, 10.0)),
//!     Wait(1.0), Hold(Mouse(Left)), Picture("shot"), Let(Mouse(Left)),
//! ])
//! ```
//!
//! After `Aboard`, places are those of the car the player is in, `x` towards its front: to look at what is
//! in a train, wherever the server stood it.
//!
//! With `inhabited: true`, the map's own creatures are there, where it places them, instead of the scene's.
//!
//! With `menu: true`, nobody joins: the steps play in the main menu. `window: (1592, 896)` plays in a
//! window of that size (16:10 otherwise), and `Bare` takes the interface away for the pictures that
//! follow.
//!
//! The settings are the player's own: set `XDG_CONFIG_HOME` to a folder of its own for the defaults, and
//! `ALSA_CONFIG_PATH=/dev/null` for silence.

use avian3d::prelude::{AngularVelocity, LinearVelocity, Position as BodyPosition};
use bevy::app::ScheduleRunnerPlugin;
use bevy::camera::{ImageRenderTarget, RenderTarget};
use bevy::input::ButtonState;
use bevy::input::gamepad::{
    GamepadConnection, GamepadConnectionEvent, RawGamepadButtonChangedEvent, RawGamepadEvent,
};
use bevy::input::keyboard::{Key, KeyboardInput, NativeKey, NativeKeyCode};
use bevy::input::mouse::{MouseButtonInput, MouseMotion};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::state::app::StatesPlugin;
use bevy::window::{PrimaryWindow, WindowResolution};
use bevy::winit::WinitPlugin;
use core::time::Duration;
use lightyear::netcode::generate_key;
use lightyear::prelude::client::input::InputSystems;
use lightyear::prelude::input::native::{ActionState, InputMarker};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc;
use sukid_client::connection::{JoinServer, ServerAddress};
use sukid_client::scene::Viewer;
use sukid_client::{ClientNetworkPlugin, ClientPlugin, assets};
use sukid_server::{Population, ServerListenAddr, ServerPlugin, ServerSettings};
use sukid_shared::aim::Aim;
use sukid_shared::arena::Arena;
use sukid_shared::battery::{Charge, Charger, Power};
use sukid_shared::inventory::{Carried, Inventory, SelectedSlot};
use sukid_shared::items::{AmmoKind, ItemKind};
use sukid_shared::map::Map;
use sukid_shared::names::PlayerName;
use sukid_shared::npc::{Npc, NpcKind};
use sukid_shared::pack::MapPack;
use sukid_shared::player::{MAX_HEALTH, eye_position};
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{
    Actions, FramePosition, Heading, Health, PlayerId, PlayerInput, Position, Stance, Traversal,
};
use sukid_shared::train::CarPlace;

/// How the mouse turns the camera, in radians per pixel (`camera.rs`), at the default sensitivity.
const SENSITIVITY: f32 = 0.003;
/// The name the player joins with, and its companions'.
const PLAYER: &str = "Player";

#[derive(Deserialize)]
struct Scene {
    map: PathBuf,
    /// Creatures the server spawns by itself: none, unless it says so.
    #[serde(default)]
    population: Option<String>,
    /// Whether the map's creatures are there: the scene places its own otherwise.
    #[serde(default)]
    inhabited: bool,
    /// Whether it stays in the main menu.
    #[serde(default)]
    menu: bool,
    /// The size of the window it plays in.
    #[serde(default = "laptop")]
    window: UVec2,
    steps: Vec<Step>,
}

/// A laptop's shape: 16:10.
fn laptop() -> UVec2 {
    UVec2::new(1434, 896)
}

#[derive(Deserialize, Clone, Debug)]
enum Step {
    Wait(f32),
    /// Puts the player there, on its feet: as high as it says.
    To(Vec3),
    /// Looks at a point.
    Look(Vec3),
    Hold(Button),
    Let(Button),
    /// Types a text on the keyboard.
    Type(String),
    /// What it carries, and the rounds in each.
    Give(Vec<(ItemKind, u16)>),
    /// Its health, from 0 to 1.
    Hurt(f32),
    /// What is left in the battery of the player of that name, from 0 to 1.
    Power(String, f32),
    /// What is left in every battery, on a charger or not, from 0 to 1.
    Charge(f32),
    /// Puts a creature there: the next of its kind among those the server has.
    Creature(NpcKind, Vec3),
    /// Puts a prop there, at rest: the next of its kind among those the server has.
    Prop(PropKind, Vec3),
    /// From here on, places are in the frame of the car nearest to the player.
    Aboard,
    /// Another player joins, and stands there.
    Friend(String, Vec3),
    /// The player of that name wakes where it stands, as in a charger, facing that way (radians).
    Wakes(String, f32),
    /// That other player holds the pick-up press on a point, or lets it go.
    Tend(String, Option<Vec3>),
    /// Types a command in the server's console.
    Console(String),
    /// Takes the interface away, for good.
    Bare,
    Picture(String),
}

#[derive(Deserialize, Clone, Copy, Debug)]
enum Button {
    Key(KeyCode),
    Mouse(MouseButton),
    Pad(GamepadButton),
}

/// What the server is asked to do between two of its updates.
type Order = Box<dyn FnOnce(&mut Host) + Send>;

struct Host {
    server: App,
    friends: BTreeMap<String, App>,
    /// The creatures and the props the scene has placed.
    placed: Vec<Entity>,
}

/// What another player does.
#[derive(Resource, Default)]
struct FriendInput(PlayerInput);

fn send_friend_input(
    input: Res<FriendInput>,
    mut states: Query<&mut ActionState<PlayerInput>, With<InputMarker<PlayerInput>>>,
) {
    for mut state in &mut states {
        state.0 = input.0;
    }
}

#[derive(Resource)]
struct Server(std::sync::Mutex<mpsc::Sender<Order>>);

impl Server {
    fn order(&self, order: impl FnOnce(&mut Host) + Send + 'static) {
        if let Ok(orders) = self.0.lock() {
            orders.send(Box::new(order)).expect("the server runs");
        }
    }
}

#[derive(Resource)]
struct Play {
    steps: std::vec::IntoIter<Step>,
    out: PathBuf,
    /// How long until the next step, in seconds.
    wait: f32,
    /// Whether places are in the frame of a car.
    aboard: bool,
}

/// Whether the scene stays in the main menu.
#[derive(Resource)]
struct Stays(bool);

#[derive(Resource)]
struct Film(Handle<Image>);

/// The gamepad in the player's hands.
#[derive(Resource)]
struct Pad(Entity);

fn plug_in(mut pads: MessageWriter<GamepadConnectionEvent>, mut commands: Commands) {
    let pad = commands.spawn_empty().id();
    let connection = GamepadConnection::Connected {
        name: "Xbox".into(),
        vendor_id: None,
        product_id: None,
    };
    pads.write(GamepadConnectionEvent::new(pad, connection));
    commands.insert_resource(Pad(pad));
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [scene, out] = args.as_slice() else {
        eprintln!("usage: play <scene.ron> <output folder>");
        std::process::exit(2);
    };
    let scene: Scene = ron::Options::default()
        .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
        .from_str(&std::fs::read_to_string(scene).expect("a scene"))
        .expect("a scene in RON");
    std::fs::create_dir_all(out).expect("an output folder");
    let mut pack = MapPack::load(&scene.map).expect("a map");
    let creatures = scene.steps.iter().filter_map(|step| match step {
        Step::Creature(kind, _) => Some(*kind),
        _ => None,
    });
    if !scene.inhabited {
        add_creatures(&mut pack.map, creatures);
    }
    let population = match &scene.population {
        Some(text) => text.parse().expect("a population"),
        None => Population::none(),
    };

    let (orders, received) = mpsc::channel::<Order>();
    let (says, port) = mpsc::channel();
    std::thread::spawn(move || {
        let mut host = Host {
            server: server(pack, population),
            friends: BTreeMap::new(),
            placed: Vec::new(),
        };
        let port = host.server.world().resource::<ServerListenAddr>().0.port();
        says.send(port).expect("the client waits");
        loop {
            for order in received.try_iter() {
                order(&mut host);
            }
            host.server.update();
            host.friends.values_mut().for_each(App::update);
            std::thread::sleep(Duration::from_millis(4));
        }
    });
    let address = ServerAddress {
        host: "127.0.0.1".into(),
        port: port.recv().expect("the server listens"),
    };

    let folder = assets::directory().expect("the game's assets");
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    resolution: WindowResolution::new(scene.window.x, scene.window.y),
                    ..default()
                }),
                ..default()
            })
            // The window is only a size: nothing shows it.
            .disable::<WinitPlugin>()
            .set(AssetPlugin {
                file_path: folder.to_string_lossy().into_owned(),
                ..default()
            }),
    )
    .add_plugins(ScheduleRunnerPlugin::run_loop(Duration::from_millis(16)))
    .add_plugins(ClientPlugin {
        network: ClientNetworkPlugin {
            server: address.clone(),
            link_conditions: None,
        },
        auto_connect: false,
    })
    .insert_resource(Server(std::sync::Mutex::new(orders)))
    .insert_resource(Play {
        steps: scene.steps.into_iter(),
        out: PathBuf::from(out),
        wait: 0.0,
        aboard: false,
    })
    .add_systems(Startup, plug_in)
    .add_systems(PostStartup, film)
    .add_systems(First, go_on);
    if !scene.menu {
        app.add_systems(Startup, move |mut commands: Commands| {
            commands.trigger(JoinServer {
                server: address.clone(),
                name: PlayerName::new(PLAYER).expect("a name"),
            });
        });
    }
    app.insert_resource(Stays(scene.menu));
    app.run();
}

/// They wait at the first spawn until the scene places them.
fn add_creatures(map: &mut Map, creatures: impl Iterator<Item = NpcKind>) {
    let wait = map
        .spawns
        .first()
        .map_or(Vec2::ZERO, |spawn| spawn.position.xz());
    map.creatures = creatures
        .map(|kind| sukid_shared::map::Creature::new(kind, wait, 0.0))
        .collect();
}

fn server(pack: MapPack, npcs: Population) -> App {
    let mut server = App::new();
    server.add_plugins((MinimalPlugins, StatesPlugin));
    server.add_plugins(ServerPlugin {
        settings: ServerSettings {
            bind: ([127, 0, 0, 1], 0).into(),
            max_players: 8,
            name: "Scene".into(),
            discovery: None,
            private_key: generate_key(),
            npcs,
            map: pack.map,
            assets: pack.assets,
            day_seconds: sukid_shared::sky::DEFAULT_DAY_SECONDS,
            save: None,
        },
    });
    server.finish();
    server.cleanup();
    server.update();
    server
}

/// Puts what the window would show in a picture.
fn film(
    cameras: Query<(Entity, &Name), With<Camera>>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
) {
    let film = images.add(Image::new_target_texture(
        window.physical_width(),
        window.physical_height(),
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    for (camera, name) in &cameras {
        if name.as_str() == "Window camera" {
            commands
                .entity(camera)
                .insert(RenderTarget::Image(ImageRenderTarget {
                    handle: film.clone(),
                    scale_factor: 1.0,
                }));
        }
    }
    commands.insert_resource(Film(film));
}

#[allow(clippy::too_many_arguments)]
fn go_on(
    time: Res<Time>,
    film: Res<Film>,
    stays: Res<Stays>,
    pad: Res<Pad>,
    // Not the picture itself, which is a node of the window's.
    interface: Query<Entity, (With<Node>, Without<ChildOf>, Without<UiTargetCamera>)>,
    server: Res<Server>,
    mut play: ResMut<Play>,
    (camera, cars): (Option<Single<&Transform, With<Viewer>>>, Query<&CarPlace>),
    window: Single<Entity, With<PrimaryWindow>>,
    developing: Query<(), With<Screenshot>>,
    mut keys: MessageWriter<KeyboardInput>,
    mut buttons: MessageWriter<MouseButtonInput>,
    mut mouse: MessageWriter<MouseMotion>,
    mut pads: MessageWriter<RawGamepadEvent>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    // The world isn't there yet.
    if camera.is_none() && !stays.0 {
        return;
    }
    play.wait -= time.delta_secs();
    while play.wait <= 0.0 {
        let Some(step) = play.steps.next() else {
            if developing.is_empty() {
                exit.write(AppExit::Success);
            }
            play.wait = 0.5;
            return;
        };
        let mut press = |button: Button, state: ButtonState| match button {
            Button::Key(key_code) => {
                keys.write(KeyboardInput {
                    key_code,
                    logical_key: Key::Unidentified(NativeKey::Unidentified),
                    state,
                    text: None,
                    repeat: false,
                    window: *window,
                });
            }
            Button::Pad(button) => {
                let value = f32::from(u8::from(state == ButtonState::Pressed));
                pads.write(RawGamepadButtonChangedEvent::new(pad.0, button, value).into());
            }
            Button::Mouse(button) => {
                buttons.write(MouseButtonInput {
                    button,
                    state,
                    window: *window,
                });
            }
        };
        let ridden = camera.as_ref().filter(|_| play.aboard).and_then(|camera| {
            let away = |car: &&CarPlace| car.position.distance(camera.translation);
            cars.iter().min_by(|a, b| away(a).total_cmp(&away(b)))
        });
        let place = |at: Vec3| ridden.map_or(at, |car| car.to_world(at));
        match step {
            Step::Wait(seconds) => play.wait = seconds,
            Step::Aboard => play.aboard = true,
            Step::To(at) => {
                let at = place(at);
                server.order(move |host| {
                    host.player(PLAYER, |player| {
                        player.insert((Position(at), FramePosition::world(at), Traversal::Free));
                    });
                });
            }
            Step::Prop(kind, at) => {
                let at = place(at);
                server.order(move |host| {
                    let world = host.server.world_mut();
                    let mut props = world.query::<(Entity, &PropKind)>();
                    let next = (props.iter(world))
                        .find(|(entity, known)| **known == kind && !host.placed.contains(entity))
                        .map(|(entity, _)| entity);
                    if let Some(entity) = next {
                        let still = (LinearVelocity::ZERO, AngularVelocity::ZERO);
                        let there = (BodyPosition(at), Position(at));
                        world.entity_mut(entity).insert((there, still));
                        host.placed.push(entity);
                    }
                });
            }
            Step::Look(at) => {
                let at = place(at);
                let Some(camera) = &camera else {
                    continue;
                };
                let (yaw, pitch, _) = camera.rotation.to_euler(EulerRot::YXZ);
                let way = at - camera.translation;
                let to_yaw = (-way.x).atan2(-way.z);
                let to_pitch = way.y.atan2(way.xz().length());
                let turn = |angle: f32| {
                    (angle + core::f32::consts::PI).rem_euclid(core::f32::consts::TAU)
                        - core::f32::consts::PI
                };
                mouse.write(MouseMotion {
                    delta: Vec2::new(turn(yaw - to_yaw), pitch - to_pitch) / SENSITIVITY,
                });
                // The camera must have turned before anything else looks through it.
                play.wait = 0.1;
            }
            Step::Hold(button) => press(button, ButtonState::Pressed),
            Step::Let(button) => press(button, ButtonState::Released),
            Step::Type(text) => {
                for letter in text.chars() {
                    keys.write(KeyboardInput {
                        key_code: KeyCode::Unidentified(NativeKeyCode::Unidentified),
                        logical_key: Key::Character(letter.to_string().into()),
                        state: ButtonState::Pressed,
                        text: Some(letter.to_string().into()),
                        repeat: false,
                        window: *window,
                    });
                }
            }
            Step::Bare => {
                for root in &interface {
                    commands.entity(root).despawn();
                }
            }
            Step::Give(items) => server.order(move |host| {
                let mut inventory = Inventory::default();
                for (item, rounds) in items {
                    inventory.insert(Carried::new(item, rounds), SelectedSlot::default().0);
                }
                for kind in AmmoKind::ALL {
                    inventory.restock(kind, kind.max_carried() / 2);
                }
                host.player(PLAYER, |player| {
                    player.insert(inventory);
                });
            }),
            Step::Hurt(left) => server.order(move |host| {
                host.player(PLAYER, |player| {
                    player.insert(Health::new(left * MAX_HEALTH));
                });
            }),
            Step::Console(line) => server.order(move |host| {
                println!(
                    "{}",
                    sukid_server::console::run(host.server.world_mut(), &line)
                );
            }),
            Step::Creature(kind, at) => server.order(move |host| {
                let world = host.server.world_mut();
                let at = at.with_y(world.resource::<Arena>().ground(at + Vec3::Y * 0.3));
                let mut creatures = world.query::<(Entity, &Npc, &mut Position)>();
                let next = (creatures.iter_mut(world))
                    .find(|(entity, npc, _)| npc.kind == kind && !host.placed.contains(entity));
                if let Some((entity, _, mut feet)) = next {
                    feet.0 = at;
                    host.placed.push(entity);
                }
            }),
            Step::Power(name, left) => server.order(move |host| {
                host.player(&name, |player| {
                    player.insert(Power(left));
                });
            }),
            Step::Charge(left) => server.order(move |host| {
                let world = host.server.world_mut();
                for mut charge in world.query::<&mut Charge>().iter_mut(world) {
                    charge.0 = left;
                }
                for mut charger in world.query::<&mut Charger>().iter_mut(world) {
                    for battery in charger.batteries.iter_mut().flatten() {
                        *battery = left;
                    }
                }
            }),
            Step::Friend(name, at) => server.order(move |host| host.befriend(&name, at)),
            Step::Wakes(name, facing) => server.order(move |host| {
                host.player(&name, |player| {
                    player.insert((Traversal::Undocking(0), Heading::new(facing)));
                });
            }),
            Step::Tend(name, at) => server.order(move |host| {
                let input = at.map(|at| {
                    let mut eye = Vec3::ZERO;
                    host.player(&name, |player| {
                        let feet = player.get::<Position>().expect("a player's place").0;
                        eye = eye_position(feet, Stance::Standing);
                    });
                    PlayerInput::new(Vec2::ZERO, Actions::PICK_UP)
                        .with_aim(Aim::from_direction(at - eye))
                });
                if let Some(friend) = host.friends.get_mut(&name) {
                    friend.insert_resource(FriendInput(input.unwrap_or_default()));
                }
            }),
            Step::Picture(name) => {
                let path = play.out.join(format!("{name}.png"));
                commands
                    .spawn(Screenshot::image(film.0.clone()))
                    .observe(save_to_disk(path));
            }
        }
    }
}

impl Host {
    /// Changes the player called `name`, on the server.
    fn player(&mut self, name: &str, change: impl FnOnce(&mut EntityWorldMut)) {
        let world = self.server.world_mut();
        let mut players = world.query_filtered::<(Entity, &PlayerName), With<PlayerId>>();
        let player = (players.iter(world))
            .find(|(_, known)| known.as_str() == name)
            .map(|(entity, _)| entity);
        if let Some(player) = player {
            change(&mut world.entity_mut(player));
        }
    }

    /// Lets another player join, and puts it at `at` once it is there.
    fn befriend(&mut self, name: &str, at: Vec3) {
        let port = self.server.world().resource::<ServerListenAddr>().0.port();
        let mut friend = App::new();
        friend.add_plugins((MinimalPlugins, StatesPlugin));
        friend.add_plugins(ClientNetworkPlugin {
            server: ServerAddress::default(),
            link_conditions: None,
        });
        friend.init_resource::<FriendInput>();
        friend.add_systems(
            FixedPreUpdate,
            send_friend_input.in_set(InputSystems::WriteClientInputs),
        );
        friend.finish();
        friend.cleanup();
        friend.world_mut().trigger(JoinServer {
            server: ServerAddress {
                host: "127.0.0.1".into(),
                port,
            },
            name: PlayerName::new(name).expect("a name"),
        });
        for _ in 0..200 {
            friend.update();
            self.server.update();
            std::thread::sleep(Duration::from_millis(4));
        }
        self.player(name, |player| {
            player.insert((Position(at), FramePosition::world(at), Traversal::Free));
        });
        self.friends.insert(name.into(), friend);
    }
}
