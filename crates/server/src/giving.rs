//! Players give their own power to each other (see [`sukid_shared::battery`]), holding the pick-up button on
//! a teammate: on its feet, with a press of its own; down for want of any, as it would be revived, which goes
//! on from there once it has enough (see [`crate::combat`]).

use crate::players::{JustPressed, PlayerActionSystems};
use crate::ragdolls::Bodies;
use bevy::prelude::*;
use lightyear::prelude::PeerId;
use lightyear::prelude::input::native::ActionState;
use sukid_shared::battery::{self, Giving, Power};
use sukid_shared::life::Life;
use sukid_shared::player::{self, REACH, eye_position};
use sukid_shared::props::PropCaster;
use sukid_shared::protocol::{Actions, PlayerId, PlayerInput, Position, Stance};

/// Once started, it goes on this much further than the reach, in meters, wherever the player aims.
const MARGIN: f32 = 1.0;

pub(crate) fn plugin(app: &mut App) {
    // Before the press does anything else: with a teammate there, it isn't for the door behind it.
    app.add_systems(
        FixedUpdate,
        give_power
            .after(crate::players::detect_presses)
            .before(PlayerActionSystems),
    );
}

/// Starts, goes on with and ends gifts, and moves the power.
fn give_power(
    time: Res<Time<Fixed>>,
    caster: PropCaster,
    bodies: Bodies,
    mut players: Query<(
        (Entity, &PlayerId),
        (&JustPressed, &ActionState<PlayerInput>),
        (&Position, &Stance, &Life),
        &mut Power,
        &mut Giving,
    )>,
) {
    let gifts: Vec<(Entity, Option<(Entity, PeerId)>)> = players
        .iter()
        .map(
            |((giver, _), (pressed, input), (feet, stance, life), _, giving)| {
                let holds = life.is_alive() && input.0.actions().contains(Actions::PICK_UP);
                if !holds {
                    return (giver, None);
                }
                let eye = eye_position(feet.0, *stance);
                let takers = (players.iter()).filter(|((taker, _), _, (.., life), power, _)| {
                    *taker != giver && battery::takes(life, **power)
                });
                let goes_on = takers.clone().find(|((_, taker), _, (feet, _, life), ..)| {
                    let at = bodies.whereabouts(life, feet.0 + Vec3::Y * player::HEIGHT / 2.0);
                    giving.0 == Some(taker.0) && eye.distance(at) < REACH + MARGIN
                });
                let starts = || {
                    let aim = input.0.aim();
                    let body = (caster.target(eye, aim)).and_then(|hit| bodies.of(hit.entity));
                    let is_aimed =
                        |life: &Life| life.down().is_some_and(|down| Some(down.corpse) == body);
                    let downed = takers.clone().find(|(_, _, (.., life), ..)| is_aimed(life));
                    downed.or_else(|| {
                        let reach = caster.line_length(eye, aim.direction(), REACH);
                        let standing = (takers.clone())
                            .filter(|(_, _, (.., life), ..)| life.is_alive())
                            .map(|taker| (taker, taker.2.0.0, *taker.2.1));
                        battery::teammate(eye, aim.direction(), reach, standing)
                            .filter(|_| pressed.contains(Actions::PICK_UP))
                    })
                };
                let taker = goes_on.or_else(starts);
                (giver, taker.map(|((taker, id), ..)| (taker, id.0)))
            },
        )
        .collect();
    for (giver, to) in gifts {
        if let Some((taker, _)) = to
            && let Ok([mut from, mut to]) = players.get_many_mut([giver, taker])
        {
            battery::give(&mut from.3, &mut to.3, time.delta_secs());
        }
        if let Ok((.., mut giving)) = players.get_mut(giver) {
            giving.set_if_neq(Giving(to.map(|(_, id)| id)));
        }
    }
}
