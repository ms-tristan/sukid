//! The settings screen, opened from the main menu or the pause menu.
//!
//! It edits the [`Settings`] resource directly, so that every change applies right away, and saves
//! them when it closes. Each section is a list of [`SettingSpec`]s: adding a setting to the menu is
//! adding a spec. Bindings have their own layout (two keys and a gamepad button per action) and a
//! capture mode.

use crate::AppState;
use crate::audio::{PlaySound, SoundEffect};
use crate::gamepad::{ActiveGamepad, MOVE_SYMBOLS, PadStyle};
use crate::microphone::{InputDevices, Microphone};
use crate::settings::{
    self, Action, ButtonMode, DisplayMode, InputButton, KeyBindings, Resolution, SaveSettings,
    ScreenFilter, Settings, Slot,
};
use crate::ui::{self, BackButton, CONTROL_WIDTH, GlyphText, StepChoice, ValueText, palette};
use bevy::diagnostic::FrameCount;
use bevy::input::keyboard::KeyboardInput;
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::input_focus::{
    AcquireFocus, AutoFocus, FocusCause, FocusedInput, InputFocus, InputFocusVisible,
};
use bevy::prelude::*;
use bevy::ui::Checked;
use bevy::ui_widgets::{Activate, SelectedTab, SliderValue, ValueChange, observe};
use core::ops::RangeInclusive;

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
        .init_resource::<BindingCapture>()
        .init_resource::<ReturnFocus>();
    app.add_systems(
        OnEnter(SettingsMenu::Open),
        (remember_focus, spawn_menu).chain(),
    );
    app.add_systems(
        OnExit(SettingsMenu::Open),
        (save_and_restore_focus, stop_capture),
    );
    // A session that ends while the menu is open sends the player back to the main menu.
    app.add_systems(OnExit(AppState::InGame), close);
    app.add_systems(Update, hide_covered_screens);
    app.add_systems(
        Update,
        (
            close_on_escape,
            switch_section,
            (
                capture_buttons,
                cancel_capture_on_focus_loss,
                sync_capture_overlay,
            )
                .chain(),
            sync_controls,
            sync_binding_buttons,
            label_reset_button,
            update_hint,
            (list_microphones, sync_microphone_choice, test_microphone),
        )
            .run_if(in_state(SettingsMenu::Open)),
    );
    app.add_observer(on_toggle_changed)
        .add_observer(on_slider_changed)
        .add_observer(on_choice_stepped)
        .add_observer(on_microphone_stepped)
        .add_observer(on_binding_activated)
        .add_observer(on_binding_key)
        .add_observer(navigate_bindings);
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

/// A line of the menu, and how to read and write its value.
struct SettingSpec {
    label: &'static str,
    control: Control,
}

enum Control {
    Toggle {
        get: fn(&Settings) -> bool,
        set: fn(&mut Settings, bool),
    },
    Slider {
        get: fn(&Settings) -> f32,
        set: fn(&mut Settings, f32),
        range: RangeInclusive<f32>,
        step: f32,
        format: fn(f32) -> String,
    },
    Choice {
        options: &'static [&'static str],
        get: fn(&Settings) -> usize,
        set: fn(&mut Settings, usize),
    },
    /// The input device to talk with: a choice among the devices found when the menu opens.
    Microphone,
    /// How loud the microphone is, while push to talk is held.
    MicrophoneLevel,
}

const HOLD_OR_TOGGLE: &[&str] = &["Hold", "Toggle"];

fn button_mode_index(mode: ButtonMode) -> usize {
    match mode {
        ButtonMode::Hold => 0,
        ButtonMode::Toggle => 1,
    }
}

fn button_mode(index: usize) -> ButtonMode {
    if index == 1 {
        ButtonMode::Toggle
    } else {
        ButtonMode::Hold
    }
}

fn percentage(value: f32) -> String {
    format!("{:.0}%", value * 100.0)
}

const GAMEPLAY: &[SettingSpec] = &[
    SettingSpec {
        label: "Stick sensitivity",
        control: Control::Slider {
            get: |settings| settings.gameplay.stick_sensitivity,
            set: |settings, value| settings.gameplay.stick_sensitivity = value,
            range: settings::STICK_SENSITIVITY_RANGE,
            step: 0.1,
            format: |value| format!("{value:.1}x"),
        },
    },
    SettingSpec {
        label: "Stick dead zone",
        control: Control::Slider {
            get: |settings| settings.gameplay.stick_dead_zone,
            set: |settings, value| settings.gameplay.stick_dead_zone = value,
            range: settings::STICK_DEAD_ZONE_RANGE,
            step: 0.05,
            format: percentage,
        },
    },
    SettingSpec {
        label: "Gamepad vibration",
        control: Control::Slider {
            get: |settings| settings.gameplay.vibration,
            set: |settings, value| settings.gameplay.vibration = value,
            range: settings::VOLUME_RANGE,
            step: 0.1,
            format: percentage,
        },
    },
    SettingSpec {
        label: "Mouse sensitivity",
        control: Control::Slider {
            get: |settings| settings.gameplay.mouse_sensitivity,
            set: |settings, value| settings.gameplay.mouse_sensitivity = value,
            range: settings::MOUSE_SENSITIVITY_RANGE,
            step: 0.1,
            format: |value| format!("{value:.1}x"),
        },
    },
    SettingSpec {
        label: "Invert vertical look",
        control: Control::Toggle {
            get: |settings| settings.gameplay.invert_vertical_look,
            set: |settings, value| settings.gameplay.invert_vertical_look = value,
        },
    },
    SettingSpec {
        label: "Run",
        control: Control::Choice {
            options: HOLD_OR_TOGGLE,
            get: |settings| button_mode_index(settings.gameplay.run_mode),
            set: |settings, index| settings.gameplay.run_mode = button_mode(index),
        },
    },
    SettingSpec {
        label: "Crouch",
        control: Control::Choice {
            options: HOLD_OR_TOGGLE,
            get: |settings| button_mode_index(settings.gameplay.crouch_mode),
            set: |settings, index| settings.gameplay.crouch_mode = button_mode(index),
        },
    },
];

