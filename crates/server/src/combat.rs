//! What hurts players, and what happens when they die.
//!
//! - Items: the uses that start on a tick hit the first prop or player in the aimed direction. A
//!   player is judged where its shooter saw it (lag compensation): the shooter's client shows the
//!   others in the past, by an interpolation delay it reports with its inputs. A can of paint hurts
//!   nobody: where it lands goes to [`crate::paint`]. An item lying there that one hits goes off in turn
//!   (see [`crate::items::set_off`]), and is applied here as a player's.
//! - Falls: landing too fast.
//! - Smashes: running into something, carried on at a train's speed (a tunnel's mouth knocking a
//!   player off a roof, see [`Momentum`]).
//! - Props: one coming at a player too fast, as a heavy crate falling on its head.
//! - Creatures: a zombie's blow ([`Strike`]).
//! - Explosions: a red barrel going off ([`Blast`], see [`crate::explosions`]). A shot sets one off.
//! - Water: going into a current deeper than a wade (see [`sukid_shared::city::Water`]).
//!
//! First aid ([`Heal`]) gives health back: whatever changes health goes through here.
//!
//! Creatures are hurt by items and props too, and judged the same way: clients show them in the
//! past as well. Whoever's health runs out leaves a body (see [`crate::ragdolls`]). A player is only
//! downed while another stands (see [`downed`]); dead for good, it leaves its items where it died,
//! and comes back in the players' train, or at a spawn point, a few seconds later. Everything
//! here is decided by the server alone: clients only see the replicated [`Health`] and [`Life`].

mod downed;

use crate::explosions::{self, Detonate, Wear, in_the_open};
use crate::glass::{CarBreaks, SHATTERING};
use crate::introduction::Introduction;
use crate::items::{SetOffBy, Struck, hit_impulse, prop_spawn, scatter_items};
use crate::paint::{Painted, Sprayed};
use crate::players::{Motion, PlayerActionSystems, spawn_point};
use crate::ragdolls::Fallen;
use crate::trains::{Berth, Berths, Drawn, merchant, rams};
use avian3d::prelude::{
    AngularVelocity, Collider, ComputedMass, Forces, LinearVelocity, Sleeping, WriteRigidBodyForces,
};
use bevy::ecs::query::QueryData;
use bevy::prelude::*;
use core::mem;
use lightyear::prelude::input::native::ActionState;
use lightyear::prelude::server::ClientOf;
use lightyear::prelude::{
    Connected, ControlledBy, InterpolationDelay, LocalTimeline, MessageSender, Tick,
};
use std::collections::VecDeque;
use sukid_shared::arena::Arena;
use sukid_shared::battery::{Power, REBIRTH, REVIVED, Stranded};
use sukid_shared::config::TICK_RATE_HZ;
use sukid_shared::doors::{self, Door, DoorSwing};
use sukid_shared::explosions::{BLAST_IMPULSE, EventChannel, blast_damage, blast_falloff};
use sukid_shared::glass::{BEHIND_SURFACE, BrokenPanes};
use sukid_shared::hits::{HitConfirmed, Outcome};
use sukid_shared::inventory::Inventory;
use sukid_shared::items::{ItemKind, LastUse, UseKind, UseStyle};
use sukid_shared::life::{
    BLEED_OUT, Death, DeathCause, Down, Life, fall_damage, impact_damage, smash_damage,
};
use sukid_shared::npc::{Activity, DAZZLED_HURT, Npc, NpcKind};
use sukid_shared::obstacles::{self, BodyContact, Obstacle};
use sukid_shared::player::{self, DAZED_TICKS, GRAVITY};
use sukid_shared::props::{Grabbed, PropCaster, PropKind, collider_radius};
use sukid_shared::protocol::{
    Actions, FramePosition, Heading, Health, HorizontalVelocity, JumpTiming, Momentum, Orientation,
    PlayerId, PlayerInput, Position, Stance, Traversal, VerticalVelocity,
};
use sukid_shared::ragdoll::{Corpse, Remains, Skeleton};
use sukid_shared::train::{self, Car, CarDoors, CarPlace, Crash, stall};
use sukid_shared::upgrades::Upgrades;

/// How far back the server looks for where a shooter saw its target, in ticks (250 ms). A client
/// reports its own delay: this bounds what a modified one can claim.
const MAX_REWIND: u32 = 16;
/// How close a prop must be to touch a player, in meters: a fast one moves several centimeters
/// per tick.
const IMPACT_MARGIN: f32 = 0.08;
/// A prop that hurt a player can't hurt it again for this many ticks: it's the same blow.
const IMPACT_COOLDOWN: u32 = 32;

pub(crate) fn plugin(app: &mut App) {
    app.add_message::<Strike>()
        .add_message::<Blast>()
        .add_message::<Heal>()
        .add_message::<Slay>();
    app.add_systems(
        FixedUpdate,
        (
            record_poses,
            heal,
            (hit_with_items, crate::items::set_off).chain(),
            crate::paint::spray,
            // The barrels shot go off at once.
            explosions::detonate,
            hit_by_creatures,
            hurt_by_blasts,
            hurt_by_falls,
            hurt_by_smashes,
            run_over,
            hurt_by_props,
            drown,
            run_out,
            spare,
            slay,
            kill,
            downed::tend,
            downed::raise_or_lose,
            respawn,
        )
            .chain()
            .in_set(PlayerActionSystems),
    );
}

