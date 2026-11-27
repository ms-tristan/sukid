//! The settings screen, opened from the main menu or the pause menu.
//!
//! It edits the [`Settings`] resource directly, so that every change applies right away, and saves
//! them when it closes. This module is the screen and its sections; what they show is in the
//! submodules.

mod bindings;
mod controls;
mod dialog;
mod microphone;
mod navigation;

pub(crate) use bindings::BindingCapture;
use controls::{AUDIO, GAMEPLAY, HUD, SettingSpec, VIDEO};
pub(crate) use dialog::ConfirmDialog;
use dialog::{close_dialog, spawn_reset_dialog};

use crate::AppState;
use crate::audio::{PlaySound, SoundEffect};
use crate::gamepad::{ActiveGamepad, MOVE_SYMBOLS};
use crate::microphone::Microphone;
use crate::settings::{Action, SaveSettings, Settings};
use crate::ui::{self, BackButton, GlyphText, palette};
use bevy::diagnostic::FrameCount;
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::input_focus::{AutoFocus, FocusCause, InputFocus, InputFocusVisible};
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, SelectedTab, ValueChange, observe};

/// Whether the settings screen is shown, over whichever screen opened it.
#[derive(States, Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) enum SettingsMenu {
    #[default]
    Closed,
    Open,
}

/// Marks a screen that opens the settings: hidden while they're open.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(crate) struct CoveredBySettings;

pub(crate) fn plugin(app: &mut App) {
    app.init_state::<SettingsMenu>();
    app.init_resource::<CurrentSection>()
        .init_resource::<ReturnFocus>();
    app.add_plugins((
        controls::plugin,
        bindings::plugin,
        navigation::plugin,
        microphone::plugin,
    ));
    app.add_systems(
        OnEnter(SettingsMenu::Open),
        (remember_focus, spawn_menu).chain(),
    );
    app.add_systems(OnExit(SettingsMenu::Open), save_and_restore_focus);
    // A session that ends while the menu is open sends the player back to the main menu.
    app.add_systems(OnExit(AppState::InGame), close);
    app.add_systems(Update, hide_covered_screens);
    app.add_systems(
        Update,
        (
            close_on_escape,
            switch_section,
            label_reset_button,
            update_hint,
        )
            .run_if(in_state(SettingsMenu::Open)),
    );
}

/// Opens the settings screen.
pub(crate) fn open(mut next_state: ResMut<NextState<SettingsMenu>>) {
    next_state.set(SettingsMenu::Open);
}

fn close(mut next_state: ResMut<NextState<SettingsMenu>>) {
    next_state.set(SettingsMenu::Closed);
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Section {
    #[default]
    Gameplay,
    Bindings,
    Hud,
    Video,
    Audio,
}

impl Section {
    const ALL: [Self; 5] = [
        Self::Gameplay,
        Self::Bindings,
        Self::Hud,
        Self::Video,
        Self::Audio,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Gameplay => "Gameplay",
            Self::Bindings => "Bindings",
            Self::Hud => "HUD",
            Self::Video => "Video",
            Self::Audio => "Audio",
        }
    }

    /// The settings of the section (bindings are listed separately).
    fn specs(self) -> &'static [SettingSpec] {
        match self {
            Self::Gameplay => GAMEPLAY,
            Self::Bindings => &[],
            Self::Hud => HUD,
            Self::Video => VIDEO,
            Self::Audio => AUDIO,
        }
    }

    /// The bindings of the gamepad and of the keyboard are reset apart: only those of the device
    /// in use.
    fn reset(self, settings: &mut Settings, gamepad: bool) {
        let defaults = Settings::default();
        match self {
            Self::Gameplay => settings.gameplay = defaults.gameplay,
            Self::Bindings => settings.bindings.reset(gamepad),
            Self::Hud => settings.hud = defaults.hud,
            Self::Video => settings.video = defaults.video,
            Self::Audio => settings.audio = defaults.audio,
        }
    }
}

/// The section shown, kept while the game runs so that the menu reopens where it was left.
#[derive(Resource, Default)]
struct CurrentSection(Section);

#[derive(Component, Clone, Copy, Debug)]
struct SectionTab(Section);

/// The scrolling list of the current section's settings.
#[derive(Component, Clone, Copy, Debug)]
struct SectionContent;

#[derive(Component, Clone, Copy, Debug)]
struct Hint;

/// The buttons below the settings.
#[derive(Component, Clone, Copy, Debug)]
struct ResetButton;

#[derive(Component, Clone, Copy, Debug)]
struct SettingsBackButton;

/// The widget that had the focus when the menu opened, to give it back on close.
#[derive(Resource, Default)]
struct ReturnFocus(Option<Entity>);

fn remember_focus(focus: Res<InputFocus>, mut return_focus: ResMut<ReturnFocus>) {
    return_focus.0 = focus.get();
}

