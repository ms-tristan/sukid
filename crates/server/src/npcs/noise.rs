//! What creatures hear: shots, glass breaking, blasts, trains running and hitting things, voices,
//! and whatever falls or is thrown. Each is a [`Noise`], heard as far as it reaches (see
//! [`Crowd::heard`](super::senses::Crowd::heard)): what goes for noises can be led away by one.

use super::NpcStep;
use super::senses::sense;
use crate::combat::Blast;
use crate::glass::CarBreaks;
use avian3d::prelude::LinearVelocity;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::glass::BrokenPanes;
use sukid_shared::items::{LastUse, UseKind, UseStyle};
use sukid_shared::props::PropKind;
use sukid_shared::protocol::Position;
use sukid_shared::train::{CarPlace, Crash};

/// How far each noise is heard, in meters.
const SHOT: f32 = 60.0;
const BLAST: f32 = 90.0;
const CRASH: f32 = 60.0;
const GLASS: f32 = 30.0;
const TRAIN: f32 = 30.0;
const FALL: f32 = 16.0;
/// A train rolling slower than this, in meters per second, is as good as silent: pushed by hand.
const ROLLING: f32 = 2.0;
/// A prop losing this much of its speed within a tick hit something, in meters per second.
const KNOCK: f32 = 3.0;

/// Something heard at `at` by the creatures within `reach` meters.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub(crate) struct Noise {
    pub at: Vec3,
    pub reach: f32,
}

pub(super) fn plugin(app: &mut App) {
    app.add_message::<Noise>();
    app.add_systems(
        FixedUpdate,
        (shots, breaks, trains, falls)
            .in_set(NpcStep::Sense)
            .before(sense),
    );
}

fn shots(uses: Query<(&LastUse, &Position), Changed<LastUse>>, mut noises: MessageWriter<Noise>) {
    for (last, at) in &uses {
        let shot = last.0.is_some_and(|last| {
            last.kind != UseKind::Reload && last.usage().style == UseStyle::Shot
        });
        if shot {
            noises.write(Noise {
                at: at.0,
                reach: SHOT,
            });
        }
    }
}

/// Blasts, and glass: the map's panes broken since the last time, and the cars'.
fn breaks(
    arena: Res<Arena>,
    mut blasts: MessageReader<Blast>,
    glazing: Query<&BrokenPanes, Changed<BrokenPanes>>,
    mut known: Local<BrokenPanes>,
    mut cars_broken: MessageReader<CarBreaks>,
    cars: Query<&CarPlace>,
    mut noises: MessageWriter<Noise>,
) {
    noises.write_batch(blasts.read().map(|blast| Noise {
        at: blast.at,
        reach: BLAST,
    }));
    for broken in &glazing {
        let fresh = broken.broken().filter(|&pane| !known.is_broken(pane));
        noises.write_batch(fresh.filter_map(|pane| {
            Some(Noise {
                at: arena.panes().get(pane)?.center,
                reach: GLASS,
            })
        }));
        *known = broken.clone();
    }
    for CarBreaks { car, .. } in cars_broken.read() {
        if let Ok(place) = cars.get(*car) {
            noises.write(Noise {
                at: place.position,
                reach: GLASS,
            });
        }
    }
}

fn trains(
    cars: Query<&CarPlace>,
    mut crashes: MessageReader<Crash>,
    mut noises: MessageWriter<Noise>,
) {
    noises.write_batch(crashes.read().map(|crash| Noise {
        at: crash.position,
        reach: CRASH,
    }));
    let rolling = cars.iter().filter(|place| place.speed.abs() > ROLLING);
    noises.write_batch(rolling.map(|place| Noise {
        at: place.position,
        reach: TRAIN,
    }));
}

/// What falls, or is thrown at something. Bodies fall softly.
fn falls(
    props: Query<(Entity, &PropKind, &Position, &LinearVelocity)>,
    mut speeds: Local<HashMap<Entity, f32>>,
    mut noises: MessageWriter<Noise>,
) {
    let moving = props.iter().filter_map(|(prop, kind, at, velocity)| {
        let speed = velocity.length();
        let before = speeds.get(&prop).copied().unwrap_or(0.0);
        if before - speed > KNOCK {
            noises.write(Noise {
                at: at.0,
                reach: FALL,
            });
        }
        (speed > KNOCK && !matches!(kind, PropKind::Body(_))).then_some((prop, speed))
    });
    let moving = moving.collect();
    *speeds = moving;
}
