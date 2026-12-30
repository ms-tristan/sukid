//! The merchant (see [`sukid_shared::train::stall`]): called from a station's telephone, it brings its car up to the
//! players' train, or to the middle of the platform, sells what it has for robots' parts, and goes back where it
//! came from once nobody is left near it. It only sells.
//!
//! Its car isn't a train's: no [`super::Block`] holds it, nothing couples to it, and this module alone moves it.
//! Neither is any of it saved, but what is known of the merchant itself ([`Merchant`]).
//!
//! Shot, it breaks: its shutters fall, its car leaves by itself with all that was in it, and nobody answers the
//! telephone until another is ready.

use super::{Block, Home, Line, bumps, in_car, is_shut, leading, vehicle};
use crate::combat::Blast;
use crate::items::pick_up_items;
use crate::players::{JustPressed, PlayerActionSystems};
use crate::props::PropSpawn;
use crate::uses::Used;
use avian3d::prelude::{
    AngularVelocity, LinearVelocity, Position as BodyPosition, Rotation as BodyRotation,
};
use bevy::prelude::*;
use lightyear::prelude::input::native::ActionState;
use serde::{Deserialize, Serialize};
use sukid_shared::arena::Arena;
use sukid_shared::city::rng::Rng;
use sukid_shared::city::tunnel::car;
use sukid_shared::inventory::Inventory;
use sukid_shared::items::ItemKind;
use sukid_shared::life::Life;
use sukid_shared::paint::Paint;
use sukid_shared::pickups::PickupKind;
use sukid_shared::player;
use sukid_shared::props::{PropCaster, PropKind};
use sukid_shared::protocol::{Actions, Orientation, PlayerId, PlayerInput, Position, Stance};
use sukid_shared::train::rail::{self, RailPlace, Track};
use sukid_shared::train::stall::{Good, HANDOVER, Stage, Stall, Tone, price};
use sukid_shared::train::{Car, CarDoors, CarKind, CarPlace, Crash, Side};
use sukid_shared::upgrades::Upgrade;
use sukid_shared::uses::Usage;

/// Its car, which no train of the map is named as.
pub(super) const CAR: Car = Car {
    train: u16::MAX,
    index: 0,
};
/// How long its telephone rings, and how long what is heard then lasts, in seconds.
const RINGS: f32 = 3.2;
const HEARD: f32 = 4.5;
/// From how far down the track it comes, in meters: the farthest of these that is clear.
const COMES_FROM: [f32; 3] = [90.0, 60.0, 40.0];
/// How near a station's middle its car stands whole at the platform, in meters.
// shortcut: a crew's train of more than two metro cars leaves it no room there, and the line is engaged.
const PLATFORM: f32 = 32.0;
/// How far from the players' train it stops, coupler to coupler, in meters.
const GAP: f32 = 0.06;
/// How fast it pumps its car along, how fast it eases up to where it stops, in meters per second, how hard it
/// slows down before that, and how hard its car gets going again, in meters per second squared.
const PACE: f32 = 6.5;
const CREEP: f32 = 0.35;
const EASES: f32 = 0.7;
const SETS_OFF: f32 = 0.9;
/// How near someone stands for it to stay, in meters, how long it waits for them, and how long it stays at most, in
/// seconds.
const NEAR: f32 = 16.0;
const PATIENCE: f32 = 30.0;
const VISIT: f32 = 420.0;
/// How long after it went it answers again, and how long it takes to be repaired, in seconds.
const RETURN: f32 = 60.0;
const REPAIR: f32 = 300.0;
/// How much it takes, in the damage done to players, and how near a blast is the end of it, in meters.
const TOUGHNESS: f32 = 160.0;
const BLASTED: f32 = 5.0;
/// How long its car stands there once it is broken, in seconds.
const STUNNED: f32 = 2.4;
/// How long it takes it to fall apart before its shutters come down, in seconds.
const COLLAPSES: f32 = 1.3;
/// How fast what lies on its tray is thrown out as it leaves, out of its car and up, in meters per second.
const THROWN: Vec3 = Vec3::new(0.0, 1.2, 2.4);
/// How loud its coupler touches, as a train that hits something this fast, in meters per second.
const TOUCHES: f32 = 1.0;

/// The merchant, whether it is there or not: which one it is, and how long until it answers, in seconds.
#[derive(Resource, Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub(crate) struct Merchant {
    look: u8,
    pub(crate) busy: f32,
}

