//! The main menu: choose a name and a server, and join it.
//!
//! Servers are found in one of two sections, side by side as tabs: the local network, where they
//! answer on their own (see [`crate::discovery`]), and a direct connection, by address and port.
//! Settings and Quit are below them: they're about the game, not one server.

use crate::AppState;
use crate::connection::{ConnectionStatus, JoinServer, LeaveServer, ServerAddress};
use crate::discovery::{LanServer, LanServers};
use crate::host_help::{self, HostHelp};
use crate::settings::{SaveSettings, Settings};
use crate::settings_menu::{self, CoveredBySettings, SettingsMenu};
use crate::ui::{self, palette};
use bevy::input::keyboard::KeyboardInput;
use bevy::input_focus::tab_navigation::{TabGroup, TabIndex};
use bevy::input_focus::{AutoFocus, FocusCause, FocusedInput, InputFocus, InputFocusVisible};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::text::{EditableText, EditableTextFilter, LineHeight};
use bevy::ui::InteractionDisabled;
use bevy::ui_widgets::{Activate, Button, SelectedTab, ValueChange, observe};
use sukid_shared::names::{MAX_NAME_CHARS, PlayerName};

/// Longest possible DNS name.
const MAX_HOST_LEN: usize = 253;
/// The height of a section, whatever it shows: the menu doesn't change size when switching, and
/// the list of servers scrolls in it.
const SECTION_HEIGHT: f32 = 150.0;
/// The picture behind the menu, a view of the game: `cargo run -p sukid_client --example play` takes
/// it from `tools/title.ron`. As tall as the game's own picture, it is never stretched.
const BACKDROP: &str = "textures/title.png";

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<FormError>()
        .init_resource::<CurrentSection>();
    app.add_systems(
        OnEnter(AppState::Menu),
        (spawn_menu, focus_first_field).chain(),
    );
    app.add_systems(
        Update,
        (
            update_status_text,
            update_join_button,
            update_lan_list,
            show_section,
            (switch_section, cancel_on_escape).run_if(in_state(SettingsMenu::Closed)),
        )
            .run_if(in_state(AppState::Menu)),
    );
    app.add_observer(submit);
}

/// A way of finding a server.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Section {
    /// The servers answering on the local network.
    #[default]
    LocalNetwork,
    /// A server reached by its address.
    Direct,
}

impl Section {
    const ALL: [Self; 2] = [Self::LocalNetwork, Self::Direct];

    fn label(self) -> &'static str {
        match self {
            Self::LocalNetwork => "Local network",
            Self::Direct => "Direct connect",
        }
    }
}

/// The section shown, kept while the game runs so that the menu reopens where it was left.
#[derive(Resource, Default, PartialEq)]
struct CurrentSection(Section);

#[derive(Component, Clone, Copy)]
struct SectionTab(Section);

/// What a section shows, hidden while another one is chosen.
#[derive(Component, Clone, Copy)]
struct SectionContent(Section);

#[derive(Component)]
struct NameInput;

#[derive(Component)]
struct HostInput;

#[derive(Component)]
struct PortInput;

#[derive(Component)]
struct JoinButton;

#[derive(Component)]
struct StatusText;

/// The column listing the servers found on the local network.
#[derive(Component)]
struct LanList;

/// Submits the form: requested by the Join button, or by pressing Enter in a field.
#[derive(Event)]
struct Submit;

/// Why the form couldn't be submitted, if it couldn't.
#[derive(Resource, Default)]
struct FormError(Option<String>);