/// A creature's blow at someone, from the creature's behavior (see [`crate::npcs`]). It lands if
/// the target is still within reach and alive.
#[derive(Message, Clone, Copy, Debug)]
pub(crate) struct Strike {
    pub attacker: Entity,
    pub target: Entity,
    /// How far the blow reaches from the attacker's feet to the target's, in meters.
    pub reach: f32,
    pub damage: f32,
    /// How hard it pushes, in newton-seconds.
    pub impulse: f32,
    /// How fast it throws a player away, or towards itself, in meters per second.
    pub throw: f32,
}

/// A blast at `at`, hurting whoever it reaches (see [`crate::explosions`]).
#[derive(Message, Clone, Copy, Debug)]
pub(crate) struct Blast {
    pub at: Vec3,
}

/// Health given back to a player, by first aid (see [`crate::items`]).
#[derive(Message, Clone, Copy, Debug)]
pub(crate) struct Heal {
    pub target: Entity,
    pub amount: f32,
}

/// The death of a player, as the console orders it (see [`crate::console`]).
#[derive(Message, Clone, Copy, Debug)]
pub(crate) struct Slay(pub Entity);

/// The server-side state of a player's or a creature's wounds.
#[derive(Component, Default, Debug)]
pub(crate) struct Vitals {
    /// The vertical velocity at the last tick, in meters per second: what a landing hits at.
    fall_speed: f32,
    /// The props that hurt the player lately, and when.
    impacts: Vec<(Entity, Tick)>,
    /// What hurt the player last: if it dies, that's what killed it.
    last_hit: Option<Hit>,
    /// For how many ticks creatures still leave the player be, as it wakes.
    dazed: u32,
    /// How hard the last blow of a creature hurt, and for how many ticks no other that isn't harder does.
    struck: (f32, u32),
    /// The share of what hurts it that its armour stops.
    armour: f32,
}

impl Vitals {
    pub fn is_dazed(&self) -> bool {
        self.dazed > 0
    }

    /// Whether a blow as hard as the last one does nothing: a pack would kill at once whoever it catches.
    pub fn is_spared(&self) -> bool {
        self.struck.1 > 0
    }

    /// Hurts whoever has this, less if it is armoured. What kills outright goes to [`Health::damage`] itself.
    fn hurt(&self, health: &mut Health, damage: f32) {
        health.damage(damage * (1.0 - self.armour));
    }
}

/// Counts how long players who wake are left alone, until the world is out of the black for them, and those just
/// struck; and notes who is armoured.
pub(crate) fn daze(mut players: Query<(&Traversal, &Upgrades, &mut Vitals)>) {
    for (traversal, upgrades, mut vitals) in &mut players {
        vitals.armour = upgrades.armour();
        vitals.struck.1 = vitals.struck.1.saturating_sub(1);
        vitals.dazed = match traversal.waking() {
            Some(ticks) => DAZED_TICKS.saturating_sub(u32::from(ticks)),
            None => vitals.dazed.saturating_sub(1),
        };
    }
}

#[derive(Clone, Copy, Debug)]
struct Hit {
    cause: DeathCause,
    /// Where the player was hit, and how hard, in newton-seconds.
    push: Option<(Vec3, Vec3)>,
}

/// How much of a body is its head, from the top, in meters.
const HEAD: f32 = 0.3 * player::SIZE;
/// How much more a shot in the head hurts anybody than one in the body.
const HEADSHOT_DAMAGE: f32 = 2.0;
/// How long after a creature's blow no other hurts the same player, but a harder one, in ticks: 0.3 s.
const SPARED_TICKS: u32 = 3 * TICK_RATE_HZ as u32 / 10;

/// The shape of a player's or a creature's body, which hits and props meet.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hitbox {
    Player(Stance),
    Npc(NpcKind),
}

impl Hitbox {
    fn of(stance: Option<&Stance>, npc: Option<&Npc>, activity: Option<&Activity>) -> Option<Self> {
        match (stance, npc) {
            (Some(stance), _) => Some(Self::Player(*stance)),
            // Sitting against its wall, a zombie is as high as a player who crouches, and built the same.
            (None, Some(_)) if activity == Some(&Activity::Slumped) => {
                Some(Self::Player(Stance::Crouching))
            }
            (None, Some(npc)) => Some(Self::Npc(npc.kind)),
            (None, None) => None,
        }
    }

    /// See [`obstacles::cast_body`].
    fn cast(
        self,
        feet: Vec3,
        origin: Vec3,
        direction: Vec3,
        range: f32,
        radius: f32,
    ) -> Option<f32> {
        match self {
            Self::Player(stance) => {
                obstacles::cast_body(feet, stance, origin, direction, range, radius)
            }
            Self::Npc(kind) => kind.cast_body(feet, origin, direction, range, radius),
        }
    }

    /// Whether `point`, where a shot meets the body standing at `feet`, is in its head. Only
    /// humans have one to aim at (players and zombies): a cat or a pigeon is all head.
    fn is_head(self, feet: Vec3, point: Vec3) -> bool {
        let human = match self {
            Self::Player(_) => true,
            Self::Npc(kind) => kind.definition().skeleton == Skeleton::Human,
        };
        human && point.y - feet.y >= self.height() - HEAD
    }

    /// How much a shot doing `damage` in the body hurts this body, where it lands. A shot in the head hurts more, and
    /// so does any while a creature is `dazzled`.
    fn shot_damage(self, damage: f32, headshot: bool, dazzled: bool) -> f32 {
        let toughness = match self {
            Self::Player(_) => 1.0,
            Self::Npc(kind) => kind.definition().toughness,
        };
        let damage = if dazzled {
            damage * DAZZLED_HURT
        } else {
            damage
        };
        match headshot {
            true => damage * HEADSHOT_DAMAGE / toughness,
            false => damage / toughness,
        }
    }