/// A shot that went into the merchant's car, and how much it does.
#[derive(Message, Clone, Copy, Debug)]
pub(crate) struct Shot(pub f32);

/// On the merchant's car, what the server alone knows of its visit.
#[derive(Component, Debug)]
pub(crate) struct Visit {
    pub(super) middle: RailPlace,
    /// Which way along the track it leaves: 1 or -1.
    way: f32,
    speed: f32,
    /// How far it is from where it stops, and from how far it came.
    left: f32,
    far: f32,
    /// Whether its front is towards the start of the track, for its windows to be over the platform.
    is_turned: bool,
    health: f32,
    /// How long it has been at what it is at, since anybody was near, and handing something over.
    stayed: f32,
    alone: f32,
    handing: f32,
    /// A train pushed against its car.
    pub(super) pushed: bool,
}

/// On a telephone off its hook: how long until what is heard in it changes.
#[derive(Component)]
pub(super) struct OffHook(f32);

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Merchant>();
    app.add_message::<Shot>();
    app.add_systems(
        FixedUpdate,
        (
            (dial, sell)
                .in_set(PlayerActionSystems)
                .after(pick_up_items),
            (take_shots, ring, hand_over)
                .chain()
                .after(PlayerActionSystems),
        ),
    );
}

/// Where the merchant's car stops, which way it leaves, and from how far it comes, for who calls from `phone`: by
/// an end of the players' train (`home`: its middle, and how far it reaches), if it is at that station, at the
/// middle of the platform otherwise. None if it can't get there: the track must be clear (see `is_blocked`).
fn berth(
    rails: &Track,
    stops: &[RailPlace],
    home: Option<(RailPlace, f32)>,
    phone: Vec3,
    is_blocked: impl Fn(Vec3) -> bool,
) -> Option<(RailPlace, f32, f32)> {
    let half = CarKind::Merchant.length() / 2.0;
    let at = |place: RailPlace| rail::point(rails, place);
    let from = |place: RailPlace, point: Vec3| at(place).distance(point);
    let stop = *(stops.iter()).min_by(|a, b| from(**a, phone).total_cmp(&from(**b, phone)))?;
    let middle = at(stop);
    let home = home.filter(|&(train, reach)| from(train, middle) < PLATFORM + reach);
    let mut docks: Vec<_> = [1.0, -1.0]
        .into_iter()
        .filter_map(|way| {
            let dock = match home {
                Some((train, reach)) => rail::reached(rails, train, way * (reach + GAP + half))?,
                None => stop,
            };
            Some((dock, way))
        })
        .filter(|&(dock, _)| from(dock, middle) < PLATFORM - half)
        .collect();
    docks.sort_by(|(a, _), (b, _)| from(*a, middle).total_cmp(&from(*b, middle)));
    COMES_FROM.into_iter().find_map(|far| {
        docks.iter().copied().find_map(|(dock, way)| {
            let steps = (far + 2.0 * half) as usize;
            let is_clear = (0..=steps).all(|step| {
                let along = way * (step as f32 - half + GAP);
                rail::reached(rails, dock, along)
                    .is_some_and(|place| !is_blocked(at(place) + Vec3::Y * car::FLOOR))
            });
            is_clear.then_some((dock, way, far))
        })
    })
}

/// How often the merchant has a battery left.
const HAS_A_BATTERY: f32 = 0.5;

/// What the merchant brings: what a crew runs out of, two of the kits robots are improved with, and something of each
/// other sort, never the same. A battery, not each time: its place is empty then.
fn stock(rng: &mut Rng) -> Vec<Option<Good>> {
    let has_a_battery = rng.chance(HAS_A_BATTERY);
    let kits = Upgrade::ALL.map(PropKind::Upgrade);
    let kit = rng.pick(kits.len());
    let other = (kit + 1 + rng.pick(kits.len() - 1)) % kits.len();
    let mut one_of = |kinds: &[PropKind]| kinds[rng.pick(kinds.len())];
    let paints = Paint::ALL.map(|paint| PropKind::Item(ItemKind::Spray(paint)));
    [
        PropKind::Battery,
        one_of(&[PropKind::Pump, PropKind::Side, PropKind::Engine]),
        one_of(&[ItemKind::Pistol, ItemKind::Rifle].map(PropKind::Item)),
        PropKind::Item(ItemKind::Hammer),
        PropKind::Pickup(PickupKind::FirstAid),
        // Before the eyes.
        kits[kit],
        kits[other],
        PropKind::Pickup(PickupKind::FirstAid),
        PropKind::Pickup(PickupKind::Ammo),
        one_of(&paints),
        PropKind::Pickup(PickupKind::Ammo),
        one_of(&[PropKind::Headlamp, PropKind::Horn]),
    ]
    .map(|kind| {
        if kind == PropKind::Battery && !has_a_battery {
            return None;
        }
        Some(Good {
            kind,
            price: price(kind)?,
        })
    })
    .to_vec()
}