fn spawn_menu(
    mut commands: Commands,
    assets: Res<AssetServer>,
    server: Res<ServerAddress>,
    settings: Res<Settings>,
    section: Res<CurrentSection>,
    mut form_error: ResMut<FormError>,
) {
    form_error.0 = None;
    // On its own: it stays behind the settings, which hide the menu. The menu's ink covers what a
    // picture as tall as the screen leaves bare on the left of a wide one.
    commands.spawn((
        Name::new("Backdrop"),
        DespawnOnExit(AppState::Menu),
        Node {
            justify_content: JustifyContent::End,
            overflow: Overflow::clip(),
            ..ui::screen()
        },
        GlobalZIndex(-1),
        BackgroundColor(palette::INK),
        children![(
            ImageNode::new(assets.load(BACKDROP)),
            Node {
                height: percent(100),
                aspect_ratio: Some(16.0 / 9.0),
                flex_shrink: 0.0,
                ..default()
            },
        )],
    ));
    let screen = commands
        .spawn((
            DespawnOnExit(AppState::Menu),
            ui::screen(),
            TabGroup::new(0),
            CoveredBySettings,
            observe(submit_on_enter),
        ))
        .id();
    let panel = commands
        .spawn((
            ChildOf(screen),
            ui::sheet(),
            children![
                (
                    Text::new("SUKID"),
                    TextFont::from_font_size(62.0).with_font(ui::DISPLAY_FONT),
                    TextColor(palette::TEXT),
                    LineHeight::RelativeToFont(1.1),
                ),
                ui::caption("Your name"),
                (
                    ui::text_input(&settings.name, MAX_NAME_CHARS),
                    EditableTextFilter::new(PlayerName::allows),
                    NameInput,
                ),
            ],
        ))
        .id();
    let tabs = commands
        .spawn((ChildOf(panel), ui::tab_list(), observe(on_section_selected)))
        .id();
    for candidate in Section::ALL {
        let tab = commands
            .spawn((
                ChildOf(tabs),
                ui::tab(candidate.label()),
                SectionTab(candidate),
            ))
            .id();
        if candidate == section.0 {
            commands.entity(tabs).insert(SelectedTab(Some(tab)));
        }
    }
    commands.spawn((
        ChildOf(panel),
        SectionContent(Section::LocalNetwork),
        section_node(),
        children![
            (
                Node {
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                },
                children![
                    ui::caption("Servers on your local network"),
                    host_help::help_button(),
                ],
            ),
            (
                Node {
                    flex_direction: FlexDirection::Column,
                    flex_grow: 1.0,
                    // Lets the list scroll rather than push the menu.
                    min_height: px(0),
                    ..default()
                },
                BackgroundColor(palette::FIELD),
                children![(LanList, ui::scroll_area())],
            ),
        ],
    ));
    commands.spawn((
        ChildOf(panel),
        SectionContent(Section::Direct),
        section_node(),
        children![
            ui::caption("Server address"),
            (
                ui::text_input(&server.host, MAX_HOST_LEN),
                EditableTextFilter::new(|c| !c.is_whitespace() && !c.is_control()),
                HostInput,
            ),
            ui::caption("Port"),
            (
                ui::text_input(&server.port.to_string(), 5),
                EditableTextFilter::new(|c| c.is_ascii_digit()),
                PortInput,
            ),
            (ui::button("Join"), JoinButton, observe(on_join_button)),
        ],
    ));
    commands.spawn((
        ChildOf(panel),
        children![
            (ui::caption(""), StatusText),
            (
                ui::secondary_button("Settings"),
                observe(
                    |_: On<Activate>, next_state: ResMut<NextState<SettingsMenu>>| {
                        settings_menu::open(next_state);
                    }
                ),
            ),
            (
                ui::secondary_button("Quit"),
                observe(|_: On<Activate>, mut exit: MessageWriter<AppExit>| {
                    exit.write(AppExit::Success);
                }),
            ),
        ],
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(5),
            ..default()
        },
    ));
}

/// The box of a section: as tall as any other.
fn section_node() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(5),
        height: px(SECTION_HEIGHT),
        ..default()
    }
}

/// A tab was chosen, with the mouse, Enter, or the arrows.
fn on_section_selected(
    change: On<ValueChange<Option<Entity>>>,
    tabs: Query<&SectionTab>,
    mut section: ResMut<CurrentSection>,
    mut commands: Commands,
) {
    let Some(tab) = change.value else {
        return;
    };
    let Ok(&SectionTab(selected)) = tabs.get(tab) else {
        return;
    };
    commands
        .entity(change.source)
        .insert(SelectedTab(Some(tab)));
    section.set_if_neq(CurrentSection(selected));
}

/// Shows the chosen section and hides the other: hidden widgets take no focus.
fn show_section(
    section: Res<CurrentSection>,
    mut contents: Query<(Ref<SectionContent>, &mut Node, &mut Visibility)>,
) {
    for (content, mut node, mut visibility) in &mut contents {
        if !section.is_changed() && !content.is_added() {
            continue;
        }
        let shown = content.0 == section.0;
        let (display, wanted) = if shown {
            (Display::Flex, Visibility::Inherited)
        } else {
            (Display::None, Visibility::Hidden)
        };
        node.display = display;
        visibility.set_if_neq(wanted);
    }
}

