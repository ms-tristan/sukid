//! The power being cut (see [`sukid_shared::blackout`]): the city's lamps go out, and it is heard.

use super::render::LampPower;
use crate::AppState;
use crate::audio::{PlaySound, SoundEffect};
use bevy::prelude::*;
use sukid_shared::blackout::Blackout;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Update, cut_the_power.run_if(in_state(AppState::InGame)));
    app.add_systems(OnExit(AppState::InGame), |mut power: ResMut<LampPower>| {
        *power = LampPower::default();
    });
}

/// The lamps go out, and the power is heard going down everywhere at once, unless it was before the player came.
fn cut_the_power(
    blackouts: Query<Ref<Blackout>, Changed<Blackout>>,
    mut lamps: ResMut<LampPower>,
    mut commands: Commands,
) {
    for blackout in &blackouts {
        *lamps = LampPower(if blackout.0 { 0.0 } else { 1.0 });
        if blackout.0 && !blackout.is_added() {
            commands.trigger(PlaySound::new(SoundEffect::PowerDown));
        }
    }
}
