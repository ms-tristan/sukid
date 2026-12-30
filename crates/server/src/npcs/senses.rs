//! What creatures perceive: who and what moves around them, and what they hear, gathered once per
//! tick for all.

use super::noise::{Flash, Noise, Scream};
use super::{Me, NpcStep};
use crate::combat::{Vitals, daze};
use crate::players::Motion;
use avian3d::prelude::LinearVelocity;
use bevy::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::battery::{Charger, LOW, Power};
use sukid_shared::city::tunnel::PLATFORM_HEIGHT;
use sukid_shared::items::{FLASH_CONE, ItemKind};
use sukid_shared::life::Life;
use sukid_shared::npc::{Npc, NpcKind};
use sukid_shared::player;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{PlayerId, Position, Stance};
use sukid_shared::train::{self, CarDoors, CarPlace, Side};
use sukid_shared::upgrades::Upgrades;

/// A prop moving faster than this is something to watch out for, in meters per second: thrown,
/// kicked or falling.
const MOVING_PROP_SPEED: f32 = 2.0;
/// A player moving faster than this on the ground runs, in meters per second: halfway between
/// walking and running.
pub(crate) const RUNNING_SPEED: f32 = (player::WALK_SPEED + player::RUN_SPEED) / 2.0;

/// How near a scream a creature must be to flee it, in meters.
const FRIGHTENING: f32 = 18.0;
/// Below this speed, in meters per second, a train stands.
pub(super) const STANDING: f32 = 0.3;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Crowd>();
    app.add_systems(FixedUpdate, (daze, sense).chain().in_set(NpcStep::Sense));
}

/// Everything alive or moving in the city, as of this tick.
#[derive(Resource, Default, Debug)]
pub(crate) struct Crowd {
    creatures: Vec<Creature>,
    /// What is heard, and whether it is underground.
    noises: Vec<(Noise, bool)>,
    /// Where the Listener's throat screams, and whether it is underground.
    screams: Vec<(Vec3, bool)>,
    flashes: Vec<Flash>,
    cars: Vec<(Entity, CarPlace, CarDoors)>,
    /// The chargers, their feet where they stand.
    chargers: Vec<Creature>,
}

/// Someone, or something, a creature may react to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Creature {
    pub entity: Entity,
    pub feet: Vec3,
    /// In meters per second.
    pub velocity: Vec3,
    pub what: What,
    /// Whether it is a player who crouches.
    pub low: bool,
    /// Whether another zombie's blow would do nothing yet (see [`Vitals::is_spared`]).
    pub spared: bool,
    /// Whether a Leech has nothing to take from it: it leaves the last [`LOW`] of a battery.
    pub flat: bool,
    /// Whether its steps are heard half as far (see [`Upgrades::quiet_feet`]).
    pub quiet: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum What {
    Player,
    Npc(NpcKind),
    /// A prop flying or rolling by.
    Prop,
}

impl Creature {
    pub fn is_running(&self) -> bool {
        self.velocity.xz().length() > RUNNING_SPEED
    }

    /// How far its steps are heard, those of others being `reach` meters away.
    pub fn heard_within(&self, reach: f32) -> f32 {
        if self.quiet { reach / 2.0 } else { reach }
    }
}

