//! The gears that take a car's pump or engine to its wheels, in front of the slot either stands in: from the
//! pinion on the shaft they turn down to the gear keyed on an axle, all in one plane. They're the car's own, there
//! before anything is set on it, for a crew to see what goes there; and they turn as it rolls, whatever moves it.

use super::PresentationSystems;
use super::handcar::{PIVOT, Piece, turned};
use super::trains::{Dressed, TrainModels, draw_parts};
use bevy::prelude::*;
use core::f32::consts::PI;
use sukid_shared::train::CarKind;

/// Across, where they turn, from the middle of the slot, and the teeth of a gear and of the pinion (see
/// `tools/blender/fixtures/models/gears.py`).
const PLANE: f32 = -0.344;
const TEETH: f32 = 32.0;
const PINION_TEETH: f32 = 12.0;
/// Where the pinion turns, along the car and up, from the middle of the slot on the floor; and the gear it
/// drives, half out of the floor.
const PINION: Vec2 = Vec2::new(0.23, 0.155);
const FIRST: Vec2 = Vec2::new(-0.1471, -0.0717);
/// The one under a handcar's deck.
const HUNG: Vec2 = Vec2::new(0.1618, -0.6323);

/// Turns so many times as fast as its car's axles, from there, in radians.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
struct Gear {
    ratio: f32,
    from: f32,
}

pub(super) fn plugin(app: &mut App) {
    app.add_systems(PostUpdate, turn.in_set(PresentationSystems::SyncTransforms));
}

/// The gears of a car of a `kind`, from the one on its axle up to the pinion: where each turns, and its teeth.
fn train(kind: CarKind) -> &'static [(Vec2, f32)] {
    const METRO: &[(Vec2, f32)] = &[
        (Vec2::new(-0.1, -0.71), TEETH),
        (FIRST, TEETH),
        (PINION, PINION_TEETH),
    ];
    const HANDCAR: &[(Vec2, f32)] = &[
        (Vec2::new(0.8, -0.68), TEETH),
        (HUNG, TEETH),
        (FIRST, TEETH),
        (PINION, PINION_TEETH),
    ];
    match kind {
        CarKind::Metro => METRO,
        CarKind::Handcar => HANDCAR,
        CarKind::Flat | CarKind::Merchant => &[],
    }
}

/// How each gear of a `train` turns, for its teeth to go between those of the one before it.
fn meshed(train: &[(Vec2, f32)]) -> impl Iterator<Item = Gear> {
    let mut last: Option<(Vec2, f32, Gear)> = None;
    train.iter().map(move |&(at, teeth)| {
        let gear = match last {
            None => Gear {
                ratio: 1.0,
                from: 0.0,
            },
            Some((before, others, by)) => {
                // Where they touch, a tooth of one meets a gap of the other.
                let way = (at - before).to_angle();
                Gear {
                    ratio: -by.ratio * others / teeth,
                    from: way + PI + (others * (way - by.from) - PI) / teeth,
                }
            }
        };
        last = Some((at, teeth, gear));
        gear
    })
}

/// Fits the gears of a car of a `kind`.
pub(super) fn fit(on: &mut ChildSpawnerCommands, kind: CarKind, models: &TrainModels) {
    let Some(pivot) = kind.layout().pump else {
        return;
    };
    let slot = pivot - Vec3::Y * PIVOT;
    let mut part = |piece, at: Transform, gear: Option<Gear>| {
        let mut part = on.spawn((at, Visibility::default()));
        part.with_children(|on| draw_parts(on, models.piece(piece)));
        if let Some(gear) = gear {
            part.insert(gear);
        }
    };
    let train = train(kind);
    if train.is_empty() {
        return;
    }
    part(Piece::Drive, Transform::from_translation(slot), None);
    for (&(at, teeth), gear) in train.iter().zip(meshed(train)) {
        let at = Transform::from_translation(slot + at.extend(PLANE));
        let piece = if teeth == TEETH {
            Piece::Gear
        } else {
            Piece::Pinion
        };
        part(piece, at, Some(gear));
    }
    if kind == CarKind::Handcar {
        let at = Transform::from_translation(slot + HUNG.extend(PLANE));
        part(Piece::Hanger, at, None);
    }
}

/// Turns the gears of the cars that roll.
fn turn(
    cars: Query<(&Dressed, &Children), Without<Gear>>,
    mut gears: Query<(&Gear, &mut Transform)>,
) {
    for (dressed, children) in &cars {
        let axle = turned(dressed.rolled).0;
        for &child in children {
            if let Ok((gear, mut at)) = gears.get_mut(child) {
                let next = at.with_rotation(Quat::from_rotation_z(gear.from + gear.ratio * axle));
                at.set_if_neq(next);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f32::consts::TAU;

    /// A gear's radius for each of its teeth, in meters: half its module.
    const EACH: f32 = 0.01;

    #[test]
    fn gears_touch_and_their_teeth_go_between_each_other_however_far_a_car_rolled() {
        for kind in [CarKind::Metro, CarKind::Handcar] {
            let train = train(kind);
            let gears: Vec<_> = meshed(train).collect();
            for (at, on) in train.windows(2).zip(gears.windows(2)) {
                let [(a, teeth), (b, others)] = [at[0], at[1]];
                let apart = a.distance(b) - EACH * (teeth + others);
                assert!(apart.abs() < 1e-3, "{kind:?}: {apart} m apart");
                let way = (b - a).to_angle();
                for axle in [0.0, 0.3, 1.7, -4.2] {
                    let [one, other] = [on[0], on[1]].map(|gear| gear.from + gear.ratio * axle);
                    // How far each is from a tooth of its own, in turns of a tooth, where they touch.
                    let tooth = teeth * (way - one) / TAU;
                    let gap = others * (way + PI - other) / TAU;
                    let met = (tooth + gap - 0.5).rem_euclid(1.0);
                    assert!(met.min(1.0 - met) < 1e-3, "{kind:?}: {met}");
                }
            }
        }
    }

    #[test]
    fn the_first_gear_is_on_an_axle() {
        for (kind, axles) in [
            (CarKind::Metro, [-8.05, -5.95]),
            (CarKind::Handcar, [-0.8, 0.8]),
        ] {
            let slot = kind.layout().pump.unwrap() - Vec3::Y * PIVOT;
            let at = slot.truncate() + train(kind)[0].0;
            assert!(axles.iter().any(|axle| (at.x - axle).abs() < 0.01), "{at}");
            assert!((at.y - 0.4).abs() < 0.03, "{at}");
        }
    }
}
