use bevy::app::{ScheduleRunnerPlugin, TerminalCtrlCHandlerPlugin};
use bevy::log::LogPlugin;
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use clap::Parser;
use core::net::{Ipv4Addr, SocketAddr};
use core::time::Duration;
use std::path::PathBuf;
use sukid_server::console::ConsolePlugin;
use sukid_server::{NEW_GAME, PRIVATE_KEY_ENV, Population, Save, ServerPlugin, ServerSettings};
use sukid_shared::city::tunnel::network::{NetworkParams, generate_under};
use sukid_shared::config::{DEFAULT_PORT, DISCOVERY_PORT, TICK_DURATION};
use sukid_shared::pack::{MapPack, PackError};

/// Authoritative Sukid game server, for one team: it goes on with the game saved, or starts a new journey
/// through tunnels of its own, as it does once a game is over.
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

    /// Play new games on this map, a `.sukmap` pack or a RON file (see `crates/shared/maps/`), instead of
    /// a journey. It is only saved with `--save`.
    #[arg(long, env = "SUKID_MAP")]
    map: Option<PathBuf>,

    /// Grow the tunnels of the next new journey from this seed, which always gives the same, instead of
    /// one drawn at random.
    #[arg(long, env = "SUKID_SEED", conflicts_with = "map")]
    seed: Option<u64>,

    /// How long a day lasts, from one noon to the next, in minutes.
    #[arg(long, env = "SUKID_DAY_MINUTES", default_value_t = 20.0, value_parser = day_minutes)]
    day_minutes: f32,

    /// The folder the game is saved in: the one found there goes on, whatever `--map` and `--seed` say
    /// (`save` by default, for a journey).
    #[arg(long, env = "SUKID_SAVE")]
    save: Option<PathBuf>,
}

/// How long the ports of a game take to be free for the next one.
const BETWEEN_GAMES: Duration = Duration::from_secs(1);
/// The towns laid over a journey's stations, built in: the server's image ships its binary alone.
const TOWNS: [&[u8]; 2] = [
    include_bytes!("../../shared/maps/kedrovy.sukmap"),
    include_bytes!("../../shared/maps/mall.sukmap"),
];

fn day_minutes(text: &str) -> Result<f32, String> {
    let minutes: f32 = text.parse().map_err(|_| "not a number".to_string())?;
    (0.1..=1440.0)
        .contains(&minutes)
        .then_some(minutes)
        .ok_or_else(|| "between 0.1 and 1440 minutes".to_string())
}

/// The map of a new game.
fn new_map(cli: &Cli, seed: u64) -> Result<MapPack, PackError> {
    if let Some(path) = &cli.map {
        return MapPack::load(path);
    }
    info!("A new journey starts, from the seed {seed}");
    let towns: Vec<_> = (TOWNS.into_iter().map(MapPack::from_bytes)).collect::<Result<_, _>>()?;
    Ok(generate_under(seed, &NetworkParams::JOURNEY, &towns).1)
}

fn main() -> AppExit {
    let mut cli = Cli::parse();
    let console = ConsolePlugin::default();
    let mut is_first = true;
    loop {
        let exit = play(&cli, console.clone(), is_first);
        if exit != AppExit::from_code(NEW_GAME) {
            return exit;
        }
        is_first = false;
        // The next journey is another one.
        cli.seed = None;
        std::thread::sleep(BETWEEN_GAMES);
    }
}

/// Runs a game until the server stops, or it is over.
fn play(cli: &Cli, console: ConsolePlugin, is_first: bool) -> AppExit {
    let mut app = App::new();
    // A failing system must not take the whole server (and every player) down.
    app.set_error_handler(bevy::ecs::error::error);
    app.add_plugins((
        // Run the main loop at the tick rate instead of spinning a CPU core.
        MinimalPlugins.set(ScheduleRunnerPlugin::run_loop(TICK_DURATION)),
        StatesPlugin,
        TerminalCtrlCHandlerPlugin,
    ));
    // The log is the process's: the games after the first find it there.
    if is_first {
        app.add_plugins(LogPlugin {
            // `lightyear_debug` traces are very verbose, and include events clients can trigger.
            // Anyone could flood the log through the other two: the UDP endpoint logs every new
            // address (its errors still show), and netcode warns about every malformed packet
            // (`netcode_log` reports those, at a bounded rate).
            filter: "info,lightyear_debug=off,lightyear_udp::endpoint=error,\
                     lightyear_netcode::error=error"
                .into(),
            ..default()
        });
    }
    let private_key = match ServerSettings::private_key_from_env() {
        Ok(key) => key,
        Err(error) => {
            error!("{error}");
            return AppExit::error();
        }
    };
    let new = || new_map(cli, cli.seed.unwrap_or_else(rand::random));
    // A map someone tries isn't their game.
    let folder = (cli.save.clone()).or_else(|| cli.map.is_none().then(|| "save".into()));
    let opened = match folder {
        Some(folder) => {
            info!("The game is saved in {}", folder.display());
            Save::open(folder, new).map(|(save, pack)| (Some(save), pack))
        }
        None => new()
            .map(|pack| (None, pack))
            .map_err(std::io::Error::other),
    };
    let (save, MapPack { map, assets }) = match opened {
        Ok(opened) => opened,
        Err(error) => {
            error!("{error}");
            return AppExit::error();
        }
    };
    app.add_plugins(ServerPlugin {
        settings: ServerSettings {
            bind: cli.bind,
            max_players: cli.max_players,
            name: cli.name.clone(),
            discovery: (!cli.no_lan).then(|| SocketAddr::new(cli.bind.ip(), DISCOVERY_PORT)),
            private_key,
            npcs: cli.npcs.clone(),
            map,
            assets,
            day_seconds: cli.day_minutes * 60.0,
            save,
        },
    })
    .add_plugins(console)
    .run()
}
