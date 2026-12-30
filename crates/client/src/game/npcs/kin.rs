//! What the zombies' kin show and sound like as they work (see [`sukid_shared::npc::NpcKind`]): the steam a Porter
//! lets out before it rushes and the dust it raises, the arcs a Leech draws to its clamps, the castors of a Crawler.
//! Their poses are the zombies' own (see [`super::zombies`]).

use super::super::carried_lamps::Carries;
use super::super::effects::Effects;
use super::super::players::GestureBones;
use super::super::render::Lamp;
use super::super::trains::effects_gain;
use super::NpcVisuals;
use super::zombies::Shamble;
use crate::AppState;
use crate::audio::{LEECH_DRINKS, TROLLEY, WorldLoop, distance_volume};
use crate::settings::Settings;
use bevy::audio::GlobalVolume;
use bevy::prelude::*;
use sukid_shared::battery::Charger;
use sukid_shared::city::LampKind;
use sukid_shared::life::Life;
use sukid_shared::npc::{Activity, Npc, NpcKind};
use sukid_shared::player::SIZE;
use sukid_shared::protocol::PlayerId;

/// How long between two arcs, or two puffs, in seconds.
const CRACKLE: f32 = 0.05;
/// How far a Leech's arcs reach, in meters, and how high over the feet of a robot they land.
const REACH: f32 = 4.0;
const CHEST: f32 = 1.15 * SIZE;
/// Where a Porter's steam comes out, over its shoulders, in its space, in meters.
const VENTS: Vec3 = Vec3::new(0.3, 1.75, 0.1);
/// How fast a Crawler goes for its castors to rattle as loud as they can, in meters per second.
const RATTLING: f32 = 3.0;

/// The loop of a kind at work, a child of the creature.
#[derive(Component)]
struct Work;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (sound, lamps, show).run_if(in_state(AppState::InGame)),
    );
}

fn sound(
    assets: Res<AssetServer>,
    settings: Res<Settings>,
    global: Res<GlobalVolume>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    creatures: Query<(Entity, &Npc, &Activity, &Life, &Transform, &Shamble)>,
    mut loops: Query<(&ChildOf, &mut WorldLoop), With<Work>>,
    mut commands: Commands,
) {
    let Some(listener) = listener else {
        return;
    };
    for (entity, npc, activity, life, at, shamble) in &creatures {
        let (file, loudness, pitch) = match npc.kind {
            NpcKind::Leech => {
                let drinks = *activity == Activity::Drain;
                (LEECH_DRINKS, if drinks { 0.8 } else { 0.0 }, 1.0)
            }
            NpcKind::Crawler => {
                let pace = match activity {
                    Activity::Cling => 0.0,
                    _ => (shamble.speed / RATTLING).min(1.0),
                };
                (TROLLEY, 0.5 * pace, 0.9 + 0.3 * pace)
            }
            _ => continue,
        };
        let Some((_, mut work)) = loops.iter_mut().find(|(of, _)| of.parent() == entity) else {
            commands.entity(entity).with_child((
                Name::new("Work"),
                Work,
                Transform::default(),
                WorldLoop::new(assets.load(file)),
            ));
            continue;
        };
        let alive = if life.is_alive() { 1.0 } else { 0.0 };
        let near = distance_volume(listener.translation(), at.translation);
        work.set(
            effects_gain(&settings, &global) * near * loudness * alive,
            pitch,
        );
    }
}

/// The light a kind gives as it works, in its space: the lineman's lamp on a Crawler's brow, all one sees of it
/// between the rails, and what the arcs of a Leech throw around, steadily: nothing here flashes.
fn lamp(kind: NpcKind, activity: Activity) -> Option<Lamp> {
    let (at, intensity, range, color) = match (kind, activity) {
        (_, Activity::Slumped | Activity::Sleep) => return None,
        (NpcKind::Crawler, _) => (
            Vec3::new(0.0, 0.45, -0.45),
            110_000.0,
            5.0,
            Vec3::new(1.2, 0.95, 0.55),
        ),
        (NpcKind::Leech, Activity::Drain) => (
            Vec3::new(0.0, 1.1, -0.7),
            16_000.0,
            3.5,
            Vec3::new(0.6, 1.0, 1.15),
        ),
        _ => return None,
    };
    let at = Transform::from_translation(at * SIZE);
    Some(Lamp {
        color,
        underground: true,
        carried: true,
        ..Lamp::new(&at, intensity, range, LampKind::Bulb)
    })
}

fn lamps(
    creatures: Query<(Entity, &Npc, &Activity, &Life, Has<Carries>), With<NpcVisuals>>,
    mut commands: Commands,
) {
    for (entity, npc, activity, life, is_lit) in &creatures {
        let lamp = lamp(npc.kind, *activity).filter(|_| life.is_alive());
        match lamp {
            Some(lamp) if !is_lit => {
                (commands.entity(entity)).try_insert(Carries(vec![lamp]));
            }
            None if is_lit => {
                commands.entity(entity).try_remove::<Carries>();
            }
            _ => {}
        }
    }
}

#[allow(clippy::type_complexity)]
fn show(
    time: Res<Time>,
    creatures: Query<(&Npc, &Activity, &Transform, Option<&GestureBones>), With<NpcVisuals>>,
    robots: Query<(&Transform, &Life), With<PlayerId>>,
    chargers: Query<&Transform, With<Charger>>,
    hands: Query<&GlobalTransform>,
    mut effects: Effects,
    mut until_next: Local<f32>,
) {
    *until_next -= time.delta_secs();
    if *until_next > 0.0 {
        return;
    }
    *until_next = CRACKLE;
    for (npc, activity, at, bones) in &creatures {
        match (npc.kind, activity) {
            (NpcKind::Leech, Activity::Drain) => {
                let Some(hand) = bones.and_then(|bones| hands.get(bones.left_arm.hand).ok()) else {
                    continue;
                };
                let robots = (robots.iter())
                    .filter(|(_, life)| life.is_alive())
                    .map(|(robot, _)| robot.translation + Vec3::Y * CHEST);
                let from = (robots.chain(chargers.iter().map(|charger| charger.translation)))
                    .filter(|from| from.distance(at.translation) < REACH)
                    .min_by(|a, b| {
                        let away = |from: &Vec3| from.distance_squared(at.translation);
                        away(a).total_cmp(&away(b))
                    });
                if let Some(from) = from {
                    // Out of who it drinks, into its clamp.
                    effects.arc(from, hand.translation());
                }
            }
            (NpcKind::Porter, Activity::Brace) => {
                for side in [1.0, -1.0] {
                    let vent = at.transform_point(VENTS * Vec3::new(side, 1.0, 1.0));
                    let out = at.rotation * Vec3::new(side, 0.8, 0.0).normalize();
                    effects.breath(vent, out);
                }
            }
            (NpcKind::Porter, Activity::Rush) => {
                effects.dust(at.translation + Vec3::Y * 0.1, Vec3::Y);
            }
            _ => {}
        }
    }
}
