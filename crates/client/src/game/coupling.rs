//! Two cars coupled, or let go of (see [`sukid_shared::train::CarControls::coupled`]): what is seen and heard
//! of it, one thing after another. Run into, they slam and jolt back with sparks; the lock drops in the claw,
//! its lever with it; the brakes' hoses come up to meet and take their air, or a handcar's hook is thrown over
//! on its chain. Let go, the lever goes over, the air comes out, the hoses drop and swing.

use super::PresentationSystems;
use super::effects::Effects;
use super::handcar::Piece;
use super::trains::{Dressed, Jolt, TrainModels, draw_parts, train_volume};
use crate::audio::{PlaySound, SoundEffect};
use bevy::prelude::*;
use core::f32::consts::PI;
use sukid_shared::arena::Arena;
use sukid_shared::train::{CarControls, CarKind, CarPlace};

/// Where a coupler's lever turns, and the cock of the hose beside it, from its face: along the car, up, and
/// across, as seen from the car.
const LEVER: Vec3 = Vec3::new(-0.13, 0.17, 0.0);
const HOSE: Vec3 = Vec3::new(-0.42, -0.02, -0.34);
/// Where a handcar's chain hangs from, from there: the eye on its pallet.
const CHAIN: Vec3 = Vec3::new(-0.06, 0.19, 0.0);
/// How far a hose hangs, and how level it is once joined to the other, in radians.
const HANGS: f32 = -1.42;
const JOINED: f32 = -0.12;
/// How far a lever is thrown, in radians.
const THROWN: f32 = 0.95;
/// How far a car jolts back, in meters.
const JOLT: f32 = 0.055;
/// When, in seconds from the slam, the lock drops, and the hoses are joined.
const LOCKS: f32 = 0.38;
const JOINS: f32 = 1.0;
/// When, from the lever thrown, the hoses part.
const PARTS: f32 = 0.22;
/// As long ago as this, nothing moves any more.
const OVER: f32 = 6.0;

/// How the couplers of a car, the rear one first, are shown: whether they hold another, and since when, in
/// seconds.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct Joints([(bool, f32); 2]);

/// What moves of the coupler at an end of a car.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
enum Moves {
    Lever(usize),
    /// Its hose, or its chain.
    Link(usize),
}

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        follow
            .run_if(resource_exists::<Arena>)
            .after(super::trains::dress),
    );
    app.add_systems(PostUpdate, pose.in_set(PresentationSystems::SyncTransforms));
}

/// Fits what moves at both ends of a car of a `kind`.
pub(super) fn fit(on: &mut ChildSpawnerCommands, kind: CarKind, models: &TrainModels) {
    for (end, &face) in kind.layout().couplers.iter().enumerate() {
        // Out of the car at each end.
        let out = Transform::from_translation(face).with_rotation(match end {
            0 => Quat::from_rotation_y(PI),
            _ => Quat::IDENTITY,
        });
        let mut part = |moves, piece, at: Vec3| {
            let at = out * Transform::from_translation(at);
            on.spawn((moves, at, Visibility::default()))
                .with_children(|on| draw_parts(on, models.piece(piece)));
        };
        match kind {
            CarKind::Handcar => part(Moves::Link(end), Piece::Chain, CHAIN),
            // Nothing couples to it.
            CarKind::Merchant => {}
            CarKind::Metro | CarKind::Flat => {
                part(Moves::Lever(end), Piece::Uncoupler, LEVER);
                part(Moves::Link(end), Piece::Hose, HOSE);
            }
        }
    }
}