    /// How the body touches `obstacle`, if they're within `margin` meters.
    fn touch(self, obstacle: &Obstacle, feet: Vec3, margin: f32) -> Option<BodyContact> {
        match self {
            Self::Player(stance) => obstacle.contact(feet, stance, margin),
            Self::Npc(kind) => {
                obstacle.touch(kind.collider(), kind.definition().body.center(feet), margin)
            }
        }
    }

    /// The height of the body, in meters.
    fn height(self) -> f32 {
        match self {
            Self::Player(stance) => player::body_height(stance),
            Self::Npc(kind) => kind.definition().body.height,
        }
    }

    /// The middle of the body, standing at `feet`.
    fn center(self, feet: Vec3) -> Vec3 {
        feet + Vec3::Y * self.height() / 2.0
    }
}

/// Where a player or a creature was on the last ticks, to judge shots against where others saw it.
#[derive(Component, Default, Debug)]
pub(crate) struct PoseHistory(VecDeque<(Tick, Vec3, Hitbox)>);

impl PoseHistory {
    /// Where the body was at `tick`, `overstep` of the way to the next one. Before the history,
    /// where it was first; after, where it is.
    fn at(&self, tick: Tick, overstep: f32) -> Option<(Vec3, Hitbox)> {
        let sample = |tick: Tick| {
            self.0
                .iter()
                .rev()
                .find(|(recorded, ..)| *recorded - tick <= 0)
                .or(self.0.front())
                .map(|&(_, feet, hitbox)| (feet, hitbox))
        };
        let (from, hitbox) = sample(tick)?;
        let (to, _) = sample(tick + 1)?;
        Some((from.lerp(to, overstep), hitbox))
    }
}

fn record_poses(
    timeline: Res<LocalTimeline>,
    mut bodies: Query<(
        &Position,
        Option<&Stance>,
        Option<&Npc>,
        Option<&Activity>,
        &mut PoseHistory,
    )>,
) {
    let tick = timeline.tick();
    for (feet, stance, npc, activity, mut history) in &mut bodies {
        let Some(hitbox) = Hitbox::of(stance, npc, activity) else {
            continue;
        };
        history.0.push_back((tick, feet.0, hitbox));
        while history.0.len() > MAX_REWIND as usize + 2 {
            history.0.pop_front();
        }
    }
}

