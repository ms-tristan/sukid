//! The list of players, shown while its button is held (Tab, or the gamepad's Select): everyone on
//! the server with its color and how long its messages take to the server and back, the local
//! player marked.
//!
//! The latencies are measured by the server, and replicated with the players ([`Latency`]).

use super::GameState;
use super::players::{name_color, player_color};
use crate::AppState;
use crate::settings::{Action, InputButton, Settings};
use crate::ui::{self, DISPLAY_FONT, palette};
use bevy::picking::Pickable;
use bevy::prelude::*;
use core::time::Duration;
use lightyear::prelude::Controlled;
use sukid_shared::names::PlayerName;
use sukid_shared::protocol::{Latency, PlayerId};

/// How often the list is rewritten while it's shown.
const REFRESH: Duration = Duration::from_millis(500);
/// Beyond this many players, the list takes two columns: it must fit in the 448-line picture.
const SINGLE_COLUMN: usize = 12;
/// The width of a column, in lines of the picture: room for the longest names.
const COLUMN_WIDTH: f32 = 270.0;
/// Latencies up to these are good, then fair; beyond, they're poor (in milliseconds).
const GOOD_LATENCY: u16 = 80;
const FAIR_LATENCY: u16 = 160;
/// The gamepad's button for it, which can't be rebound (like Start, which pauses).
const PAD_BUTTON: InputButton = InputButton::Pad(GamepadButton::Select);

pub(super) fn plugin(app: &mut App) {
    app.add_systems(OnEnter(AppState::InGame), spawn);
    app.add_systems(
        Update,
        (show, refresh).chain().run_if(in_state(AppState::InGame)),
    );
}

#[derive(Component)]
struct PlayerList;

#[derive(Component)]
struct Count;

#[derive(Component)]
struct Rows;

/// A player, as the list shows it.
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    peer: lightyear::prelude::PeerId,
    name: String,
    latency: Option<u16>,
    is_local: bool,
}

fn spawn(mut commands: Commands) {
    commands.spawn((
        Name::new("Player list"),
        DespawnOnExit(AppState::InGame),
        PlayerList,
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            top: px(40),
            justify_content: JustifyContent::Center,
            ..default()
        },
        Visibility::Hidden,
        Pickable::IGNORE,
        children![(
            Node {
                min_width: px(300),
                max_width: percent(96),
                flex_direction: FlexDirection::Column,
                row_gap: px(4),
                padding: UiRect::axes(px(14), px(10)),
                border: px(2).all(),
                ..default()
            },
            BackgroundGradient::from(LinearGradient::to_bottom(vec![
                ColorStop::auto(palette::PANEL_TOP),
                ColorStop::auto(palette::PANEL_BOTTOM),
            ])),
            BorderColor::all(palette::FRAME),
            Outline::new(px(1), px(0), Color::BLACK),
            ui::hard_shadow(5.0),
            children![
                (
                    Node {
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Baseline,
                        column_gap: px(16),
                        ..default()
                    },
                    children![
                        (
                            Text::new("PLAYERS"),
                            TextFont::from_font_size(28.0).with_font(DISPLAY_FONT),
                            TextColor(palette::TITLE),
                            ui::text_shadow(2.0),
                        ),
                        (Count, ui::caption("")),
                    ],
                ),
                (
                    Rows,
                    Node {
                        display: Display::Grid,
                        column_gap: px(10),
                        row_gap: px(2),
                        ..default()
                    },
                ),
            ],
        )],
    ));
}

/// Shows the list while its button is held, during play.
fn show(
    buttons: Res<ButtonInput<InputButton>>,
    settings: Res<Settings>,
    state: Res<State<GameState>>,
    mut list: Single<&mut Visibility, With<PlayerList>>,
) {
    let held =
        settings.bindings.pressed(Action::PlayerList, &buttons) || buttons.pressed(PAD_BUTTON);
    let visibility = if held && *state.get() == GameState::Playing {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    list.set_if_neq(visibility);
}

/// Rewrites the rows when the players or their latencies change, while the list is shown.
fn refresh(
    time: Res<Time>,
    list: Single<&Visibility, With<PlayerList>>,
    players: Query<(&PlayerId, &PlayerName, Option<&Latency>, Has<Controlled>)>,
    rows: Single<(Entity, &mut Node), With<Rows>>,
    mut count: Single<&mut Text, With<Count>>,
    mut shown: Local<Vec<Entry>>,
    mut since: Local<Duration>,
    mut commands: Commands,
) {
    *since += time.delta();
    let opened = shown.is_empty();
    if *list.into_inner() == Visibility::Hidden {
        shown.clear();
        return;
    }
    if !opened && *since < REFRESH {
        return;
    }
    *since = Duration::ZERO;
    let mut entries: Vec<Entry> = players
        .iter()
        .map(|(id, name, latency, is_local)| Entry {
            peer: id.0,
            name: name.as_str().to_owned(),
            latency: latency.map(|latency| latency.0),
            is_local,
        })
        .collect();
    entries.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then(a.peer.to_bits().cmp(&b.peer.to_bits()))
    });
    if *shown == entries {
        return;
    }
    let online = match entries.len() {
        1 => "1 online".to_owned(),
        count => format!("{count} online"),
    };
    if count.0 != online {
        count.0 = online;
    }
    let (rows, mut node) = rows.into_inner();
    let columns = if entries.len() > SINGLE_COLUMN { 2 } else { 1 };
    node.grid_template_columns = vec![RepeatedGridTrack::px(columns, COLUMN_WIDTH)];
    let mut rows = commands.entity(rows);
    rows.despawn_children();
    rows.with_children(|rows| {
        for entry in &entries {
            rows.spawn(row(entry));
        }
    });
    *shown = entries;
}

/// A player's line: its color, its name (and whether it's us), its latency.
fn row(entry: &Entry) -> impl Bundle {
    let (latency, color) = match entry.latency {
        Some(millis) => (format!("{millis} ms"), latency_color(millis)),
        None => ("\u{2014}".to_owned(), palette::TEXT_MUTED),
    };
    let you = if entry.is_local { "YOU" } else { "" };
    (
        Node {
            align_items: AlignItems::Center,
            column_gap: px(6),
            padding: UiRect::axes(px(6), px(1)),
            border: px(1).all(),
            ..default()
        },
        ui::sunken(if entry.is_local {
            palette::FIELD_HOVERED
        } else {
            palette::FIELD
        }),
        children![
            (
                Node {
                    width: px(10),
                    height: px(10),
                    border: px(1).all(),
                    ..default()
                },
                ui::raised(player_color(entry.peer)),
            ),
            (
                Text::new(entry.name.clone()),
                TextFont::from_font_size(15.0),
                TextColor(name_color(entry.peer)),
                TextLayout::no_wrap(),
                Node {
                    flex_grow: 1.0,
                    ..default()
                },
            ),
            (
                Text::new(you),
                TextFont::from_font_size(11.0),
                TextColor(palette::TITLE),
            ),
            (
                Text::new(latency),
                TextFont::from_font_size(14.0),
                TextColor(color),
            ),
        ],
    )
}

fn latency_color(millis: u16) -> Color {
    if millis <= GOOD_LATENCY {
        palette::HEALTH
    } else if millis <= FAIR_LATENCY {
        palette::TITLE
    } else {
        palette::ERROR
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latencies_are_colored_by_how_good_they_are() {
        assert_eq!(latency_color(12), palette::HEALTH);
        assert_eq!(latency_color(GOOD_LATENCY), palette::HEALTH);
        assert_eq!(latency_color(120), palette::TITLE);
        assert_eq!(latency_color(400), palette::ERROR);
    }
}
