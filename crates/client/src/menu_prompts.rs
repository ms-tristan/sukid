//! With a gamepad, a bar at the bottom of the menus tells which buttons do what, as on consoles.
//! The settings, the emote list and the binding popup say it themselves.

use crate::AppState;
use crate::game::GameState;
use crate::gamepad::{ActiveGamepad, MOVE_SYMBOLS, PadStyle};
use crate::host_help::HostHelp;
use crate::settings_menu::{ConfirmDialog, SettingsMenu};
use crate::ui::{self, GlyphText, palette};
use bevy::picking::Pickable;
use bevy::prelude::*;

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn);
    app.add_systems(Update, update);
}

/// A menu the bar explains.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Menu {
    Main,
    Pause,
    Dialog,
    Help,
}

fn prompts(menu: Menu, style: PadStyle) -> String {
    let confirm = style.name(style.confirm());
    let back = style.name(style.back());
    let common = format!("{MOVE_SYMBOLS}: move   {confirm}: select");
    match menu {
        Menu::Main => format!(
            "{common}   {} / {}: section",
            style.name(GamepadButton::LeftTrigger),
            style.name(GamepadButton::RightTrigger)
        ),
        Menu::Pause => format!(
            "{common}   {back} / {}: resume",
            style.name(GamepadButton::Start)
        ),
        Menu::Dialog => format!("{common}   {back}: cancel"),
        Menu::Help => format!("{common}   {back}: close"),
    }
}

#[derive(Component)]
struct Bar;

#[derive(Component)]
struct BarText;

fn spawn(mut commands: Commands) {
    commands.spawn((
        Name::new("Menu prompts"),
        Bar,
        Node {
            position_type: PositionType::Absolute,
            bottom: px(8),
            width: percent(100),
            justify_content: JustifyContent::Center,
            ..default()
        },
        // Over the menus and their dialogs.
        GlobalZIndex(2),
        Visibility::Hidden,
        Pickable::IGNORE,
        children![(
            Node {
                padding: UiRect::axes(px(10), px(3)),
                border: px(2).all(),
                ..default()
            },
            ui::raised(palette::SECONDARY),
            Outline::new(px(1), px(0), Color::BLACK),
            ui::hard_shadow(2.0),
            Pickable::IGNORE,
            children![(
                BarText,
                Text::default(),
                GlyphText::default(),
                TextFont::from_font_size(14.0),
                TextColor(palette::TEXT),
                Pickable::IGNORE,
            )],
        )],
    ));
}

fn update(
    device: Res<ActiveGamepad>,
    app_state: Res<State<AppState>>,
    game_state: Option<Res<State<GameState>>>,
    settings_menu: Res<State<SettingsMenu>>,
    dialogs: Query<(), With<ConfirmDialog>>,
    help: Query<(), With<HostHelp>>,
    mut bar: Single<&mut Visibility, With<Bar>>,
    mut text: Single<&mut GlyphText, With<BarText>>,
) {
    let menu = if !dialogs.is_empty() {
        Some(Menu::Dialog)
    } else if !help.is_empty() {
        Some(Menu::Help)
    } else if *settings_menu.get() == SettingsMenu::Open {
        None
    } else if *app_state.get() == AppState::Menu {
        Some(Menu::Main)
    } else {
        game_state
            .filter(|state| *state.get() == GameState::Paused)
            .map(|_| Menu::Pause)
    };
    let Some((menu, style)) = menu.zip(device.0) else {
        bar.set_if_neq(Visibility::Hidden);
        return;
    };
    bar.set_if_neq(Visibility::Inherited);
    let wanted = prompts(menu, style);
    if text.0 != wanted {
        text.0 = wanted;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompts_name_the_buttons_of_the_pad_in_use() {
        assert_eq!(
            prompts(Menu::Pause, PadStyle::Xbox),
            "✚ / ◉: move   A: select   B / ☰: resume"
        );
        // Nintendo's pads validate with their A, on the right.
        let nintendo = prompts(Menu::Dialog, PadStyle::Nintendo);
        assert!(nintendo.ends_with("A: select   B: cancel"), "{nintendo}");
        let main = prompts(Menu::Main, PadStyle::Xbox);
        assert!(main.ends_with("LB / RB: section"), "{main}");
    }
}