/// Page Up and Page Down (the shoulder buttons of a gamepad) go to the other section, as in the
/// settings.
fn switch_section(
    keys: Res<ButtonInput<KeyCode>>,
    help: Query<(), With<HostHelp>>,
    tabs: Query<(Entity, &SectionTab, &ChildOf)>,
    section: Res<CurrentSection>,
    mut focus: ResMut<InputFocus>,
    mut visible: ResMut<InputFocusVisible>,
    mut commands: Commands,
) {
    let step = isize::from(keys.just_pressed(KeyCode::PageDown))
        - isize::from(keys.just_pressed(KeyCode::PageUp));
    if step == 0 || !help.is_empty() {
        return;
    }
    let count = Section::ALL.len() as isize;
    let current = Section::ALL
        .iter()
        .position(|candidate| *candidate == section.0)
        .unwrap_or_default() as isize;
    let wanted = Section::ALL[(current + step).rem_euclid(count) as usize];
    let Some((tab, _, list)) = tabs.iter().find(|(_, tab, _)| tab.0 == wanted) else {
        return;
    };
    // As if the tab had been clicked; the focus follows, as what had it may be hidden now.
    commands.trigger(ValueChange {
        source: list.parent(),
        value: Some(tab),
        is_final: true,
    });
    focus.set(tab, FocusCause::Navigated);
    visible.0 = true;
}

/// Escape (or the gamepad's back button) gives up joining.
fn cancel_on_escape(
    keys: Res<ButtonInput<KeyCode>>,
    status: Res<ConnectionStatus>,
    help: Query<(), With<HostHelp>>,
    mut commands: Commands,
) {
    if keys.just_pressed(KeyCode::Escape) && status.is_active() && help.is_empty() {
        commands.trigger(LeaveServer);
    }
}

/// Fills the LAN panel with one row per server, when the list changes (or the menu opens).
fn update_lan_list(
    servers: Res<LanServers>,
    list: Single<(Entity, Ref<LanList>)>,
    mut commands: Commands,
) {
    let (list, marker) = list.into_inner();
    if !servers.is_changed() && !marker.is_added() {
        return;
    }
    let mut list = commands.entity(list);
    list.despawn_children();
    if servers.0.is_empty() {
        list.with_child(ui::caption("Searching\u{2026}"));
        return;
    }
    list.with_children(|list| {
        for server in &servers.0 {
            let row = list.spawn(lan_row(server)).id();
            if !server.compatible {
                list.commands().entity(row).insert(InteractionDisabled);
            }
        }
    });
}

/// A button for a server: its name and players on a line, its address below. Servers of another
/// version are greyed out and can't be joined.
fn lan_row(server: &LanServer) -> impl Bundle {
    let (color, players) = if server.compatible {
        (
            palette::TEXT,
            format!("{}/{}", server.players, server.max_players),
        )
    } else {
        (palette::TEXT_MUTED, "Other version".to_owned())
    };
    let addr = server.addr;
    let compatible = server.compatible;
    (
        Button,
        ui::ButtonStyle::Field,
        Hovered::default(),
        TabIndex(0),
        ui::focus_ring(),
        Node {
            flex_direction: FlexDirection::Column,
            padding: UiRect::axes(px(8), px(2)),
            border: px(1).all(),
            ..default()
        },
        ui::flat(palette::FIELD, palette::LINE),
        children![
            (
                Node {
                    justify_content: JustifyContent::SpaceBetween,
                    column_gap: px(8),
                    ..default()
                },
                children![
                    (
                        Text::new(server.name.clone()),
                        TextFont::from_font_size(15.0),
                        TextColor(color),
                    ),
                    (
                        Text::new(players),
                        TextFont::from_font_size(14.0),
                        TextColor(palette::TEXT_MUTED),
                    ),
                ],
            ),
            (
                Text::new(addr.to_string()),
                TextFont::from_font_size(12.0),
                TextColor(palette::TEXT_MUTED),
            ),
        ],
        observe(
            move |_: On<Activate>,
                  mut host: Single<&mut EditableText, (With<HostInput>, Without<PortInput>)>,
                  mut port: Single<&mut EditableText, (With<PortInput>, Without<HostInput>)>,
                  mut commands: Commands| {
                if compatible {
                    host.editor_mut().set_text(&addr.ip().to_string());
                    port.editor_mut().set_text(&addr.port().to_string());
                    commands.trigger(Submit);
                }
            },
        ),
    )
}

