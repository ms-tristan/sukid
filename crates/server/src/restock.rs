//! What the level places and players use up (supplies taken, barrels blown up) comes back where it
//! was, half a minute later, once nobody stands there.

use crate::props::PropSpawn;
use bevy::prelude::*;
use lightyear::prelude::{LocalTimeline, Tick};
use sukid_shared::config::TICK_RATE_HZ;
use sukid_shared::life::Life;
use sukid_shared::player;
use sukid_shared::props::{PropKind, PropScale};
use sukid_shared::protocol::{PlayerId, Position};

/// How long what was used up takes to come back, in ticks (30 seconds).
const DELAY: u32 = 30 * TICK_RATE_HZ as u32;
/// When its place is taken, how long it waits before trying again, in ticks (1 second).
const RETRY: u32 = TICK_RATE_HZ as u32;

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<Restocking>();
    app.add_observer(schedule);
    app.add_systems(FixedUpdate, bring_back);
}

/// Marks a prop of the level that comes back once used up, and where it was put.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct Restocks {
    kind: PropKind,
    position: Vec3,
    orientation: Quat,
    scale: f32,
}

impl Restocks {
    /// What comes back as `spawn` once used up, if it's used up at all.
    pub fn of(spawn: &PropSpawn) -> Option<Self> {
        let used_up = spawn.kind.explodes() || spawn.kind.pickup().is_some();
        used_up.then_some(Self {
            kind: spawn.kind,
            position: spawn.position,
            orientation: spawn.orientation,
            scale: spawn.scale,
        })
    }

    fn spawn(self) -> PropSpawn {
        PropSpawn {
            orientation: self.orientation,
            scale: self.scale,
            ..PropSpawn::new(self.kind, self.position)
        }
    }
}

/// What comes back, and when.
#[derive(Resource, Default, Debug)]
struct Restocking(Vec<(Tick, Restocks)>);

/// A prop that comes back was used up: it's despawned.
fn schedule(
    removed: On<Remove<Restocks>>,
    props: Query<&Restocks>,
    timeline: Res<LocalTimeline>,
    mut restocking: ResMut<Restocking>,
) {
    if let Ok(restocks) = props.get(removed.entity) {
        restocking
            .0
            .push((timeline.tick() + DELAY as i32, *restocks));
    }
}

fn bring_back(
    timeline: Res<LocalTimeline>,
    mut restocking: ResMut<Restocking>,
    players: Query<(&Position, &Life), With<PlayerId>>,
    props: Query<(&PropKind, Option<&PropScale>, &Position), Without<PlayerId>>,
    mut commands: Commands,
) {
    let now = timeline.tick();
    if restocking.0.iter().all(|(tick, _)| now - *tick < 0) {
        return;
    }
    for (tick, restocks) in core::mem::take(&mut restocking.0) {
        let radius = restocks.kind.definition().shape.bounding_radius() * restocks.scale;
        let occupied = || {
            let player_there = players.iter().any(|(feet, life)| {
                let distance = feet.xz().distance(restocks.position.xz());
                life.is_alive() && distance < radius + player::RADIUS
            });
            player_there
                || props.iter().any(|(kind, scale, position)| {
                    let scale = scale.map_or(1.0, |scale| scale.0);
                    let reach = radius + kind.definition().shape.bounding_radius() * scale;
                    position.distance(restocks.position) < reach
                })
        };
        if now - tick < 0 {
            restocking.0.push((tick, restocks));
        } else if occupied() {
            restocking.0.push((now + RETRY as i32, restocks));
        } else {
            commands.spawn((restocks.spawn().bundle(), restocks));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sukid_shared::items::ItemKind;
    use sukid_shared::pickups::PickupKind;

    #[test]
    fn only_what_is_used_up_comes_back() {
        let at = Vec3::ONE;
        for (kind, comes_back) in [
            (PropKind::Barrel, true),
            (PropKind::Pickup(PickupKind::Ammo), true),
            (PropKind::Pickup(PickupKind::FirstAid), true),
            // Items go in inventories and back in the world: they're never used up.
            (PropKind::Item(ItemKind::Rifle), false),
            (PropKind::Crate, false),
        ] {
            let restocks = Restocks::of(&PropSpawn::new(kind, at));
            assert_eq!(restocks.is_some(), comes_back, "{kind:?}");
        }
    }
}
