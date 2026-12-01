use bevy::asset::AssetPlugin;
use bevy::log::LogPlugin;
use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::settings::{WgpuFeatures, WgpuSettings};
use bevy_egui::EguiPlugin;
use clap::Parser;
use std::path::PathBuf;
use sukid_client::assets;
use sukid_client::scene::{Air, ScenePlugin};
use sukid_editor::EditorPlugin;
use sukid_editor::document::Document;

/// Sukid map editor.
#[derive(Parser, Debug)]
#[command(version)]
struct Cli {
    /// The map to edit, a RON file (see `crates/shared/maps/`). A name that doesn't exist yet
    /// starts a new map saved there. Without one, a new map starts.
    map: Option<PathBuf>,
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
    let document = match cli.map {
        Some(path) if path.exists() => match Document::open(&path) {
            Ok(document) => document,
            Err(error) => {
                eprintln!("error: {}: {error}", path.display());
                return AppExit::error();
            }
        },
        Some(path) => {
            let mut document = Document::blank(Vec2::splat(200.0), true);
            document.path = Some(path);
            document
        }
        None => Document::blank(Vec2::splat(200.0), true),
    };
    App::new()
        .set_error_handler(bevy::ecs::error::error)
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Sukid map editor".into(),
                        resolution: (1600, 960).into(),
                        resize_constraints: WindowResizeConstraints {
                            min_width: 900.0,
                            min_height: 560.0,
                            ..default()
                        },
                        ..default()
                    }),
                    // The editor asks first, if there are unsaved changes.
                    close_when_requested: false,
                    ..default()
                })
                .set(RenderPlugin {
                    render_creation: WgpuSettings {
                        // See the client: some drivers advertise what they can't enable.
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
        .add_plugins(EguiPlugin::default())
        .add_plugins(ScenePlugin { air: Air::Clear })
        .add_plugins(EditorPlugin { document })
        .run()
}