impl Crowd {
    /// Everyone and everything within `radius` meters of `point`, but `me`.
    pub fn around(
        &self,
        me: Entity,
        point: Vec3,
        radius: f32,
    ) -> impl Iterator<Item = &Creature> + '_ {
        self.creatures.iter().filter(move |creature| {
            creature.entity != me && creature.feet.distance_squared(point) < radius * radius
        })
    }

    /// The closest of those that `filter` keeps, but `me`.
    pub fn closest(
        &self,
        me: Entity,
        point: Vec3,
        filter: impl Fn(&Creature) -> bool,
    ) -> Option<&Creature> {
        self.creatures
            .iter()
            .filter(|creature| creature.entity != me && filter(creature))
            .min_by(|a, b| {
                a.feet
                    .distance_squared(point)
                    .total_cmp(&b.feet.distance_squared(point))
            })
    }

    /// Where the nearest noise `me` hears is, with `ears` times as good a hearing as others: on the
    /// surface with it, or underground with it.
    pub fn heard(&self, me: &Me, ears: f32) -> Option<Vec3> {
        let distance = |noise: &Noise| noise.at.distance(me.feet);
        self.noises
            .iter()
            .filter(|(noise, underground)| {
                distance(noise) < noise.reach * ears
                    && me.arena.is_underground(me.feet) == *underground
            })
            .min_by(|(a, _), (b, _)| distance(a).total_cmp(&distance(b)))
            .map(|(noise, _)| noise.at)
    }

    /// Where a scream that makes `me` flee comes from, on its side of the ground.
    pub fn frightened(&self, me: &Me) -> Option<Vec3> {
        let near = |at: Vec3| at.distance(me.feet) < FRIGHTENING;
        (self.screams.iter())
            .find(|(at, underground)| near(*at) && me.arena.is_underground(me.feet) == *underground)
            .map(|(at, _)| *at)
    }

    /// The closest charger of those that `filter` keeps.
    pub fn charger(&self, point: Vec3, filter: impl Fn(&Creature) -> bool) -> Option<&Creature> {
        let away = |charger: &&Creature| charger.feet.distance_squared(point);
        (self.chargers.iter())
            .filter(|charger| filter(charger))
            .min_by(|a, b| away(a).total_cmp(&away(b)))
    }

    pub fn cars(&self) -> impl Iterator<Item = (Entity, &CarPlace)> {
        self.cars.iter().map(|(car, place, _)| (*car, place))
    }

    /// Whether who stands at `feet` is in a car with walls.
    pub fn is_indoors(&self, feet: Vec3) -> bool {
        let middle = feet + Vec3::Y * player::HEIGHT / 2.0;
        self.cars()
            .any(|(_, place)| place.kind.is_closed() && place.holds(middle))
    }

    /// Whether a camera flashes in the eyes of `me`: it is what the camera sees, near enough, and nothing
    /// of the city is in between.
    pub fn dazzles(&self, me: &Me) -> bool {
        let reach = ItemKind::Camera.definition().usage.range;
        let eyes = me.feet + Vec3::Y * me.kind.definition().body.height * 0.85;
        self.flashes.iter().any(|flash| {
            let to = eyes - flash.eye;
            let distance = to.length();
            Dir3::new(to).is_ok_and(|towards| {
                distance < reach
                    && towards.dot(flash.ahead) > FLASH_CONE
                    && (me.arena)
                        .light_stops(flash.eye, *towards, distance)
                        .is_none()
            })
        })
    }

    /// Whether a car stands or runs on the track at `point`, on the track's middle.
    pub fn is_under_a_car(&self, point: Vec3) -> bool {
        let inside = point + Vec3::Y * PLATFORM_HEIGHT + Vec3::Y * player::HEIGHT / 2.0;
        self.cars().any(|(_, place)| place.holds(inside))
    }

    /// The car near `feet` that `prey` is shut in, if any: it stands, with no door open on their side.
    pub fn shelter(&self, feet: Vec3, prey: Vec3) -> Option<(CarPlace, CarDoors)> {
        let shut = |(place, doors): &(CarPlace, CarDoors)| {
            let side = if place.to_local(feet).z < 0.0 {
                Side::Left
            } else {
                Side::Right
            };
            place.kind.is_closed()
                && place.speed.abs() < STANDING
                && place.is_near(feet)
                && place.holds(prey + Vec3::Y * player::HEIGHT / 2.0)
                && doors.side(side) <= train::SHUT
        };
        (self.cars.iter())
            .map(|&(_, place, doors)| (place, doors))
            .find(shut)
    }
}

