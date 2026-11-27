//! The choice of the microphone, and its level while push to talk is held.

use super::SettingsMenu;
use super::bindings::BindingCapture;
use crate::microphone::{InputDevices, Microphone};
use crate::settings::{Action, InputButton, Settings};
use crate::ui::{self, CONTROL_WIDTH, StepChoice, ValueText, palette};
use bevy::prelude::*;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (list_microphones, sync_microphone_choice, test_microphone)
            .run_if(in_state(SettingsMenu::Open)),
    );
    app.add_observer(on_microphone_stepped);
}

/// The choice of the microphone.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct MicrophoneChoice;

/// The bar of the microphone's level.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct MicrophoneMeter;

/// The meter showing how loud the microphone is, in its row.
pub(super) fn spawn_meter(commands: &mut Commands, row: Entity) {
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

/// Names longer than this, in characters, are cut: they must fit in the choice.
const MAX_DEVICE_NAME: usize = 22;

/// Lists the microphones when their choice is shown: one may have been plugged in since.
pub(super) fn list_microphones(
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

pub(super) fn on_microphone_stepped(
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

pub(super) fn sync_microphone_choice(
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
pub(super) fn test_microphone(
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