/// Applies the uses that started on this tick (see [`sukid_shared::items::ItemSystems`]).
fn hit_with_items(
    timeline: Res<LocalTimeline>,
    arena: Res<Arena>,
    (players, items): (
        Query<(
            Entity,
            &PlayerId,
            &LastUse,
            &Position,
            &Stance,
            &Life,
            &ControlledBy,
        )>,
        Query<(Entity, &SetOffBy, &LastUse, &Position)>,
    ),
    delays: Query<&InterpolationDelay>,
    targets: Query<(Entity, &PoseHistory, &Life)>,
    mut victims: Query<(&mut Health, &mut Vitals, Option<&Activity>)>,
    caster: PropCaster,
    doors: Query<(Entity, &Door, &DoorSwing)>,
    cars: Query<(Entity, &CarPlace, &CarDoors)>,
    mut bodies: Query<(Forces, &ComputedMass)>,
    mut glazing: Query<&mut BrokenPanes>,
    mut car_breaks: MessageWriter<CarBreaks>,
    mut wear: ResMut<Wear>,
    mut detonations: MessageWriter<Detonate>,
    (mut sprays, mut shots, mut struck_items): (
        MessageWriter<Sprayed>,
        MessageWriter<merchant::Shot>,
        MessageWriter<Struck>,
    ),
    mut confirmations: Query<&mut MessageSender<HitConfirmed>, (With<ClientOf>, With<Connected>)>,
) {
    let now = timeline.tick();
    let players = (players.iter())
        .filter(|(.., life, _)| life.is_alive())
        .map(|(player, id, last_use, feet, stance, _, controller)| {
            let eye = player::eye_position(feet.0, *stance);
            (player, id.0, last_use, eye, Some(controller.owner))
        });
    // Nobody aims what a blow sets off: it hits who is there now, and no client is told.
    let items = (items.iter()).map(|(item, by, last_use, at)| (item, by.0, last_use, at.0, None));
    for (shooter, id, last_use, eye, client) in players.chain(items) {
        let Some(item_use) = last_use
            .0
            .filter(|last| last.tick == now && last.kind != UseKind::Reload)
        else {
            continue;
        };
        let usage = item_use.usage();
        let hits_nothing = matches!(
            usage.style,
            UseStyle::Scream | UseStyle::Flash | UseStyle::Switch
        );
        if hits_nothing {
            continue; // Only heard, or seen: see `npcs::noise`.
        }
        let direction = item_use.aim.direction();
        // Where the shooter saw the others: never further back than allowed.
        let (seen, overstep) = (client.and_then(|client| delays.get(client).ok()))
            .map_or((now, 0.0), |delay| delay.tick_and_overstep(now));
        let (seen, overstep) = if now - seen > MAX_REWIND as i32 {
            (now - MAX_REWIND, 0.0)
        } else {
            (seen, overstep)
        };
        // Through nothing of the city, nor a door, nor a train's car; but a shot goes through every
        // door, and their glass and thin walls.
        let shot = usage.style == UseStyle::Shot;
        let wall = match shot {
            true => arena.stops_shot(eye, direction, usage.range),
            false => arena.raycast(eye, direction, usage.range),
        };
        let range = wall.unwrap_or(usage.range);
        let door = (!shot)
            .then(|| doors::nearest(doors.iter(), arena.doors(), eye, direction, range))
            .flatten();
        let range = door.map_or(range, |(_, door)| door);
        let car = match shot {
            true => train::stops_shot(cars.iter(), eye, direction, range),
            false => train::nearest(cars.iter(), eye, direction, range),
        };
        let range = car.map_or(range, |(_, car)| car);
        let player_hit = targets
            .iter()
            .filter(|(target, _, life)| *target != shooter && life.is_alive())
            .filter_map(|(target, history, _)| {
                let (feet, hitbox) = history.at(seen, overstep)?;
                let distance = hitbox.cast(feet, eye, direction, range, usage.radius)?;
                let headshot = usage.style != UseStyle::Swing
                    && hitbox.is_head(feet, eye + direction * distance);
                Some((target, distance, hitbox, headshot, feet))
            })
            .min_by(|(_, a, ..), (_, b, ..)| a.total_cmp(b));
        let prop_hit = caster.cast_through(eye, direction, range, usage.radius, Some(shooter));
        if let (Some(ItemKind::Spray(paint)), UseKind::Use) = (item_use.item, item_use.kind) {
            // The nearest of what it reaches; a door stops it unpainted (its leaf swings).
            let surface = match (car, wall) {
                (Some((car, distance)), _) => Some((distance, Painted::Car(car))),
                (None, Some(_)) if door.is_none() => Some((range, Painted::World)),
                _ => None,
            };
            let body = player_hit.map(|(target, distance, _, head, feet)| {
                (distance, Painted::Body { target, feet, head })
            });
            let prop = prop_hit.map(|hit| (hit.distance, Painted::Prop(hit.entity)));
            let reached = [body, prop, surface]
                .into_iter()
                .flatten()
                .min_by(|(a, _), (b, _)| a.total_cmp(b));
            if let Some((distance, on)) = reached {
                sprays.write(Sprayed {
                    eye,
                    direction,
                    distance,
                    paint,
                    on,
                });
            }
            continue;
        }
        // The glass it goes through breaks, up to what it hits: a door or a car nearer than the city
        // stops it there; the city a little behind its surface.
        let door = wall.is_none_or(|wall| range < wall - 1e-3) && range < usage.range;
        let hit = player_hit
            .map(|(_, distance, ..)| distance)
            .into_iter()
            .chain(prop_hit.as_ref().map(|hit| hit.distance))
            .fold(usage.range, f32::min);
        let stop = if door { hit.min(range) } else { hit };
        for (car, place, doors) in &cars {
            // A leaf's glass is a little behind its frame.
            let reach = hit.min(range) + BEHIND_SURFACE;
            let panes = train::broken_along(*place, *doors, eye, direction, reach);
            if panes != doors.broken {
                car_breaks.write(CarBreaks { car, panes });
            }
        }
        let struck =
            |place: &CarPlace| stall::hits_keeper(*place, eye, direction, hit.min(range)).is_some();
        if shot && cars.iter().any(|(_, place, _)| struck(place)) {
            shots.write(merchant::Shot(usage.damage));
        }
        if let Ok(broken) = glazing.single() {
            let wall = wall.filter(|_| !door);
            let panes = crate::glass::along(&arena, broken, eye, direction, stop, wall);
            crate::glass::shatter(&mut glazing, &panes);
        }
        match (player_hit, prop_hit) {
            (Some((target, distance, hitbox, headshot, _)), prop)
                if prop.is_none_or(|prop| distance <= prop.distance) =>
            {
                if let Ok((mut health, mut vitals, activity)) = victims.get_mut(target) {
                    let dazzled = activity == Some(&Activity::Dazzled);
                    let damage = hitbox.shot_damage(usage.damage, headshot, dazzled);
                    vitals.hurt(&mut health, damage);
                    vitals.last_hit = Some(Hit {
                        cause: DeathCause::Killed {
                            by: id,
                            item: item_use.item,
                        },
                        push: Some((eye + direction * distance, direction * usage.impulse)),
                    });
                    // Only the shooter is told: they are the one who needs to see it landed.
                    if let Some(mut sender) =
                        client.and_then(|client| confirmations.get_mut(client).ok())
                    {
                        let outcome = if health.is_dead() {
                            Outcome::Killed
                        } else {
                            Outcome::Hurt
                        };
                        sender.send::<EventChannel>(HitConfirmed { outcome });
                    }
                }
            }
            (_, Some(hit)) if usage.style == UseStyle::Shot && hit.kind.explodes() => {
                detonations.write(Detonate(hit.entity));
            }
            (_, Some(hit)) if hit.kind.toughness().is_some() => {
                // Worn down by every shot and blow, it goes off, or opens, past what it takes.
                if wear.wear(hit.entity, hit.kind, usage.damage) {
                    detonations.write(Detonate(hit.entity));
                }
                if let Ok((mut forces, mass)) = bodies.get_mut(hit.entity) {
                    let impulse = hit_impulse(usage.impulse, mass.value());
                    let point = eye + direction * hit.distance;
                    forces.apply_linear_impulse_at_point(direction * impulse, point);
                }
            }
            (_, Some(hit)) => {
                if hit.kind.item().is_some() {
                    struck_items.write(Struck {
                        item: hit.entity,
                        by: id,
                    });
                }
                if let Ok((mut forces, mass)) = bodies.get_mut(hit.entity) {
                    let impulse = hit_impulse(usage.impulse, mass.value());
                    let point = eye + direction * hit.distance;
                    forces.apply_linear_impulse_at_point(direction * impulse, point);
                }
            }
            _ => {}
        }
    }
}