pub(super) fn sense(
    mut crowd: ResMut<Crowd>,
    arena: Res<Arena>,
    mut noises: MessageReader<Noise>,
    mut screams: MessageReader<Scream>,
    mut flashes: MessageReader<Flash>,
    players: Query<
        (
            (Entity, &Position, &Motion, &Stance),
            (&Life, &Vitals, &Power, &Upgrades),
        ),
        With<PlayerId>,
    >,
    creatures: Query<(Entity, &Npc, &Position, &Motion, &Life)>,
    props: Query<(Entity, &Position, &LinearVelocity), With<PropKind>>,
    cars: Query<(Entity, &CarPlace, &CarDoors)>,
    chargers: Query<(Entity, &Position, &Charger)>,
) {
    let heard = noises.read();
    crowd.noises.clear();
    (crowd.noises).extend(heard.map(|&noise| (noise, arena.is_underground(noise.at))));
    crowd.screams.clear();
    let screams = screams.read();
    (crowd.screams).extend(screams.map(|&Scream(at)| (at, arena.is_underground(at))));
    crowd.flashes.clear();
    crowd.flashes.extend(flashes.read());
    crowd.cars.clear();
    (crowd.cars).extend((cars.iter()).map(|(car, &place, &doors)| (car, place, doors)));
    let half = PropKind::Charger.definition().shape.size().y / 2.0;
    crowd.chargers.clear();
    (crowd.chargers).extend(chargers.iter().map(|(entity, at, charger)| Creature {
        entity,
        feet: at.0 - Vec3::Y * half,
        velocity: Vec3::ZERO,
        what: What::Prop,
        low: false,
        spared: false,
        flat: charger.left() <= LOW,
        quiet: false,
    }));
    crowd.creatures.clear();
    let players = players
        .iter()
        // Who wakes can't defend itself yet.
        .filter(|(_, (life, vitals, ..))| life.is_alive() && !vitals.is_dazed())
        .map(
            |((entity, feet, motion, stance), (_, vitals, power, upgrades))| Creature {
                entity,
                feet: feet.0,
                velocity: motion.velocity,
                what: What::Player,
                low: *stance != Stance::Standing,
                spared: vitals.is_spared(),
                flat: power.0 <= LOW,
                quiet: upgrades.quiet_feet,
            },
        );
    let creatures = creatures.iter().filter(|(.., life)| life.is_alive()).map(
        |(entity, npc, feet, motion, _)| Creature {
            entity,
            feet: feet.0,
            velocity: motion.velocity,
            what: What::Npc(npc.kind),
            low: false,
            spared: false,
            flat: true,
            quiet: false,
        },
    );
    // Props at rest sleep, and aren't worth a look.
    let props = props
        .iter()
        .filter(|(.., velocity)| velocity.0.length_squared() > MOVING_PROP_SPEED.powi(2))
        .map(|(entity, position, velocity)| Creature {
            entity,
            feet: position.0,
            velocity: velocity.0,
            what: What::Prop,
            low: false,
            spared: false,
            flat: true,
            quiet: false,
        });
    let everyone = players.chain(creatures).chain(props);
    crowd.creatures.extend(everyone);
}

#[cfg(test)]
impl Crowd {
    /// Puts everyone on felt soles.
    pub fn muffle(&mut self) {
        self.creatures.iter_mut().for_each(|one| one.quiet = true);
    }

    pub fn of(creatures: impl IntoIterator<Item = Creature>) -> Self {
        Self {
            creatures: creatures.into_iter().collect(),
            ..Self::default()
        }
    }

    /// The same, with a throat screaming on the surface.
    pub fn with_scream(mut self, at: Vec3) -> Self {
        self.screams.push((at, false));
        self
    }

    /// The same, with a car standing or running there.
    pub fn with_car(mut self, place: CarPlace, doors: CarDoors) -> Self {
        self.cars.push((Entity::PLACEHOLDER, place, doors));
        self
    }

    /// The same, with a charger standing there.
    pub fn with_charger(mut self, charger: Creature) -> Self {
        self.chargers.push(charger);
        self
    }

    /// The same, with something heard on the surface.
    pub fn with_noise(mut self, noise: Noise) -> Self {
        self.noises.push((noise, false));
        self
    }
}
