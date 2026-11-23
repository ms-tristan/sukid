//! The main menu: choose a server and join it.

use crate::AppState;
use crate::connection::{ConnectionStatus, JoinServer, LeaveServer, ServerAddress};
use crate::settings_menu::{self, CoveredBySettings, SettingsMenu};
use crate::ui::{self, palette};
use bevy::input::keyboard::KeyboardInput;
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::input_focus::{AutoFocus, FocusedInput};
use bevy::prelude::*;
use bevy::text::{EditableText, EditableTextFilter};
use bevy::ui_widgets::{Activate, observe};

/// Longest possible DNS name.
const MAX_HOST_LEN: usize = 253;

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<FormError>();
    app.add_systems(OnEnter(AppState::Menu), spawn_menu);
    app.add_systems(
        Update,
        (update_status_text, update_join_button).run_if(in_state(AppState::Menu)),
    );
    app.add_observer(submit);
}

#[derive(Component)]
struct HostInput;

#[derive(Component)]
struct PortInput;

#[derive(Component)]
struct JoinButton;

#[derive(Component)]
struct StatusText;

/// Submits the form: requested by the Join button, or by pressing Enter in a field.
#[derive(Event)]
struct Submit;

/// Why the form couldn't be submitted, if it couldn't.
#[derive(Resource, Default)]
struct FormError(Option<String>);

fn spawn_menu(
    mut commands: Commands,
    server: Res<ServerAddress>,
    mut form_error: ResMut<FormError>,
) {
    form_error.0 = None;
    commands.spawn((Camera2d, DespawnOnExit(AppState::Menu)));
    commands.spawn((
        DespawnOnExit(AppState::Menu),
        ui::screen(),
        BackgroundColor(palette::BACKGROUND),
        TabGroup::new(0),
        CoveredBySettings,
        observe(submit_on_enter),
        children![(
            ui::panel(),
            children![
                ui::title("SUKID"),
                ui::caption("Server address"),
                (
                    ui::text_input(&server.host, MAX_HOST_LEN),
                    EditableTextFilter::new(|c| !c.is_whitespace() && !c.is_control()),
                    HostInput,
                    AutoFocus,
                ),
                ui::caption("Port"),
                (
                    ui::text_input(&server.port.to_string(), 5),
                    EditableTextFilter::new(|c| c.is_ascii_digit()),
                    PortInput,
                ),
                (ui::button("Join"), JoinButton, observe(on_join_button)),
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
        )],
    ));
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
    host: Single<&EditableText, With<HostInput>>,
    port: Single<&EditableText, With<PortInput>>,
    mut form_error: ResMut<FormError>,
    mut commands: Commands,
) {
    if status.is_active() {
        return;
    }
    match parse_server_address(&host.value().to_string(), &port.value().to_string()) {
        Ok(server) => {
            form_error.0 = None;
            commands.trigger(JoinServer(server));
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