/// Creatures' blows hurt whoever they reach.
fn hit_by_creatures(
    mut strikes: MessageReader<Strike>,
    attackers: Query<(&Npc, &Position, &Life)>,
    mut victims: Query<(
        &Position,
        Option<&Stance>,
        &Life,
        &mut Health,
        &mut Vitals,
        Option<(&FramePosition, &mut Momentum)>,
    )>,
    cars: Query<(&Car, &CarPlace)>,
) {
    for strike in strikes.read() {
        let Ok((npc, from, attacker_life)) = attackers.get(strike.attacker) else {
            continue;
        };
        let Ok((feet, stance, life, mut health, mut vitals, thrown)) =
            victims.get_mut(strike.target)
        else {
            continue;
        };
        if !attacker_life.is_alive()
            || !life.is_alive()
            || vitals.is_dazed()
            || from.distance(feet.0) > strike.reach
            || (vitals.is_spared() && strike.damage <= vitals.struck.0)
        {
            continue;
        }
        vitals.hurt(&mut health, strike.damage);
        if stance.is_some() {
            vitals.struck = (strike.damage, SPARED_TICKS);
        }
        let height = stance.map_or(player::HEIGHT, |stance| player::body_height(*stance));
        let chest = feet.0 + Vec3::Y * height * 0.7;
        let direction = (feet.0 - from.0).with_y(0.0).normalize_or_zero();
        if let Some((frame, mut momentum)) = thrown.filter(|_| strike.throw != 0.0) {
            // What a passenger carries on with is in its car's frame.
            let ridden = cars.iter().find(|(car, _)| frame.car == Some(**car));
            let turn = ridden.map_or(Quat::IDENTITY, |(_, place)| place.rotation().inverse());
            momentum.velocity = (turn * direction).xz() * strike.throw;
        }
        vitals.last_hit = Some(Hit {
            cause: DeathCause::Attacked(npc.kind),
            push: Some((chest, (direction + Vec3::Y * 0.2) * strike.impulse)),
        });
    }
}

/// Blasts hurt whoever they reach, through nothing of the city, and blow their bodies away.
fn hurt_by_blasts(
    arena: Res<Arena>,
    mut blasts: MessageReader<Blast>,
    mut glazing: Query<&mut BrokenPanes>,
    cars: Query<(Entity, &CarPlace, &CarDoors)>,
    mut car_breaks: MessageWriter<CarBreaks>,
    mut bodies: Query<(
        &Position,
        Option<&Stance>,
        Option<&Npc>,
        &Life,
        &mut Health,
        &mut Vitals,
    )>,
) {
    for blast in blasts.read() {
        if let Ok(broken) = glazing.single() {
            let panes = crate::glass::around(&arena, broken, blast.at);
            crate::glass::shatter(&mut glazing, &panes);
        }
        for (car, place, doors) in &cars {
            let panes = train::broken_around(*place, *doors, blast.at, SHATTERING);
            if panes != doors.broken {
                car_breaks.write(CarBreaks { car, panes });
            }
        }
        for (feet, stance, npc, life, mut health, mut vitals) in &mut bodies {
            let Some(hitbox) = Hitbox::of(stance, npc, None) else {
                continue;
            };
            let center = hitbox.center(feet.0);
            let distance = center.distance(blast.at);
            let damage = blast_damage(distance);
            if !life.is_alive() || damage <= 0.0 || !in_the_open(&arena, blast.at, center) {
                continue;
            }
            vitals.hurt(&mut health, damage);
            let away = (center - blast.at).normalize_or(Vec3::Y) + Vec3::Y * 0.5;
            vitals.last_hit = Some(Hit {
                cause: DeathCause::Exploded,
                push: Some((center, away * BLAST_IMPULSE * blast_falloff(distance))),
            });
        }
    }
}

/// First aid gives the living their health back.
fn heal(mut heals: MessageReader<Heal>, mut bodies: Query<(&Life, &mut Health)>) {
    for heal in heals.read() {
        if let Ok((life, mut health)) = bodies.get_mut(heal.target)
            && life.is_alive()
        {
            health.heal(heal.amount);
        }
    }
}

/// Nothing that happened hurts who flies (see [`Traversal::Flying`]), nor flattens its battery: the console alone
/// can, after this.
fn spare(mut players: Query<(&Traversal, &Life, &mut Health, &mut Power, &mut Vitals)>) {
    for (traversal, life, mut health, mut power, mut vitals) in &mut players {
        if *traversal == Traversal::Flying && life.is_alive() {
            health.set_if_neq(Health::full());
            power.set_if_neq(Power(1.0));
            vitals.last_hit = None;
        }
    }
}

/// Who the console kills has no health left, or no time, if it was down already.
fn slay(
    timeline: Res<LocalTimeline>,
    mut slain: MessageReader<Slay>,
    mut players: Query<(&mut Life, &mut Health, &mut Vitals)>,
) {
    for &Slay(player) in slain.read() {
        let Ok((mut life, mut health, mut vitals)) = players.get_mut(player) else {
            continue;
        };
        if let Some(&down) = life.down() {
            *life = Life::Downed(Down {
                until: timeline.tick(),
                revival: None,
                ..down
            });
        } else if life.is_alive() {
            health.damage(player::MAX_HEALTH);
            vitals.last_hit = None;
        }
    }
}

