use bevy::app::{ScheduleRunnerPlugin, TerminalCtrlCHandlerPlugin};
use bevy::log::LogPlugin;
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use clap::Parser;
use core::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use sukid_server::console::ConsolePlugin;
use sukid_server::{PRIVATE_KEY_ENV, Population, ServerPlugin, ServerSettings};
use sukid_shared::city::tunnel::network::{NetworkParams, generate_under};
use sukid_shared::config::{DEFAULT_PORT, DISCOVERY_PORT, TICK_DURATION};
use sukid_shared::map;
use sukid_shared::pack::MapPack;

/// Authoritative Sukid game server.
///
/// The game uses UDP on the given port, and connect tokens are issued over TCP on the same port:
/// open both in your firewall.
#[derive(Parser, Debug)]
#[command(version, after_help = format!(
    "The netcode private key is generated randomly at startup, unless set (64 hex characters) \
     in the {PRIVATE_KEY_ENV} environment variable."
))]
struct Cli {
    /// Address to listen on.
    #[arg(long, env = "SUKID_BIND", default_value_t = SocketAddr::new(Ipv4Addr::UNSPECIFIED.into(), DEFAULT_PORT))]
    bind: SocketAddr,

    /// Maximum number of players connected at the same time.
    #[arg(long, env = "SUKID_MAX_PLAYERS", default_value_t = 32)]
    max_players: usize,

    /// Name shown in clients' LAN server list.
    #[arg(long, env = "SUKID_NAME", default_value = "Sukid server")]
    name: String,

    /// Don't answer LAN discovery probes (UDP 7778, whatever the game port).
    #[arg(long, env = "SUKID_NO_LAN")]
    no_lan: bool,

    /// How many creatures live in the city, changing the default: `kind=count` pairs separated by
    /// commas, among pigeon, cat, zombie and listener (`zombie=0` lets players be).
    #[arg(long, env = "SUKID_NPCS", default_value = "")]
    npcs: Population,

    /// The map to run, a `.sukmap` pack or a RON file (see `crates/shared/maps/`), instead of the
    /// town square.
    #[arg(long, env = "SUKID_MAP")]
    map: Option<PathBuf>,

    /// Grow a network of metro tunnels from this seed and run it, the towns over some of its
    /// stations, instead of a map file: the same seed always gives the same network.
    #[arg(long, env = "SUKID_SEED", conflicts_with = "map")]
    seed: Option<u64>,

    /// How long a day lasts, from one noon to the next, in minutes.
    #[arg(long, env = "SUKID_DAY_MINUTES", default_value_t = 20.0, value_parser = day_minutes)]
    day_minutes: f32,

    /// The folder players' trains are saved in, a file per player name.
    #[arg(long, env = "SUKID_SAVES", default_value = "saves")]
    saves: PathBuf,
}

/// The towns laid over a network's stations (see `--seed`), built in: the server's image ships
/// its binary alone.
const TOWNS: [&[u8]; 1] = [include_bytes!("../../shared/maps/kedrovy.sukmap")];

fn day_minutes(text: &str) -> Result<f32, String> {
    let minutes: f32 = text.parse().map_err(|_| "not a number".to_string())?;
    (0.1..=1440.0)
        .contains(&minutes)
        .then_some(minutes)
        .ok_or_else(|| "between 0.1 and 1440 minutes".to_string())
}

fn main() -> AppExit {
    let cli = Cli::parse();
    let private_key = match ServerSettings::private_key_from_env() {
        Ok(key) => key,
        Err(error) => {
            eprintln!("error: {error}");
            return AppExit::error();
        }
    };
    let params = NetworkParams {
        introduction: true,
        ..Default::default()
    };
    let pack = match (&cli.map, cli.seed) {
        (Some(path), _) => MapPack::load(path),
        (None, Some(seed)) => {
            MapPack::from_bytes(TOWNS[0]).map(|kedrovy| generate_under(seed, &params, &[kedrovy]).1)
        }
        (None, None) => MapPack::from_bytes(map::TOWN_SQUARE.as_bytes()),
    };
    let MapPack { map, assets } = match pack {
        Ok(pack) => pack,
        Err(error) => {
            eprintln!("error: {error}");
            return AppExit::error();
        }
    };

    App::new()
        // A failing system must not take the whole server (and every player) down.
        .set_error_handler(bevy::ecs::error::error)
        .add_plugins((
            // Run the main loop at the tick rate instead of spinning a CPU core.
            MinimalPlugins.set(ScheduleRunnerPlugin::run_loop(TICK_DURATION)),
            LogPlugin {
                // `lightyear_debug` traces are very verbose, and include events clients can trigger.
                // Anyone could flood the log through the other two: the UDP endpoint logs every new
                // address (its errors still show), and netcode warns about every malformed packet
                // (`netcode_log` reports those, at a bounded rate).
                filter: "info,lightyear_debug=off,lightyear_udp::endpoint=error,\
                         lightyear_netcode::error=error"
                    .into(),
                ..default()
            },
            StatesPlugin,
            TerminalCtrlCHandlerPlugin,
        ))
        .add_plugins(ServerPlugin {
            settings: ServerSettings {
                bind: cli.bind,
                max_players: cli.max_players,
                name: cli.name,
                discovery: (!cli.no_lan).then(|| SocketAddr::new(cli.bind.ip(), DISCOVERY_PORT)),
                private_key,
                npcs: cli.npcs,
                map,
                assets,
                day_seconds: cli.day_minutes * 60.0,
                saves: Some(cli.saves),
            },
        })
        .add_plugins(ConsolePlugin)
        .run()
}
