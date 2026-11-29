//! The bindings: two keys and a gamepad button per action, and the capture that changes them.

use super::SettingsMenu;
use super::dialog::ConfirmDialog;
use super::dialog::{close_dialog, spawn_dialog};
use crate::audio::{PlaySound, SoundEffect};
use crate::gamepad::{ActiveGamepad, PadStyle};
use crate::settings::{Action, InputButton, KeyBindings, Settings, Slot};
use crate::ui::{self, GlyphText, palette};
use bevy::diagnostic::FrameCount;
use bevy::input::keyboard::KeyboardInput;
use bevy::input_focus::{AcquireFocus, FocusedInput, InputFocus};
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, observe};

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<BindingCapture>();
    app.add_systems(OnExit(SettingsMenu::Open), stop_capture);
    app.add_systems(
        Update,
        (
            (
                capture_buttons,
                cancel_capture_on_focus_loss,
                sync_capture_overlay,
            )
                .chain(),
            sync_binding_buttons,
        )
            .run_if(in_state(SettingsMenu::Open)),
    );
    app.add_observer(on_binding_activated)
        .add_observer(on_binding_key);
}

/// The width of a binding button, and of the two of the keyboard with the gap between them.
const BINDING_WIDTH: f32 = 110.0;

const KEY_COLUMNS_WIDTH: f32 = 2.0 * BINDING_WIDTH + 8.0;

/// A widget showing one of the buttons bound to an action. Activate it to change the button.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct BindingButton {
    pub(super) action: Action,
    pub(super) slot: Slot,
}

/// The grid of the bindings: a row per action, a column per slot.
pub(super) fn spawn_rows(commands: &mut Commands, content: Entity) {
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
}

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
    pub(super) button: Option<Entity>,
    pub(super) changed_on_frame: u32,
}

impl BindingCapture {
    pub fn is_capturing(&self) -> bool {
        self.button.is_some()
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

pub(super) fn stop_capture(mut capture: ResMut<BindingCapture>) {
    capture.button = None;
}

#[cfg(test)]
mod tests {
    use super::*;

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
        for button in [GamepadButton::DPadDown, GamepadButton::South] {
            assert_eq!(
                swap_warning(&bindings, wanted(Action::Jump, button), pad),
                None
            );
        }
    }
}