/// Landing too fast hurts.
fn hurt_by_falls(mut players: Query<(&VerticalVelocity, &Life, &mut Health, &mut Vitals)>) {
    for (velocity, life, mut health, mut vitals) in &mut players {
        // The movement stops falls on the ground or on a prop: the velocity drops to zero at once.
        let landed = life.is_alive() && velocity.0 == 0.0 && vitals.fall_speed < 0.0;
        if landed {
            let damage = fall_damage(-vitals.fall_speed);
            if damage > 0.0 {
                vitals.hurt(&mut health, damage);
                vitals.last_hit = Some(Hit {
                    cause: DeathCause::Fall,
                    push: None,
                });
            }
        }
        vitals.fall_speed = velocity.0;
    }
}

/// Running into something at a train's speed hurts: the movement says how much it struck.
fn hurt_by_smashes(mut players: Query<(&Momentum, &Life, &mut Health, &mut Vitals)>) {
    for (momentum, life, mut health, mut vitals) in &mut players {
        let damage = smash_damage(momentum.struck);
        if life.is_alive() && damage > 0.0 {
            vitals.hurt(&mut health, damage);
            vitals.last_hit = Some(Hit {
                cause: DeathCause::Smashed,
                push: None,
            });
        }
    }
}

/// A train running fast kills the creatures standing on the track ahead of it, and throws the
/// players there, hurt as much as they'd be running into it. A slow one only pushes them, as
/// anything a body can't walk through does.
fn run_over(
    cars: Query<&CarPlace>,
    mut bodies: Query<(
        &Position,
        &Life,
        &mut Health,
        &mut Vitals,
        Option<&mut Momentum>,
        Option<&Npc>,
    )>,
    mut crashes: MessageWriter<Crash>,
) {
    for place in &cars {
        for (feet, life, mut health, mut vitals, momentum, npc) in &mut bodies {
            // It passes over who lies between the rails.
            let is_low = npc.is_some_and(|npc| npc.kind == NpcKind::Crawler);
            if !life.is_alive() || is_low || !rams(place, feet.0) {
                continue;
            }
            let at = feet.0 + Vec3::Y;
            let speed = place.rotation() * Vec3::X * place.speed;
            if let Some(mut momentum) = momentum {
                // Once thrown ahead of it, it isn't hit again until the train catches up.
                if momentum.velocity.dot(speed.xz()) > speed.length_squared() / 2.0 {
                    continue;
                }
                momentum.velocity = speed.xz() * THROWN;
                vitals.hurt(&mut health, smash_damage(place.speed.abs()));
            } else {
                health.damage(player::MAX_HEALTH);
            }
            vitals.last_hit = Some(Hit {
                cause: DeathCause::Smashed,
                push: Some((at, (speed + Vec3::Y * 2.0) * RUN_OVER)),
            });
            crashes.write(Crash {
                position: at,
                speed: place.speed.abs(),
            });
        }
    }
}

/// How much faster than itself a train throws a player it hits.
const THROWN: f32 = 1.5;
/// How hard a train throws a body, in newton-seconds per meter per second.
const RUN_OVER: f32 = 50.0;

/// A current takes whoever goes into it deeper than a wade, player or creature: its body is
/// swept along.
fn drown(arena: Res<Arena>, mut bodies: Query<(&Position, &Life, &mut Health, &mut Vitals)>) {
    for (feet, life, mut health, mut vitals) in &mut bodies {
        if !life.is_alive() || !arena.drowns(feet.0) {
            continue;
        }
        let current = arena
            .water(feet.0 + Vec3::Y * sukid_shared::city::DROWNING_DEPTH)
            .map_or(Vec3::ZERO, |(water, _)| water.current());
        health.damage(player::MAX_HEALTH);
        vitals.last_hit = Some(Hit {
            cause: DeathCause::Drowned,
            push: Some((feet.0 + Vec3::Y, current * SWEPT)),
        });
    }
}

/// A robot whose battery is flat goes down where it is.
fn run_out(mut players: Query<(&Power, &Life, &mut Health, &mut Vitals)>) {
    for (power, life, mut health, mut vitals) in &mut players {
        if life.is_alive() && power.0 <= 0.0 {
            health.damage(player::MAX_HEALTH);
            vitals.last_hit = Some(Hit {
                cause: DeathCause::Drained,
                push: None,
            });
        }
    }
}

/// How hard a current throws a drowned body, in newton-seconds per meter per second of it.
const SWEPT: f32 = 25.0;

