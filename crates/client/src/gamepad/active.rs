//! Whether the player is using a gamepad, which the interface follows.

use super::sticks::tilt;
use super::style::{PadStyle, style_of};
use crate::settings::Settings;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;

/// The gamepad the player is using, if the last thing they touched is one: the interface then
/// names its buttons rather than keys.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ActiveGamepad(pub Option<PadStyle>);

pub(super) fn follow_device(
    gamepads: Query<(&Gamepad, Option<&Name>)>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    settings: Res<Settings>,
    mut active: ResMut<ActiveGamepad>,
) {
    let dead_zone = settings.gameplay.stick_dead_zone;
    let used = gamepads.iter().find(|(pad, _)| {
        pad.get_just_pressed().next().is_some()
            // Held too: a direction held in the menus types its keys again and again.
            || pad.digital().get_pressed().next().is_some()
            || tilt(pad.left_stick(), dead_zone) != Vec2::ZERO
            || tilt(pad.right_stick(), dead_zone) != Vec2::ZERO
    });
    // The gamepad first: in menus, it types keys on the same frame (see `type_keys`).
    if let Some((pad, name)) = used {
        active.set_if_neq(ActiveGamepad(Some(style_of(pad, name))));
    } else if keys.get_just_pressed().next().is_some()
        || mouse.get_just_pressed().next().is_some()
        || motion.delta != Vec2::ZERO
        || scroll.delta != Vec2::ZERO
        || gamepads.is_empty()
    {
        active.set_if_neq(ActiveGamepad(None));
    }
}