/// From 0 to 1 as `t` goes from `from` on for `during` seconds, gently.
fn eased(t: f32, from: f32, during: f32) -> f32 {
    let t = ((t - from) / during).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How far a lever is thrown, `since` seconds after its coupler took hold, or let go.
fn lever((coupled, since): (bool, f32)) -> f32 {
    THROWN
        * match coupled {
            // The claw of the other lifts the lock as it slides in, which falls behind it.
            true => eased(since, 0.0, 0.06) - eased(since, LOCKS - 0.05, 0.07),
            false => eased(since, 0.0, 0.14) - eased(since, 0.7, 0.35),
        }
}

/// How a hose or a chain stands, in radians from level, `since` seconds after it was joined, or dropped.
fn link((coupled, since): (bool, f32)) -> f32 {
    match coupled {
        true => HANGS + (JOINED - HANGS) * eased(since, JOINS - 0.32, 0.32),
        false => {
            let t = (since - PARTS).max(0.0);
            // Let fall, it swings under its cock until it hangs still.
            HANGS + (JOINED - HANGS) * ops::exp(-2.6 * t) * ops::cos(7.5 * t)
        }
    }
}

impl Joints {
    /// How far the car is jolted along its length, in meters: back from what it has just run into.
    pub fn jolt(&self) -> f32 {
        let from = |end: usize| {
            let (coupled, since) = self.0[end];
            if !coupled || since > 1.0 {
                return 0.0;
            }
            JOLT * ops::exp(-6.5 * since) * ops::sin(17.0 * since)
        };
        from(0) - from(1)
    }
}

/// Follows what the server says of every coupler, and sounds each moment of it.
fn follow(
    time: Res<Time>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut cars: Query<(Entity, &CarPlace, &CarControls, Option<&mut Joints>), With<Dressed>>,
    mut jolt: Jolt,
    mut effects: Effects,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    for (car, place, controls, joints) in &mut cars {
        let Some(mut joints) = joints else {
            // As it is when this client first sees it.
            let joints = Joints(controls.coupled.map(|coupled| (coupled, OVER)));
            commands.entity(car).insert(joints);
            continue;
        };
        for end in 0..2 {
            let (was, before) = joints.0[end];
            let is = controls.coupled[end];
            if was == is && before >= OVER {
                continue;
            }
            // Just now, or going on.
            let (from, since) = match was == is {
                true => (before, before + dt),
                false => (-1.0, 0.0),
            };
            joints.0[end] = (is, since);
            let at = place.to_world(place.kind.layout().couplers[end]);
            let is_due = |at: f32| from < at && since >= at;
            let mut sound = |effect, volume: f32, speed| {
                let Some(listener) = &listener else {
                    return;
                };
                let volume = volume * train_volume(listener.translation(), at);
                if volume > 0.0 {
                    let sound = PlaySound::new(effect).at(at).with_volume(volume);
                    commands.trigger(sound.with_speed(speed));
                }
            };
            // The slam is of both cars: heard once, from the one behind.
            let is_behind = end == 1;
            if is && is_behind && is_due(0.0) {
                effects.sparks(at, 40);
                jolt.feel(at, 0.7);
                sound(SoundEffect::Coupling, 1.0, 1.0);
            }
            let has_air = place.kind != CarKind::Handcar;
            match (is, has_air) {
                (true, true) => {
                    if is_due(LOCKS) {
                        sound(SoundEffect::CouplerLatch, 0.9, 1.0);
                    }
                    if is_due(JOINS) {
                        sound(SoundEffect::TrainAir, 0.45, 1.5);
                    }
                }
                (false, true) => {
                    if is_due(0.0) {
                        sound(SoundEffect::CouplerLatch, 0.9, 0.85);
                    }
                    if is_due(PARTS) {
                        sound(SoundEffect::TrainAir, 1.0, 1.1);
                    }
                }
                (true, false) => {
                    if is_due(JOINS - 0.3) {
                        sound(SoundEffect::CouplerChain, 0.9, 1.0);
                    }
                }
                (false, false) => {
                    if is_due(PARTS) {
                        sound(SoundEffect::CouplerChain, 0.8, 1.15);
                    }
                }
            }
        }
    }
}

/// Moves the levers, the hoses and the chains.
fn pose(
    cars: Query<(&Joints, &Children)>,
    mut parts: Query<(&Moves, &mut Transform), Without<Joints>>,
) {
    for (joints, children) in &cars {
        for &child in children {
            let Ok((moves, mut part)) = parts.get_mut(child) else {
                continue;
            };
            let (end, angle) = match *moves {
                Moves::Lever(end) => (end, lever(joints.0[end])),
                Moves::Link(end) => (end, link(joints.0[end])),
            };
            let out = Quat::from_rotation_y(if end == 0 { PI } else { 0.0 });
            let next = part.with_rotation(out * Quat::from_rotation_z(angle));
            part.set_if_neq(next);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hoses_hang_until_they_are_joined_and_levers_come_back() {
        for coupled in [true, false] {
            // At first as it was, and in the end as it stays.
            let (first, last) = match coupled {
                true => (HANGS, JOINED),
                false => (JOINED, HANGS),
            };
            assert!((link((coupled, 0.0)) - first).abs() < 1e-3);
            assert!((link((coupled, OVER)) - last).abs() < 1e-3);
            assert_eq!(lever((coupled, 0.0)), 0.0);
            assert!(lever((coupled, 0.25)) > 0.8 * THROWN);
            assert!(lever((coupled, OVER)).abs() < 1e-4);
        }
        // Dropped, a hose swings past where it hangs, never up over its cock.
        let swing = (0..300).map(|step| link((false, step as f32 * 0.02)));
        let (low, high) = swing.fold((0.0_f32, -9.0_f32), |(low, high), at| {
            (low.min(at), high.max(at))
        });
        assert!(low < HANGS - 0.1 && low > -PI && high < 0.0, "{low} {high}");
    }

    #[test]
    fn a_car_jolts_back_from_what_it_ran_into_and_settles() {
        let ran_into = |since| Joints([(false, OVER), (true, since)]).jolt();
        assert!(ran_into(0.06) < -0.01, "{}", ran_into(0.06));
        assert!(ran_into(0.9).abs() < 0.002);
        // The one hit goes the other way.
        let hit = Joints([(true, 0.06), (false, OVER)]).jolt();
        assert!((hit + ran_into(0.06)).abs() < 1e-6);
        assert_eq!(Joints([(true, OVER); 2]).jolt(), 0.0);
    }
}