/// Props coming at players and creatures too fast hurt them.
///
/// Neither are rigid bodies: the physics doesn't stop a prop at them. This looks at the props
/// touching each body and how fast they come towards it, over the ground and in the car it rides: the
/// charger beside a passenger goes as fast as both, and comes at nobody.
fn hurt_by_props(
    timeline: Res<LocalTimeline>,
    mut bodies: Query<(
        Option<&PlayerId>,
        &Position,
        Option<&Stance>,
        Option<&Npc>,
        &Life,
        &mut Health,
        &mut Vitals,
        Option<&Upgrades>,
    )>,
    props: Query<
        (
            Entity,
            &PropKind,
            &Position,
            &Orientation,
            &Collider,
            &LinearVelocity,
            &ComputedMass,
            Option<&Grabbed>,
        ),
        // A prop at rest strikes no one: only those moving are checked against every body.
        Without<Sleeping>,
    >,
    cars: Query<(&CarPlace, &LinearVelocity, &AngularVelocity)>,
) {
    let now = timeline.tick();
    for (id, feet, stance, npc, life, mut health, mut vitals, upgrades) in &mut bodies {
        let Some(hitbox) = Hitbox::of(stance, npc, None) else {
            continue;
        };
        if !life.is_alive() {
            continue;
        }
        vitals
            .impacts
            .retain(|(_, tick)| now - *tick < IMPACT_COOLDOWN as i32);
        for (entity, kind, position, orientation, collider, velocity, mass, grabbed) in &props {
            let reach = collider_radius(collider) + hitbox.height();
            if feet.distance_squared(position.0) > reach * reach {
                continue;
            }
            // What a player holds up is under its control; what it only drags can fall on it.
            let strength = upgrades.copied().unwrap_or_default().strength();
            let liftable = mass.value() * GRAVITY < strength;
            let held = grabbed.is_some_and(|grabbed| id.is_some_and(|id| grabbed.by == id.0));
            if (held && liftable) || vitals.impacts.iter().any(|(hit, _)| *hit == entity) {
                continue;
            }
            let obstacle = Obstacle {
                collider,
                position: position.0,
                orientation: orientation.0,
            };
            let Some(contact) = hitbox.touch(&obstacle, feet.0, IMPACT_MARGIN) else {
                continue;
            };
            // The normal goes from the prop towards the body.
            let ridden = cars.iter().find(|(place, ..)| {
                place.is_near(feet.0) && train::carries(place.kind, place.to_local(feet.0))
            });
            let carried = ridden.map_or(Vec3::ZERO, |(place, linear, angular)| {
                linear.0 + angular.0.cross(position.0 - place.position)
            });
            let over_ground = velocity.0.dot(contact.normal);
            let speed = over_ground.min((velocity.0 - carried).dot(contact.normal));
            let damage = impact_damage(mass.value(), speed);
            if damage > 0.0 {
                vitals.hurt(&mut health, damage);
                vitals.impacts.push((entity, now));
                vitals.last_hit = Some(Hit {
                    cause: DeathCause::Crushed(*kind),
                    push: None,
                });
            }
        }
    }
}

/// Players and creatures without health left die: they leave a body, and players their items. A
/// player goes down instead while another still stands, unless a river took it.
fn kill(
    timeline: Res<LocalTimeline>,
    arena: Res<Arena>,
    mut corpses: Local<u32>,
    mut dying: Query<(
        Option<&PlayerId>,
        Option<&Npc>,
        &Health,
        &mut Life,
        &Position,
        &Heading,
        &Motion,
        Option<&mut Inventory>,
        &Vitals,
    )>,
    mut commands: Commands,
) {
    let someone_stands = dying
        .iter()
        .any(|(id, _, health, life, ..)| id.is_some() && life.is_alive() && !health.is_dead());
    for (id, npc, health, mut life, feet, heading, motion, inventory, vitals) in &mut dying {
        if !life.is_alive() || !health.is_dead() {
            continue;
        }
        let of = match (id, npc) {
            (Some(id), _) => Remains::Player(id.0),
            (None, Some(npc)) => Remains::Npc(*npc),
            (None, None) => continue,
        };
        let hit = vitals.last_hit.unwrap_or(Hit {
            cause: DeathCause::Fall,
            push: None,
        });
        let corpse = Corpse { id: *corpses, of };
        *corpses = corpses.wrapping_add(1);
        Fallen {
            corpse,
            feet: feet.0,
            facing: heading.to_quat(),
            velocity: motion.velocity,
            push: hit.push,
        }
        .spawn(&mut commands);
        if let Some(PlayerId(peer)) = id
            && someone_stands
            && hit.cause != DeathCause::Drowned
        {
            *life = Life::Downed(Down {
                cause: hit.cause,
                until: timeline.tick() + BLEED_OUT as i32,
                corpse: corpse.id,
                revival: None,
            });
            info!("{peer} went down: {:?}", hit.cause);
            continue;
        }
        let left = inventory.map_or_else(default, |mut inventory| mem::take(&mut *inventory));
        if let Some(drop) = npc.and_then(|npc| npc.kind.definition().drops) {
            // Before it, out of its body.
            let away = drop.definition().shape.bounding_radius() + player::RADIUS;
            let at = arena.clamp(feet.0 + heading.to_quat() * Vec3::NEG_Z * away);
            commands.spawn(prop_spawn(&arena, drop, at + Vec3::Y).bundle());
        }
        scatter_items(&mut commands, &arena, &left, feet.0);
        *life = Life::Dead(Death {
            cause: hit.cause,
            tick: timeline.tick(),
            corpse: corpse.id,
        });
        match of {
            Remains::Player(peer) => info!("{peer} died: {:?}", hit.cause),
            Remains::Npc(npc) => debug!("A {:?} died: {:?}", npc.kind, hit.cause),
        }
    }
}