const HUD: &[SettingSpec] = &[
    SettingSpec {
        label: "Show FPS",
        control: Control::Toggle {
            get: |settings| settings.hud.show_fps,
            set: |settings, value| settings.hud.show_fps = value,
        },
    },
    SettingSpec {
        label: "Show latency",
        control: Control::Toggle {
            get: |settings| settings.hud.show_latency,
            set: |settings, value| settings.hud.show_latency = value,
        },
    },
    SettingSpec {
        label: "Show player count",
        control: Control::Toggle {
            get: |settings| settings.hud.show_player_count,
            set: |settings, value| settings.hud.show_player_count = value,
        },
    },
    SettingSpec {
        label: "Interface scale",
        control: Control::Slider {
            get: |settings| settings.hud.interface_scale,
            set: |settings, value| settings.hud.interface_scale = value,
            range: settings::INTERFACE_SCALE_RANGE,
            step: 0.25,
            format: percentage,
        },
    },
];

const VIDEO: &[SettingSpec] = &[
    SettingSpec {
        label: "Display mode",
        control: Control::Choice {
            options: &["Windowed", "Fullscreen"],
            get: |settings| match settings.video.display_mode {
                DisplayMode::Windowed => 0,
                DisplayMode::Fullscreen => 1,
            },
            set: |settings, index| {
                settings.video.display_mode = if index == 1 {
                    DisplayMode::Fullscreen
                } else {
                    DisplayMode::Windowed
                };
            },
        },
    },
    SettingSpec {
        label: "Vertical sync",
        control: Control::Toggle {
            get: |settings| settings.video.vsync,
            set: |settings, value| settings.video.vsync = value,
        },
    },
    SettingSpec {
        label: "Field of view",
        control: Control::Slider {
            get: |settings| settings.video.field_of_view,
            set: |settings, value| settings.video.field_of_view = value,
            range: settings::FIELD_OF_VIEW_RANGE,
            step: 5.0,
            format: |value| format!("{value:.0}°"),
        },
    },
    SettingSpec {
        label: "Resolution",
        control: Control::Choice {
            options: &["448 lines", "Native"],
            get: |settings| match settings.video.resolution {
                Resolution::Authentic => 0,
                Resolution::Native => 1,
            },
            set: |settings, index| {
                settings.video.resolution = if index == 1 {
                    Resolution::Native
                } else {
                    Resolution::Authentic
                };
            },
        },
    },
    SettingSpec {
        label: "Screen filter",
        control: Control::Choice {
            options: &["Off", "Composite"],
            get: |settings| match settings.video.screen_filter {
                ScreenFilter::Off => 0,
                ScreenFilter::Composite => 1,
            },
            set: |settings, index| {
                settings.video.screen_filter = if index == 1 {
                    ScreenFilter::Composite
                } else {
                    ScreenFilter::Off
                };
            },
        },
    },
    SettingSpec {
        label: "Shadows",
        control: Control::Toggle {
            get: |settings| settings.video.shadows,
            set: |settings, value| settings.video.shadows = value,
        },
    },
];

const VOLUME_STEP: f32 = 0.05;

const AUDIO: &[SettingSpec] = &[
    SettingSpec {
        label: "Master volume",
        control: Control::Slider {
            get: |settings| settings.audio.master_volume,
            set: |settings, value| settings.audio.master_volume = value,
            range: settings::VOLUME_RANGE,
            step: VOLUME_STEP,
            format: percentage,
        },
    },
    SettingSpec {
        label: "Effects volume",
        control: Control::Slider {
            get: |settings| settings.audio.effects_volume,
            set: |settings, value| settings.audio.effects_volume = value,
            range: settings::VOLUME_RANGE,
            step: VOLUME_STEP,
            format: percentage,
        },
    },
    SettingSpec {
        label: "Interface volume",
        control: Control::Slider {
            get: |settings| settings.audio.interface_volume,
            set: |settings, value| settings.audio.interface_volume = value,
            range: settings::VOLUME_RANGE,
            step: VOLUME_STEP,
            format: percentage,
        },
    },
    SettingSpec {
        label: "Ambience volume",
        control: Control::Slider {
            get: |settings| settings.audio.ambience_volume,
            set: |settings, value| settings.audio.ambience_volume = value,
            range: settings::VOLUME_RANGE,
            step: VOLUME_STEP,
            format: percentage,
        },
    },
    SettingSpec {
        label: "Mute in background",
        control: Control::Toggle {
            get: |settings| settings.audio.mute_in_background,
            set: |settings, value| settings.audio.mute_in_background = value,
        },
    },
    SettingSpec {
        label: "Voice chat",
        control: Control::Toggle {
            get: |settings| settings.audio.voice_chat,
            set: |settings, value| settings.audio.voice_chat = value,
        },
    },
    SettingSpec {
        label: "Voice volume",
        control: Control::Slider {
            get: |settings| settings.audio.voice_volume,
            set: |settings, value| settings.audio.voice_volume = value,
            range: settings::VOLUME_RANGE,
            step: VOLUME_STEP,
            format: percentage,
        },
    },
    SettingSpec {
        label: "Microphone",
        control: Control::Microphone,
    },
    SettingSpec {
        label: "Microphone volume",
        control: Control::Slider {
            get: |settings| settings.audio.microphone_volume,
            set: |settings, value| settings.audio.microphone_volume = value,
            range: settings::VOLUME_RANGE,
            step: VOLUME_STEP,
            format: percentage,
        },
    },
    SettingSpec {
        label: "Microphone level",
        control: Control::MicrophoneLevel,
    },
];