fn spawn_menu(
    app_state: Res<State<AppState>>,
    section: Res<CurrentSection>,
    settings: Res<Settings>,
    mut commands: Commands,
) {
    // In game, the world stays visible behind the menu.
    let background = match app_state.get() {
        AppState::Menu => palette::BACKGROUND,
        AppState::InGame => palette::OVERLAY,
    };
    let screen = commands
        .spawn((
            Name::new("Settings menu"),
            DespawnOnExit(SettingsMenu::Open),
            ui::screen(),
            BackgroundColor(background),
            // Tab stays within the menu.
            TabGroup::modal(),
        ))
        .id();
    let panel = commands
        .spawn((
            ChildOf(screen),
            ui::wide_panel(),
            children![ui::title("Settings")],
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
            commands.entity(tab).insert(AutoFocus);
            commands.entity(tabs).insert(SelectedTab(Some(tab)));
        }
    }
    let content = commands
        .spawn((ChildOf(panel), ui::scroll_area(), SectionContent))
        .id();
    spawn_section(&mut commands, content, section.0, &settings);
    commands.spawn((
        ChildOf(panel),
        ui::caption(""),
        GlyphText::default(),
        Hint,
        Node {
            margin: px(4).top(),
            ..default()
        },
    ));
    commands.spawn((
        ChildOf(panel),
        Node {
            column_gap: px(8),
            justify_content: JustifyContent::End,
            ..default()
        },
        children![
            (
                ui::secondary_button("Reset section"),
                ResetButton,
                observe(
                    |_: On<Activate>,
                     section: Res<CurrentSection>,
                     device: Res<ActiveGamepad>,
                     mut settings: ResMut<Settings>,
                     reset: Single<Entity, With<ResetButton>>,
                     mut commands: Commands| {
                        let gamepad = device.0.is_some();
                        // Bindings take time to set up: losing them must be a choice.
                        if section.0 == Section::Bindings {
                            spawn_reset_dialog(&mut commands, gamepad, *reset);
                        } else {
                            section.0.reset(&mut settings, gamepad);
                        }
                    }
                ),
            ),
            (
                ui::button("Back"),
                BackButton,
                SettingsBackButton,
                observe(
                    |_: On<Activate>, next_state: ResMut<NextState<SettingsMenu>>| {
                        close(next_state);
                    }
                ),
            ),
        ],
    ));
}

fn spawn_section(commands: &mut Commands, content: Entity, section: Section, settings: &Settings) {
    commands
        .entity(content)
        .despawn_children()
        .insert(ScrollPosition::default());
    if section == Section::Bindings {
        bindings::spawn_rows(commands, content);
    } else {
        controls::spawn_rows(commands, content, section.specs(), settings);
    }
}

fn on_section_selected(
    change: On<ValueChange<Option<Entity>>>,
    tabs: Query<&SectionTab>,
    content: Single<Entity, With<SectionContent>>,
    mut section: ResMut<CurrentSection>,
    settings: Res<Settings>,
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
    if section.0 != selected {
        section.0 = selected;
        spawn_section(&mut commands, *content, selected, &settings);
    }
}

fn save_and_restore_focus(
    return_focus: Res<ReturnFocus>,
    entities: Query<()>,
    mut focus: ResMut<InputFocus>,
    mut commands: Commands,
) {
    commands.trigger(SaveSettings);
    if let Some(entity) = return_focus.0.filter(|entity| entities.contains(*entity)) {
        // Not `Navigated`: giving the focus back is not a move the player makes.
        focus.set(entity, FocusCause::Auto);
    }
}

fn hide_covered_screens(
    state: Res<State<SettingsMenu>>,
    mut screens: Query<&mut Visibility, With<CoveredBySettings>>,
) {
    let visibility = match state.get() {
        SettingsMenu::Open => Visibility::Hidden,
        SettingsMenu::Closed => Visibility::Inherited,
    };
    for mut screen in &mut screens {
        screen.set_if_neq(visibility);
    }
}

fn close_on_escape(
    keys: Res<ButtonInput<KeyCode>>,
    capture: Res<BindingCapture>,
    dialogs: Query<(Entity, &ConfirmDialog)>,
    mut focus: ResMut<InputFocus>,
    next_state: ResMut<NextState<SettingsMenu>>,
    mut commands: Commands,
) {
    // While capturing, Escape cancels the capture instead (see `on_binding_key`).
    if keys.just_pressed(KeyCode::Escape) && capture.button.is_none() {
        commands.trigger(PlaySound::new(SoundEffect::Back));
        // Over the menu, the dialog is what Escape closes.
        if dialogs.is_empty() {
            close(next_state);
        } else {
            close_dialog(&dialogs, &mut focus, &mut commands);
        }
    }
}

