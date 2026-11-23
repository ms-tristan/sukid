//! In-game overlays: controls reminder, network stats and the pause menu.

use super::GameState;
use crate::AppState;
use crate::connection::LeaveServer;
use crate::ui::{self, palette};
use bevy::input_focus::AutoFocus;
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::prelude::*;
use bevy::time::common_conditions::on_timer;
use bevy::ui_widgets::{Activate, observe};
use core::time::Duration;
use lightyear::prelude::client::Client;
use lightyear::prelude::PingManager;
use sukid_shared::protocol::PlayerId;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(OnEnter(AppState::InGame), spawn_hud);
    app.add_systems(OnEnter(GameState::Paused), spawn_pause_menu);
    app.add_systems(
        Update,
        update_network_stats
            .run_if(in_state(AppState::InGame))
            .run_if(on_timer(Duration::from_millis(250))),
    );
}

#[derive(Component)]
struct NetworkStats;

fn spawn_hud(mut commands: Commands) {
    commands.spawn((
        DespawnOnExit(AppState::InGame),
        Node {
            width: percent(100),
            justify_content: JustifyContent::SpaceBetween,
            padding: px(12).all(),
            ..default()
        },
        children![
            ui::caption("WASD: move · Mouse: look · Wheel: zoom · Esc: menu"),
            (ui::caption(""), NetworkStats),
        ],
    ));
}

fn update_network_stats(
    client: Single<&PingManager, With<Client>>,
    players: Query<(), With<PlayerId>>,
    mut text: Single<&mut Text, With<NetworkStats>>,
) {
    text.0 = format!(
        "{} online · {} ms",
        players.iter().count(),
        client.rtt().as_millis()
    );
}

fn spawn_pause_menu(mut commands: Commands) {
    commands.spawn((
        DespawnOnExit(GameState::Paused),
        ui::screen(),
        BackgroundColor(palette::OVERLAY),
        TabGroup::new(0),
        children![(
            ui::panel(),
            children![
                ui::title("Paused"),
                (
                    ui::button("Resume"),
                    AutoFocus,
                    observe(|_: On<Activate>, mut next_state: ResMut<NextState<GameState>>| {
                        next_state.set(GameState::Playing);
                    }),
                ),
                (
                    ui::button("Leave server"),
                    observe(|_: On<Activate>, mut commands: Commands| {
                        commands.trigger(LeaveServer);
                    }),
                ),
            ],
        )],
    ));
}
