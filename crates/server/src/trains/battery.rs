//! What runs on batteries (see [`sukid_shared::battery`]), once a second: the trains, off the chargers on their
//! cars' mounts, and the robots, off their own, charged against a charger wherever it stands.
//!
//! A battery let go of against a charger is clipped on it, and comes off as a prop again. A train whose
//! chargers are flat goes dark, and its engines' levers fall back to stop. Once no charger has any power left,
//! nobody comes back: when they all are dead, the game is over.

use super::{Block, Drawn, Home, Pumping};
use crate::npcs::RUNNING_SPEED;
use crate::props::PropSpawn;
use crate::saves::GameOver;
use crate::uses::Used;
use bevy::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::battery::{
    Charge, Charger, DRIVE, EFFORT, GAME_OVER, LIGHTS, Power, ROBOT, Stranded, Supply,
    is_at_charger, load, recharge, takes,
};
use sukid_shared::life::Life;
use sukid_shared::props::{Grabbed, PropKind};
use sukid_shared::protocol::{HorizontalVelocity, Orientation, PlayerId, Position, Traversal};
use sukid_shared::train::motion::{FULL_SPEED, mass};
use sukid_shared::train::{Car, CarPlace, Lever, is_seated};
use sukid_shared::upgrades::Upgrades;
use sukid_shared::uses::{SwitchedOff, Usage};

/// How often batteries drain, in seconds.
pub(super) const EVERY: f32 = 1.0;
/// How far from the side of a charger a battery taken out of it is put, in meters.
const BESIDE: f32 = 0.05;

/// Every battery is full, and every charger has none, unless told otherwise.
#[allow(clippy::type_complexity)]
pub(super) fn fill(
    new: Query<(Entity, &PropKind), (Added<PropKind>, Without<Charge>, Without<Charger>)>,
    mut commands: Commands,
) {
    for (prop, kind) in &new {
        match kind {
            PropKind::Battery => commands.entity(prop).insert(Charge::default()),
            PropKind::Charger => commands.entity(prop).insert(Charger::default()),
            _ => continue,
        };
    }
}

/// Clips a battery let go of against a charger on it. And a charger let go of in a car is where the crew lives from
/// then on, once it is on its way or out of the introduction.
pub(super) fn let_go(
    trigger: On<Remove<Grabbed>>,
    arena: Option<Res<Arena>>,
    props: Query<(&PropKind, &Position, Option<&Charge>)>,
    mut chargers: Query<(&Position, &Orientation, &mut Charger), Without<Grabbed>>,
    cars: Query<(&Car, &CarPlace)>,
    mut home: ResMut<Home>,
    mut commands: Commands,
) {
    let Ok((kind, at, charge)) = props.get(trigger.entity) else {
        return;
    };
    match kind {
        PropKind::Battery => {
            let near = chargers.iter_mut().find_map(|(there, turn, charger)| {
                let place = charger.clips((there.0, turn.0), at.0)?;
                Some((charger, place))
            });
            if let Some((mut charger, place)) = near {
                charger.batteries[place] = Some(charge.copied().unwrap_or_default().0);
                commands.entity(trigger.entity).try_despawn();
            }
        }
        PropKind::Charger => {
            let site = arena.as_ref().and_then(|arena| arena.introduction());
            let is_waking = home.0.is_none() && site.is_some_and(|site| site.contains(at.0));
            let on = (cars.iter())
                .filter(|_| !is_waking)
                .find(|(_, place)| is_seated(place.kind, *kind, place.to_local(at.0)));
            if let Some((car, _)) = on.filter(|(car, _)| home.0 != Some(**car)) {
                info!("The crew moves into another car");
                home.0 = Some(*car);
            }
        }
        _ => {}
    }
}

/// A battery comes off its charger, on the side its player aims at.
pub(super) fn take_out(
    mut uses: MessageReader<Used>,
    mut chargers: Query<(&Position, &Orientation, &mut Charger)>,
    mut commands: Commands,
) {
    for used in uses.read().filter(|used| used.usage == Usage::TakeOut) {
        let Ok((at, turn, mut charger)) = chargers.get_mut(used.prop) else {
            continue;
        };
        if charger.batteries == [None; 2] {
            continue;
        }
        let Some((place, left)) = charger.take_out() else {
            continue;
        };
        let size = |kind: PropKind| kind.definition().shape.size();
        let aside = (size(PropKind::Charger).z + size(PropKind::Battery).z) / 2.0 + BESIDE;
        let side = (turn.0.inverse() * (used.at - at.0)).z;
        let out = Charger::PLACES[place] + Vec3::Z * aside.copysign(side);
        let spawn = PropSpawn {
            orientation: turn.0,
            ..PropSpawn::new(PropKind::Battery, at.0 + turn.0 * out)
        };
        commands.spawn((spawn.bundle(), Charge(left)));
    }
}