/// The section `step` tabs after `section`, going round.
fn neighbor_section(section: Section, step: isize) -> Section {
    let count = Section::ALL.len() as isize;
    let current = Section::ALL
        .iter()
        .position(|candidate| *candidate == section)
        .unwrap_or_default() as isize;
    Section::ALL[(current + step).rem_euclid(count) as usize]
}

/// Page Up and Page Down (the shoulder buttons of a gamepad) go to the previous and next section,
/// from anywhere in the menu.
fn switch_section(
    keys: Res<ButtonInput<KeyCode>>,
    section: Res<CurrentSection>,
    capture: Res<BindingCapture>,
    frame: Res<FrameCount>,
    dialogs: Query<(), With<ConfirmDialog>>,
    tabs: Query<(Entity, &SectionTab, &ChildOf)>,
    mut focus: ResMut<InputFocus>,
    mut visible: ResMut<InputFocusVisible>,
    mut commands: Commands,
) {
    let step = isize::from(keys.just_pressed(KeyCode::PageDown))
        - isize::from(keys.just_pressed(KeyCode::PageUp));
    // A key being captured, or just captured, is a binding.
    if step == 0
        || capture.button.is_some()
        || capture.changed_on_frame == frame.0
        || !dialogs.is_empty()
    {
        return;
    }
    let wanted = neighbor_section(section.0, step);
    let Some((tab, _, list)) = tabs.iter().find(|(_, tab, _)| tab.0 == wanted) else {
        return;
    };
    // As if the tab had been clicked. The focus follows: what had it may be gone.
    commands.trigger(ValueChange {
        source: list.parent(),
        value: Some(tab),
        is_final: true,
    });
    focus.set(tab, FocusCause::Navigated);
    visible.0 = true;
}

/// What the reset button would reset.
fn reset_label(section: Section, gamepad: bool) -> &'static str {
    match section {
        Section::Bindings if gamepad => "Reset gamepad",
        Section::Bindings => "Reset keyboard and mouse",
        _ => "Reset section",
    }
}

fn label_reset_button(
    section: Res<CurrentSection>,
    device: Res<ActiveGamepad>,
    buttons: Query<&Children, With<ResetButton>>,
    mut texts: Query<&mut Text>,
) {
    let label = reset_label(section.0, device.0.is_some());
    for children in &buttons {
        for child in children.iter() {
            if let Ok(mut text) = texts.get_mut(child)
                && text.0 != label
            {
                label.clone_into(&mut text.0);
            }
        }
    }
}

fn update_hint(
    section: Res<CurrentSection>,
    settings: Res<Settings>,
    device: Res<ActiveGamepad>,
    microphone: Res<Microphone>,
    mut hint: Single<&mut GlyphText, With<Hint>>,
) {
    let (confirm, unbind, back) = match device.0 {
        Some(style) => (
            style.name(style.confirm()),
            style.name(GamepadButton::North),
            style.name(style.back()),
        ),
        None => ("Enter".to_owned(), "Delete".to_owned(), "Escape".to_owned()),
    };
    let move_with = if device.0.is_some() {
        MOVE_SYMBOLS
    } else {
        "Tab or arrows"
    };
    let text = match section.0 {
        Section::Bindings => {
            format!(
                "{move_with}: move · {confirm}: change a binding · {unbind}: unbind it · {back}: back"
            )
        }
        Section::Audio if microphone.failed() => {
            format!("The microphone could not be opened · {back}: back")
        }
        Section::Audio if settings.audio.voice_chat => format!(
            "Hold {} to test the microphone · Left/Right: adjust · {back}: back",
            settings.bindings.label(Action::PushToTalk, device.0)
        ),
        _ => format!("{move_with}: move · Left/Right: adjust · {confirm}: select · {back}: back"),
    };
    // Page Up and Page Down do it too, but only a gamepad's buttons need telling.
    let text = match device.0 {
        Some(style) => format!(
            "{} / {}: section · {text}",
            style.name(GamepadButton::LeftTrigger),
            style.name(GamepadButton::RightTrigger)
        ),
        None => text,
    };
    if hint.0 != text {
        hint.0 = text;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_follow_each_other_in_a_circle() {
        assert_eq!(neighbor_section(Section::Gameplay, 1), Section::Bindings);
        assert_eq!(neighbor_section(Section::Gameplay, -1), Section::Audio);
        assert_eq!(neighbor_section(Section::Audio, 1), Section::Gameplay);
    }

    #[test]
    fn resetting_a_section_only_resets_it() {
        let mut settings = Settings::default();
        settings.audio.master_volume = 0.1;
        settings.video.vsync = false;
        Section::Audio.reset(&mut settings, false);
        assert_eq!(settings.audio, Settings::default().audio);
        assert!(!settings.video.vsync);
    }
}
