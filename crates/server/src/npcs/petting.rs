//! Players with empty hands pet the cats they click: each click is a pat that everyone sees.

use crate::players::{JustPressed, PlayerActionSystems};
use bevy::prelude::*;
use lightyear::prelude::input::native::ActionState;
use sukid_shared::inventory::{Inventory, SelectedSlot};
use sukid_shared::life::Life;
use sukid_shared::npc::{NpcCaster, Pats, petted};
use sukid_shared::player;
use sukid_shared::props::PropCaster;
use sukid_shared::protocol::{Actions, PlayerInput, Position, Stance};

pub(super) fn plugin(app: &mut App) {
    app.add_systems(FixedUpdate, pet.in_set(PlayerActionSystems));
}

/// A click is a press, which needs the button released in between: a player pats at most every
/// other tick, whatever its client sends.
fn pet(
    players: Query<(
        &JustPressed,
        &ActionState<PlayerInput>,
        &Position,
        &Stance,
        &Inventory,
        &SelectedSlot,
        &Life,
    )>,
    creatures: NpcCaster,
    props: PropCaster,
    mut pats: Query<&mut Pats>,
) {
    for (pressed, input, feet, stance, inventory, selected, life) in &players {
        let empty_hands = inventory.get(selected.0).is_none();
        if !pressed.contains(Actions::USE) || !empty_hands || !life.is_alive() {
            continue;
        }
        let eye = player::eye_position(feet.0, *stance);
        let aim = input.0.aim();
        let Some(creature) = petted(creatures.target(eye, aim), props.target(eye, aim)) else {
            continue;
        };
        if let Ok(mut pats) = pats.get_mut(creature.entity) {
            pats.0 = pats.0.wrapping_add(1);
        }
    }
}