/// A telephone picked up rings, unless the merchant is out.
fn dial(
    mut uses: MessageReader<Used>,
    merchant: Res<Merchant>,
    visits: Query<(), With<Visit>>,
    phones: Query<(), Without<OffHook>>,
    mut commands: Commands,
) {
    for used in uses.read().filter(|used| used.usage == Usage::Call) {
        if !phones.contains(used.prop) {
            continue;
        }
        let heard = match merchant.busy > 0.0 || !visits.is_empty() {
            true => (Tone::Busy, OffHook(HEARD)),
            false => (Tone::Ringing, OffHook(RINGS)),
        };
        commands.entity(used.prop).insert(heard);
    }
}

/// Once a telephone has rung, the merchant answers and sets off, if it can come; then it is hung up.
#[allow(clippy::type_complexity)]
fn ring(
    time: Res<Time<Fixed>>,
    (arena, line, home): (Res<Arena>, Res<Line>, Res<Home>),
    mut merchant: ResMut<Merchant>,
    mut phones: Query<(Entity, &Position, &Tone, &mut OffHook)>,
    visits: Query<(), With<Visit>>,
    blocks: Query<&Block>,
    cars: Query<&CarPlace>,
    rocks: Query<(&PropKind, &Position, &Orientation)>,
    mut commands: Commands,
) {
    if merchant.busy > 0.0 {
        merchant.busy = (merchant.busy - time.delta_secs()).max(0.0);
    }
    for (phone, at, tone, mut hook) in &mut phones {
        hook.0 -= time.delta_secs();
        if hook.0 > 0.0 {
            continue;
        }
        let mut phone = commands.entity(phone);
        if *tone != Tone::Ringing {
            phone.remove::<(Tone, OffHook)>();
            continue;
        }
        let train = blocks.iter().find(|block| block.has(*home));
        let train = train.map(|block| (block.run.middle, block.half()));
        let is_blocked = |point: Vec3| {
            cars.iter().any(|place| in_car(place, point))
                || rocks.iter().any(|rock| is_shut(point, rock, arena.gate()))
        };
        let way = berth(&line, arena.stops(), train, at.0, is_blocked)
            .filter(|_| visits.is_empty() && merchant.busy == 0.0);
        let Some((dock, way, far)) = way else {
            phone.insert((Tone::Busy, OffHook(HEARD)));
            continue;
        };
        phone.insert((Tone::Answered, OffHook(HEARD)));
        let is_turned = rail::car_place(&line, dock, CarKind::Merchant)
            .to_local(at.0)
            .z
            < 0.0;
        let visit = Visit {
            middle: rail::moved(&line, dock, way * far),
            way,
            speed: 0.0,
            left: far,
            far,
            is_turned,
            health: TOUGHNESS,
            stayed: 0.0,
            alone: 0.0,
            handing: 0.0,
            pushed: false,
        };
        let stall = Stall {
            look: merchant.look,
            goods: stock(&mut Rng::new(rand::random())),
            ..default()
        };
        info!("The merchant is on its way");
        let place = visit.place(&line);
        // Its booth is open as it comes: it is seen pumping.
        commands.spawn((
            vehicle(CAR, place, CarDoors::sides([1.0, 0.0])),
            stall,
            visit,
        ));
        // One alone comes, however many call.
        break;
    }
}

impl Visit {
    /// Where its car stands on the track.
    fn place(&self, rails: &Track) -> CarPlace {
        let place = rail::car_place(rails, self.middle, CarKind::Merchant);
        let (turn, sign) = match self.is_turned {
            true => (core::f32::consts::PI, -1.0),
            false => (0.0, 1.0),
        };
        CarPlace {
            yaw: place.yaw + turn,
            speed: self.speed * sign,
            ..place
        }
    }
}

