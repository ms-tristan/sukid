//! The settings other than the bindings: each is a [`SettingSpec`], shown as a slider, a toggle
//! or a choice. Adding a setting to the menu is adding a spec.

use super::SettingsMenu;
use super::microphone::{MicrophoneChoice, spawn_meter};
use crate::settings::{
    self, ButtonMode, DisplayMode, FrameRateLimit, Resolution, ScreenFilter, Settings,
};
use crate::ui::{self, StepChoice, ValueText};
use bevy::prelude::*;
use bevy::ui::Checked;
use bevy::ui_widgets::{SliderValue, ValueChange};
use core::ops::RangeInclusive;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Update, sync_controls.run_if(in_state(SettingsMenu::Open)));
    app.add_observer(on_toggle_changed)
        .add_observer(on_slider_changed)
        .add_observer(on_choice_stepped);
}

/// A line of the menu, and how to read and write its value.
pub(super) struct SettingSpec {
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

pub(super) const GAMEPLAY: &[SettingSpec] = &[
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
        label: "Head bob",
        control: Control::Slider {
            get: |settings| settings.gameplay.head_bob,
            set: |settings, value| settings.gameplay.head_bob = value,
            range: settings::VOLUME_RANGE,
            step: 0.1,
            format: percentage,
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

pub(super) const HUD: &[SettingSpec] = &[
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

pub(super) const VIDEO: &[SettingSpec] = &[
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
        label: "Frame rate limit",
        control: Control::Choice {
            options: &["Off", "30", "60", "120", "144"],
            get: |settings| {
                FrameRateLimit::ALL
                    .iter()
                    .position(|limit| *limit == settings.video.frame_rate_limit)
                    .unwrap_or(0)
            },
            set: |settings, index| {
                settings.video.frame_rate_limit =
                    FrameRateLimit::ALL.get(index).copied().unwrap_or_default();
            },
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

pub(super) const AUDIO: &[SettingSpec] = &[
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
pub(super) struct SettingControl(&'static SettingSpec);

/// Shows the current value of every setting control: the settings are the source of truth.
pub(super) fn sync_controls(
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

/// A row per setting, with the widget that edits it.
pub(super) fn spawn_rows(
    commands: &mut Commands,
    content: Entity,
    specs: &'static [SettingSpec],
    settings: &Settings,
) {
    for spec in specs {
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
            Control::MicrophoneLevel => spawn_meter(commands, row),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings_menu::Section;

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
}
