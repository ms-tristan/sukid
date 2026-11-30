//! Red barrels going off: a shot sets one off (see [`crate::combat`]), and its blast sets off the
//! barrels it reaches, a moment later.
//!
//! A blast blows the props around away, and tells every client where it happened, for them to see
//! and hear it ([`Explosion`]). Whoever it reaches is hurt by [`crate::combat`], which gets a
//! [`Blast`]: it alone writes health.

use crate::combat::Blast;
use crate::items::hit_impulse;
use avian3d::prelude::{ComputedMass, Forces, WriteRigidBodyForces};
use bevy::platform::collections::HashSet;
use bevy::prelude::*;
use lightyear::prelude::server::ClientOf;
use lightyear::prelude::{Connected, LocalTimeline, MessageSender, Tick};
use sukid_shared::arena::Arena;
use sukid_shared::explosions::{
    BLAST_IMPULSE, CHAIN_DELAY, CHAIN_TICKS_PER_METER, EventChannel, Explosion, blast_falloff,
};
use sukid_shared::props::PropKind;
use sukid_shared::protocol::Position;

/// Props are blown away and upwards: this much of the push goes up, so that they fly.
const LIFT: f32 = 0.35;

pub(crate) fn plugin(app: &mut App) {
    app.add_message::<Detonate>();
    app.init_resource::<Fuses>();
}

/// Sets a barrel off, on this tick.
#[derive(Message, Clone, Copy, Debug)]
pub(crate) struct Detonate(pub Entity);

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
    mut props: Query<(Entity, &PropKind, &Position, Forces, &ComputedMass)>,
    mut senders: Query<&mut MessageSender<Explosion>, (With<ClientOf>, With<Connected>)>,
    mut blasts: MessageWriter<Blast>,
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
        let Ok((_, kind, position, _, _)) = props.get(barrel) else {
            continue; // Gone already: set off twice on the same tick, for one.
        };
        if !kind.explodes() || !gone.insert(barrel) {
            continue;
        }
        let at = position.0;
        commands.entity(barrel).despawn();
        blasts.write(Blast { at });
        for mut sender in &mut senders {
            sender.send::<EventChannel>(Explosion { position: at });
        }
        for (prop, kind, position, mut forces, mass) in &mut props {
            let offset = position.0 - at;
            let distance = offset.length();
            let strength = blast_falloff(distance);
            if gone.contains(&prop) || strength <= 0.0 || !in_the_open(&arena, at, position.0) {
                continue;
            }
            if kind.explodes() {
                if !fuses.0.iter().any(|(fused, _)| *fused == prop) {
                    let delay = CHAIN_DELAY + (distance * CHAIN_TICKS_PER_METER) as u32;
                    fuses.0.push((prop, now + delay as i32));
                }
                continue;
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