/// Moves the merchant's car: up to where it stops, its shutters open as long as somebody is near, then back where
/// it came from, where it is gone.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(super) fn run(
    (time, arena): (Res<Time<Fixed>>, Res<Arena>),
    mut line: ResMut<Line>,
    home: Res<Home>,
    mut merchant: ResMut<Merchant>,
    mut visits: Query<(
        Entity,
        (&mut Visit, &mut Stall, &mut CarPlace),
        (&CarDoors, &mut super::DoorTargets),
        &mut BodyPosition,
        &mut BodyRotation,
        &mut LinearVelocity,
        &mut AngularVelocity,
    )>,
    cars: Query<(&Car, &CarPlace), Without<Visit>>,
    blocks: Query<&Block>,
    rocks: Query<(&PropKind, &Position, &Orientation)>,
    players: Query<(&Position, &Life), With<PlayerId>>,
    mut thrown: Query<(&PropKind, &Position, &mut LinearVelocity), (Without<Visit>, Without<Car>)>,
    mut crashes: MessageWriter<Crash>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    for (entity, own, doors, mut position, mut rotation, mut linear, mut angular) in &mut visits {
        let ((mut visit, mut stall, mut place), (doors, mut targets)) = (own, doors);
        let stands = place.position;
        visit.stayed += dt;
        let is_near = |around: f32| {
            (players.iter()).any(|(feet, life)| life.is_alive() && feet.distance(stands) < around)
        };
        // How far it goes this tick, away from where it stops if positive.
        let mut by = 0.0;
        match stall.stage {
            Stage::Coming => {
                visit.speed = (2.0 * EASES * visit.left).sqrt().clamp(CREEP, PACE);
                by = -(visit.speed * dt).min(visit.left);
            }
            Stage::Open => {
                visit.speed = 0.0;
                visit.alone = if is_near(NEAR) { 0.0 } else { visit.alone + dt };
                let train = blocks.iter().find(|block| block.has(*home));
                let is_done = visit.alone > PATIENCE
                    || visit.stayed > VISIT
                    || visit.pushed
                    // The train it came to goes on.
                    || train.is_some_and(|block| {
                        let reach = block.half() + CarKind::Merchant.length() / 2.0;
                        let at = rail::point(&line, block.run.middle);
                        block.run.speed.abs() > SETS_OFF && at.distance(stands) < reach + 1.0
                    });
                if is_done && stall.handing.is_none() {
                    stall.stage = Stage::Leaving;
                }
            }
            Stage::Broken if visit.stayed < STUNNED => {}
            Stage::Leaving | Stage::Broken => {
                if doors.side(Side::Right) == 0.0 {
                    visit.speed = (visit.speed + SETS_OFF * dt).min(PACE);
                    by = visit.speed * dt;
                }
            }
        }
        let wanted = match stall.stage {
            Stage::Coming | Stage::Leaving => [1.0, 0.0],
            Stage::Open => [1.0, 1.0],
            // Its crew sees it come apart first.
            Stage::Broken if visit.stayed < COLLAPSES => targets.0,
            Stage::Broken => [0.0, 0.0],
        };
        if targets.0 != wanted {
            targets.0 = wanted;
            if wanted[Side::Right as usize] == 0.0 {
                // What nobody took off its tray.
                for (_, at, mut velocity) in &mut thrown {
                    if is_on_tray(&place, at.0) {
                        velocity.0 = place.rotation() * THROWN;
                    }
                }
            }
        }
        let ahead = Visit {
            middle: rail::moved(&line, visit.middle, visit.way * by),
            speed: visit.speed * visit.way * by.signum(),
            ..*visit
        };
        let next = ahead.place(&line);
        let others = cars.iter().map(|(car, place)| (car.train, place));
        let coupler = leading(&[next], next.speed);
        let is_stopped = by != 0.0
            && (bumps(&[next], next.speed, others).is_some()
                || coupler.is_some_and(|coupler| {
                    (rocks.iter()).any(|rock| is_shut(coupler, rock, arena.gate()))
                })
                || ahead.middle == visit.middle);
        let is_gone = by > 0.0 && (visit.left >= visit.far || is_stopped && !is_near(NEAR));
        if is_gone {
            if stall.stage == Stage::Leaving {
                merchant.busy = merchant.busy.max(RETURN);
            }
            commands.entity(entity).despawn();
            continue;
        }
        if is_stopped {
            visit.speed = 0.0;
            // Something got in its way.
            if stall.stage == Stage::Coming {
                stall.stage = Stage::Leaving;
            }
        }
        let next = if is_stopped || by == 0.0 {
            CarPlace {
                speed: 0.0,
                ..*place
            }
        } else {
            visit.middle = ahead.middle;
            visit.left += by;
            next
        };
        // Out of a way its switch isn't set to, it pushes it over, as any train.
        let half = CarKind::Merchant.length() / 2.0;
        for (switch, branch) in line.switches_under(visit.middle, half) {
            if line.is_set(switch) != branch {
                line.set(switch, branch);
            }
        }
        if stall.stage == Stage::Coming && visit.left <= 0.0 {
            stall.stage = Stage::Open;
            visit.stayed = 0.0;
            let end = usize::from(next.speed > 0.0);
            crashes.write(Crash {
                position: next.to_world(next.kind.layout().couplers[end]),
                speed: TOUCHES,
            });
        }
        super::roll(
            (*place, next),
            dt,
            &mut position,
            &mut rotation,
            &mut linear,
            &mut angular,
        );
        place.set_if_neq(next);
    }
}

