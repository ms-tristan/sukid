//! The samovars' warmth (see [`sukid_shared::samovar`]): once a second, whoever stays by one that
//! stands, and that nobody drags, gets a little health back.

use crate::combat::Heal;
use bevy::prelude::*;
use bevy::time::common_conditions::on_timer;
use core::time::Duration;
use sukid_shared::life::Life;
use sukid_shared::props::{Grabbed, PropKind};
use sukid_shared::protocol::{Orientation, PlayerId, Position};
use sukid_shared::samovar::{COMFORT, WARMTH, is_upright};

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(FixedUpdate, warm.run_if(on_timer(Duration::from_secs(1))));
}

fn warm(
    samovars: Query<(&PropKind, &Position, &Orientation), Without<Grabbed>>,
    players: Query<(Entity, &Position, &Life), With<PlayerId>>,
    mut heals: MessageWriter<Heal>,
) {
    let warming: Vec<Vec3> = samovars
        .iter()
        .filter(|(kind, _, turn)| **kind == PropKind::Samovar && is_upright(turn.0))
        .map(|(_, at, _)| at.0)
        .collect();
    for (target, feet, life) in &players {
        if life.is_alive() && warming.iter().any(|at| at.distance(feet.0) < WARMTH) {
            heals.write(Heal {
                target,
                amount: COMFORT,
            });
        }
    }
}
