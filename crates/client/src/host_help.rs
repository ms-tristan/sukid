//! The "?" of the LAN panel: how to host a game, and what to do when a server doesn't show up.
//!
//! The game only explains, and copies the commands: it never touches a firewall itself. The ports
//! are opened for the time of a game where the system allows it.

use crate::AppState;
use crate::audio::{PlaySound, SoundEffect};
use crate::ui::{self, BackButton, palette};
use bevy::clipboard::Clipboard;
use bevy::input_focus::tab_navigation::{TabGroup, TabIndex};
use bevy::input_focus::{AutoFocus, FocusCause, InputFocus};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, Button, SelectedTab, ValueChange, observe};
use sukid_shared::config::{DEFAULT_PORT as GAME, DISCOVERY_PORT as LAN};

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(Update, close_on_escape.run_if(in_state(AppState::Menu)));
}

/// The systems the help is written for.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum System {
    Windows,
    Linux,
    MacOs,
}

impl System {
    const ALL: [Self; 3] = [Self::Windows, Self::Linux, Self::MacOs];

    /// The system this client runs on: the likeliest one to host.
    fn current() -> Self {
        if cfg!(target_os = "windows") {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Linux
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Windows => "Windows",
            Self::Linux => "Linux",
            Self::MacOs => "macOS",
        }
    }
}

/// A piece of the help, from top to bottom.
#[derive(Debug)]
enum Block {
    Heading(&'static str),
    Text(String),
    /// Typed in a terminal, with a button copying it.
    Command(String),
}

/// What the tab of a system says. The Linux commands go by firewall, not by distribution.
fn page(system: System) -> Vec<Block> {
    use Block::{Command, Heading, Text};
    let ports = format!("UDP {GAME} and {LAN}, and TCP {GAME}");
    let mut page = vec![Heading("1. Start the server")];
    page.extend(match system {
        System::Windows => [
            Text("In PowerShell, in the game's folder:".into()),
            Command(".\\server.exe --name \"My server\"".into()),
        ],
        System::Linux => [
            Text("In a terminal, in the game's folder:".into()),
            Command("./server --name \"My server\"".into()),
        ],
        System::MacOs => [
            Text("There is no macOS download yet. From the game's source code:".into()),
            Command("cargo run --release -p sukid_server -- --name \"My server\"".into()),
        ],
    });
    page.push(Heading("2. Let players in, on the computer that hosts"));
    match system {
        System::Windows => page.extend([
            Text(
                "If Windows asks, allow the server on your network. If it doesn't ask, or the \
                 server stays invisible, run this in PowerShell as administrator:"
                    .into(),
            ),
            Command(format!(
                "New-NetFirewallRule -DisplayName \"Sukid\" -Action Allow \
                 -Protocol UDP -LocalPort {GAME},{LAN}\n\
                 New-NetFirewallRule -DisplayName \"Sukid\" -Action Allow \
                 -Protocol TCP -LocalPort {GAME}"
            )),
            Text("After playing, remove these rules (they stay otherwise):".into()),
            Command("Remove-NetFirewallRule -DisplayName \"Sukid\"".into()),
            Text(
                "If you refused Windows' question, also allow server.exe in Windows Security, \
                 under Firewall, \"Allow an app\": a refusal wins over the rules above."
                    .into(),
            ),
        ]),
        System::Linux => page.extend([
            Text("With firewalld (\"firewall-cmd --state\" says running), for 2 hours:".into()),
            Command(format!(
                "sudo firewall-cmd --add-port={GAME}-{LAN}/udp --timeout=2h\n\
                 sudo firewall-cmd --add-port={GAME}/tcp --timeout=2h"
            )),
            Text("Otherwise, with ufw (Omarchy, Ubuntu) or iptables:".into()),
            Command(iptables_hosting('I')),
            Text("After playing, close them again (a restart does it too):".into()),
            Command(iptables_hosting('D')),
            Text(format!("With another firewall, allow {ports}.")),
        ]),
        System::MacOs => page.push(Text(format!(
            "The firewall is in System Settings, under Network. If it is on, allow incoming \
             connections for the server when macOS asks, or add it in the firewall's options. \
             Another firewall must allow {ports}."
        ))),
    }
    page.push(Heading("A player can't see the server?"));
    page.push(Text(
        "Both computers must be on the same network, and a VPN must allow local network access. \
         Joining by address works without the list: type the host's address in \"Server \
         address\", then Join. To find that address, on the host:"
            .into(),
    ));
    page.push(Command(
        match system {
            System::Windows => "ipconfig",
            System::Linux => "ip -4 addr",
            System::MacOs => "ipconfig getifaddr en0",
        }
        .into(),
    ));
    // Only Linux firewalls commonly drop the answers to a broadcast.
    if system == System::Linux {
        page.extend([
            Text(
                "A player's firewall can also hide servers. On the player's computer, with ufw \
                 or iptables:"
                    .into(),
            ),
            Command(iptables_finding('I')),
            Text("Then, to undo it:".into()),
            Command(iptables_finding('D')),
        ]);
    }
    page
}

/// Opens (`I`, insert) or closes (`D`, delete) what a host needs. These rules are not saved.
fn iptables_hosting(action: char) -> String {
    format!(
        "sudo iptables -{action} INPUT -p udp -m multiport --dports {GAME},{LAN} -j ACCEPT\n\
         sudo iptables -{action} INPUT -p tcp --dport {GAME} -j ACCEPT"
    )
}

/// Same, for the answers a player looking for servers gets from the discovery port.
fn iptables_finding(action: char) -> String {
    format!("sudo iptables -{action} INPUT -p udp --sport {LAN} -j ACCEPT")
}

/// The window over the menu.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct HostHelp {
    /// The button that gets the focus back once it closes.
    return_to: Entity,
}