/// The widget editing a setting.
#[derive(Component, Clone, Copy)]
struct SettingControl(&'static SettingSpec);

/// The width of a binding button, and of the two of the keyboard with the gap between them.
const BINDING_WIDTH: f32 = 110.0;
const KEY_COLUMNS_WIDTH: f32 = 2.0 * BINDING_WIDTH + 8.0;

#[derive(Component, Clone, Copy, Debug)]
struct SectionTab(Section);

/// The scrolling list of the current section's settings.
#[derive(Component, Clone, Copy, Debug)]
struct SectionContent;

#[derive(Component, Clone, Copy, Debug)]
struct Hint;

/// A widget showing one of the buttons bound to an action. Activate it to change the button.
#[derive(Component, Clone, Copy, Debug)]
struct BindingButton {
    action: Action,
    slot: Slot,
}

/// The buttons below the settings.
#[derive(Component, Clone, Copy, Debug)]
struct ResetButton;

#[derive(Component, Clone, Copy, Debug)]
struct SettingsBackButton;

/// Covers the menu during a capture: the click or the scroll that ends it only does that.
#[derive(Component, Clone, Copy, Debug)]
struct CaptureOverlay;

/// The binding button waiting for a key, a click or a scroll, if any.
///
/// Starting and ending a capture are both reactions to a key press (Enter starts it, the next
/// key ends it), and both run within the same frame as the press. Remembering the frame of the
/// last change keeps one press from doing both, whichever observer runs first.
#[derive(Resource, Default)]
pub(crate) struct BindingCapture {
    button: Option<Entity>,
    changed_on_frame: u32,
}

impl BindingCapture {
    pub fn is_capturing(&self) -> bool {
        self.button.is_some()
    }
}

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
        let header = commands
            .spawn((ChildOf(content), ui::row(), children![ui::label("")]))
            .id();
        for (title, width) in [
            ("Keyboard and mouse", KEY_COLUMNS_WIDTH),
            ("Gamepad", BINDING_WIDTH),
        ] {
            commands.spawn((
                ChildOf(header),
                Node {
                    width: px(width),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                children![ui::caption(title)],
            ));
        }
        for action in Action::ALL {
            let row = commands
                .spawn((
                    ChildOf(content),
                    ui::row(),
                    children![ui::label(action.label())],
                ))
                .id();
            if action.is_gamepad_only() {
                commands.spawn((
                    ChildOf(row),
                    Node {
                        width: px(KEY_COLUMNS_WIDTH),
                        ..default()
                    },
                ));
            }
            for slot in Slot::ALL {
                if action.is_gamepad_only() && slot != Slot::Gamepad {
                    continue;
                }
                commands.spawn((
                    ChildOf(row),
                    ui::field_button("", px(BINDING_WIDTH)),
                    BindingButton { action, slot },
                ));
            }
        }
        return;
    }
    for spec in section.specs() {
        let row = commands
            .spawn((
                ChildOf(content),
                ui::row(),
                children![ui::label(spec.label)],
            ))
            .id();
        let control = SettingControl(spec);
        match &spec.control {
            // `sync_controls` shows its value within the frame.
            Control::Toggle { .. } => {
                commands.spawn((ChildOf(row), ui::toggle(), control));
            }
            Control::Slider {
                get, range, step, ..
            } => {
                let slider = ui::slider(get(settings), range.clone(), *step);
                commands.spawn((ChildOf(row), slider, control));
            }
            Control::Choice { .. } => {
                commands.spawn((ChildOf(row), ui::stepper(), control));
            }
            Control::Microphone => {
                commands.spawn((ChildOf(row), ui::stepper(), MicrophoneChoice));
            }
            Control::MicrophoneLevel => {
                let level = commands
                    .spawn((
                        Node {
                            width: percent(0),
                            height: percent(100),
                            ..default()
                        },
                        ui::raised(palette::HEALTH).0,
                        MicrophoneMeter,
                    ))
                    .id();
                commands
                    .spawn((
                        ChildOf(row),
                        Node {
                            width: CONTROL_WIDTH,
                            height: px(14),
                            padding: px(1).all(),
                            border: px(2).all(),
                            ..default()
                        },
                        ui::sunken(palette::FIELD),
                    ))
                    .add_child(level);
            }
        }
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

/// Shows the current value of every setting control: the settings are the source of truth.
fn sync_controls(
    settings: Res<Settings>,
    controls: Query<(
        Entity,
        &SettingControl,
        Option<&SliderValue>,
        Has<Checked>,
        &Children,
    )>,
    mut texts: Query<&mut Text, With<ValueText>>,
    mut commands: Commands,
) {
    for (entity, SettingControl(spec), slider_value, checked, children) in &controls {
        let text = match &spec.control {
            Control::Toggle { get, .. } => {
                match (get(&settings), checked) {
                    (true, false) => commands.entity(entity).insert(Checked),
                    (false, true) => commands.entity(entity).remove::<Checked>(),
                    _ => continue,
                };
                continue;
            }
            Control::Slider { get, format, .. } => {
                let value = get(&settings);
                if slider_value.is_some_and(|current| current.0 != value) {
                    commands.entity(entity).insert(SliderValue(value));
                }
                format(value)
            }
            Control::Choice { options, get, .. } => options
                .get(get(&settings))
                .copied()
                .unwrap_or_default()
                .to_owned(),
            // Shown by their own systems.
            Control::Microphone | Control::MicrophoneLevel => continue,
        };
        for child in children.iter() {
            if let Ok(mut value_text) = texts.get_mut(child)
                && value_text.0 != text
            {
                value_text.0.clone_from(&text);
            }
        }
    }
}

fn sync_binding_buttons(
    settings: Res<Settings>,
    capture: Res<BindingCapture>,
    device: Res<ActiveGamepad>,
    buttons: Query<(Entity, &BindingButton, &Children)>,
    mut texts: Query<(Option<&mut GlyphText>, &mut TextColor), With<Text>>,
    mut commands: Commands,
) {
    for (entity, button, children) in &buttons {
        let bound = settings.bindings.get(button.action).get(button.slot);
        let (label, color) = match bound {
            _ if capture.button == Some(entity) => ("...".to_owned(), palette::TEXT),
            Some(bound) => (bound.label(device.0.unwrap_or_default()), palette::TEXT),
            None => ("Unbound".to_owned(), palette::TEXT_MUTED),
        };
        for child in children.iter() {
            if let Ok((text, mut text_color)) = texts.get_mut(child) {
                match text {
                    Some(mut text) => {
                        if text.0 != label {
                            text.0.clone_from(&label);
                        }
                    }
                    None => {
                        commands.entity(child).insert(GlyphText(label.clone()));
                    }
                }
                text_color.set_if_neq(TextColor(color));
            }
        }
    }
}

/// Asks before changing bindings other than the one the player is on.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct ConfirmDialog {
    /// The button that gets the focus back once the dialog closes.
    return_to: Entity,
}

/// What the reset dialog warns of: what will be lost, and what won't.
fn reset_warning(gamepad: bool) -> &'static str {
    if gamepad {
        "Your gamepad buttons will be lost. Keys and mouse buttons are kept."
    } else {
        "Your keys and mouse buttons will be lost. Gamepad buttons are kept."
    }
}

