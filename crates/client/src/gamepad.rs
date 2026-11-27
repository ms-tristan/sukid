//! Playing with a gamepad: its sticks, the names of its buttons, and the menus. Which button does
//! what is in the bindings, with the keys.

mod active;
mod focus;
mod menus;
mod sticks;
mod style;

pub(crate) use active::ActiveGamepad;
pub(crate) use menus::MOVE_SYMBOLS;
pub(crate) use sticks::stick;
pub(crate) use style::PadStyle;

use bevy::input::InputSystems;
use bevy::input::gamepad::gamepad_event_processing_system;
use bevy::input::keyboard::keyboard_input_system;
use bevy::prelude::*;

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<ActiveGamepad>();
    // Between the two: the keys are typed on the frame the button is pressed. Before that, and
    // before anything else reads them, pads are put at rest if the window isn't in front.
    app.add_systems(
        PreUpdate,
        (focus::ignore_unfocused_pads, menus::type_keys)
            .chain()
            .in_set(InputSystems)
            .after(gamepad_event_processing_system)
            .before(keyboard_input_system),
    );
    app.add_systems(PreUpdate, active::follow_device.after(InputSystems));
}