#[derive(Component)]
struct HelpContent;

/// The "?" opening the help, in the top right corner of its parent.
pub(crate) fn help_button() -> impl Bundle {
    (
        Button,
        ui::ButtonStyle::Secondary,
        Hovered::default(),
        TabIndex(0),
        ui::focus_ring(),
        Node {
            position_type: PositionType::Absolute,
            top: px(8),
            right: px(8),
            width: px(24),
            height: px(24),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: px(2).all(),
            ..default()
        },
        ui::raised(palette::SECONDARY),
        ui::hard_shadow(2.0),
        children![(
            Text::new("?"),
            TextFont::from_font_size(17.0).with_font(ui::DISPLAY_FONT),
            TextColor(palette::TEXT),
        )],
        observe(open),
    )
}

fn open(activate: On<Activate>, shown: Query<(), With<HostHelp>>, mut commands: Commands) {
    if !shown.is_empty() {
        return;
    }
    let screen = commands
        .spawn((
            Name::new("Hosting help"),
            DespawnOnExit(AppState::Menu),
            HostHelp {
                return_to: activate.entity,
            },
            ui::screen(),
            GlobalZIndex(1),
            BackgroundColor(palette::OVERLAY),
            // The focus stays within the window.
            TabGroup::modal(),
        ))
        .id();
    let panel = commands
        .spawn((
            ChildOf(screen),
            ui::wide_panel(),
            children![ui::title("Host a game")],
        ))
        .id();
    let tabs = commands
        .spawn((ChildOf(panel), ui::tab_list(), observe(on_os_selected)))
        .id();
    let current = System::current();
    for system in System::ALL {
        let tab = commands
            .spawn((ChildOf(tabs), ui::tab(system.label()), system))
            .id();
        if system == current {
            commands.entity(tab).insert(AutoFocus);
            commands.entity(tabs).insert(SelectedTab(Some(tab)));
        }
    }
    let content = commands
        .spawn((ChildOf(panel), ui::scroll_area(), HelpContent))
        .id();
    spawn_page(&mut commands, content, current);
    commands.spawn((
        ChildOf(panel),
        ui::button("Close"),
        BackButton,
        observe(
            |_: On<Activate>,
             help: Query<(Entity, &HostHelp)>,
             mut focus: ResMut<InputFocus>,
             mut commands: Commands| close(&help, &mut focus, &mut commands),
        ),
    ));
}

fn spawn_page(commands: &mut Commands, content: Entity, system: System) {
    commands
        .entity(content)
        .despawn_children()
        .insert(ScrollPosition::default());
    for block in page(system) {
        match block {
            Block::Heading(text) => {
                commands.spawn((ChildOf(content), ui::label(text)));
            }
            Block::Text(text) => {
                commands.spawn((ChildOf(content), ui::caption(&text)));
            }
            Block::Command(command) => spawn_command(commands, content, command),
        }
    }
}

