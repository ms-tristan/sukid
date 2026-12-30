//! The authoritative Sukid game server.
//!
//! The server owns the game state: it simulates every player from the inputs the clients send, the
//! creatures of the city, and the physics of every prop, and replicates the result to them. Add [`ServerPlugin`] to a headless app (see `main.rs`).

// A panic stops the game for every player: handle the error instead (tests may unwrap, see
// `clippy.toml`).
#![deny(clippy::unwrap_used, clippy::expect_used)]

mod allowance;
mod auth;
mod chat;
mod combat;
pub mod console;
mod discovery;
mod doors;
mod emotes;
mod explosions;
mod gate;
mod giving;
mod glass;
mod grabs;
mod introduction;
mod items;
mod level;
mod mission;
mod netcode_log;
mod network;
mod npcs;
mod paint;
mod physics;
mod players;
mod props;
mod ragdolls;
mod salvage;
mod samovar;
mod saves;
mod settings;
mod sky;
mod store;
mod surprises;
mod trains;
mod uses;
mod voice;

pub use discovery::DiscoveryAddr;
pub use network::ServerListenAddr;
pub use npcs::{Population, PopulationError};
pub use saves::{GameOver, NEW_GAME, Save};
pub use settings::{PRIVATE_KEY_ENV, ServerSettings, SettingsError, parse_private_key};
pub use surprises::Blackouts;

use bevy::prelude::*;
use lightyear::prelude::server::ServerPlugins;
use sukid_shared::SharedPlugin;
#[cfg(test)]
use sukid_shared::arena::Arena;
use sukid_shared::config::TICK_DURATION;
use sukid_shared::map::LoadMap;

/// The complete game server: networking, connect-token issuing and gameplay.
pub struct ServerPlugin {
    pub settings: ServerSettings,
}

impl Plugin for ServerPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(ServerPlugins {
            tick_duration: TICK_DURATION,
        });
        // The protocol must be registered after Lightyear's plugins.
        app.add_plugins(SharedPlugin);
        app.insert_resource(self.settings.clone());
        // Before anything starts: the level and the creatures are placed on it.
        LoadMap(self.settings.map.clone()).apply(app.world_mut());
        app.add_plugins((
            network::plugin,
            players::plugin,
            physics::plugin,
            props::plugin,
            level::plugin,
            grabs::plugin,
            items::plugin,
            combat::plugin,
            discovery::plugin,
            ragdolls::plugin,
            salvage::plugin,
            npcs::plugin,
            netcode_log::plugin,
            explosions::plugin,
            doors::plugin,
        ))
        .add_plugins((
            sky::plugin,
            glass::plugin,
            paint::plugin,
            allowance::plugin,
            chat::plugin,
            emotes::plugin,
            voice::plugin,
            trains::plugin,
            saves::plugin,
            (uses::plugin, store::plugin, gate::plugin),
            mission::plugin,
            introduction::plugin,
            samovar::plugin,
            surprises::plugin,
            giving::plugin,
        ));
    }
}

/// The town square's arena, built once for all the tests.
#[cfg(test)]
fn town_square() -> &'static Arena {
    static ARENA: std::sync::OnceLock<Arena> = std::sync::OnceLock::new();
    ARENA.get_or_init(|| Arena::new(&sukid_shared::map::Map::town_square()))
}
