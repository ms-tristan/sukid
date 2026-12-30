//! In-game overlays: the player's health, performance and network stats, and the pause menu.
//!
//! What the player reads at a glance is in the picture's bottom corners, on plates of ink of the same
//! height: health on the left, over the player's battery, with the chat over them, and on the right what is in hand, over the
//! slots ([`super::ammo_counter`], [`super::hotbar`]). The top is the world's, but for the stats.

use super::GameState;
use super::hotbar::SLOT_SIZE;
use crate::AppState;
use crate::connection::LeaveServer;
use crate::settings::{HudSettings, Settings};
use crate::settings_menu::{self, CoveredBySettings, SettingsMenu};
use crate::ui::{self, BackButton, DISPLAY_FONT, palette};
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::input_focus::AutoFocus;
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::prelude::*;
use bevy::time::common_conditions::on_timer;
use bevy::ui_widgets::{Activate, observe};
use core::time::Duration;
use lightyear::prelude::client::Client;
use lightyear::prelude::{Controlled, PingManager};
use sukid_shared::battery::{self, Power};
use sukid_shared::protocol::{Health, PlayerId};

pub(super) fn plugin(app: &mut App) {
    app.add_systems(OnEnter(AppState::InGame), spawn_hud);
    app.add_systems(OnEnter(GameState::Paused), (spawn_pause_menu, hide_hud));
    app.add_systems(OnExit(GameState::Paused), show_hud);
    app.add_systems(
        Update,
        update_stats.run_if(in_state(AppState::InGame)).run_if(
            // Refreshing a few times per second keeps the numbers readable.
            on_timer(Duration::from_millis(250)).or_else(resource_changed::<Settings>),
        ),
    );
    app.add_systems(
        Update,
        (update_health, update_power).run_if(in_state(AppState::InGame)),
    );
}

#[derive(Component)]
struct Stats;

/// A part of the HUD: gone while the game is paused, whose menus cover it.
#[derive(Component)]
pub(super) struct Hud;

/// How far the HUD stays from the picture's edges, in lines.
pub(super) const MARGIN: f32 = 14.0;
/// The width of the plate the health is on, and of the bar in it.
pub(super) const VITALS_WIDTH: f32 = 160.0;
const BAR_WIDTH: f32 = 106.0;
/// Under this fraction, the health turns red.
const LOW: f32 = 0.3;
/// How long the bar stays lit and outlined once the health stops rising, in seconds: longer than
/// between two sips of a samovar's warmth.
const MENDING: f32 = 1.3;
/// How much of its battery a robot loses a second that something else than its own steps takes, and how long that is
/// shown, in seconds.
const DRUNK: f32 = 0.02;
const DRINKING: f32 = 0.3;
/// How fast what a blow took leaves the bar, in bars per second, and how long it stays first.
const LOSS_SPEED: f32 = 0.5;
const LOSS_STAYS: f32 = 0.4;

/// The figure of the local player's health.
#[derive(Component)]
struct HealthFigure;

/// The local player's life bar.
#[derive(Component)]
struct HealthTrack;

/// Its fill.
#[derive(Component)]
struct HealthBar;

/// The local player's battery, drawn as its cells, which go out one after the other; the first of them
/// last. Hidden while the player has none that drains.
#[derive(Component)]
struct Cells;

#[derive(Component)]
struct Cell(u8);

const CELLS: u8 = 12;

/// What the last blows took of it, which leaves the bar a little later.
#[derive(Component)]
struct HealthLoss;

/// The line around a bar while it fills, whatever fills it, or is drunk.
fn outline(color: Option<Color>) -> Outline {
    Outline::new(px(1), px(1), color.unwrap_or(Color::NONE))
}

fn spawn_hud(mut commands: Commands) {
    let fill = |color: Color| {
        (
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                ..default()
            },
            BackgroundColor(color),
        )
    };
    commands.spawn((
        Name::new("Health"),
        Hud,
        DespawnOnExit(AppState::InGame),
        Node {
            position_type: PositionType::Absolute,
            left: px(MARGIN),
            bottom: px(MARGIN),
            width: px(VITALS_WIDTH),
            height: px(SLOT_SIZE),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            padding: UiRect::horizontal(px(10)),
            ..default()
        },
        BackgroundColor(palette::PLATE),
        children![
            (
                HealthFigure,
                Text::default(),
                TextFont::from_font_size(20.0).with_font(DISPLAY_FONT),
                TextColor(palette::TEXT),
            ),
            (
                Node {
                    width: px(BAR_WIDTH),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(5),
                    ..default()
                },
                children![
                    (
                        HealthTrack,
                        outline(None),
                        Node {
                            width: percent(100),
                            height: px(5),
                            ..default()
                        },
                        BackgroundColor(palette::FIELD_HOVERED),
                        children![
                            (HealthLoss, fill(palette::ERROR)),
                            (HealthBar, fill(palette::TEXT)),
                        ],
                    ),
                    (
                        Cells,
                        outline(None),
                        Node {
                            height: px(4),
                            column_gap: px(2),
                            display: Display::None,
                            ..default()
                        },
                        Children::spawn(SpawnIter((0..CELLS).map(|cell| {
                            (
                                Cell(cell),
                                Node {
                                    flex_grow: 1.0,
                                    ..default()
                                },
                                BackgroundColor(palette::FIELD_HOVERED),
                            )
                        }))),
                    ),
                ],
            ),
        ],
    ));
    commands.spawn((
        Name::new("Stats"),
        Hud,
        DespawnOnExit(AppState::InGame),
        Stats,
        Text::default(),
        TextFont::from_font_size(11.0),
        TextColor(palette::TEXT_MUTED),
        BackgroundColor(palette::PLATE),
        Node {
            position_type: PositionType::Absolute,
            right: px(MARGIN),
            top: px(8),
            padding: UiRect::horizontal(px(5)),
            display: Display::None,
            ..default()
        },
    ));
}

