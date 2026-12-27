//! The downed (see [`Life::Downed`]): a teammate revives one by holding the pick-up button on its
//! body for [`REVIVE_TIME`]; otherwise it dies for good after [`BLEED_OUT`], sooner if it gives up,
//! holding Jump, or at once when nobody stands any more, or in a river. Their body is a ragdoll like
//! any other: players carry it as they carry props.
//!
//! [`BLEED_OUT`]: sukid_shared::life::BLEED_OUT

use super::Standing;
use crate::items::scatter_items;
use crate::ragdolls::Bodies;
use avian3d::prelude::Collider;
use bevy::prelude::*;
use lightyear::prelude::input::native::ActionState;
use lightyear::prelude::{LocalTimeline, PeerId};
use sukid_shared::arena::Arena;
use sukid_shared::battery::{Giving, Power, is_too_flat};
use sukid_shared::inventory::Inventory;
use sukid_shared::life::{Death, Down, Life, REVIVED_HEALTH, Revival};
use sukid_shared::obstacles::{self, Obstacle};
use sukid_shared::player::{self, RADIUS, REACH};
use sukid_shared::props::{Grabbed, PropCaster, PropKind};
use sukid_shared::protocol::{
    Actions, FramePosition, Health, Orientation, PlayerId, PlayerInput, Position, Stance, Traversal,
};
use sukid_shared::train::{self, Car, CarDoors, CarPlace, layout};

/// Once started, reviving goes on this much further than the reach, in meters, wherever the player
/// aims: a body is thin, and may be dragged along meanwhile.
const TENDING_MARGIN: f32 = 1.0;
/// How high a body may lie over the ground and still stand up there, in meters. On anything higher
/// (a car's roof, a crate), it stands up beside who revived it.
const LYING: f32 = 0.6;

/// Starts, goes on with and gives up revivals, as players hold the pick-up button on bodies.
pub(super) fn tend(
    timeline: Res<LocalTimeline>,
    caster: PropCaster,
    bodies: Bodies,
    mut players: Query<(
        &PlayerId,
        &ActionState<PlayerInput>,
        &Position,
        &Stance,
        Option<&Power>,
        &mut Life,
    )>,
) {
    if players.iter().all(|(.., life)| life.down().is_none()) {
        return;
    }
    let busy: Vec<PeerId> = players
        .iter()
        .filter_map(|(.., life)| Some(life.down()?.revival?.by))
        .collect();
    // Who holds the button, from where, and the body it aims at.
    let tending: Vec<(PeerId, Vec3, Option<u32>)> = players
        .iter()
        .filter(|(_, input, .., life)| {
            life.is_alive() && input.0.actions().contains(Actions::PICK_UP)
        })
        .map(|(id, input, feet, stance, ..)| {
            let eye = player::eye_position(feet.0, *stance);
            let aimed = caster.target(eye, input.0.aim());
            (id.0, eye, aimed.and_then(|hit| bodies.of(hit.entity)))
        })
        .collect();
    for (.., power, mut life) in &mut players {
        let Some(&down) = life.down() else {
            continue;
        };
        // First it is given some (see `crate::giving`).
        if power.is_some_and(|power| is_too_flat(&down, *power)) {
            continue;
        }
        let Some(body) = bodies.root(down.corpse) else {
            continue;
        };
        let goes_on = down.revival.filter(|revival| {
            tending.iter().any(|(id, eye, _)| {
                *id == revival.by && eye.distance(body) < REACH + TENDING_MARGIN
            })
        });
        let revival = goes_on.or_else(|| {
            tending
                .iter()
                .find(|(id, _, aimed)| *aimed == Some(down.corpse) && !busy.contains(id))
                .map(|(id, ..)| Revival {
                    by: *id,
                    since: timeline.tick(),
                })
        });
        if revival != down.revival {
            *life = Life::Downed(Down { revival, ..down });
        }
    }
}