/// Whether what is at `at` lies on the tray of the merchant's car at `place`.
fn is_on_tray(place: &CarPlace, at: Vec3) -> bool {
    let Some(stall) = &place.kind.layout().stall else {
        return false;
    };
    let off = place.to_local(at) - stall.tray;
    off.x.abs() < 0.6 && off.z.abs() < 0.45 && (-0.05..0.4).contains(&off.y)
}

/// A press on something for sale buys it, for who has the parts, unless the merchant's hands are full.
#[allow(clippy::type_complexity)]
fn sell(
    arena: Res<Arena>,
    caster: PropCaster,
    mut players: Query<(
        &JustPressed,
        &ActionState<PlayerInput>,
        &Position,
        &Stance,
        &Life,
        &mut Inventory,
    )>,
    mut stalls: Query<(&CarPlace, &CarDoors, &mut Stall, &mut Visit)>,
) {
    for (pressed, input, feet, stance, life, mut inventory) in &mut players {
        if !pressed.contains(Actions::PICK_UP) || !life.is_alive() {
            continue;
        }
        let eye = player::eye_position(feet.0, *stance);
        let direction = input.0.aim().direction();
        let prop = caster.target(eye, input.0.aim()).map(|hit| hit.distance);
        for (place, doors, mut stall, mut visit) in &mut stalls {
            let aimed = stall
                .aimed(&arena, (*place, *doors), eye, direction)
                .filter(|&(_, distance)| prop.is_none_or(|prop| distance < prop));
            let Some((stand, good)) =
                aimed.and_then(|(stand, _)| Some((stand, (*stall.goods.get(stand)?)?)))
            else {
                continue;
            };
            if stall.handing.is_some() {
                continue;
            }
            // Who hasn't enough isn't accessed mutably: its inventory would be sent again.
            if inventory.count(ItemKind::Part) >= good.price
                && inventory.pay(ItemKind::Part, good.price)
            {
                stall.handing = Some(stand as u8);
                visit.handing = 0.0;
            } else {
                stall.refused = stall.refused.wrapping_add(1);
            }
        }
    }
}

/// What the merchant sold is a prop once it has handed it over: on its tray, or on the platform, once nobody
/// stands there.
fn hand_over(
    time: Res<Time<Fixed>>,
    mut stalls: Query<(&CarPlace, &mut Stall, &mut Visit)>,
    players: Query<(&Position, &Life), With<PlayerId>>,
    mut commands: Commands,
) {
    for (place, mut stall, mut visit) in &mut stalls {
        let Some(stand) = stall.handing.map(usize::from) else {
            continue;
        };
        let alive = players.iter().filter(|(_, life)| life.is_alive());
        if stall.is_waiting(*place, visit.handing, alive.map(|(feet, _)| feet.0)) {
            continue;
        }
        visit.handing += time.delta_secs();
        let layout = place.kind.layout().stall.as_ref();
        let Some((good, at)) = layout.and_then(|layout| stall.given(layout, stand)) else {
            stall.handing = None;
            continue;
        };
        let to = place.to_world(at.translation);
        if visit.handing < HANDOVER || stall.stage == Stage::Broken {
            continue;
        }
        let spawn = PropSpawn {
            orientation: place.rotation() * at.rotation,
            ..PropSpawn::new(good.kind, to)
        };
        commands.spawn(spawn.bundle());
        stall.handing = None;
        if let Some(sold) = stall.goods.get_mut(stand) {
            *sold = None;
        }
    }
}