/// A command in a sunken box, with its Copy button on the right.
fn spawn_command(commands: &mut Commands, content: Entity, command: String) {
    let row = commands
        .spawn((
            ChildOf(content),
            Node {
                column_gap: px(8),
                align_items: AlignItems::Center,
                // A scrolling column must not squash its lines.
                flex_shrink: 0.0,
                ..default()
            },
            children![(
                Node {
                    // From nothing, so that a long command wraps instead of squeezing the button.
                    flex_basis: px(0),
                    flex_grow: 1.0,
                    min_width: px(0),
                    padding: UiRect::axes(px(8), px(3)),
                    border: px(2).all(),
                    ..default()
                },
                ui::sunken(palette::FIELD),
                children![(
                    Text::new(command.clone()),
                    TextFont::from_font_size(14.0),
                    TextColor(palette::TEXT),
                )],
            )],
        ))
        .id();
    commands.spawn((
        ChildOf(row),
        ui::field_button("Copy", px(64)),
        observe(
            move |activate: On<Activate>,
                  mut clipboard: ResMut<Clipboard>,
                  children: Query<&Children>,
                  mut texts: Query<&mut Text>| {
                let label = match clipboard.set_text(command.as_str()) {
                    Ok(()) => "Copied",
                    Err(error) => {
                        warn!("Cannot copy to the clipboard: {error}");
                        "Failed"
                    }
                };
                let Ok(children) = children.get(activate.entity) else {
                    return;
                };
                let mut texts = texts.iter_many_mut(children);
                while let Some(Ok(mut text)) = texts.fetch_next() {
                    label.clone_into(&mut text.0);
                }
            },
        ),
    ));
}

fn on_os_selected(
    change: On<ValueChange<Option<Entity>>>,
    tabs: Query<&System>,
    selected: Query<&SelectedTab>,
    content: Single<Entity, With<HelpContent>>,
    mut commands: Commands,
) {
    let Some(tab) = change.value else {
        return;
    };
    let Ok(&system) = tabs.get(tab) else {
        return;
    };
    if selected.get(change.source).is_ok_and(|s| s.0 == Some(tab)) {
        return;
    }
    commands
        .entity(change.source)
        .insert(SelectedTab(Some(tab)));
    spawn_page(&mut commands, *content, system);
}

/// Escape, or the back button of a gamepad (typed as Escape).
fn close_on_escape(
    keys: Res<ButtonInput<KeyCode>>,
    help: Query<(Entity, &HostHelp)>,
    mut focus: ResMut<InputFocus>,
    mut commands: Commands,
) {
    if keys.just_pressed(KeyCode::Escape) && !help.is_empty() {
        commands.trigger(PlaySound::new(SoundEffect::Back));
        close(&help, &mut focus, &mut commands);
    }
}

fn close(help: &Query<(Entity, &HostHelp)>, focus: &mut InputFocus, commands: &mut Commands) {
    for (window, help) in help {
        commands.entity(window).despawn();
        focus.set(help.return_to, FocusCause::Navigated);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commands(system: System) -> Vec<String> {
        page(system)
            .into_iter()
            .filter_map(|block| match block {
                Block::Command(command) => Some(command),
                Block::Heading(_) | Block::Text(_) => None,
            })
            .collect()
    }

    #[test]
    fn what_the_help_opens_it_also_closes() {
        let linux = commands(System::Linux);
        for rules in [iptables_hosting, iptables_finding] {
            assert!(linux.contains(&rules('I')), "{linux:?}");
            assert!(linux.contains(&rules('D')), "{linux:?}");
        }
        let windows = commands(System::Windows).join("\n");
        assert!(windows.contains("New-NetFirewallRule -DisplayName \"Sukid\""));
        assert!(windows.contains("Remove-NetFirewallRule -DisplayName \"Sukid\""));
    }

    #[test]
    fn hosting_opens_the_ports_of_the_game_and_of_discovery() {
        let rules = iptables_hosting('I');
        assert!(rules.contains(&format!("-p udp -m multiport --dports {GAME},{LAN} ")));
        assert!(rules.contains(&format!("-p tcp --dport {GAME} ")));
        let windows = commands(System::Windows).join("\n");
        assert!(windows.contains(&format!("-Protocol UDP -LocalPort {GAME},{LAN}")));
        assert!(windows.contains(&format!("-Protocol TCP -LocalPort {GAME}")));
    }
}
