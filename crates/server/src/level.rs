//! The props the map lists, spawned when the server starts (see [`sukid_shared::map`]).

use crate::props::PropSpawn;
use crate::restock::Restocks;
use bevy::prelude::*;
use sukid_shared::map::Map;

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn_props);
}

fn spawn_props(mut commands: Commands, map: Res<Map>) {
    for placement in &map.props {
        let spawn = PropSpawn {
            orientation: placement.orientation(),
            scale: placement.pose.scale,
            ..PropSpawn::new(placement.kind, placement.pose.position)
        };
        let restocks = Restocks::of(&spawn);
        let mut prop = commands.spawn(spawn.bundle());
        if let Some(restocks) = restocks {
            prop.insert(restocks);
        }
    }
}