/// A dialog with only its safe answer, first and focused: pressing twice by mistake changes
/// nothing. Returns its panel, for the button that goes ahead.
fn spawn_dialog(
    commands: &mut Commands,
    return_to: Entity,
    question: String,
    warning: String,
) -> Entity {
    let screen = commands
        .spawn((
            Name::new("Confirmation"),
            DespawnOnExit(SettingsMenu::Open),
            ConfirmDialog { return_to },
            ui::screen(),
            GlobalZIndex(1),
            BackgroundColor(palette::OVERLAY),
            // The focus stays within the dialog.
            TabGroup::modal(),
        ))
        .id();
    let panel = commands
        .spawn((
            ChildOf(screen),
            ui::panel(),
            children![
                (ui::label(""), GlyphText(question)),
                (ui::caption(""), GlyphText(warning)),
            ],
        ))
        .id();
    commands.spawn((
        ChildOf(panel),
        ui::button("Cancel"),
        BackButton,
        AutoFocus,
        observe(
            |_: On<Activate>,
             dialogs: Query<(Entity, &ConfirmDialog)>,
             mut focus: ResMut<InputFocus>,
             mut commands: Commands| {
                close_dialog(&dialogs, &mut focus, &mut commands);
            },
        ),
    ));
    panel
}

/// What it resets is settled when it opens: picking up the mouse to answer doesn't change it.
fn spawn_reset_dialog(commands: &mut Commands, gamepad: bool, return_to: Entity) {
    let question = format!("{}?", reset_label(Section::Bindings, gamepad));
    let warning = reset_warning(gamepad).to_owned();
    let panel = spawn_dialog(commands, return_to, question, warning);
    commands.spawn((
        ChildOf(panel),
        ui::secondary_button("Reset"),
        observe(
            move |_: On<Activate>,
                  dialogs: Query<(Entity, &ConfirmDialog)>,
                  mut focus: ResMut<InputFocus>,
                  mut settings: ResMut<Settings>,
                  mut commands: Commands| {
                Section::Bindings.reset(&mut settings, gamepad);
                close_dialog(&dialogs, &mut focus, &mut commands);
            },
        ),
    ));
}

/// A button waiting to be given to a binding.
#[derive(Clone, Copy, Debug)]
struct Rebinding {
    action: Action,
    slot: Slot,
    button: InputButton,
}

/// The question and the consequences of a swap, if the button belongs to another action. The
/// other action may be far down the list: the dialog is what shows it changes.
fn swap_warning(
    bindings: &KeyBindings,
    wanted: Rebinding,
    pad: PadStyle,
) -> Option<(String, String)> {
    let Rebinding {
        action,
        slot,
        button,
    } = wanted;
    let (other, _) = bindings.holder(button)?;
    if other == action || !slot.accepts(button) {
        return None;
    }
    let name = button.label(pad);
    let question = format!("{name} is already used by \"{}\"", other.label());
    let theirs = match bindings.get(action).get(slot) {
        Some(previous) => format!("\"{}\" takes {}", other.label(), previous.label(pad)),
        None => format!("\"{}\" loses it and gets nothing", other.label()),
    };
    let consequences = format!("\"{}\" takes {name}.\n{theirs}.", action.label());
    Some((question, consequences))
}

