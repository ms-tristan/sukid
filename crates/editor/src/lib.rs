//! The Sukid map editor.
//!
//! It places what the game's code already defines, and shapes the terrain: buildings, scenery,
//! props, items, supplies, creatures and the places players appear. It creates no logic of its
//! own. What it saves is a [`Map`](sukid_shared::map::Map) in RON, the very file the server loads
//! (`server --map`).
//!
//! The world is drawn by the game's own scenery (the client's `scene` module), so what is on
//! screen is what players will see. The tools work on a [`Document`](document::Document), which
//! remembers what the map was before each change.

pub mod brush;
mod camera;
pub mod catalog;
pub mod document;
pub mod files;
pub mod footprint;
mod gizmo;
mod interaction;
mod overlay;
pub mod picking;
pub mod state;
mod sync;
mod ui;
pub mod validate;

use bevy::prelude::*;
use document::Document;

/// Adds the editor's tools and interface. The app needs the game's `ScenePlugin` and an egui
/// plugin.
#[derive(Clone)]
pub struct EditorPlugin {
    pub document: Document,
}

impl Plugin for EditorPlugin {
    fn build(&self, app: &mut App) {
        // Egui would pick the first camera that spawns: the editor's camera says so itself.
        app.insert_resource(bevy_egui::EguiGlobalSettings {
            auto_create_primary_context: false,
            ..default()
        });
        app.insert_resource(self.document.map.clone());
        app.insert_resource(self.document.clone());
        app.insert_resource(state::Tool::Select)
            .init_resource::<document::Clipboard>()
            .insert_resource(sukid_shared::pack::MapAssets(self.document.assets.clone()))
            .init_resource::<state::Selected>()
            .init_resource::<state::Grid>()
            .init_resource::<state::Cursor>()
            .init_resource::<state::UiState>()
            .init_resource::<state::BrushSettings>()
            .init_resource::<state::Status>()
            .init_resource::<state::Problems>()
            .init_resource::<state::Turn>();
        app.add_plugins((
            camera::plugin,
            gizmo::plugin,
            interaction::plugin,
            sync::plugin,
            overlay::plugin,
            ui::plugin,
        ));
    }
}
