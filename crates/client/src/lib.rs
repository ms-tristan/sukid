//! The Sukid game client.
//!
//! - [`ClientNetworkPlugin`] is the networking core (Lightyear, protocol, connection lifecycle).
//!   It doesn't render anything, so it can also drive headless clients (tests, bots).
//! - [`ClientPlugin`] is the full game: networking, menus, settings, sound and the 3D game.

pub mod assets;
mod audio;
pub mod connection;
pub mod discovery;
pub mod frame_report;
mod game;
mod gamepad;
mod host_help;
mod menu;
mod menu_prompts;
mod microphone;
mod screen;
mod settings;
mod settings_menu;
mod ui;

pub use game::scene;

use bevy::diagnostic::FrameTimeDiagnosticsPlugin;
use bevy::prelude::*;
use connection::{ConnectionPlugin, JoinServer, ServerAddress};
use lightyear::prelude::LinkConditionerConfig;
use lightyear::prelude::client::ClientPlugins;
use sukid_shared::SharedPlugin;
use sukid_shared::config::TICK_DURATION;

/// The screen the client is on. The connection lifecycle drives the transitions.
#[derive(States, Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum AppState {
    #[default]
    Menu,
    InGame,
}

/// Networking core of the client, independent of rendering.
#[derive(Clone)]
pub struct ClientNetworkPlugin {
    /// The server proposed by default in the menu.
    pub server: ServerAddress,
    /// Simulates degraded network conditions on received packets, to test the netcode.
    pub link_conditions: Option<LinkConditionerConfig>,
}

impl Plugin for ClientNetworkPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(ClientPlugins {
            tick_duration: TICK_DURATION,
        });
        // The protocol must be registered after Lightyear's plugins.
        app.add_plugins(SharedPlugin);
        app.init_state::<AppState>();
        app.add_plugins(discovery::plugin);
        app.add_plugins(ConnectionPlugin {
            server: self.server.clone(),
            link_conditions: self.link_conditions.clone(),
        });
    }
}

/// The complete game client. Requires Bevy's `DefaultPlugins`.
pub struct ClientPlugin {
    pub network: ClientNetworkPlugin,
    /// Join the default server right away instead of waiting in the menu.
    pub auto_connect: bool,
}

impl Plugin for ClientPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(self.network.clone());
        // Measures the frame rate shown in the HUD.
        if !app.is_plugin_added::<FrameTimeDiagnosticsPlugin>() {
            app.add_plugins(FrameTimeDiagnosticsPlugin::default());
        }
        // Settings first: the other plugins read them.
        app.add_plugins((
            settings::plugin,
            audio::plugin,
            microphone::plugin,
            screen::plugin,
            ui::plugin,
            settings_menu::plugin,
            gamepad::plugin,
            menu_prompts::plugin,
            menu::plugin,
            host_help::plugin,
            game::plugin,
        ));
        if self.auto_connect {
            app.add_systems(
                Startup,
                |address: Res<ServerAddress>,
                 settings: Res<settings::Settings>,
                 mut commands: Commands| {
                    commands.trigger(JoinServer {
                        server: address.clone(),
                        name: settings.player_name(),
                    });
                },
            );
        }
    }
}
