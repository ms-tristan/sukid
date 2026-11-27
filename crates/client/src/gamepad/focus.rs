//! A gamepad doesn't care which window is in front: unlike the keyboard and mouse, it would keep
//! acting on the game behind another one. While the window isn't focused, the pads are at rest.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

/// Releases every button and centers every stick, before anything reads them. A button still held
/// when the focus comes back does nothing until pressed again.
pub(super) fn ignore_unfocused_pads(
    window: Query<&Window, With<PrimaryWindow>>,
    mut gamepads: Query<&mut Gamepad>,
) {
    if window.single().is_ok_and(|window| !window.focused) {
        for mut gamepad in &mut gamepads {
            gamepad.digital_mut().reset_all();
            let axes: Vec<_> = gamepad.analog().all_axes().copied().collect();
            for axis in axes {
                gamepad.analog_mut().set(axis, 0.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::settings::Settings;
    use bevy::input::gamepad::{
        GamepadConnection, GamepadConnectionEvent, RawGamepadAxisChangedEvent,
        RawGamepadButtonChangedEvent, RawGamepadEvent,
    };
    use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
    use bevy::prelude::*;
    use bevy::window::PrimaryWindow;

    #[test]
    fn pads_are_ignored_while_the_window_is_not_focused() {
        let mut app = App::new();
        app.add_plugins(bevy::input::InputPlugin);
        app.init_resource::<Time>();
        app.init_resource::<AccumulatedMouseMotion>();
        app.init_resource::<AccumulatedMouseScroll>();
        app.init_resource::<Settings>();
        crate::gamepad::plugin(&mut app);
        let window = app
            .world_mut()
            .spawn((
                Window {
                    focused: false,
                    ..default()
                },
                PrimaryWindow,
            ))
            .id();
        let pad = app.world_mut().spawn_empty().id();
        app.world_mut().write_message(GamepadConnectionEvent::new(
            pad,
            GamepadConnection::Connected {
                name: "Test pad".to_owned(),
                vendor_id: None,
                product_id: None,
            },
        ));
        app.update();
        let press = |app: &mut App, value| {
            app.world_mut().write_message(RawGamepadEvent::Button(
                RawGamepadButtonChangedEvent::new(pad, GamepadButton::South, value),
            ));
            app.update();
        };

        app.world_mut()
            .write_message(RawGamepadEvent::Axis(RawGamepadAxisChangedEvent::new(
                pad,
                GamepadAxis::LeftStickY,
                -1.0,
            )));
        press(&mut app, 1.0);
        let gamepad = app.world().get::<Gamepad>(pad).unwrap();
        assert!(!gamepad.pressed(GamepadButton::South));
        assert_eq!(gamepad.left_stick(), Vec2::ZERO);
        // Neither the menus' keys.
        let keys = app.world().resource::<ButtonInput<KeyCode>>();
        assert_eq!(keys.get_pressed().count(), 0);

        // Back in front, a new press counts again.
        press(&mut app, 0.0);
        app.world_mut().get_mut::<Window>(window).unwrap().focused = true;
        press(&mut app, 1.0);
        let keys = app.world().resource::<ButtonInput<KeyCode>>();
        assert!(keys.pressed(KeyCode::Enter));
    }
}
