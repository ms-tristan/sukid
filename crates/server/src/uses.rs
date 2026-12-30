//! What props do when a player uses them (see [`sukid_shared::uses`]): the pick-up press tells of it
//! with a [`Used`], and each usage has its system here.

use crate::items::pick_up_items;
use crate::players::PlayerActionSystems;
use crate::trains::Worked;
use bevy::prelude::*;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Orientation, Position};
use sukid_shared::train::{self, CarPlace, Control, Lever};
use sukid_shared::upgrades::Upgrades;
use sukid_shared::uses::{SwitchedOff, Usage};

/// A player uses `prop`, aiming at the point `at` of it.
#[derive(Message, Clone, Copy, Debug)]
pub(crate) struct Used {
    pub by: Entity,
    pub prop: Entity,
    pub usage: Usage,
    pub at: Vec3,
}

pub(crate) fn plugin(app: &mut App) {
    app.add_message::<Used>();
    app.add_systems(
        FixedUpdate,
        (move_levers, flip_switches, sound_horns, put_on)
            .in_set(PlayerActionSystems)
            .after(pick_up_items),
    );
}

/// On a car's mount, an engine's lever goes a notch towards the end of it aimed at.
fn move_levers(
    mut uses: MessageReader<Used>,
    engines: Query<(&Position, &Orientation, Option<&Lever>)>,
    // Without power, it stays at stop.
    cars: Query<&CarPlace, Without<SwitchedOff>>,
    mut commands: Commands,
) {
    for used in uses.read().filter(|used| used.usage == Usage::Lever) {
        if let Ok((position, orientation, lever)) = engines.get(used.prop)
            && cars.iter().any(|place| {
                train::is_seated(place.kind, PropKind::Engine, place.to_local(position.0))
            })
        {
            let ahead = (orientation.0.inverse() * (used.at - position.0)).x > 0.0;
            let lever = lever.copied().unwrap_or_default().moved(ahead);
            commands.entity(used.prop).insert(lever);
        }
    }
}

/// A press on a horn set on a car works that car's button, where it has none.
fn sound_horns(
    mut uses: MessageReader<Used>,
    horns: Query<(&PropKind, &Position)>,
    cars: Query<(Entity, &CarPlace)>,
    mut works: MessageWriter<Worked>,
) {
    for used in uses.read().filter(|used| used.usage == Usage::Sound) {
        let Ok((kind, at)) = horns.get(used.prop) else {
            continue;
        };
        let on = (cars.iter())
            .find(|(_, place)| train::is_seated(place.kind, *kind, place.to_local(at.0)));
        works.write_batch(on.map(|(car, _)| Worked {
            car,
            control: Control::Button(1),
        }));
    }
}

/// Who puts a kit on has it for good; one it has already stays for another.
fn put_on(
    mut uses: MessageReader<Used>,
    kits: Query<&PropKind>,
    mut players: Query<&mut Upgrades>,
    mut commands: Commands,
) {
    // Despawning is deferred: two players don't put the same kit on.
    let mut gone = Vec::new();
    for used in uses.read().filter(|used| used.usage == Usage::PutOn) {
        if let Ok(&PropKind::Upgrade(upgrade)) = kits.get(used.prop)
            && let Ok(mut upgrades) = players.get_mut(used.by)
            && !upgrades.has(upgrade)
            && !gone.contains(&used.prop)
        {
            upgrades.add(upgrade);
            gone.push(used.prop);
            commands.entity(used.prop).despawn();
        }
    }
}

/// A switch turns off and on; a breaker thrown stays so.
fn flip_switches(
    mut uses: MessageReader<Used>,
    off: Query<Has<SwitchedOff>>,
    mut commands: Commands,
) {
    for used in uses.read() {
        match off.get(used.prop).map(|off| (used.usage, off)) {
            Ok((Usage::Switch | Usage::Throw, true)) => {
                commands.entity(used.prop).remove::<SwitchedOff>()
            }
            Ok((Usage::Switch, false)) => commands.entity(used.prop).insert(SwitchedOff),
            _ => continue,
        };
    }
}