/// Gets up the players revived, where their body lies, and lets die those nobody revived in time.
#[allow(clippy::type_complexity)]
pub(super) fn raise_or_lose(
    timeline: Res<LocalTimeline>,
    arena: Res<Arena>,
    bodies: Bodies,
    cars: Query<(&Car, &CarPlace, &CarDoors)>,
    props: Query<(
        &PropKind,
        &Position,
        &Orientation,
        &Collider,
        Option<&Grabbed>,
    )>,
    mut players: Query<
        (
            &PlayerId,
            // None until its first input is here: a newcomer stands all the same.
            Option<&ActionState<PlayerInput>>,
            Standing,
            &mut Inventory,
        ),
        Without<PropKind>,
    >,
    gifts: Query<&Giving>,
    mut commands: Commands,
) {
    let now = timeline.tick();
    let up: Vec<(PeerId, Vec3, FramePosition)> = players
        .iter()
        .filter(|(_, _, player, _)| player.life.is_alive())
        .map(|(id, _, player, _)| (id.0, player.position.0, *player.frame))
        .collect();
    for (id, input, mut player, mut inventory) in &mut players {
        let Some(&down) = player.life.down() else {
            continue;
        };
        // Who went down jumping still holds the button: it gives up by pressing it anew.
        let jumps = input.is_some_and(|input| input.0.actions().contains(Actions::JUMP));
        if player.jump.held && !jumps {
            player.jump.held = false;
        }
        let gives_up = jumps && !player.jump.held;
        let body = bodies.root(down.corpse).unwrap_or(player.position.0);
        let reviver = down
            .revival
            .and_then(|revival| up.iter().find(|(id, ..)| *id == revival.by));
        let drowned = arena.drowns(body);
        if let (Some(revival), Some(&(by, beside, frame)), false) = (down.revival, reviver, drowned)
        {
            // Being revived, it doesn't die, however late.
            if revival.progress(now) < 1.0 {
                continue;
            }
            let blocking = |feet| player::blocking_props(props.iter(), feet, None);
            let (at, frame) = stand_up(&arena, &cars, blocking, body).unwrap_or((beside, frame));
            player.stand(Health::new(REVIVED_HEALTH), at, frame, Traversal::Waking(0));
            bodies.take_away(down.corpse, &mut commands);
            info!("{by} revived {}", id.0);
        } else if up.is_empty()
            || drowned
            // Nor while it is given what it needs to be.
            || down.ticks_left(now) == 0 && !gifts.iter().any(|gift| gift.0 == Some(id.0))
        {
            scatter_items(&mut commands, &arena, &inventory, body);
            *inventory = Inventory::default();
            *player.life = Life::Dead(Death {
                cause: down.cause,
                tick: now,
                corpse: down.corpse,
            });
            info!("{} died, not revived: {:?}", id.0, down.cause);
        } else if gives_up {
            *player.life = Life::Downed(down.giving_up());
        }
    }
}

/// Where who lies at `body` stands up, in the world and in its frame: in the car it lies in, or on
/// the ground. None if it has no room there.
fn stand_up<'a, B: Iterator<Item = Obstacle<'a>>>(
    arena: &Arena,
    cars: &Query<(&Car, &CarPlace, &CarDoors)>,
    blocking: impl Fn(Vec3) -> B,
    body: Vec3,
) -> Option<(Vec3, FramePosition)> {
    let car = cars.iter().find(|(_, place, _)| place.holds(body));
    let Some((&car, place, doors)) = car else {
        let feet = body.with_y(arena.ground(body));
        let fits = body.y - feet.y < LYING
            && player::has_room(arena, feet, Stance::Standing, blocking(feet));
        return fits.then_some((feet, FramePosition::world(feet)));
    };
    let (low, high) = layout().inside;
    let margin = Vec3::new(RADIUS, 0.0, RADIUS);
    let feet = place
        .to_local(body)
        .clamp(low + margin, high - margin)
        .with_y(layout().floor());
    let world = place.to_world(feet);
    let walls = train::obstacles(*place, *doors);
    let blocked = obstacles::overlaps(walls, world, Stance::Standing)
        || obstacles::overlaps(blocking(world), world, Stance::Standing);
    let frame = FramePosition {
        car: Some(car),
        feet,
    };
    (!blocked).then_some((world, frame))
}
