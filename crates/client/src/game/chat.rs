//! The text chat: the last lines in the bottom left, over the player's health, and a line to type on.
//!
//! The chat key opens the line (the player stands still meanwhile); Enter sends it, Escape closes
//! it. A message starting with a slash is a command: `/wave` and the other emotes, or `/help`. Lines
//! hide after a while, and all come back while typing.

use super::GameState;
use super::emotes::RequestEmote;
use super::hotbar::SLOT_SIZE;
use super::hud::{Hud, MARGIN};
use super::players::name_color;
use crate::AppState;
use crate::audio::{PlaySound, SoundEffect};
use crate::settings::{Action, InputButton, InputButtonSystems, Settings};
use crate::ui::{self, palette};
use bevy::input::keyboard::KeyboardInput;
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::input_focus::{AutoFocus, FocusedInput};
use bevy::prelude::*;
use bevy::text::{EditableText, EditableTextFilter};
use bevy::ui_widgets::observe;
use lightyear::prelude::client::Client;
use lightyear::prelude::*;
use std::collections::VecDeque;
use sukid_shared::chat::{ChatChannel, ChatLine, MAX_MESSAGE_CHARS, SendChat};
use sukid_shared::emotes::EmoteKind;
use sukid_shared::names::is_printable;

/// How many lines are shown.
const SHOWN_LINES: usize = 8;
/// How long a line stays shown, in seconds, when the chat isn't open.
const LINE_LIFETIME: f32 = 12.0;
const FONT_SIZE: f32 = 14.0;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<ChatLog>();
    app.add_systems(OnEnter(AppState::InGame), spawn_chat);
    app.add_systems(OnExit(AppState::InGame), clear_log);
    app.add_systems(OnEnter(GameState::Chatting), spawn_input);
    app.add_systems(
        PreUpdate,
        open_chat
            .after(InputButtonSystems)
            .run_if(in_state(GameState::Playing)),
    );
    app.add_systems(
        Update,
        (receive_lines, show_lines)
            .chain()
            .run_if(in_state(AppState::InGame)),
    );
}

/// A line of the chat, in colored parts.
struct LoggedLine {
    parts: Vec<(String, Color)>,
    /// When it arrived, in seconds of the clock.
    at: f32,
}

/// The last lines of the chat.
#[derive(Resource, Default)]
struct ChatLog {
    lines: VecDeque<LoggedLine>,
    /// Counts the lines ever added: the box is rebuilt when it changes.
    added: u64,
}

impl ChatLog {
    fn push(&mut self, parts: Vec<(String, Color)>, at: f32) {
        if self.lines.len() == SHOWN_LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(LoggedLine { parts, at });
        self.added += 1;
    }

    /// A line from the game itself, not from a player.
    fn notice(&mut self, text: impl Into<String>, at: f32) {
        self.push(vec![(text.into(), palette::TEXT_MUTED)], at);
    }
}

fn clear_log(mut log: ResMut<ChatLog>) {
    *log = ChatLog::default();
}

/// The column of lines, and of the line being typed when the chat is open.
#[derive(Component)]
struct ChatBox;

/// The column of lines, in the [`ChatBox`].
#[derive(Component)]
struct ChatLines;

/// A shown line, with the time it arrived.
#[derive(Component)]
struct ShownLine(f32);

fn spawn_chat(mut commands: Commands) {
    commands.spawn((
        Name::new("Chat"),
        Hud,
        DespawnOnExit(AppState::InGame),
        ChatBox,
        Node {
            position_type: PositionType::Absolute,
            left: px(MARGIN),
            // Over the health: the lines go up as they come.
            bottom: px(MARGIN + SLOT_SIZE + 8.0),
            width: px(300),
            max_width: percent(60),
            flex_direction: FlexDirection::Column,
            ..default()
        },
        children![(
            ChatLines,
            Node {
                flex_direction: FlexDirection::Column,
                // Each line's plate as wide as its text.
                align_items: AlignItems::Start,
                ..default()
            },
        )],
    ));
}