/// Gives a button to a binding, asking first if another action loses it.
fn rebind(
    commands: &mut Commands,
    settings: &mut ResMut<Settings>,
    wanted: Rebinding,
    pad: PadStyle,
    return_to: Entity,
) {
    let Some((question, consequences)) = swap_warning(&settings.bindings, wanted, pad) else {
        settings
            .bindings
            .bind(wanted.action, wanted.slot, Some(wanted.button));
        commands.trigger(PlaySound::new(SoundEffect::Confirm));
        return;
    };
    let panel = spawn_dialog(commands, return_to, question, consequences);
    commands.spawn((
        ChildOf(panel),
        ui::secondary_button("Swap"),
        observe(
            move |_: On<Activate>,
                  dialogs: Query<(Entity, &ConfirmDialog)>,
                  mut focus: ResMut<InputFocus>,
                  mut settings: ResMut<Settings>,
                  mut commands: Commands| {
                settings
                    .bindings
                    .bind(wanted.action, wanted.slot, Some(wanted.button));
                close_dialog(&dialogs, &mut focus, &mut commands);
            },
        ),
    ));
}

/// Closes the dialog, and gives the focus back to the button that opened it.
fn close_dialog(
    dialogs: &Query<(Entity, &ConfirmDialog)>,
    focus: &mut InputFocus,
    commands: &mut Commands,
) {
    for (entity, dialog) in dialogs {
        commands.entity(entity).despawn();
        focus.set(dialog.return_to, FocusCause::Navigated);
    }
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

/// The choice of the microphone.
#[derive(Component, Clone, Copy, Debug)]
struct MicrophoneChoice;

/// The bar of the microphone's level.
#[derive(Component, Clone, Copy, Debug)]
struct MicrophoneMeter;

/// Names longer than this, in characters, are cut: they must fit in the choice.
const MAX_DEVICE_NAME: usize = 22;

/// Lists the microphones when their choice is shown: one may have been plugged in since.
fn list_microphones(
    choices: Query<(), Added<MicrophoneChoice>>,
    mut devices: ResMut<InputDevices>,
) {
    if !choices.is_empty() {
        devices.refresh();
    }
}

/// The choices: the system's default, then every device found.
fn microphone_options(devices: &InputDevices) -> Vec<Option<String>> {
    let found = devices
        .list
        .iter()
        .flatten()
        .map(|(id, _)| Some(id.clone()));
    core::iter::once(None).chain(found).collect()
}

fn on_microphone_stepped(
    step: On<StepChoice>,
    choices: Query<(), With<MicrophoneChoice>>,
    devices: Res<InputDevices>,
    mut settings: ResMut<Settings>,
) {
    if !choices.contains(step.entity) {
        return;
    }
    let options = microphone_options(&devices);
    // A device that isn't connected anymore counts as the default.
    let current = options
        .iter()
        .position(|option| *option == settings.audio.microphone)
        .unwrap_or_default();
    let index = (current as i32 + step.delta).rem_euclid(options.len() as i32);
    settings.audio.microphone = options[index as usize].clone();
}

fn sync_microphone_choice(
    settings: Res<Settings>,
    devices: Res<InputDevices>,
    choices: Query<&Children, With<MicrophoneChoice>>,
    mut texts: Query<&mut Text, With<ValueText>>,
) {
    let name = match &settings.audio.microphone {
        None => "System default",
        Some(id) => match devices.name(id) {
            Some(name) => name,
            None if devices.list.is_none() => "…",
            None => "Not connected",
        },
    };
    let text = if name.chars().count() > MAX_DEVICE_NAME {
        let cut: String = name.chars().take(MAX_DEVICE_NAME - 1).collect();
        format!("{}…", cut.trim_end())
    } else {
        name.to_owned()
    };
    for children in &choices {
        for child in children.iter() {
            if let Ok(mut value) = texts.get_mut(child)
                && value.0 != text
            {
                value.0.clone_from(&text);
            }
        }
    }
}

/// While push to talk is held, the microphone records (nothing is sent) and its level shows.
fn test_microphone(
    settings: Res<Settings>,
    buttons: Res<ButtonInput<InputButton>>,
    capture: Res<BindingCapture>,
    mut microphone: ResMut<Microphone>,
    mut meters: Query<&mut Node, With<MicrophoneMeter>>,
) {
    if meters.is_empty() {
        return;
    }
    let testing = settings.audio.voice_chat
        && capture.button.is_none()
        && settings.bindings.pressed(Action::PushToTalk, &buttons);
    if testing {
        microphone.record(&settings.audio);
    }
    for mut meter in &mut meters {
        meter.width = percent(microphone.level() * 100.0);
    }
}

/// What to press while a binding waits: the popup is the only place saying how to get out of it.
fn capture_prompt(slot: Slot, device: Option<PadStyle>) -> String {
    let wanted = match slot {
        Slot::Gamepad => "Press a button of the gamepad.",
        Slot::Primary | Slot::Secondary => "Press a key or a mouse button, or scroll.",
    };
    let (cancel, unbind) = match device {
        Some(style) => (
            style.name(GamepadButton::Start),
            style.name(GamepadButton::Select),
        ),
        None => ("Escape".to_owned(), "Delete".to_owned()),
    };
    format!("{wanted}\n{cancel}: cancel · {unbind}: unbind")
}

fn sync_capture_overlay(
    capture: Res<BindingCapture>,
    device: Res<ActiveGamepad>,
    buttons: Query<&BindingButton>,
    overlays: Query<Entity, With<CaptureOverlay>>,
    mut commands: Commands,
) {
    let capturing = capture.button.and_then(|button| buttons.get(button).ok());
    let Some(button) = capturing else {
        for overlay in &overlays {
            commands.entity(overlay).despawn();
        }
        return;
    };
    if !overlays.is_empty() {
        return;
    }
    let prompt = capture_prompt(button.slot, device.0);
    commands.spawn((
        Name::new("Binding capture"),
        DespawnOnExit(SettingsMenu::Open),
        CaptureOverlay,
        ui::screen(),
        GlobalZIndex(1),
        BackgroundColor(palette::OVERLAY),
        // Clicking it must not take the focus away from the binding button.
        observe(|mut acquire: On<AcquireFocus>| acquire.propagate(false)),
        children![(
            ui::panel(),
            children![
                ui::label(button.action.label()),
                (ui::caption(""), GlyphText(prompt)),
            ],
        )],
    ));
}

fn on_toggle_changed(
    change: On<ValueChange<bool>>,
    controls: Query<&SettingControl>,
    mut settings: ResMut<Settings>,
) {
    if let Ok(SettingControl(spec)) = controls.get(change.source)
        && let Control::Toggle { set, .. } = &spec.control
    {
        set(&mut settings, change.value);
    }
}

fn on_slider_changed(
    change: On<ValueChange<f32>>,
    controls: Query<&SettingControl>,
    mut settings: ResMut<Settings>,
) {
    if let Ok(SettingControl(spec)) = controls.get(change.source)
        && let Control::Slider {
            set, range, step, ..
        } = &spec.control
    {
        set(&mut settings, snap(change.value, range, *step));
    }
}

/// Rounds a slider value to the nearest step, so that repeated steps don't accumulate float
/// errors (0.1 + 0.1 + 0.1 ≠ 0.3) and mouse input lands on round values.
fn snap(value: f32, range: &RangeInclusive<f32>, step: f32) -> f32 {
    let start = *range.start();
    let steps = ((value - start) / step).round();
    (start + steps * step).clamp(start, *range.end())
}

fn on_choice_stepped(
    step: On<StepChoice>,
    controls: Query<&SettingControl>,
    mut settings: ResMut<Settings>,
) {
    if let Ok(SettingControl(spec)) = controls.get(step.entity)
        && let Control::Choice { options, get, set } = &spec.control
    {
        let count = options.len() as i32;
        let index = (get(&settings) as i32 + step.delta).rem_euclid(count.max(1));
        set(&mut settings, index as usize);
    }
}

fn on_binding_activated(
    activate: On<Activate>,
    buttons: Query<(), With<BindingButton>>,
    frame: Res<FrameCount>,
    mut capture: ResMut<BindingCapture>,
) {
    if buttons.contains(activate.entity)
        && capture.button.is_none()
        && capture.changed_on_frame != frame.0
    {
        capture.button = Some(activate.entity);
        capture.changed_on_frame = frame.0;
    }
}

/// While a binding button waits for a key, the next key press becomes its binding (Escape
/// cancels, Delete or Backspace unbind). Otherwise, Delete or Backspace unbind the focused
/// button's key.
fn on_binding_key(
    mut input: On<FocusedInput<KeyboardInput>>,
    buttons: Query<&BindingButton>,
    frame: Res<FrameCount>,
    mut capture: ResMut<BindingCapture>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut settings: ResMut<Settings>,
    device: Res<ActiveGamepad>,
    mut commands: Commands,
) {
    let Ok(&BindingButton { action, slot }) = buttons.get(input.focused_entity) else {
        return;
    };
    let (pressed, repeat, key_code) = (
        input.input.state.is_pressed(),
        input.input.repeat,
        input.input.key_code,
    );
    let capturing = capture.button == Some(input.focused_entity);
    if capturing {
        // Keep every key from the rest of the UI (Tab, arrows...) while waiting for one.
        input.propagate(false);
    }
    if !pressed || repeat {
        return;
    }
    if !capturing {
        if matches!(key_code, KeyCode::Delete | KeyCode::Backspace) {
            input.propagate(false);
            settings.bindings.bind(action, slot, None);
            commands.trigger(PlaySound::new(SoundEffect::Back));
        }
        return;
    }
    if capture.changed_on_frame == frame.0 {
        return; // The press that started the capture.
    }
    let unbinds = matches!(key_code, KeyCode::Delete | KeyCode::Backspace);
    // A gamepad button is awaited (see `capture_buttons`): keys only cancel or unbind.
    if slot == Slot::Gamepad && key_code != KeyCode::Escape && !unbinds {
        return;
    }
    capture.button = None;
    capture.changed_on_frame = frame.0;
    if key_code == KeyCode::Escape {
        // Escape must not also close the menu, which reads it later in the frame.
        keys.clear_just_pressed(KeyCode::Escape);
        commands.trigger(PlaySound::new(SoundEffect::Back));
    } else if unbinds {
        settings.bindings.bind(action, slot, None);
        commands.trigger(PlaySound::new(SoundEffect::Back));
    } else {
        let wanted = Rebinding {
            action,
            slot,
            button: InputButton::Key(key_code),
        };
        let pad = device.0.unwrap_or_default();
        rebind(
            &mut commands,
            &mut settings,
            wanted,
            pad,
            input.focused_entity,
        );
    }
}

/// Where the arrows lead in the bindings page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Destination {
    Binding(Action, Slot),
    /// The tab above the grid.
    Tab,
    /// The buttons below it.
    Reset,
    Back,
    /// The edge of the grid: the focus stays.
    Nowhere,
}

