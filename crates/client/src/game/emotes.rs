//! Choosing an emote: the emote key opens a list, a number or a click plays one. The server
//! decides whether the player can (see `sukid_shared::emotes`); how they're shown is in
//! [`super::gestures`].

use super::GameState;
use crate::AppState;
use crate::gamepad::{ActiveGamepad, MOVE_SYMBOLS};
use crate::settings::{Action, InputButton, InputButtonSystems, Settings};
use crate::ui;
use bevy::input_focus::AutoFocus;
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, observe};
use lightyear::prelude::client::Client;
use lightyear::prelude::*;
use sukid_shared::chat::ChatChannel;
use sukid_shared::emotes::{EmoteKind, PlayEmote};

/// The keys that pick an emote in the list, in the order of [`EmoteKind::ALL`].
const KEYS: [KeyCode; EmoteKind::ALL.len()] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
];

pub(super) fn plugin(app: &mut App) {
    app.add_observer(request);
    app.add_systems(OnEnter(GameState::ChoosingEmote), spawn_list);
    app.add_systems(
        PreUpdate,
        (
            open_list.run_if(in_state(GameState::Playing)),
            pick_with_keys.run_if(in_state(GameState::ChoosingEmote)),
        )
            .after(InputButtonSystems)
            .run_if(in_state(AppState::InGame)),
    );
}

/// Asks the server to play an emote.
#[derive(Event, Clone, Copy, Debug)]
pub(super) struct RequestEmote(pub EmoteKind);

fn request(
    trigger: On<RequestEmote>,
    mut senders: Query<&mut MessageSender<PlayEmote>, With<Client>>,
) {
    for mut sender in &mut senders {
        sender.send::<ChatChannel>(PlayEmote(trigger.0));
    }
}

fn open_list(
    buttons: Res<ButtonInput<InputButton>>,
    settings: Res<Settings>,
    mut next_state: ResMut<NextState<GameState>>,
) {
    if settings.bindings.just_pressed(Action::Emotes, &buttons) {
        next_state.set(GameState::ChoosingEmote);
    }
}

/// A number picks an emote, the emote key closes the list.
fn pick_with_keys(
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<InputButton>>,
    settings: Res<Settings>,
    mut next_state: ResMut<NextState<GameState>>,
    mut commands: Commands,
) {
    if let Some(kind) = EmoteKind::ALL
        .into_iter()
        .zip(KEYS)
        .find_map(|(kind, key)| keys.just_pressed(key).then_some(kind))
    {
        commands.trigger(RequestEmote(kind));
        next_state.set(GameState::Playing);
    } else if settings.bindings.just_pressed(Action::Emotes, &buttons) {
        next_state.set(GameState::Playing);
    }
}

fn spawn_list(device: Res<ActiveGamepad>, mut commands: Commands) {
    let list = commands
        .spawn((
            DespawnOnExit(GameState::ChoosingEmote),
            ui::screen(),
            TabGroup::new(0),
        ))
        .id();
    let panel = commands
        .spawn((ChildOf(list), ui::panel(), children![ui::title("Emotes")]))
        .id();
    for (index, kind) in EmoteKind::ALL.into_iter().enumerate() {
        let mut button = commands.spawn((
            ChildOf(panel),
            // A gamepad has no numbers: it moves through the list.
            ui::secondary_button(&match device.0 {
                Some(_) => kind.label().to_owned(),
                None => format!("{}   {}", index + 1, kind.label()),
            }),
            observe(
                move |_: On<Activate>,
                      mut next_state: ResMut<NextState<GameState>>,
                      mut commands: Commands| {
                    commands.trigger(RequestEmote(kind));
                    next_state.set(GameState::Playing);
                },
            ),
        ));
        if index == 0 {
            button.insert(AutoFocus);
        }
    }
    let help = match device.0 {
        Some(style) => format!(
            "{MOVE_SYMBOLS}: choose · {}: play · {}: back",
            style.name(style.confirm()),
            style.name(style.back())
        ),
        None => "Or type /wave, /cheer... in the chat".to_owned(),
    };
    commands.spawn((ChildOf(panel), ui::caption(""), ui::GlyphText(help)));
}
