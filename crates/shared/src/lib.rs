//! Everything the Sukid client and server must agree on.
//!
//! - [`config`]: tick rate, default port and protocol version.
//! - [`protocol`]: the replicated components and the input type.
//! - [`player`], [`jump`], [`slide`], [`climb`], [`obstacles`], [`items`], [`inventory`] and [`arena`]: the
//!   deterministic gameplay rules. The server runs them to simulate the authoritative world, and each client runs the exact
//!   same code to predict its own player.
//! - [`props`]: the physical objects of the world. Only the server simulates them. Some are
//!   [`pickups`]; red barrels go off in [`explosions`].
//! - [`doors`]: the doors of the city, which players open and close. The server swings them.
//! - [`npc`]: the creatures of the city (pigeons, cats, zombies). Only the server simulates them.
//! - [`map`]: what the world is made of, as data: the [`city`], its [`terrain`], the props lying
//!   around and where creatures start. Its [`arena`] is what the rules collide with.
//! - [`hits`]: the server tells a shooter that a shot hurt someone, for the hitmarker.
//! - [`paint`]: the splats of spray cans, kept on what they're painted on.
//! - [`life`] and [`ragdoll`]: damage, deaths, and the bodies the dead leave.
//! - [`names`], [`chat`], [`emotes`] and [`voice`]: how players call themselves and talk to each
//!   other.
//! - [`auth`]: the connect-token handshake that precedes the game connection.
//!
//! Both sides must add [`SharedPlugin`] *after* Lightyear's `ClientPlugins` / `ServerPlugins`, so
//! that they register the same protocol in the same order.

pub mod aim;
pub mod arena;
pub mod auth;
pub mod battery;
pub mod blackout;
pub mod chat;
pub mod city;
pub mod climb;
pub mod config;
pub mod decorations;
pub mod discovery;
pub mod doors;
pub mod emotes;
pub mod explosions;
pub mod gate;
pub mod glass;
pub mod hall;
pub mod hits;
pub mod introduction;
pub mod inventory;
pub mod items;
pub mod jump;
pub mod life;
pub mod map;
pub mod model;
pub mod names;
pub mod npc;
pub mod obstacles;
pub mod pack;
pub mod paint;
pub mod pickups;
pub mod player;
pub mod pose;
pub mod props;
pub mod protocol;
pub mod ragdoll;
pub mod relief;
pub mod samovar;
pub mod sky;
pub mod slide;
pub mod terrain;
pub mod train;
pub mod upgrades;
pub mod uses;
pub mod vehicles;
pub mod voice;

use bevy::prelude::*;

/// Registers the network protocol and the shared simulation.
pub struct SharedPlugin;

impl Plugin for SharedPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            protocol::ProtocolPlugin,
            map::MapPlugin,
            props::PropPlugin,
            items::ItemPlugin,
            player::PlayerMovementPlugin,
        ));
    }
}
