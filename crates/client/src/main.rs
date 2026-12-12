use bevy::asset::AssetPlugin;
use bevy::diagnostic::{EntityCountDiagnosticsPlugin, LogDiagnosticsPlugin};
use bevy::log::LogPlugin;
use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::diagnostic::RenderDiagnosticsPlugin;
use bevy::render::settings::{WgpuFeatures, WgpuSettings};
use clap::{Parser, ValueEnum};
use lightyear::prelude::LinkConditionerConfig;
use sukid_client::assets;
use sukid_client::connection::ServerAddress;
use sukid_client::frame_report::FrameReportPlugin;
use sukid_client::{ClientNetworkPlugin, ClientPlugin};
use sukid_shared::config::DEFAULT_PORT;

/// Sukid game client.
#[derive(Parser, Debug)]
#[command(version)]
struct Cli {
    /// Server host name or IP address, proposed in the menu.
    #[arg(long, default_value = "127.0.0.1")]
    host: String,

    /// Server port, proposed in the menu.
    #[arg(long, default_value_t = DEFAULT_PORT)]
    port: u16,

    /// Join the server right away instead of waiting in the menu.
    #[arg(long)]
    connect: bool,

    /// Simulate degraded network conditions on received packets, to test the netcode.
    #[arg(long, value_enum)]
    simulate_network: Option<NetworkConditions>,

    /// Log every few seconds how long frames take, to find out what slows the game down on a
    /// machine. `passes` also times each render pass on the CPU and the GPU, which costs frames.
    #[arg(long, value_enum, num_args = 0..=1, default_missing_value = "frames")]
    diagnostics: Option<Diagnostics>,
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq)]
enum Diagnostics {
    Frames,
    Passes,
}

#[derive(ValueEnum, Clone, Copy, Debug)]
enum NetworkConditions {
    Good,
    Average,
    Poor,
}

impl From<NetworkConditions> for LinkConditionerConfig {
    fn from(conditions: NetworkConditions) -> Self {
        match conditions {
            NetworkConditions::Good => Self::good_condition(),
            NetworkConditions::Average => Self::average_condition(),
            NetworkConditions::Poor => Self::poor_condition(),
        }
    }
}

fn main() -> AppExit {
    let cli = Cli::parse();
    let assets = match assets::directory() {
        Ok(assets) => assets,
        Err(error) => {
            eprintln!("error: {error}");
            return AppExit::error();
        }
    };
    let mut app = App::new();
    app
        // Log failing systems instead of crashing the game.
        .set_error_handler(bevy::ecs::error::error)
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Sukid".into(),
                        ..default()
                    }),
                    ..default()
                })
                .set(RenderPlugin {
                    render_creation: WgpuSettings {
                        // Bevy requests every feature the adapter advertises. Mesa's NVK
                        // advertises cooperative matrices but cannot enable them, which
                        // makes `vkCreateDevice` fail and the client panic at startup.
                        // The game does not use them.
                        disabled_features: Some(WgpuFeatures::EXPERIMENTAL_COOPERATIVE_MATRIX),
                        ..default()
                    }
                    .into(),
                    ..default()
                })
                .set(AssetPlugin {
                    file_path: assets.to_string_lossy().into_owned(),
                    ..default()
                })
                .set(LogPlugin {
                    filter: format!("{},lightyear_debug=off", bevy::log::DEFAULT_FILTER),
                    ..default()
                }),
        )
        .add_plugins(ClientPlugin {
            network: ClientNetworkPlugin {
                server: ServerAddress {
                    host: cli.host,
                    port: cli.port,
                },
                link_conditions: cli.simulate_network.map(Into::into),
            },
            auto_connect: cli.connect,
        });
    if cli.diagnostics.is_some() {
        app.add_plugins(FrameReportPlugin);
    }
    if cli.diagnostics == Some(Diagnostics::Passes) {
        app.add_plugins((
            LogDiagnosticsPlugin::default(),
            RenderDiagnosticsPlugin,
            EntityCountDiagnosticsPlugin::default(),
        ));
    }
    app.run()
}