/// The first time, the name is what's missing; then, the server most likely changes: its address,
/// or which one of the local network.
fn focus_first_field(
    settings: Res<Settings>,
    section: Res<CurrentSection>,
    name: Single<Entity, With<NameInput>>,
    host: Single<Entity, With<HostInput>>,
    tabs: Query<(Entity, &SectionTab)>,
    mut commands: Commands,
) {
    let tab = tabs
        .iter()
        .find(|(_, tab)| tab.0 == section.0)
        .map(|(tab, _)| tab);
    let field = match (settings.name.is_empty(), section.0, tab) {
        (true, ..) => *name,
        (false, Section::Direct, _) | (false, _, None) => *host,
        (false, Section::LocalNetwork, Some(tab)) => tab,
    };
    commands.entity(field).insert(AutoFocus);
}

fn on_join_button(_: On<Activate>, status: Res<ConnectionStatus>, mut commands: Commands) {
    if status.is_active() {
        commands.trigger(LeaveServer);
    } else {
        commands.trigger(Submit);
    }
}

/// Enter in a text field submits the form (buttons handle Enter themselves).
fn submit_on_enter(mut input: On<FocusedInput<KeyboardInput>>, mut commands: Commands) {
    let key = &input.input;
    if key.state.is_pressed()
        && !key.repeat
        && matches!(key.key_code, KeyCode::Enter | KeyCode::NumpadEnter)
    {
        input.propagate(false);
        commands.trigger(Submit);
    }
}

fn submit(
    _: On<Submit>,
    status: Res<ConnectionStatus>,
    name: Single<&EditableText, With<NameInput>>,
    host: Single<&EditableText, With<HostInput>>,
    port: Single<&EditableText, With<PortInput>>,
    mut settings: ResMut<Settings>,
    mut form_error: ResMut<FormError>,
    mut commands: Commands,
) {
    if status.is_active() {
        return;
    }
    let name = match PlayerName::new(&name.value().to_string()) {
        Ok(name) => name,
        Err(error) => {
            form_error.0 = Some(error.to_string());
            return;
        }
    };
    match parse_server_address(&host.value().to_string(), &port.value().to_string()) {
        Ok(server) => {
            form_error.0 = None;
            if settings.name != name.as_str() {
                settings.name = name.to_string();
                commands.trigger(SaveSettings);
            }
            commands.trigger(JoinServer { server, name });
        }
        Err(error) => form_error.0 = Some(error.to_owned()),
    }
}

fn parse_server_address(host: &str, port: &str) -> Result<ServerAddress, &'static str> {
    let host = host.trim();
    if host.is_empty() {
        return Err("Enter the address of the server.");
    }
    let port = port
        .trim()
        .parse()
        .ok()
        .filter(|&port| port != 0)
        .ok_or("The port must be a number between 1 and 65535.")?;
    Ok(ServerAddress {
        host: host.to_owned(),
        port,
    })
}

fn update_status_text(
    status: Res<ConnectionStatus>,
    form_error: Res<FormError>,
    text: Single<(&mut Text, &mut TextColor), With<StatusText>>,
) {
    let (message, color) = match (&form_error.0, &*status) {
        (Some(error), _) | (None, ConnectionStatus::Failed(error)) => {
            (error.as_str(), palette::ERROR)
        }
        (None, ConnectionStatus::Idle) => ("", palette::TEXT_MUTED),
        (None, ConnectionStatus::RequestingToken) => {
            ("Contacting the server…", palette::TEXT_MUTED)
        }
        (None, ConnectionStatus::Connecting) => ("Connecting…", palette::TEXT_MUTED),
        (None, ConnectionStatus::Connected) => ("Connected", palette::TEXT_MUTED),
        (None, ConnectionStatus::Rejoining) => ("Joining again…", palette::TEXT_MUTED),
    };
    let (mut text, mut text_color) = text.into_inner();
    if text.0 != message {
        text.0 = message.to_owned();
    }
    text_color.set_if_neq(TextColor(color));
}

fn update_join_button(
    status: Res<ConnectionStatus>,
    button: Single<&Children, With<JoinButton>>,
    mut texts: Query<&mut Text>,
) {
    let label = if status.is_active() { "Cancel" } else { "Join" };
    for child in button.iter() {
        if let Ok(mut text) = texts.get_mut(child)
            && text.0 != label
        {
            text.0 = label.to_owned();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_addresses() {
        let server = parse_server_address(" example.com ", "7777").unwrap();
        assert_eq!(server.host, "example.com");
        assert_eq!(server.port, 7777);
    }

    #[test]
    fn rejects_invalid_addresses() {
        assert!(parse_server_address("", "7777").is_err());
        assert!(parse_server_address("localhost", "0").is_err());
        assert!(parse_server_address("localhost", "65536").is_err());
        assert!(parse_server_address("localhost", "").is_err());
    }
}