/// Turns what the server sends into lines.
fn receive_lines(
    time: Res<Time>,
    mut receivers: Query<&mut MessageReceiver<ChatLine>, With<Client>>,
    mut log: ResMut<ChatLog>,
    mut commands: Commands,
) {
    let now = time.elapsed_secs();
    for mut receiver in &mut receivers {
        for line in receiver.receive() {
            let parts = match line {
                ChatLine::Said {
                    speaker,
                    name,
                    text,
                } => {
                    commands.trigger(PlaySound::new(SoundEffect::Chat));
                    vec![
                        (format!("{name}: "), name_color(speaker)),
                        (text, palette::TEXT),
                    ]
                }
                ChatLine::Joined { player, name } => vec![
                    (name.to_string(), name_color(player)),
                    (" joined the game".to_owned(), palette::TEXT_MUTED),
                ],
                ChatLine::Left { player, name } => vec![
                    (name.to_string(), name_color(player)),
                    (" left the game".to_owned(), palette::TEXT_MUTED),
                ],
            };
            log.push(parts, now);
        }
    }
}

/// Rebuilds the box when lines arrive, and hides those that are too old unless the chat is open.
fn show_lines(
    time: Res<Time>,
    log: Res<ChatLog>,
    state: Res<State<GameState>>,
    column: Single<Entity, With<ChatLines>>,
    mut lines: Query<(&ShownLine, &mut Visibility)>,
    mut shown: Local<Option<u64>>,
    mut commands: Commands,
) {
    if *shown != Some(log.added) {
        *shown = Some(log.added);
        commands.entity(*column).despawn_children();
        for line in &log.lines {
            let mut text = commands.spawn((
                ShownLine(line.at),
                Text::default(),
                TextFont::from_font_size(FONT_SIZE),
                Node {
                    padding: UiRect::axes(px(8), px(1)),
                    ..default()
                },
                BackgroundColor(palette::PLATE),
                ChildOf(*column),
            ));
            for (part, color) in &line.parts {
                text.with_child((
                    TextSpan::new(part),
                    TextFont::from_font_size(FONT_SIZE),
                    TextColor(*color),
                ));
            }
        }
    }
    let typing = *state.get() == GameState::Chatting;
    let now = time.elapsed_secs();
    for (line, mut visibility) in &mut lines {
        let visible = typing || now - line.0 < LINE_LIFETIME;
        visibility.set_if_neq(if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

fn open_chat(
    buttons: Res<ButtonInput<InputButton>>,
    settings: Res<Settings>,
    mut next_state: ResMut<NextState<GameState>>,
) {
    if settings.bindings.just_pressed(Action::Chat, &buttons) {
        next_state.set(GameState::Chatting);
    }
}

/// The line being typed.
#[derive(Component)]
struct ChatInput;

fn spawn_input(chat_box: Single<Entity, With<ChatBox>>, mut commands: Commands) {
    let row = commands
        .spawn((
            DespawnOnExit(GameState::Chatting),
            ChildOf(*chat_box),
            TabGroup::new(0),
            Node {
                align_items: AlignItems::Center,
                column_gap: px(6),
                margin: px(4).top(),
                padding: px(8).left(),
                ..default()
            },
            BackgroundColor(palette::PANEL),
            children![(
                Text::new("Say"),
                TextFont::from_font_size(FONT_SIZE),
                TextColor(palette::ACCENT),
            )],
        ))
        .id();
    commands
        .spawn((
            ChildOf(row),
            ui::text_input("", MAX_MESSAGE_CHARS),
            EditableTextFilter::new(is_printable),
            ChatInput,
            AutoFocus,
            observe(send_on_enter),
        ))
        // Replaces the field's own node (a bundle can't hold two): it fills the row.
        .insert(Node {
            flex_grow: 1.0,
            padding: UiRect::axes(px(6), px(2)),
            border: px(1).all(),
            ..default()
        });
}

fn send_on_enter(
    mut input: On<FocusedInput<KeyboardInput>>,
    fields: Query<&EditableText, With<ChatInput>>,
    time: Res<Time>,
    mut log: ResMut<ChatLog>,
    mut senders: Query<&mut MessageSender<SendChat>, With<Client>>,
    mut next_state: ResMut<NextState<GameState>>,
    mut commands: Commands,
) {
    let key = &input.input;
    if !key.state.is_pressed()
        || key.repeat
        || !matches!(key.key_code, KeyCode::Enter | KeyCode::NumpadEnter)
    {
        return;
    }
    input.propagate(false);
    let Ok(field) = fields.get(input.focused_entity) else {
        return;
    };
    let text = field.value().to_string();
    next_state.set(GameState::Playing);
    match parse(&text) {
        Typed::Nothing => {}
        Typed::Message(message) => {
            for mut sender in &mut senders {
                sender.send::<ChatChannel>(SendChat(message.clone()));
            }
        }
        Typed::Emote(kind) => commands.trigger(RequestEmote(kind)),
        Typed::Help => log.notice(help(), time.elapsed_secs()),
        Typed::Unknown(command) => log.notice(
            format!("Unknown command /{command}. {}", help()),
            time.elapsed_secs(),
        ),
    }
}

/// What the player typed.
#[derive(Debug, PartialEq, Eq)]
enum Typed {
    Nothing,
    Message(String),
    Emote(EmoteKind),
    Help,
    Unknown(String),
}

fn parse(text: &str) -> Typed {
    let text = text.trim();
    let Some(command) = text.strip_prefix('/') else {
        return if text.is_empty() {
            Typed::Nothing
        } else {
            Typed::Message(text.to_owned())
        };
    };
    let command = command.split_whitespace().next().unwrap_or_default();
    if let Some(kind) = EmoteKind::from_command(command) {
        Typed::Emote(kind)
    } else if matches!(command, "help" | "emotes" | "") {
        Typed::Help
    } else {
        Typed::Unknown(command.to_owned())
    }
}

fn help() -> String {
    let emotes: Vec<String> = EmoteKind::ALL
        .iter()
        .map(|kind| format!("/{}", kind.command()))
        .collect();
    format!("Emotes: {}", emotes.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slashes_start_commands() {
        assert_eq!(parse("  "), Typed::Nothing);
        assert_eq!(parse(" hi there "), Typed::Message("hi there".into()));
        assert_eq!(parse("/wave"), Typed::Emote(EmoteKind::Wave));
        assert_eq!(parse("/Dance now"), Typed::Emote(EmoteKind::Dance));
        assert_eq!(parse("/help"), Typed::Help);
        assert_eq!(parse("/"), Typed::Help);
        assert_eq!(parse("/fly"), Typed::Unknown("fly".into()));
        assert!(help().contains("/shrug"));
    }

    #[test]
    fn typing_writes_on_the_line() {
        use bevy::input::ButtonState;
        use bevy::input::keyboard::Key;
        use bevy::state::app::StatesPlugin;
        use bevy::window::PrimaryWindow;
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            StatesPlugin,
            bevy::asset::AssetPlugin::default(),
            bevy::input::InputPlugin,
            bevy::input_focus::InputDispatchPlugin,
            bevy::clipboard::ClipboardPlugin,
            bevy::text::TextPlugin,
            bevy::ui_widgets::TextInputPlugin,
        ));
        app.init_state::<AppState>().add_sub_state::<GameState>();
        app.init_resource::<bevy::input_focus::InputFocus>()
            .init_resource::<bevy::picking::events::PointerState>()
            .init_resource::<UiScale>()
            .add_message::<bevy::picking::events::PointerRelease>()
            .add_message::<bevy::window::Ime>()
            .init_resource::<ChatLog>();
        app.add_systems(OnEnter(GameState::Chatting), spawn_input);
        let window = app
            .world_mut()
            .spawn((Window::default(), PrimaryWindow))
            .id();
        app.world_mut().spawn(ChatBox);
        app.world_mut()
            .resource_mut::<NextState<AppState>>()
            .set(AppState::InGame);
        app.update();
        app.world_mut()
            .resource_mut::<NextState<GameState>>()
            .set(GameState::Chatting);
        app.update();
        for c in ["h", "i"] {
            app.world_mut().write_message(KeyboardInput {
                key_code: KeyCode::KeyH,
                logical_key: Key::Character(c.into()),
                state: ButtonState::Pressed,
                text: Some(c.into()),
                repeat: false,
                window,
            });
        }
        app.update();
        app.update();
        let mut fields = app
            .world_mut()
            .query_filtered::<&EditableText, With<ChatInput>>();
        let field = fields.single(app.world()).unwrap();
        assert_eq!(field.value().to_string(), "hi");
    }

    #[test]
    fn the_log_keeps_the_last_lines() {
        let mut log = ChatLog::default();
        for i in 0..20 {
            log.notice(format!("{i}"), 0.0);
        }
        assert_eq!(log.lines.len(), SHOWN_LINES);
        assert_eq!(log.added, 20);
        assert_eq!(log.lines.back().unwrap().parts[0].0, "19");
    }
}
