//! Red barrels going off: a shot sets one off (see [`crate::combat`]), and its blast sets off the
//! barrels it reaches, a moment later. Vehicles go off too, once worn down by shots and blasts
//! ([`Wear`]): they stay, wrecks (see [`sukid_shared::vehicles`]). A rockfall beside one is cleared.
//!
//! A blast blows the props around away, and tells every client where it happened, for them to see
//! and hear it ([`Explosion`]). Whoever it reaches is hurt by [`crate::combat`], which gets a
//! [`Blast`]: it alone writes health.

use crate::combat::Blast;
use crate::items::hit_impulse;
use avian3d::prelude::{ComputedMass, Forces, WriteRigidBodyForces};
use bevy::platform::collections::{HashMap, HashSet};
use bevy::prelude::*;
use lightyear::prelude::server::ClientOf;
use lightyear::prelude::{Connected, LocalTimeline, MessageSender, Tick};
use sukid_shared::arena::Arena;
use sukid_shared::explosions::{
    BLAST_IMPULSE, CHAIN_DELAY, CHAIN_TICKS_PER_METER, EventChannel, Explosion, blast_damage,
    blast_falloff, clears,
};
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Orientation, Position};
use sukid_shared::vehicles::{BLAST_WEAR, Wrecked};

/// Props are blown away and upwards: this much of the push goes up, so that they fly.
const LIFT: f32 = 0.35;
/// How fast a vehicle going off jumps, in meters per second.
const WRECK_JUMP: f32 = 3.5;

pub(crate) fn plugin(app: &mut App) {
    app.add_message::<Detonate>().add_message::<Burst>();
    app.init_resource::<Fuses>();
    app.init_resource::<Wear>();
}

/// A strongbox that gave, and where it was: what is in it is there now (see [`crate::surprises`]).
#[derive(Message, Clone, Copy, Debug)]
pub(crate) struct Burst(pub Vec3);

/// Sets a barrel off, on this tick.
#[derive(Message, Clone, Copy, Debug)]
pub(crate) struct Detonate(pub Entity);

/// How worn down each vehicle or strongbox is by shots and blasts, in the damage they would do to a player.
#[derive(Resource, Default, Debug)]
pub(crate) struct Wear(HashMap<Entity, f32>);

impl Wear {
    /// How worn down it is.
    pub(crate) fn of(&self, vehicle: Entity) -> f32 {
        self.0.get(&vehicle).copied().unwrap_or(0.0)
    }

    /// Wears `vehicle` down by `damage`: whether it is now past what it takes.
    pub(crate) fn wear(&mut self, vehicle: Entity, kind: PropKind, damage: f32) -> bool {
        let Some(toughness) = kind.toughness() else {
            return false;
        };
        let worn = self.0.entry(vehicle).or_default();
        *worn += damage.max(0.0);
        *worn >= toughness
    }
}

/// Barrels caught in a blast, and the tick they go off.
#[derive(Resource, Default, Debug)]
pub(crate) struct Fuses(Vec<(Entity, Tick)>);

