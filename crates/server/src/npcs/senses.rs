//! What creatures perceive: who and what moves around them, gathered once per tick for all.

use super::NpcStep;
use crate::players::Motion;
use avian3d::prelude::LinearVelocity;
use bevy::prelude::*;
use sukid_shared::life::Life;
use sukid_shared::npc::{Npc, NpcKind};
use sukid_shared::player;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{PlayerId, Position};

/// A prop moving faster than this is something to watch out for, in meters per second: thrown,
/// kicked or falling.
const MOVING_PROP_SPEED: f32 = 2.0;
/// A player moving faster than this on the ground runs, in meters per second: halfway between
/// walking and running.
const RUNNING_SPEED: f32 = (player::WALK_SPEED + player::RUN_SPEED) / 2.0;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Crowd>();
    app.add_systems(FixedUpdate, sense.in_set(NpcStep::Sense));
}

/// Everything alive or moving in the city, as of this tick.
#[derive(Resource, Default, Debug)]
pub(crate) struct Crowd(Vec<Creature>);

/// Someone, or something, a creature may react to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Creature {
    pub entity: Entity,
    pub feet: Vec3,
    /// In meters per second.
    pub velocity: Vec3,
    pub what: What,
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
}

impl Crowd {
    /// Everyone and everything within `radius` meters of `point`, but `me`.
    pub fn around(
        &self,
        me: Entity,
        point: Vec3,
        radius: f32,
    ) -> impl Iterator<Item = &Creature> + '_ {
        self.0.iter().filter(move |creature| {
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
        self.0
            .iter()
            .filter(|creature| creature.entity != me && filter(creature))
            .min_by(|a, b| {
                a.feet
                    .distance_squared(point)
                    .total_cmp(&b.feet.distance_squared(point))
            })
    }
}

fn sense(
    mut crowd: ResMut<Crowd>,
    players: Query<(Entity, &Position, &Motion, &Life), With<PlayerId>>,
    creatures: Query<(Entity, &Npc, &Position, &Motion, &Life)>,
    props: Query<(Entity, &Position, &LinearVelocity), With<PropKind>>,
) {
    crowd.0.clear();
    let players =
        players
            .iter()
            .filter(|(.., life)| life.is_alive())
            .map(|(entity, feet, motion, _)| Creature {
                entity,
                feet: feet.0,
                velocity: motion.velocity,
                what: What::Player,
            });
    let creatures = creatures.iter().filter(|(.., life)| life.is_alive()).map(
        |(entity, npc, feet, motion, _)| Creature {
            entity,
            feet: feet.0,
            velocity: motion.velocity,
            what: What::Npc(npc.kind),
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
        });
    crowd.0.extend(players.chain(creatures).chain(props));
}

#[cfg(test)]
impl Crowd {
    pub fn of(creatures: impl IntoIterator<Item = Creature>) -> Self {
        Self(creatures.into_iter().collect())
    }
}
