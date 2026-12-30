//! The props the map lists, spawned when the server starts (see [`sukid_shared::map`]), and what lies
//! in its stations (see [`dressing::finds`]): what is in their bins. But the engines it places: one
//! alone is there (see [`crate::mission`]).

use crate::mission::Sought;
use crate::props::PropSpawn;
use bevy::prelude::*;
use sukid_shared::city::tunnel::dressing;
use sukid_shared::items::{ItemKind, Loaded};
use sukid_shared::map::Map;
use sukid_shared::props::PropKind;
use sukid_shared::uses::SwitchedOff;

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn_props);
}

fn spawn_props(mut commands: Commands, map: Res<Map>) {
    let placed = (map.props.iter()).filter(|prop| prop.kind != PropKind::Engine);
    let mut is_one_lit = false;
    for placement in placed.chain(&dressing::finds(&map)) {
        let mut prop = commands.spawn(PropSpawn::of(placement).bundle());
        match placement.kind {
            PropKind::Samovar => _ = prop.insert(Sought(placement.pose.position)),
            // Nobody has thrown it for forty years.
            PropKind::Breaker => _ = prop.insert(SwitchedOff),
            // One of those in the introduction was left on, by which the others are seen.
            PropKind::Item(ItemKind::Flashlight) if is_one_lit => _ = prop.insert(Loaded(0)),
            PropKind::Item(ItemKind::Flashlight) => is_one_lit = true,
            _ => {}
        }
    }
}
