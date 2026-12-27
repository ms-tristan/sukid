//! The mission: up in the town, far from the tracks, lies an engine, which players find, drag down
//! to their train and set on its mount (see [`crate::trains`]).
//!
//! The map says where it may be, by placing engines: one of them is there, at random. It is heavy,
//! takes both hands, and is heard: midway, a pack of zombies comes for it, out of sight, the bigger
//! the more players there are.
//!
//! A samovar the map places is another such haul, and draws its pack as well (see
//! [`sukid_shared::samovar`]).
//!
//! A map without any (the tunnels alone) leaves them in its stations' technical rooms (see
//! [`sukid_shared::city::tunnel::dressing`]): no mission there.

use crate::npcs::Pack;
use crate::props::PropSpawn;
use bevy::prelude::*;
use sukid_shared::map::Map;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{PlayerId, Position};

/// How far the engine is dragged from where it lay before it draws the pack, in meters.
const MIDWAY: f32 = 25.0;

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(Startup, hide_engine);
    app.add_systems(FixedUpdate, draw_the_pack);
}

/// What players look for: where it lay, until it drew the pack.
#[derive(Component)]
pub(crate) struct Sought(pub Vec3);

/// Puts an engine at one of the map's places.
fn hide_engine(map: Res<Map>, mut commands: Commands) {
    let mut places = (map.props.iter()).filter(|prop| prop.kind == PropKind::Engine);
    let count = places.clone().count();
    let place = places.nth((rand::random::<f32>() * count as f32) as usize);
    if let Some(place) = place {
        info!("An engine lies at {}", place.pose.position);
        commands.spawn((PropSpawn::of(place).bundle(), Sought(place.pose.position)));
    }
}

/// Calls the pack once the engine is midway.
fn draw_the_pack(
    engines: Query<(Entity, &Sought, &Position)>,
    players: Query<(), With<PlayerId>>,
    mut packs: MessageWriter<Pack>,
    mut commands: Commands,
) {
    for (engine, sought, position) in &engines {
        if sought.0.distance(position.0) > MIDWAY {
            commands.entity(engine).remove::<Sought>();
            packs.write(Pack {
                around: position.0,
                // Six for who is alone, three more a teammate.
                count: 3 + 3 * players.iter().count(),
                horde: false,
            });
        }
    }
}
