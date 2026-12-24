//! The props the map lists, spawned when the server starts (see [`sukid_shared::map`]), and what lies
//! in its stations (see [`dressing::finds`]): the engines of their technical rooms, what is in their
//! bins.

use crate::props::PropSpawn;
use crate::restock::Restocks;
use bevy::prelude::*;
use sukid_shared::city::tunnel::dressing;
use sukid_shared::map::Map;

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn_props);
}

fn spawn_props(mut commands: Commands, map: Res<Map>) {
    // shortcut: the stations have engines, until missions bring them back as loot.
    for placement in map.props.iter().chain(&dressing::finds(&map)) {
        let spawn = PropSpawn::of(placement);
        let restocks = Restocks::of(&spawn);
        let mut prop = commands.spawn(spawn.bundle());
        if let Some(restocks) = restocks {
            prop.insert(restocks);
        }
    }
}
