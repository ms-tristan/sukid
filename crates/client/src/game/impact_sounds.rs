//! Sounds of props hitting something: the ground, a wall, another prop.
//!
//! The server simulates the physics and only sends where props are. Here, a hit is heard from how
//! a prop moves: its velocity, measured 30 times a second, suddenly losing speed along its
//! direction of travel (a crate landing, a ball bouncing). Speeding up (being thrown) is silent.

use crate::AppState;
use crate::audio::{PlaySound, SoundEffect, distance_volume};
use bevy::prelude::*;
use sukid_shared::decorations::DecorationKind;
use sukid_shared::items::ItemKind;
use sukid_shared::pickups::PickupKind;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::Position;
use sukid_shared::upgrades::Upgrade;

use super::camera::PlayerCamera;

/// How often a prop's velocity is measured, in seconds: positions arrive 32 times a second.
const SAMPLE_PERIOD: f32 = 1.0 / 30.0;
/// The speed a prop must lose at once to be heard, in meters per second (falling gains 0.33 m/s
/// between two measures: it's never mistaken for a hit).
const MIN_SPEED_LOSS: f32 = 2.0;
/// Losing this much speed or more is as loud as a hit gets.
const LOUD_SPEED_LOSS: f32 = 9.0;
/// A prop moving faster than this was moved by a correction, not by physics.
const MAX_SPEED: f32 = 40.0;
/// A prop is heard at most this often, in seconds: resting contacts jitter.
const COOLDOWN: f32 = 0.15;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (track_props, listen_to_props)
            .chain()
            .run_if(in_state(AppState::InGame)),
    );
}

/// What a prop's motion was at its last measure.
#[derive(Component, Default, Debug)]
struct ImpactTracker {
    last_position: Option<Vec3>,
    velocity: Option<Vec3>,
    since_sample: f32,
    cooldown: f32,
}

fn track_props(
    props: Query<Entity, (With<PropKind>, Without<ImpactTracker>)>,
    mut commands: Commands,
) {
    for prop in &props {
        commands.entity(prop).insert(ImpactTracker::default());
    }
}

fn listen_to_props(
    time: Res<Time>,
    camera: Option<Single<&Transform, With<PlayerCamera>>>,
    mut props: Query<(&PropKind, &Position, &mut ImpactTracker)>,
    mut commands: Commands,
) {
    let Some(camera) = camera else {
        return;
    };
    let dt = time.delta_secs();
    for (kind, position, mut tracker) in &mut props {
        tracker.cooldown -= dt;
        tracker.since_sample += dt;
        if tracker.since_sample < SAMPLE_PERIOD {
            continue;
        }
        let elapsed = tracker.since_sample;
        tracker.since_sample = 0.0;
        let previous = tracker.last_position.replace(position.0);
        let Some(previous) = previous else {
            continue;
        };
        let velocity = (position.0 - previous) / elapsed;
        if velocity.length() > MAX_SPEED {
            tracker.velocity = None;
            continue;
        }
        let before = tracker.velocity.replace(velocity);
        let Some(strength) = before.and_then(|before| impact_strength(before, velocity)) else {
            continue;
        };
        if tracker.cooldown > 0.0 {
            continue;
        }
        tracker.cooldown = COOLDOWN;
        let volume = strength * distance_volume(camera.translation, position.0);
        if volume > 0.0 {
            let (effect, speed) = sound_of(*kind);
            commands.trigger(
                PlaySound::new(effect)
                    .with_volume(volume)
                    // Harder hits sound a little lower.
                    .with_speed(speed * (1.05 - 0.1 * strength))
                    .at(position.0),
            );
        }
    }
}

/// How hard a prop moving at `before` hit something to move at `after` now, from 0 to 1; none if
/// it didn't lose enough speed along its direction of travel.
fn impact_strength(before: Vec3, after: Vec3) -> Option<f32> {
    let direction = before.try_normalize()?;
    let loss = (before - after).dot(direction);
    (loss >= MIN_SPEED_LOSS).then(|| {
        let strength = (loss - MIN_SPEED_LOSS) / (LOUD_SPEED_LOSS - MIN_SPEED_LOSS);
        0.25 + 0.75 * strength.clamp(0.0, 1.0)
    })
}