fn hide_hud(mut parts: Query<&mut Visibility, With<Hud>>) {
    for mut part in &mut parts {
        *part = Visibility::Hidden;
    }
}

fn show_hud(mut parts: Query<&mut Visibility, With<Hud>>) {
    for mut part in &mut parts {
        *part = Visibility::Inherited;
    }
}

fn update_stats(
    settings: Res<Settings>,
    diagnostics: Res<DiagnosticsStore>,
    client: Single<&PingManager, With<Client>>,
    players: Query<(), With<PlayerId>>,
    stats: Single<(&mut Text, &mut Node), With<Stats>>,
) {
    let fps = diagnostics
        .get(&FrameTimeDiagnosticsPlugin::FPS)
        .and_then(|fps| fps.smoothed());
    let shown = format_stats(&settings.hud, fps, players.iter().count(), client.rtt());
    let (mut text, mut node) = stats.into_inner();
    if text.0 != shown {
        // Without its plate either, when nothing is shown.
        node.display = if shown.is_empty() {
            Display::None
        } else {
            Display::Flex
        };
        text.0 = shown;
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

fn update_health(
    time: Res<Time>,
    player: Query<&Health, (With<PlayerId>, With<Controlled>)>,
    mut bar: Single<(&mut Node, &mut BackgroundColor), (With<HealthBar>, Without<HealthLoss>)>,
    mut loss: Single<&mut Node, (With<HealthLoss>, Without<HealthBar>)>,
    mut track: Single<&mut Outline, With<HealthTrack>>,
    mut figure: Single<(&mut Text, &mut TextColor), With<HealthFigure>>,
    mut last: Local<f32>,
    // How long the health is still shown as rising, and what the bar has left to lose: how much it
    // still shows, and in how long that starts to leave.
    mut mending: Local<f32>,
    mut lost: Local<(f32, f32)>,
) {
    let Ok(health) = player.single() else {
        return;
    };
    let left = health.fraction().clamp(0.0, 1.0);
    let was = core::mem::replace(&mut *last, left);
    *mending = match left > was && was > 0.0 {
        true => MENDING,
        false => *mending - time.delta_secs(),
    };
    if left < was {
        lost.1 = LOSS_STAYS;
    }
    lost.1 -= time.delta_secs();
    if lost.1 <= 0.0 {
        lost.0 -= LOSS_SPEED * time.delta_secs();
    }
    lost.0 = lost.0.max(left);
    track.set_if_neq(outline((*mending > 0.0).then_some(palette::ACCENT)));
    let color = if *mending > 0.0 {
        palette::ACCENT
    } else if left < LOW {
        palette::ERROR
    } else {
        palette::TEXT
    };
    let (bar, fill) = &mut *bar;
    fill.set_if_neq(BackgroundColor(color));
    fill_to(bar, left);
    fill_to(&mut loss, lost.0);
    let (text, ink) = &mut *figure;
    ink.set_if_neq(TextColor(color));
    // Rounded up: nobody alive is at 0.
    let points = format!("{:.0}", (100.0 * left).ceil());
    if text.0 != points {
        text.0 = points;
    }
}

fn update_power(
    time: Res<Time>,
    player: Query<&Power, (With<PlayerId>, With<Controlled>)>,
    row: Single<(&mut Node, &mut Outline), With<Cells>>,
    mut cells: Query<(&Cell, &mut BackgroundColor)>,
    mut last: Local<f32>,
    // How long it is still shown as charging: longer than between two steps of it.
    mut charging: Local<f32>,
    // The same as something drinks it, and how long ago it last went down.
    (mut drunk, mut since): (Local<f32>, Local<f32>),
) {
    let (mut row, mut line) = row.into_inner();
    let power = player.single().ok();
    let display = match power {
        Some(_) => Display::Flex,
        None => Display::None,
    };
    if row.display != display {
        row.display = display;
    }
    let Some(&Power(left)) = power else {
        return;
    };
    let was = core::mem::replace(&mut *last, left);
    *charging = match left > was && was > 0.0 {
        true => MENDING,
        false => *charging - time.delta_secs(),
    };
    *since += time.delta_secs();
    *drunk -= time.delta_secs();
    if left < was {
        if was - left > DRUNK * *since {
            *drunk = DRINKING;
        }
        *since = 0.0;
    }
    line.set_if_neq(outline(if *charging > 0.0 {
        Some(palette::ACCENT)
    } else {
        (*drunk > 0.0).then_some(palette::ERROR)
    }));
    let lit = if *charging > 0.0 {
        palette::ACCENT
    } else if left < battery::LOW {
        palette::ERROR
    } else {
        palette::TEXT
    };
    for (cell, mut color) in &mut cells {
        let is_lit = left * f32::from(CELLS) > f32::from(cell.0);
        let shown = if is_lit { lit } else { palette::FIELD_HOVERED };
        color.set_if_neq(BackgroundColor(shown));
    }
}

/// Fills a bar up to a share of it.
fn fill_to(node: &mut Mut<Node>, share: f32) {
    let width = percent(100.0 * share);
    // Writing a node every frame would lay the interface out again every frame.
    if node.width != width {
        node.width = width;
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
            ui::sheet(),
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
