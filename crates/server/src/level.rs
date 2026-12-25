//! The props the map lists, spawned when the server starts (see [`sukid_shared::map`]), and what lies
//! in its stations (see [`dressing::finds`]): what is in their bins. But the engines it places: one
//! alone is there (see [`crate::mission`]).

use crate::mission::Sought;
use crate::props::PropSpawn;
use crate::restock::Restocks;
use bevy::prelude::*;
use sukid_shared::city::tunnel::dressing;
use sukid_shared::map::Map;
use sukid_shared::props::PropKind;

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn_props);
}

fn spawn_props(mut commands: Commands, map: Res<Map>) {
    let placed = (map.props.iter()).filter(|prop| prop.kind != PropKind::Engine);
    for placement in placed.chain(&dressing::finds(&map)) {
        let spawn = PropSpawn::of(placement);
        let restocks = Restocks::of(&spawn);
        let mut prop = commands.spawn(spawn.bundle());
        if let Some(restocks) = restocks {
            prop.insert(restocks);
        }
        if placement.kind == PropKind::Samovar {
            prop.insert(Sought(placement.pose.position));
        }
    }
}
