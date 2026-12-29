//! What runs on batteries (see [`sukid_shared::battery`]), once a second: the trains, off those on their
//! cars' mounts, and the robots, off their own, charged at a car's charger.
//!
//! A train whose batteries are flat goes dark, its engines' levers fall back to stop, and the players'
//! brings nobody back: once they all are dead, the game is over.

use super::{Block, Drawn, Home};
use crate::saves::GameOver;
use bevy::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::battery::{
    Charge, DRIVE, GAME_OVER, LIGHTS, Power, ROBOT, Stranded, Supply, is_at_charger, recharge,
};
use sukid_shared::life::Life;
use sukid_shared::props::{Grabbed, PropKind};
use sukid_shared::protocol::{FramePosition, PlayerId, Position};
use sukid_shared::train::motion::FULL_SPEED;
use sukid_shared::train::{Car, CarPlace, Lever, is_seated};
use sukid_shared::uses::SwitchedOff;

/// How often batteries drain, in seconds.
pub(super) const EVERY: f32 = 1.0;

/// Every battery is full, unless its save says otherwise.
pub(super) fn fill(
    new: Query<(Entity, &PropKind), (Added<PropKind>, Without<Charge>)>,
    mut commands: Commands,
) {
    for (battery, _) in new.iter().filter(|(_, kind)| **kind == PropKind::Battery) {
        commands.entity(battery).insert(Charge::default());
    }
}

/// Drains the batteries of every train and every robot, and charges the robots at the trains' chargers.
/// The players' train pays for those it brought back too.
#[allow(clippy::type_complexity)]
pub(super) fn drain(
    home: Res<Home>,
    mut drawn: ResMut<Drawn>,
    blocks: Query<&Block>,
    cars: Query<(Entity, &Car, &CarPlace, Has<SwitchedOff>, Option<&Supply>)>,
    // Dragged off its mount, a battery is unplugged at once.
    mut batteries: Query<(&PropKind, &Position, &mut Charge), Without<Grabbed>>,
    engines: Query<(Entity, &PropKind, &Position, &Lever)>,
    mut players: Query<(&Life, &FramePosition, &mut Power)>,
    arena: Res<Arena>,
    mut commands: Commands,
) {
    // Nothing is lost while nobody is there to look for more; and only the players' train is lit for them.
    let is_played = players.iter().any(|(life, ..)| life.is_alive());
    // Nor where there is no car at all, nor will be, thus no charger.
    if !cars.is_empty() || arena.introduction().is_some() {
        for (_, _, mut power) in (players.iter_mut()).filter(|(life, ..)| life.is_alive()) {
            power.0 = (power.0 - EVERY / ROBOT).max(0.0);
        }
    }
    for block in &blocks {
        let cars: Vec<_> = (cars.iter())
            .filter(|(_, car, ..)| block.index_of(**car).is_some())
            .collect();
        let on_mount = |kind: PropKind, at: &Position| {
            (cars.iter()).any(|(_, _, place, ..)| is_seated(place.kind, kind, place.to_local(at.0)))
        };
        let running: Vec<_> = (engines.iter())
            .filter(|(_, kind, at, lever)| lever.0 != 0 && on_mount(**kind, at))
            .collect();
        let mut plugged: Vec<_> = (batteries.iter_mut())
            .filter(|(kind, at, charge)| {
                **kind == PropKind::Battery && charge.0 > 0.0 && on_mount(**kind, at)
            })
            .map(|(.., charge)| charge)
            .collect();
        let (lights, reborn) = match block.has(*home) && is_played {
            true => (cars.len() as f32 / LIGHTS, core::mem::take(&mut drawn.0)),
            false => (0.0, 0.0),
        };
        let drive: f32 = (running.iter())
            .map(|(.., lever)| lever.speed().abs() / FULL_SPEED / DRIVE)
            .sum();
        let each = ((lights + drive) * EVERY + reborn) / plugged.len().max(1) as f32;
        if each > 0.0 {
            for charge in &mut plugged {
                charge.0 = (charge.0 - each).max(0.0);
            }
        }
        for (life, frame, mut power) in &mut players {
            let charges = (cars.iter()).any(|(_, car, place, ..)| {
                frame.car == Some(**car) && is_at_charger(place.kind, frame.feet)
            });
            if !life.is_alive() || !charges || power.0 >= 1.0 {
                continue;
            }
            if let Some(fullest) = plugged.iter_mut().max_by(|a, b| a.0.total_cmp(&b.0)) {
                recharge(&mut *fullest, &mut power, EVERY);
            }
        }
        let is_flat = plugged.iter().all(|charge| charge.0 <= 0.0);
        let left = Supply(plugged.iter().map(|charge| charge.0).sum::<f32>().min(1.0));
        for (car, _, _, was_flat, supply) in &cars {
            if *supply != Some(&left) {
                commands.entity(*car).insert(left);
            }
            match is_flat {
                true if !was_flat => commands.entity(*car).insert(SwitchedOff),
                false if *was_flat => commands.entity(*car).remove::<SwitchedOff>(),
                _ => continue,
            };
        }
        for (engine, ..) in running.iter().filter(|_| is_flat) {
            commands.entity(*engine).insert(Lever::default());
        }
    }
}

/// Keeps the dead dead while the players' train is flat, and says so.
pub(super) fn strand(
    home: Res<Home>,
    flat: Query<&Car, With<SwitchedOff>>,
    players: Query<(Entity, &Life, Has<Stranded>), With<PlayerId>>,
    mut commands: Commands,
) {
    let is_flat = flat.iter().any(|car| Some(*car) == home.0);
    for (player, life, was_stranded) in &players {
        let is_stranded = is_flat && life.death().is_some();
        match is_stranded {
            true if !was_stranded => commands.entity(player).insert(Stranded),
            false if was_stranded => commands.entity(player).remove::<Stranded>(),
            _ => continue,
        };
    }
}

/// Once nobody is left whom the train could bring back, and they had the time to read it, the game is over.
pub(super) fn end_game(
    players: Query<Has<Stranded>, With<PlayerId>>,
    mut waited: Local<f32>,
    mut over: MessageWriter<GameOver>,
) {
    let is_over = !players.is_empty() && players.iter().all(|stranded| stranded);
    *waited = if is_over { *waited + EVERY } else { 0.0 };
    if *waited >= GAME_OVER {
        *waited = 0.0;
        over.write(GameOver);
    }
}