fn has_slot(action: Action, slot: Slot) -> bool {
    slot == Slot::Gamepad || !action.is_gamepad_only()
}

/// From a binding button: Up and Down stay in its column (skipping the rows without it), Left and
/// Right in its row.
fn from_binding(action: Action, slot: Slot, key: KeyCode) -> Destination {
    let row = Action::ALL
        .iter()
        .position(|candidate| *candidate == action);
    let (Some(row), Some(column)) = (row, Slot::ALL.iter().position(|other| *other == slot)) else {
        return Destination::Nowhere;
    };
    let in_column = |candidate: &&Action| has_slot(**candidate, slot);
    let beside = |column: Option<usize>| {
        column
            .and_then(|column| Slot::ALL.get(column))
            .filter(|slot| has_slot(action, **slot))
            .map_or(Destination::Nowhere, |slot| {
                Destination::Binding(action, *slot)
            })
    };
    match key {
        KeyCode::ArrowUp => (Action::ALL[..row].iter().rev().find(in_column))
            .map_or(Destination::Tab, |above| Destination::Binding(*above, slot)),
        KeyCode::ArrowDown => (Action::ALL[row + 1..].iter().find(in_column))
            .map_or(Destination::Reset, |below| {
                Destination::Binding(*below, slot)
            }),
        KeyCode::ArrowLeft => beside(column.checked_sub(1)),
        KeyCode::ArrowRight => beside(Some(column + 1)),
        _ => Destination::Nowhere,
    }
}

