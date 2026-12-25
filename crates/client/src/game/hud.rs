//! In-game overlays: performance and network stats, and the pause menu.

use super::GameState;
use crate::AppState;
use crate::connection::LeaveServer;
use crate::settings::{HudSettings, Settings};
use crate::settings_menu::{self, CoveredBySettings, SettingsMenu};
use crate::ui::{self, BackButton, palette};
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::input_focus::AutoFocus;
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::prelude::*;
use bevy::time::common_conditions::on_timer;
use bevy::ui_widgets::{Activate, observe};
use core::time::Duration;
use lightyear::prelude::client::Client;
use lightyear::prelude::{Controlled, PingManager};
use sukid_shared::protocol::{Health, PlayerId};

pub(super) fn plugin(app: &mut App) {
    app.add_systems(OnEnter(AppState::InGame), spawn_hud);
    app.add_systems(OnEnter(GameState::Paused), spawn_pause_menu);
    app.add_systems(
        Update,
        update_stats.run_if(in_state(AppState::InGame)).run_if(
            // Refreshing a few times per second keeps the numbers readable.
            on_timer(Duration::from_millis(250)).or_else(resource_changed::<Settings>),
        ),
    );
    app.add_systems(Update, update_health_bar.run_if(in_state(AppState::InGame)));
}

#[derive(Component)]
struct Stats;

/// The green fill of the local player's life bar.
#[derive(Component)]
struct HealthBar;

/// What the health bar is in, lit while the player gets its health back.
#[derive(Component)]
struct HealthFrame;

/// How long the bar stays lit once the health stops rising, in seconds: longer than between two sips
/// of a samovar's warmth.
const MENDING: f32 = 1.3;

fn spawn_hud(mut commands: Commands) {
    commands.spawn((
        DespawnOnExit(AppState::InGame),
        Node {
            width: percent(100),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            column_gap: px(8),
            padding: px(10).all(),
            ..default()
        },
        children![
            (
                Node {
                    width: px(130),
                    height: px(12),
                    padding: px(1).all(),
                    border: px(2).all(),
                    ..default()
                },
                ui::sunken(palette::FIELD),
                Outline::new(px(1), px(0), Color::BLACK),
                ui::hard_shadow(2.0),
                HealthFrame,
                children![(
                    Node {
                        width: percent(100),
                        height: percent(100),
                        ..default()
                    },
                    ui::raised(palette::HEALTH).0,
                    HealthBar,
                )],
            ),
            (ui::caption(""), Stats),
        ],
    ));
}

fn update_stats(
    settings: Res<Settings>,
    diagnostics: Res<DiagnosticsStore>,
    client: Single<&PingManager, With<Client>>,
    players: Query<(), With<PlayerId>>,
    mut text: Single<&mut Text, With<Stats>>,
) {
    let fps = diagnostics
        .get(&FrameTimeDiagnosticsPlugin::FPS)
        .and_then(|fps| fps.smoothed());
    let stats = format_stats(&settings.hud, fps, players.iter().count(), client.rtt());
    if text.0 != stats {
        text.0 = stats;
    }
}

/// The stats line, with only the parts the player chose to see.
fn format_stats(hud: &HudSettings, fps: Option<f64>, players: usize, rtt: Duration) -> String {
    let mut parts = Vec::with_capacity(3);
    if hud.show_fps
        && let Some(fps) = fps
    {
        parts.push(format!("{fps:.0} FPS"));
    }
    if hud.show_player_count {
        parts.push(format!("{players} online"));
    }
    if hud.show_latency {
        parts.push(format!("{} ms", rtt.as_millis()));
    }
    parts.join(" · ")
}

fn update_health_bar(
    time: Res<Time>,
    player: Query<&Health, (With<PlayerId>, With<Controlled>)>,
    mut bar: Query<&mut Node, With<HealthBar>>,
    mut frame: Single<&mut Outline, With<HealthFrame>>,
    mut last: Local<f32>,
    mut mending: Local<f32>,
) {
    let Ok(health) = player.single() else {
        return;
    };
    let Ok(mut bar) = bar.single_mut() else {
        return;
    };
    let was = core::mem::replace(&mut *last, health.fraction());
    *mending = match *last > was && was > 0.0 {
        true => MENDING,
        false => *mending - time.delta_secs(),
    };
    let color = if *mending > 0.0 {
        palette::FOCUS_RING
    } else {
        Color::BLACK
    };
    if frame.color != color {
        frame.color = color;
    }
    // Writing the node every frame would lay the interface out again every frame.
    let width = percent(health.fraction().clamp(0.0, 1.0) * 100.0);
    if bar.width != width {
        bar.width = width;
    }
}

fn spawn_pause_menu(mut commands: Commands) {
    commands.spawn((
        DespawnOnExit(GameState::Paused),
        ui::screen(),
        BackgroundColor(palette::OVERLAY),
        TabGroup::new(0),
        CoveredBySettings,
        children![(
            ui::panel(),
            children![
                ui::title("Paused"),
                (
                    ui::button("Resume"),
                    BackButton,
                    AutoFocus,
                    observe(
                        |_: On<Activate>, mut next_state: ResMut<NextState<GameState>>| {
                            next_state.set(GameState::Playing);
                        }
                    ),
                ),
                (
                    ui::secondary_button("Settings"),
                    observe(
                        |_: On<Activate>, next_state: ResMut<NextState<SettingsMenu>>| {
                            settings_menu::open(next_state);
                        }
                    ),
                ),
                (
                    ui::secondary_button("Leave server"),
                    observe(|_: On<Activate>, mut commands: Commands| {
                        commands.trigger(LeaveServer);
                    }),
                ),
            ],
        )],
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_show_only_enabled_parts() {
        let rtt = Duration::from_millis(42);
        let all = HudSettings::default();
        assert_eq!(
            format_stats(&all, Some(59.6), 3, rtt),
            "60 FPS · 3 online · 42 ms"
        );
        // No FPS measurement yet: the rest still shows.
        assert_eq!(format_stats(&all, None, 3, rtt), "3 online · 42 ms");
        let latency_only = HudSettings {
            show_fps: false,
            show_player_count: false,
            ..all
        };
        assert_eq!(format_stats(&latency_only, Some(60.0), 3, rtt), "42 ms");
        let nothing = HudSettings {
            show_latency: false,
            ..latency_only
        };
        assert_eq!(format_stats(&nothing, Some(60.0), 3, rtt), "");
    }
}
