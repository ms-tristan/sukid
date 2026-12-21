//! The props the map lists, spawned when the server starts (see [`sukid_shared::map`]), and on
//! each station's platform an engine and decorations, for players to bring to their trains, and a
//! can of paint, of a colour of its own, to paint them with.

use crate::props::PropSpawn;
use crate::restock::Restocks;
use bevy::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::decorations::DecorationKind;
use sukid_shared::items::ItemKind;
use sukid_shared::map::Map;
use sukid_shared::paint::Paint;
use sukid_shared::props::PropKind;
use sukid_shared::train;

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn_props);
}

fn spawn_props(mut commands: Commands, map: Res<Map>, arena: Res<Arena>) {
    // shortcut: they wait at every station, until missions bring them back as loot.
    let waiting = core::iter::once((0.0, PropKind::Engine)).chain(
        (DecorationKind::ALL.into_iter().map(PropKind::Decoration))
            .zip(0..)
            .map(|(kind, i)| (4.0 + 3.0 * i as f32, kind)),
    );
    for (&stop, paint) in arena.stops().iter().zip(Paint::ALL.into_iter().cycle()) {
        let can = (-6.0, PropKind::Item(ItemKind::Spray(paint)));
        for (along, kind) in waiting.clone().chain([can]) {
            if let Some((position, orientation)) =
                train::on_platform(arena.rails(), stop, along, kind)
            {
                let spawn = PropSpawn {
                    orientation,
                    ..PropSpawn::new(kind, position)
                };
                commands.spawn(spawn.bundle());
            }
        }
    }
    for placement in &map.props {
        let spawn = PropSpawn::of(placement);
        let restocks = Restocks::of(&spawn);
        let mut prop = commands.spawn(spawn.bundle());
        if let Some(restocks) = restocks {
            prop.insert(restocks);
        }
    }
}
