//! A robot giving its own power to another (see [`sukid_shared::battery`]): it holds its hands out to it, an
//! arc crackles from them to its chest, lights both, and hums higher as the other fills. The arms are
//! posed with the gestures (see [`super::gestures`]). A robot at a car's charger hums the same.

use super::effects::{Effects, Glare};
use super::players::{GestureBones, PlayerVisuals};
use super::trains::effects_gain;
use crate::AppState;
use crate::audio::{POWER_HUM, WorldLoop, distance_volume};
use crate::settings::Settings;
use bevy::audio::GlobalVolume;
use bevy::prelude::*;
use sukid_shared::battery::{Giving, Power, is_at_charger, takes};
use sukid_shared::life::Life;
use sukid_shared::protocol::{FramePosition, PlayerId};
use sukid_shared::train::{Car, CarPlace};
use sukid_shared::uses::SwitchedOff;

/// How high over its feet a robot takes what it is given, in meters.
const CHEST: f32 = 1.15;
/// How long the arc stays the same, in seconds.
const CRACKLE: f32 = 0.05;
/// How the arc lights what is around it.
const GLARE: Glare = Glare {
    brightness: 0.25,
    range: 4.0,
    burns: 0.05,
    dies: 0.15,
};

/// On a player whose arms show a gift: where the hands it holds out reach, in the world, or being given.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(super) enum Flow {
    To(Vec3),
    In,
}

/// The hum of power flowing, a child of who gives it, or of who takes it from a charger.
#[derive(Component)]
struct Hum;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (follow_gifts, crackle)
            .chain()
            .run_if(in_state(AppState::InGame)),
    );
}

type Shown = (With<PlayerVisuals>, With<PlayerId>);

/// Says who gives to whom, where they are now, and makes them hum, as those who charge.
#[allow(clippy::type_complexity)]
fn follow_gifts(
    assets: Res<AssetServer>,
    players: Query<(Entity, &PlayerId, &Transform, &Life, &Giving, Option<&Flow>), Shown>,
    charged: Query<(&Life, &FramePosition, &Power), Shown>,
    cars: Query<(&Car, &CarPlace, Has<SwitchedOff>)>,
    hums: Query<(Entity, &ChildOf), With<Hum>>,
    mut commands: Commands,
) {
    for (player, id, _, life, giving, was) in &players {
        let gives = giving.0.and_then(|taker| {
            let (_, _, at, life, ..) = (players.iter()).find(|(_, id, ..)| id.0 == taker)?;
            // The downed are drawn where their body lies.
            let height = if life.is_alive() { CHEST } else { 0.0 };
            Some(Flow::To(at.translation + Vec3::Y * height))
        });
        let is_given = || players.iter().any(|(.., other, _)| other.0 == Some(id.0));
        let flow = gives.or_else(|| (life.is_alive() && is_given()).then_some(Flow::In));
        if flow.as_ref() != was {
            match flow {
                Some(flow) => commands.entity(player).insert(flow),
                None => commands.entity(player).remove::<Flow>(),
            };
        }
        let charges = charged.get(player).is_ok_and(|(life, frame, power)| {
            let is_plugged = |(car, place, is_flat): (&Car, &CarPlace, bool)| {
                !is_flat && frame.car == Some(*car) && is_at_charger(place.kind, frame.feet)
            };
            life.is_alive() && takes(life, *power) && cars.iter().any(is_plugged)
        });
        let hum = hums.iter().find(|(_, of)| of.parent() == player);
        match (gives.is_some() || charges, hum) {
            (true, None) => {
                commands.entity(player).with_child((
                    Name::new("Hum of power"),
                    Hum,
                    Transform::from_xyz(0.0, CHEST, 0.0),
                    WorldLoop::new(assets.load(POWER_HUM)),
                ));
            }
            (false, Some((hum, _))) => commands.entity(hum).despawn(),
            _ => {}
        }
    }
}

/// The arc, from the hand held out, and its hum.
fn crackle(
    time: Res<Time>,
    settings: Res<Settings>,
    global: Res<GlobalVolume>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    givers: Query<(&Flow, &GestureBones)>,
    players: Query<(&PlayerId, &Giving, &Power)>,
    hands: Query<&GlobalTransform>,
    mut hums: Query<(&ChildOf, &GlobalTransform, &mut WorldLoop), With<Hum>>,
    mut effects: Effects,
    mut until_next: Local<f32>,
) {
    if let Some(listener) = listener {
        for (of, at, mut hum) in &mut hums {
            // Who gives to nobody charges itself.
            let taker = (players.get(of.parent()).ok()).map(|(id, to, _)| to.0.unwrap_or(id.0));
            let filled = (players.iter())
                .find(|(id, ..)| Some(id.0) == taker)
                .map_or(0.0, |(.., power)| power.0);
            let near = distance_volume(listener.translation(), at.translation());
            hum.set(
                effects_gain(&settings, &global) * near * 1.4,
                1.3 + 0.7 * filled,
            );
        }
    }
    *until_next -= time.delta_secs();
    if *until_next > 0.0 {
        return;
    }
    *until_next = CRACKLE;
    for (flow, bones) in &givers {
        let (Flow::To(chest), Ok(hand)) = (flow, hands.get(bones.left_arm.hand)) else {
            continue;
        };
        effects.arc(hand.translation(), *chest);
        effects.light(*chest, GLARE, None);
    }
}