/// Moves the focus through the bindings as the grid they are, rather than one button after the
/// other.
fn navigate_bindings(
    mut input: On<FocusedInput<KeyboardInput>>,
    section: Res<CurrentSection>,
    capture: Res<BindingCapture>,
    frame: Res<FrameCount>,
    bindings: Query<(Entity, &BindingButton)>,
    tabs: Query<(Entity, &SectionTab)>,
    reset: Query<Entity, With<ResetButton>>,
    back: Query<Entity, With<SettingsBackButton>>,
    mut focus: ResMut<InputFocus>,
    mut visible: ResMut<InputFocusVisible>,
) {
    let key = input.input.key_code;
    let arrow = matches!(
        key,
        KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::ArrowLeft | KeyCode::ArrowRight
    );
    // An arrow being captured, or just captured, is a binding.
    if section.0 != Section::Bindings
        || !arrow
        || !input.input.state.is_pressed()
        || capture.button.is_some()
        || capture.changed_on_frame == frame.0
    {
        return;
    }
    let focused = input.focused_entity;
    let destination = if let Ok((_, button)) = bindings.get(focused) {
        from_binding(button.action, button.slot, key)
    } else if reset.contains(focused) || back.contains(focused) {
        match key {
            KeyCode::ArrowUp => {
                Destination::Binding(Action::ALL[Action::ALL.len() - 1], Slot::Gamepad)
            }
            KeyCode::ArrowLeft => Destination::Reset,
            KeyCode::ArrowRight => Destination::Back,
            _ => Destination::Nowhere,
        }
    } else if tabs.contains(focused) && key == KeyCode::ArrowUp {
        // The top: a direction held up stops here instead of coming back from the bottom.
        Destination::Nowhere
    } else {
        // The tabs and everything else keep their other arrows.
        return;
    };
    input.propagate(false);
    let target = match destination {
        Destination::Binding(action, slot) => bindings
            .iter()
            .find(|(_, button)| button.action == action && button.slot == slot)
            .map(|(entity, _)| entity),
        Destination::Tab => tabs
            .iter()
            .find(|(_, tab)| tab.0 == Section::Bindings)
            .map(|(entity, _)| entity),
        Destination::Reset => reset.iter().next(),
        Destination::Back => back.iter().next(),
        Destination::Nowhere => None,
    };
    if let Some(target) = target {
        focus.set(target, FocusCause::Navigated);
        visible.0 = true;
    }
}

/// While a binding button waits, a click, a scroll or a gamepad button (as its slot accepts)
/// becomes its binding too.
fn capture_buttons(
    buttons: Res<ButtonInput<InputButton>>,
    binding_buttons: Query<&BindingButton>,
    frame: Res<FrameCount>,
    mut capture: ResMut<BindingCapture>,
    mut settings: ResMut<Settings>,
    device: Res<ActiveGamepad>,
    mut commands: Commands,
) {
    let waiting = capture
        .button
        .and_then(|button| binding_buttons.get(button).ok());
    let Some(&BindingButton { action, slot }) = waiting else {
        return;
    };
    if capture.changed_on_frame == frame.0 {
        return; // The click that started the capture.
    }
    // Keys go through the focused widget instead (see `on_binding_key`).
    let pressed = buttons
        .get_just_pressed()
        .copied()
        .find(|button| !matches!(button, InputButton::Key(_)) && slot.accepts(*button));
    if let Some(button) = pressed
        && let Some(return_to) = capture.button
    {
        capture.button = None;
        capture.changed_on_frame = frame.0;
        let wanted = Rebinding {
            action,
            slot,
            button,
        };
        let pad = device.0.unwrap_or_default();
        rebind(&mut commands, &mut settings, wanted, pad, return_to);
    }
}

/// Whatever takes the focus away cancels the capture.
fn cancel_capture_on_focus_loss(focus: Res<InputFocus>, mut capture: ResMut<BindingCapture>) {
    if capture.button.is_some() && capture.button != focus.get() {
        capture.button = None;
    }
}