/// Sets off the barrels shot on this tick, and those whose fuse burnt out. Runs between the hits
/// and the wounds of [`crate::combat`], which orders it.
pub(crate) fn detonate(
    timeline: Res<LocalTimeline>,
    arena: Res<Arena>,
    mut requests: MessageReader<Detonate>,
    mut fuses: ResMut<Fuses>,
    mut props: Query<(
        Entity,
        &PropKind,
        &Position,
        Forces,
        &ComputedMass,
        Has<Wrecked>,
    )>,
    // What nothing moves has no `Forces`.
    fixed: Query<(Entity, &PropKind, &Position, &Orientation)>,
    mut wear: ResMut<Wear>,
    mut senders: Query<&mut MessageSender<Explosion>, (With<ClientOf>, With<Connected>)>,
    mut blasts: MessageWriter<Blast>,
    mut burst: MessageWriter<Burst>,
    mut commands: Commands,
) {
    let now = timeline.tick();
    let mut due: Vec<Entity> = requests.read().map(|Detonate(barrel)| *barrel).collect();
    fuses.0.retain(|&(barrel, tick)| {
        let burnt = now - tick >= 0;
        if burnt {
            due.push(barrel);
        }
        !burnt
    });
    let mut gone = HashSet::new();
    for barrel in due {
        let Ok((_, kind, position, _, _, wrecked)) = props.get(barrel) else {
            continue; // Gone already: set off twice on the same tick, for one.
        };
        if *kind == PropKind::Strongbox && gone.insert(barrel) {
            // Its door gives, and nothing blows.
            commands.entity(barrel).despawn();
            wear.0.remove(&barrel);
            burst.write(Burst(position.0));
            continue;
        }
        let vehicle = kind.vehicle().is_some() && !wrecked;
        if !(kind.explodes() || vehicle) || !gone.insert(barrel) {
            continue;
        }
        let at = position.0;
        if vehicle {
            // It stays, a wreck, thrown up by its own blast.
            commands.entity(barrel).insert(Wrecked);
            wear.0.remove(&barrel);
            if let Ok((_, _, _, mut forces, mass, _)) = props.get_mut(barrel) {
                forces.apply_linear_impulse(Vec3::Y * WRECK_JUMP * mass.value());
            }
        } else {
            commands.entity(barrel).despawn();
        }
        blasts.write(Blast { at });
        for mut sender in &mut senders {
            sender.send::<EventChannel>(Explosion { position: at });
        }
        for (prop, kind, position, turn) in &fixed {
            let is_cleared = *kind == PropKind::Rockfall && clears(at, position.0, turn.0);
            if is_cleared && in_the_open(&arena, at, position.0) && gone.insert(prop) {
                commands.entity(prop).despawn();
            }
        }
        for (prop, kind, position, mut forces, mass, wrecked) in &mut props {
            let offset = position.0 - at;
            let distance = offset.length();
            let strength = blast_falloff(distance);
            if gone.contains(&prop) || strength <= 0.0 || !in_the_open(&arena, at, position.0) {
                continue;
            }
            // A vehicle worn down past what it takes goes off in turn, as a barrel does.
            let worn_out = !wrecked && wear.wear(prop, *kind, blast_damage(distance) * BLAST_WEAR);
            if kind.explodes() || worn_out {
                if !fuses.0.iter().any(|(fused, _)| *fused == prop) {
                    let delay = CHAIN_DELAY + (distance * CHAIN_TICKS_PER_METER) as u32;
                    fuses.0.push((prop, now + delay as i32));
                }
                if kind.explodes() {
                    continue;
                }
            }
            let away = (offset.normalize_or(Vec3::Y) + Vec3::Y * LIFT).normalize();
            let impulse = hit_impulse(BLAST_IMPULSE * strength, mass.value());
            forces.apply_linear_impulse(away * impulse);
        }
    }
}

/// Whether nothing of the city stands between a blast at `at` and `point`.
pub(crate) fn in_the_open(arena: &Arena, at: Vec3, point: Vec3) -> bool {
    let offset = point - at;
    let distance = offset.length();
    let Some(direction) = offset.try_normalize() else {
        return true;
    };
    arena
        .raycast(at, direction, distance)
        .is_none_or(|wall| wall >= distance - 1e-3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walls_shelter_from_blasts() {
        // In the middle of the square, nothing is in the way.
        let arena = crate::town_square();
        let at = Vec3::new(0.0, 0.5, 0.0);
        assert!(in_the_open(arena, at, Vec3::new(3.0, 1.0, 1.0)));
        assert!(in_the_open(arena, at, at));
        // The eastern fountain's rim stands between them.
        let before = Vec3::new(21.5, 1.5, 0.0);
        let behind = Vec3::new(24.0, 1.5, 0.0);
        assert!(!in_the_open(arena, before, behind));
        // Out of range anyway, but never through the ground.
        assert!(!in_the_open(arena, at, Vec3::new(0.0, -2.0, 0.0)));
    }
}
