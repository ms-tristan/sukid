//! End-to-end test: a real server and headless clients, talking over sockets on localhost.
//!
//! A single test binary, since each one links the whole game: the tests are grouped by topic in
//! `end_to_end/`, which a crate root only reaches through `path` attributes.

#[path = "end_to_end/harness.rs"]
mod harness;

#[path = "end_to_end/assets.rs"]
mod assets;
#[path = "end_to_end/battery.rs"]
mod battery;
#[path = "end_to_end/combat.rs"]
mod combat;
#[path = "end_to_end/console.rs"]
mod console;
#[path = "end_to_end/creatures.rs"]
mod creatures;
#[path = "end_to_end/doors.rs"]
mod doors;
#[path = "end_to_end/downed.rs"]
mod downed;
#[path = "end_to_end/driving.rs"]
mod driving;
#[path = "end_to_end/gate.rs"]
mod gate;
#[path = "end_to_end/handcar.rs"]
mod handcar;
#[path = "end_to_end/introduction.rs"]
mod introduction;
#[path = "end_to_end/items.rs"]
mod items;
#[path = "end_to_end/kin.rs"]
mod kin;
#[path = "end_to_end/merchant.rs"]
mod merchant;
#[path = "end_to_end/mission.rs"]
mod mission;
#[path = "end_to_end/movement.rs"]
mod movement;
#[path = "end_to_end/network.rs"]
mod network;
#[path = "end_to_end/paint.rs"]
mod paint;
#[path = "end_to_end/parts.rs"]
mod parts;
#[path = "end_to_end/props.rs"]
mod props;
#[path = "end_to_end/rockfalls.rs"]
mod rockfalls;
#[path = "end_to_end/saves.rs"]
mod saves;
#[path = "end_to_end/sky.rs"]
mod sky;
#[path = "end_to_end/social.rs"]
mod social;
#[path = "end_to_end/stations.rs"]
mod stations;
#[path = "end_to_end/store.rs"]
mod store;
#[path = "end_to_end/surprises.rs"]
mod surprises;
#[path = "end_to_end/terrain.rs"]
mod terrain;
#[path = "end_to_end/train.rs"]
mod train;
#[path = "end_to_end/tunnels.rs"]
mod tunnels;
#[path = "end_to_end/upgrades.rs"]
mod upgrades;
#[path = "end_to_end/wrecks.rs"]
mod wrecks;
