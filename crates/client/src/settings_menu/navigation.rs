//! Moving through the bindings with the arrows, or the D-pad of a gamepad.

use super::bindings::BindingButton;
use super::bindings::BindingCapture;
use super::{CurrentSection, ResetButton, Section, SectionTab, SettingsBackButton};
use crate::settings::{Action, Slot};
use bevy::diagnostic::FrameCount;
use bevy::input::keyboard::KeyboardInput;
use bevy::input_focus::{FocusCause, FocusedInput, InputFocus, InputFocusVisible};
use bevy::prelude::*;

pub(super) fn plugin(app: &mut App) {
    app.add_observer(navigate_bindings);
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
}