fn stop_capture(mut capture: ResMut<BindingCapture>) {
    capture.button = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bindings_are_navigated_as_a_grid() {
        use Destination::{Binding, Nowhere, Reset, Tab};
        let from = from_binding;
        let (up, down) = (KeyCode::ArrowUp, KeyCode::ArrowDown);
        let (left, right) = (KeyCode::ArrowLeft, KeyCode::ArrowRight);
        let jump = |slot, key| from(Action::Jump, slot, key);
        assert_eq!(jump(Slot::Gamepad, up), Binding(Action::Run, Slot::Gamepad));
        assert_eq!(
            jump(Slot::Primary, down),
            Binding(Action::Crouch, Slot::Primary)
        );
        assert_eq!(
            jump(Slot::Primary, right),
            Binding(Action::Jump, Slot::Secondary)
        );
        assert_eq!(
            jump(Slot::Gamepad, left),
            Binding(Action::Jump, Slot::Secondary)
        );
        assert_eq!(jump(Slot::Primary, left), Nowhere);
        assert_eq!(jump(Slot::Gamepad, right), Nowhere);
        // Out of the grid, at the top and at the bottom.
        assert_eq!(from(Action::ALL[0], Slot::Secondary, up), Tab);
        assert_eq!(from(Action::PushToTalk, Slot::Primary, down), Reset);
        // The wheel only has a gamepad button: the keyboard columns go past it.
        assert_eq!(
            from(Action::PreviousSlot, Slot::Primary, down),
            Binding(Action::Chat, Slot::Primary)
        );
        assert_eq!(
            from(Action::PreviousSlot, Slot::Gamepad, down),
            Binding(Action::ItemWheel, Slot::Gamepad)
        );
        assert_eq!(from(Action::ItemWheel, Slot::Gamepad, left), Nowhere);
    }

    #[test]
    fn taking_the_button_of_another_action_is_confirmed() {
        let bindings = KeyBindings::default();
        let pad = PadStyle::Xbox;
        let wanted = |action, button| Rebinding {
            action,
            slot: Slot::Gamepad,
            button: InputButton::Pad(button),
        };
        let (question, consequences) =
            swap_warning(&bindings, wanted(Action::Jump, GamepadButton::East), pad).unwrap();
        assert_eq!(question, "B is already used by \"Crouch\"");
        assert_eq!(consequences, "\"Jump\" takes B.\n\"Crouch\" takes A.");
        let (_, consequences) =
            swap_warning(&bindings, wanted(Action::Chat, GamepadButton::East), pad).unwrap();
        assert!(consequences.ends_with("\"Crouch\" loses it and gets nothing."));
        // A free button, or the one already there, is bound right away.
        for button in [GamepadButton::DPadLeft, GamepadButton::South] {
            assert_eq!(
                swap_warning(&bindings, wanted(Action::Jump, button), pad),
                None
            );
        }
    }

    #[test]
    fn sections_follow_each_other_in_a_circle() {
        assert_eq!(neighbor_section(Section::Gameplay, 1), Section::Bindings);
        assert_eq!(neighbor_section(Section::Gameplay, -1), Section::Audio);
        assert_eq!(neighbor_section(Section::Audio, 1), Section::Gameplay);
    }

    fn all_specs() -> impl Iterator<Item = &'static SettingSpec> {
        Section::ALL.into_iter().flat_map(Section::specs)
    }

    #[test]
    fn controls_read_back_what_they_write() {
        let mut settings = Settings::default();
        for spec in all_specs() {
            match &spec.control {
                Control::Toggle { get, set } => {
                    let flipped = !get(&settings);
                    set(&mut settings, flipped);
                    assert_eq!(get(&settings), flipped, "{}", spec.label);
                }
                Control::Slider {
                    get, set, range, ..
                } => {
                    set(&mut settings, *range.end());
                    assert_eq!(get(&settings), *range.end(), "{}", spec.label);
                }
                Control::Choice { options, get, set } => {
                    for index in 0..options.len() {
                        set(&mut settings, index);
                        assert_eq!(get(&settings), index, "{}", spec.label);
                    }
                }
                Control::Microphone | Control::MicrophoneLevel => {}
            }
        }
        assert_ne!(settings, Settings::default());
    }

    #[test]
    fn the_default_microphone_comes_first() {
        let devices = InputDevices {
            list: Some(vec![("alsa:mic".into(), "Headset".into())]),
            ..default()
        };
        assert_eq!(
            microphone_options(&devices),
            [None, Some("alsa:mic".to_owned())]
        );
        assert_eq!(microphone_options(&InputDevices::default()), [None]);
    }

    #[test]
    fn slider_steps_fit_their_range_and_defaults() {
        let defaults = Settings::default();
        for spec in all_specs() {
            if let Control::Slider {
                get, range, step, ..
            } = &spec.control
            {
                let span = range.end() - range.start();
                let steps = span / step;
                assert!((steps - steps.round()).abs() < 1e-4, "{}", spec.label);
                let default = get(&defaults);
                assert_eq!(snap(default, range, *step), default, "{}", spec.label);
            }
        }
    }

    #[test]
    fn snapping_rounds_to_steps_within_range() {
        let range = 0.0..=1.0;
        assert_eq!(snap(0.1 + 0.1 + 0.1, &range, 0.05), 0.3);
        assert_eq!(snap(0.62, &range, 0.05), 0.6);
        assert_eq!(snap(1.3, &range, 0.05), 1.0);
        assert_eq!(snap(-0.2, &range, 0.05), 0.0);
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