/// Wears the merchant down, and breaks it.
fn take_shots(
    mut shots: MessageReader<Shot>,
    mut blasts: MessageReader<Blast>,
    mut stalls: Query<(&CarPlace, &mut Stall, &mut Visit)>,
    mut merchant: ResMut<Merchant>,
) {
    let shots: Vec<f32> = shots.read().map(|shot| shot.0).collect();
    let blasts: Vec<Vec3> = blasts.read().map(|blast| blast.at).collect();
    for (place, mut stall, mut visit) in &mut stalls {
        if !shots.is_empty() {
            visit.health -= shots.iter().sum::<f32>();
            stall.hits = stall.hits.wrapping_add(shots.len() as u8);
        }
        if (blasts.iter()).any(|at| at.distance(place.position) < BLASTED) {
            visit.health = 0.0;
        }
        if visit.health > 0.0 || stall.stage == Stage::Broken {
            continue;
        }
        info!("The merchant is broken");
        stall.stage = Stage::Broken;
        visit.stayed = 0.0;
        visit.speed = 0.0;
        // Another comes next time, or the same, repaired.
        merchant.look = merchant.look.wrapping_add(1);
        merchant.busy = REPAIR;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sukid_shared::city::tunnel::ModuleKind;
    use sukid_shared::city::{Element, Module};
    use sukid_shared::map::Map;

    /// A station with a long tunnel on from it, and a wall behind it.
    fn arena() -> Arena {
        let mut map = Map::empty(Vec2::new(400.0, 40.0));
        let station = Module {
            kind: ModuleKind::StationSide,
            at: Vec2::ZERO,
            height: 0.0,
            yaw: 0.0,
        };
        let mut module = station;
        map.elements.push(Element::Module(module));
        for _ in 0..3 {
            module = Module::joined_to(ModuleKind::StraightLong, module.portals()[1]);
            map.elements.push(Element::Module(module));
        }
        Arena::new(&map)
    }

    #[test]
    fn it_docks_to_the_end_of_the_train_it_can_reach_or_to_the_platform() {
        let arena = arena();
        let (rails, stop) = (arena.rails(), arena.stops()[0]);
        let phone = Vec3::new(30.0, 1.0, 7.0);
        let at = |place: RailPlace| rail::point(rails, place).x;
        let (middle, half) = (at(stop), CarKind::Merchant.length() / 2.0);
        let dock = |home, is_blocked: &dyn Fn(Vec3) -> bool| {
            let (dock, way, far) = berth(rails, arena.stops(), home, phone, is_blocked)?;
            let from = rail::reached(rails, dock, way * far).map(at);
            Some((at(dock) - middle, from.unwrap() - at(dock)))
        };
        // Nobody's train there: at the middle of the platform, from the only side with a tunnel.
        let (alone, from) = dock(None, &|_| false).unwrap();
        assert!(alone.abs() < 0.1 && from > 80.0, "{alone} {from}");
        // The players' train there: against its end on that side, coming from as near as it must.
        let reach = 7.0;
        let train = |point: Vec3| (point.x - middle).abs() < reach;
        let is_blocked = |point: Vec3| train(point) || point.x > middle + 95.0;
        let (docked, from) = dock(Some((stop, reach)), &is_blocked).unwrap();
        assert!((docked - reach - half - GAP).abs() < 0.1, "{docked}");
        assert!((50.0..70.0).contains(&from), "{from}");
        // Nothing gets through a rockfall just out of the station.
        assert_eq!(dock(None, &|point: Vec3| point.x > middle + 30.0), None);
    }

    #[test]
    fn every_good_has_a_price_and_batteries_alone_are_sometimes_missing() {
        let layout = CarKind::Merchant.layout().stall.as_ref().unwrap();
        let mut batteries = 0;
        for seed in 0..100 {
            let mut rng = Rng::new(seed);
            // The first numbers of seeds close together are close too.
            rng.unit();
            let goods = stock(&mut rng);
            assert_eq!(goods.len(), layout.stands.len());
            assert!(goods[1..].iter().all(Option::is_some), "{goods:?}");
            let kits: Vec<_> = (goods.iter().flatten())
                .filter(|good| matches!(good.kind, PropKind::Upgrade(_)))
                .collect();
            assert!(kits.len() == 2 && kits[0].kind != kits[1].kind, "{kits:?}");
            batteries += usize::from(goods[0].is_some());
        }
        assert!((35..65).contains(&batteries), "{batteries}");
    }
}