/// Whom each charger charges: who stands against it, until it is full, or walks off.
#[allow(clippy::type_complexity)]
pub(super) fn plug_in(
    mut chargers: Query<(&Position, &Orientation, &mut Charger, Has<Grabbed>)>,
    players: Query<(&PlayerId, &Position, &Life, &Power, &Traversal)>,
) {
    for (at, turn, mut charger, is_carried) in &mut chargers {
        let was = charger.robot;
        let is_plugged = |(id, feet, life, power, traversal): &(
            &PlayerId,
            &Position,
            &Life,
            &Power,
            &Traversal,
        )| {
            life.is_alive()
                && traversal.waking().is_none()
                && (takes(life, **power) || was == Some(id.0) && power.0 < 1.0)
                && is_at_charger((at.0, turn.0), feet.0)
        };
        let has_power = !is_carried && charger.left() > 0.0;
        let there = players.iter().filter(|_| has_power).filter(is_plugged);
        // Whoever it charges already stays the one.
        let robot = there
            .max_by_key(|(id, ..)| was == Some(id.0))
            .map(|(id, ..)| id.0);
        if charger.robot != robot {
            charger.robot = robot;
        }
    }
}

/// Drains every charger and every robot, and charges those plugged in. Whom the chargers brought back costs them too.
#[allow(clippy::type_complexity)]
pub(super) fn drain(
    home: Res<Home>,
    mut drawn: ResMut<Drawn>,
    pumping: Res<Pumping>,
    blocks: Query<&Block>,
    cars: Query<(Entity, &Car, &CarPlace, Has<SwitchedOff>, Option<&Supply>)>,
    // Carried off its mount, a charger is unplugged at once.
    mut chargers: Query<(&Position, &mut Charger, Has<Grabbed>)>,
    engines: Query<(Entity, &PropKind, &Position, &Lever), Without<Grabbed>>,
    mut players: Query<(&PlayerId, &Life, &HorizontalVelocity, &Upgrades, &mut Power)>,
    arena: Res<Arena>,
    mut commands: Commands,
) {
    // Nothing is lost while nobody is there to look for more; and only the players' train is lit for them.
    let is_played = players.iter().any(|(_, life, ..)| life.is_alive());
    // Nor where there is no car at all, nor will be, thus no charger.
    if !cars.is_empty() || arena.introduction().is_some() {
        for (id, _, pace, upgrades, mut power) in
            (players.iter_mut()).filter(|(_, life, ..)| life.is_alive())
        {
            let effort = match pace.0.length() > RUNNING_SPEED || pumping.0.contains(&id.0) {
                true => EFFORT,
                false => 1.0,
            };
            power.0 = (power.0 - effort * EVERY / (ROBOT * upgrades.capacity())).max(0.0);
        }
    }
    let mut reborn = core::mem::take(&mut drawn.0);
    for (_, mut charger, _) in &mut chargers {
        if reborn > 0.0 && charger.left() > 0.0 {
            reborn -= charger.draw(reborn);
        }
        let robot =
            (charger.robot).and_then(|robot| players.iter_mut().find(|(id, ..)| id.0 == robot));
        if let Some((.., mut power)) = robot {
            recharge(&mut charger, &mut power, EVERY);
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
        let lights = match block.has(*home) && is_played {
            true => 1.0 / LIGHTS,
            false => 0.0,
        };
        // Several engines share the work: what it takes is the train's weight, and how fast it goes.
        let speed = (running.iter()).map(|(.., lever)| lever.speed().abs());
        let drive = speed.fold(0.0, f32::max) / FULL_SPEED / DRIVE;
        let mut wanted = load(mass(&block.kinds())) * (lights + drive) * EVERY;
        let mut left = 0.0;
        for (at, mut charger, is_carried) in &mut chargers {
            if is_carried || !on_mount(PropKind::Charger, at) {
                continue;
            }
            if wanted > 0.0 && charger.left() > 0.0 {
                wanted -= charger.draw(wanted);
            }
            left += charger.left();
        }
        let is_flat = left <= 0.0;
        let left = Supply(left.min(1.0));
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

/// Keeps the dead dead while no charger has anything left, and says so: once the crew has a train to live in.
/// Before that, it comes back on its way through the introduction.
pub(super) fn strand(
    home: Res<Home>,
    chargers: Query<&Charger>,
    players: Query<(Entity, &Life, Has<Stranded>), With<PlayerId>>,
    mut commands: Commands,
) {
    let is_flat = home.0.is_some() && chargers.iter().all(|charger| charger.left() <= 0.0);
    for (player, life, was_stranded) in &players {
        let is_stranded = is_flat && life.death().is_some();
        match is_stranded {
            true if !was_stranded => commands.entity(player).insert(Stranded),
            false if was_stranded => commands.entity(player).remove::<Stranded>(),
            _ => continue,
        };
    }
}

/// Once nobody is left whom a charger could bring back, and they had the time to read it, the game is over.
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
