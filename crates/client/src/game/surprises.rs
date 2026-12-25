//! What the streets hide, seen and heard (see `sukid_server`'s surprises): a car whose alarm
//! sounds, its lamps flashing, a radio calling. And the samovar's steam, while it stands.

use super::city::AmbientEmitter;
use super::effects::Effects;
use super::models::{self, ModelStyle, PartAssets};
use crate::AppState;
use crate::audio::{PlaySound, SoundEffect, distance_volume};
use bevy::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::city::AmbientSound;
use sukid_shared::decorations::Calling;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::Orientation;
use sukid_shared::samovar::is_upright;
use sukid_shared::vehicles::{Alarm, VehicleKind};

/// How long the alarm's recording lasts, in seconds: it starts again then.
const HONKING: f32 = 3.5;
/// How often a car's lamps flash, a second: under three, for photosensitive players.
const FLASHES: f32 = 1.5;
/// An alarm is heard this much further than a sound of the world: across the town.
const LOUD: f32 = 3.0;
/// How often a samovar lets out a puff of steam, in seconds, and how high its top is over its
/// middle, in meters.
const PUFF_EVERY: f32 = 0.35;
const TOP: f32 = 0.55;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<AlarmLamps>();
    app.add_systems(
        Update,
        (
            sound_alarms,
            give_sounds,
            hush,
            steam.run_if(resource_exists::<Arena>),
        )
            .run_if(in_state(AppState::InGame)),
    );
}

/// A car's four lamps, lit.
#[derive(Resource)]
struct AlarmLamps(Vec<PartAssets>);

impl FromWorld for AlarmLamps {
    fn from_world(world: &mut World) -> Self {
        Self(models::prepare(
            models::alarm_lamps(VehicleKind::Zhiguli.size()),
            world,
        ))
    }
}

/// The lamps of a car whose alarm sounds, a child of it, and for how long it has, in seconds.
#[derive(Component)]
struct Flashing(f32);

fn sound_alarms(
    time: Res<Time>,
    lamps: Res<AlarmLamps>,
    cars: Query<(Entity, Has<Alarm>, &GlobalTransform, Option<&Children>), With<PropKind>>,
    mut flashing: Query<(&mut Flashing, &mut Visibility)>,
    ear: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    for (car, sounding, at, children) in &cars {
        let lit = children
            .into_iter()
            .flatten()
            .copied()
            .find(|&child| flashing.contains(child));
        let Some(lit) = lit else {
            if sounding {
                let lit = commands
                    .spawn((
                        ChildOf(car),
                        Flashing(0.0),
                        Transform::default(),
                        Visibility::Hidden,
                    ))
                    .id();
                models::attach(&mut commands, lit, &lamps.0, &ModelStyle::default());
            }
            continue;
        };
        if !sounding {
            commands.entity(lit).despawn();
            continue;
        }
        let Ok((mut elapsed, mut visibility)) = flashing.get_mut(lit) else {
            continue;
        };
        let honks = |elapsed: f32| (elapsed / HONKING).ceil() as u32;
        let before = honks(elapsed.0);
        elapsed.0 += dt;
        let on = (elapsed.0 * FLASHES).fract() < 0.5;
        visibility.set_if_neq(if on {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if honks(elapsed.0) > before
            && let Some(ear) = &ear
        {
            let (ear, at) = (ear.translation(), at.translation());
            commands.trigger(
                PlaySound::new(SoundEffect::CarAlarm)
                    .at(at)
                    .with_volume(distance_volume(ear, ear + (at - ear) / LOUD)),
            );
        }
    }
}

/// The loop of a prop that makes one, a child of it.
#[derive(Component)]
struct Murmur;

/// The samovars simmer; a radio left calling calls.
fn give_sounds(
    props: Query<(Entity, &PropKind), (Added<PropKind>, With<PropKind>)>,
    radios: Query<Entity, Added<Calling>>,
    mut commands: Commands,
) {
    let samovars = props
        .iter()
        .filter(|(_, kind)| **kind == PropKind::Samovar)
        .map(|(samovar, _)| (samovar, AmbientSound::Samovar));
    for (prop, sound) in samovars.chain(radios.iter().map(|radio| (radio, AmbientSound::Call))) {
        commands.spawn((
            Name::new("Murmur"),
            ChildOf(prop),
            Murmur,
            AmbientEmitter(sound),
            Transform::default(),
            Visibility::default(),
        ));
    }
}

/// A radio moved falls silent.
fn hush(
    mut silent: RemovedComponents<Calling>,
    murmurs: Query<(Entity, &ChildOf), With<Murmur>>,
    mut commands: Commands,
) {
    for radio in silent.read() {
        for (murmur, _) in murmurs.iter().filter(|(_, of)| of.parent() == radio) {
            commands.entity(murmur).despawn();
        }
    }
}

fn steam(
    time: Res<Time>,
    samovars: Query<(&PropKind, &Orientation, &GlobalTransform)>,
    mut effects: Effects,
) {
    let now = time.elapsed_secs();
    let puff = |now: f32| (now / PUFF_EVERY) as u32;
    if puff(now) == puff(now - time.delta_secs()) {
        return;
    }
    for (_, turn, at) in samovars.iter().filter(|(k, ..)| **k == PropKind::Samovar) {
        if is_upright(turn.0) {
            effects.steam(at.translation() + Vec3::Y * TOP);
        }
    }
}