/// The dead come back, as new, against the players' charger, or while none has power, at a camp of the
/// introduction or a spawn point, once they've waited and pressed Jump: they take their time to see what killed them. On the
/// button's release, or the press would also jump where they come back (holding it jumps, see
/// `JumpTiming`). It takes a little of the charger's battery; once the crew has a train, nobody comes back
/// without.
fn respawn(
    timeline: Res<LocalTimeline>,
    arena: Res<Arena>,
    mut introduction: ResMut<Introduction>,
    berths: Berths,
    mut drawn: ResMut<Drawn>,
    mut players: Query<
        (
            (&PlayerId, Has<Stranded>),
            &ActionState<PlayerInput>,
            Standing,
            &mut Power,
        ),
        Without<PropKind>,
    >,
) {
    let mut up: Vec<Vec3> = (players.iter())
        .filter(|(_, _, player, _)| player.life.is_alive())
        .map(|(_, _, player, _)| player.position.0)
        .collect();
    for ((id, is_stranded), input, mut player, mut power) in &mut players {
        let jump = &mut player.jump;
        let Some(death) = player.life.death().copied() else {
            continue;
        };
        // The dead don't move: their jump timing only follows the button.
        let held = input.0.actions().contains(Actions::JUMP);
        let released = jump.held && !held;
        if jump.held != held {
            jump.held = held;
        }
        if timeline.tick() - death.respawn_tick() < 0 || !released || is_stranded {
            continue;
        }
        let berth = berths.free(up.iter().copied());
        // Enough to charge there, or as new where nothing charges.
        let least = match berth {
            Some(_) => REVIVED,
            None => 1.0,
        };
        if berth.is_some() {
            drawn.0 += REBIRTH;
        }
        let berth = berth.or_else(|| introduction.camp(&arena));
        let berth = berth.unwrap_or_else(|| {
            // Not always the same spawn point.
            let seed = id.0.to_bits().wrapping_add(u64::from(death.corpse));
            Berth::standing(spawn_point(&arena, seed))
        });
        up.push(berth.at);
        player.stand(Health::full(), berth);
        power.0 = power.0.max(least);
    }
}

/// All that says how a player stands, for it to stand anew, back from the dead or revived.
#[derive(QueryData)]
#[query_data(mutable)]
struct Standing {
    life: &'static mut Life,
    health: &'static mut Health,
    position: &'static mut Position,
    frame: &'static mut FramePosition,
    heading: &'static mut Heading,
    vertical_velocity: &'static mut VerticalVelocity,
    horizontal_velocity: &'static mut HorizontalVelocity,
    momentum: &'static mut Momentum,
    stance: &'static mut Stance,
    traversal: &'static mut Traversal,
    jump: &'static mut JumpTiming,
    motion: &'static mut Motion,
    vitals: &'static mut Vitals,
    history: &'static mut PoseHistory,
}

impl StandingItem<'_, '_> {
    /// Alive with `health`, as `berth` says, standing still: neither a fall, a slide nor a climb goes on from
    /// where it fell.
    fn stand(&mut self, health: Health, berth: Berth) {
        *self.life = Life::Alive;
        *self.health = health;
        self.position.0 = berth.at;
        *self.frame = berth.frame;
        *self.heading = berth.heading;
        self.vertical_velocity.0 = 0.0;
        self.horizontal_velocity.0 = Vec2::ZERO;
        *self.momentum = Momentum::default();
        *self.stance = Stance::Standing;
        *self.traversal = berth.traversal;
        *self.jump = JumpTiming::default();
        self.motion.reset(berth.at);
        *self.vitals = Vitals::default();
        self.history.0.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heads_are_the_top_of_human_bodies() {
        let feet = Vec3::new(3.0, 1.0, -2.0);
        let standing = Hitbox::Player(Stance::Standing);
        assert!(standing.is_head(feet, feet + Vec3::Y * 1.4));
        assert!(!standing.is_head(feet, feet + Vec3::Y * 1.0));
        // Crouching, the head is lower.
        let crouching = Hitbox::Player(Stance::Crouching);
        let top = player::body_height(Stance::Crouching);
        assert!(crouching.is_head(feet, feet + Vec3::Y * (top - 0.1)));
        assert!(Hitbox::Npc(NpcKind::Zombie).is_head(feet, feet + Vec3::Y * 1.4));
        // A cat has none to aim at.
        assert!(!Hitbox::Npc(NpcKind::Cat).is_head(feet, feet + Vec3::Y * 0.5));
    }

    #[test]
    fn headshots_hurt_players_more_and_put_creatures_down() {
        let player = Hitbox::Player(Stance::Standing);
        assert_eq!(player.shot_damage(20.0, false, false), 20.0);
        assert_eq!(player.shot_damage(20.0, true, false), 40.0);
        let zombie = Hitbox::Npc(NpcKind::Zombie);
        // Six shots of a pistol, or three in the head.
        let shots = |headshot| player::MAX_HEALTH / zombie.shot_damage(20.0, headshot, false);
        assert!(shots(false) > 5.0 && shots(false) < 6.0);
        assert!(shots(true) > 2.0 && shots(true) < 3.0);
        // One that sits has its head lower.
        let npc = Npc {
            kind: NpcKind::Zombie,
            variant: 0,
        };
        let head = Vec3::Y * 0.75;
        let hit = |activity| Hitbox::of(None, Some(&npc), Some(&activity)).unwrap();
        assert!(hit(Activity::Slumped).is_head(Vec3::ZERO, head));
        assert!(!hit(Activity::Rising).is_head(Vec3::ZERO, head));
    }

    #[test]
    fn shots_are_judged_where_the_shooter_saw_the_target() {
        let mut history = PoseHistory::default();
        for tick in 10..20 {
            history.0.push_back((
                Tick(tick),
                Vec3::X * tick as f32,
                Hitbox::Player(Stance::Standing),
            ));
        }
        let at = |tick, overstep| history.at(Tick(tick), overstep).unwrap().0.x;
        assert_eq!(at(12, 0.0), 12.0);
        assert_eq!(at(12, 0.25), 12.25);
        // Further back than the history: where it was first; later: where it is.
        assert_eq!(at(2, 0.0), 10.0);
        assert_eq!(at(30, 0.5), 19.0);
        assert_eq!(PoseHistory::default().at(Tick(3), 0.0), None);
    }
}