/// The sound a prop makes when it hits something, and its playback speed (heavier is lower).
pub(super) fn sound_of(kind: PropKind) -> (SoundEffect, f32) {
    match kind {
        PropKind::Crate | PropKind::Plank | PropKind::Item(ItemKind::Bat) => {
            (SoundEffect::ImpactWood, 1.0)
        }
        PropKind::Barrel | PropKind::HeavyCrate => (SoundEffect::ImpactWood, 0.8),
        PropKind::Item(ItemKind::Hammer | ItemKind::Pistol | ItemKind::Rifle) => {
            (SoundEffect::ImpactMetal, 1.1)
        }
        PropKind::Item(ItemKind::Spray(_)) => (SoundEffect::ImpactMetal, 1.4),
        PropKind::Item(ItemKind::Throat | ItemKind::Camera | ItemKind::Flashlight) => {
            (SoundEffect::ImpactMetal, 1.2)
        }
        PropKind::Item(ItemKind::Part) => (SoundEffect::ImpactMetal, 1.45),
        PropKind::Pickup(PickupKind::Ammo) => (SoundEffect::ImpactMetal, 0.9),
        PropKind::Pickup(PickupKind::FirstAid) => (SoundEffect::ImpactSoft, 1.2),
        PropKind::SteelBlock => (SoundEffect::ImpactMetal, 0.75),
        PropKind::Engine | PropKind::Battery | PropKind::Pump | PropKind::Charger => {
            (SoundEffect::ImpactMetal, 0.85)
        }
        PropKind::Axle | PropKind::Side | PropKind::Fuse => (SoundEffect::ImpactMetal, 0.7),
        PropKind::Headlamp => (SoundEffect::ImpactMetal, 1.15),
        PropKind::Pallet => (SoundEffect::ImpactWood, 0.7),
        PropKind::Samovar | PropKind::Horn => (SoundEffect::ImpactMetal, 1.25),
        PropKind::Strongbox => (SoundEffect::ImpactMetal, 0.65),
        // They never move.
        PropKind::Rockfall => (SoundEffect::ImpactSoft, 0.7),
        PropKind::Telephone
        | PropKind::Breaker
        | PropKind::Shutter
        | PropKind::FuseBoard
        | PropKind::GateLeaf => (SoundEffect::ImpactMetal, 1.0),
        PropKind::Trolley => (SoundEffect::ImpactMetal, 1.45),
        PropKind::Decoration(DecorationKind::Armchair | DecorationKind::TeddyBear) => {
            (SoundEffect::ImpactSoft, 1.0)
        }
        PropKind::Decoration(DecorationKind::StandingLamp | DecorationKind::Radio) => {
            (SoundEffect::ImpactMetal, 1.2)
        }
        PropKind::Decoration(
            DecorationKind::PottedPlant | DecorationKind::Gnome | DecorationKind::LineMap,
        ) => (SoundEffect::ImpactWood, 1.2),
        PropKind::Ball => (SoundEffect::ImpactSoft, 1.0),
        PropKind::Upgrade(Upgrade::QuietFeet) => (SoundEffect::ImpactSoft, 1.3),
        PropKind::Upgrade(_) => (SoundEffect::ImpactMetal, 1.15),
        // A body: a dull thud.
        PropKind::Body(_) => (SoundEffect::ImpactSoft, 0.7),
        // A car's body, a lorry's: deep and long.
        PropKind::Vehicle(_) => (SoundEffect::ImpactMetal, 0.55),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn landing_and_bouncing_are_heard() {
        // Falling at 6 m/s, then resting on the ground.
        let landing = impact_strength(Vec3::NEG_Y * 6.0, Vec3::ZERO).unwrap();
        // A ball bouncing back up loses more speed along its fall: a harder hit.
        let bounce = impact_strength(Vec3::NEG_Y * 6.0, Vec3::Y * 4.0).unwrap();
        assert!(bounce > landing);
        assert!(landing > 0.0 && bounce <= 1.0);
    }

    #[test]
    fn falling_rolling_and_being_thrown_are_silent() {
        // Gravity between two measures.
        let falling = Vec3::NEG_Y * 5.0;
        assert_eq!(
            impact_strength(falling, falling + Vec3::NEG_Y * 9.81 * SAMPLE_PERIOD),
            None
        );
        // Rolling on, a little slower.
        assert_eq!(impact_strength(Vec3::X * 3.0, Vec3::X * 2.9), None);
        // Thrown from rest, or sped up.
        assert_eq!(impact_strength(Vec3::ZERO, Vec3::X * 12.0), None);
        assert_eq!(impact_strength(Vec3::X * 2.0, Vec3::X * 12.0), None);
    }

    #[test]
    fn every_prop_makes_a_sound() {
        for kind in PropKind::all() {
            let (_, speed) = sound_of(kind);
            assert!(speed > 0.5 && speed < 1.5);
        }
    }
}
