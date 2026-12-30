//! The first train, a bare handcar, its pump, and what its crew finds for it (the server's
//! `trains/wrecks.rs`), drawn as they are found and once they are on it, and what moves of them: the axles turn as they roll, under blocks that stay
//! upright, and the pump rocks with the handcar's wheels, geared to them, whoever drives it (see
//! `handcar.py` and `upgrades.py` in `tools/blender/fixtures/models/`), with the hands of who stands at it.

use super::PresentationSystems;
use super::players::PlayerVisuals;
use super::store;
use super::trains::{Dressed, TrainModels, draw_parts};
use super::upgrades;
use crate::AppState;
use crate::audio::{PlaySound, SoundEffect, distance_volume};
use bevy::prelude::*;
use core::f32::consts::FRAC_PI_2;
use sukid_shared::inventory::{Inventory, SelectedSlot};
use sukid_shared::life::Life;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::FramePosition;
use sukid_shared::train::{self, Bolted, Car, CarKind, CarPlace};

/// The radius of its wheels, in meters, and how many times its crank turns while they turn once.
const WHEEL: f32 = 0.42;
const GEAR: f32 = 0.5;
/// How far its beam rocks either way, in radians.
const ROCKS: f32 = 0.24;
/// Where the beam's pivot is over the foot of the pump, and where its rod hangs from the beam, from there.
pub(super) const PIVOT: f32 = 0.95;
const ROD: Vec3 = Vec3::new(0.3, -0.08, 0.0);
/// Where its handles are, along the beam, and where on them each hand holds, across, in meters.
const HANDLES: f32 = 0.8;
const HOLDS: f32 = 0.24;
/// How far from its pivot one stands who holds a handle, along the car, and how far aside, in meters.
const STANDS: core::ops::Range<f32> = 0.6..1.6;
const ASIDE: f32 = 0.5;
/// How often a wrench is heard on what is being unbolted, in seconds.
const BITES: f32 = 0.55;

/// A model of a part, drawn around the middle its script gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Piece {
    Pallet,
    Axle,
    Blocks,
    Pump,
    Beam,
    Rod,
    Headlamp,
    Side,
    Flat,
    /// What moves at a coupler (see [`super::coupling`]).
    Uncoupler,
    Hose,
    Chain,
    /// The crew's charger, and what moves of it (see [`super::charger`]).
    Charger,
    Harness,
    Plate,
    Coils,
    Lens,
    /// What takes a pump or an engine to the wheels (see [`super::gears`]).
    Gear,
    Pinion,
    Drive,
    Hanger,
    /// What works in a department store (see [`super::store`]).
    Breaker,
    Knife,
    Slat,
    Trolley,
    /// The sealed gate, and what it wants (see [`super::gate`]).
    Fuse,
    FuseBoard,
    GateLeaf,
    GateFrame,
    Winch,
    Cable,
    Beacon,
    /// What robots are improved with (see [`super::upgrades`]).
    Sole,
    Toe,
    Ram,
    Pack,
    Cuirass,
    Pauldron,
}

impl Piece {
    pub const ALL: [Self; 38] = [
        Self::Pallet,
        Self::Axle,
        Self::Blocks,
        Self::Pump,
        Self::Beam,
        Self::Rod,
        Self::Headlamp,
        Self::Side,
        Self::Flat,
        Self::Uncoupler,
        Self::Hose,
        Self::Chain,
        Self::Charger,
        Self::Harness,
        Self::Plate,
        Self::Coils,
        Self::Lens,
        Self::Gear,
        Self::Pinion,
        Self::Drive,
        Self::Hanger,
        Self::Breaker,
        Self::Knife,
        Self::Slat,
        Self::Trolley,
        Self::Fuse,
        Self::FuseBoard,
        Self::GateLeaf,
        Self::GateFrame,
        Self::Winch,
        Self::Cable,
        Self::Beacon,
        Self::Sole,
        Self::Toe,
        Self::Ram,
        Self::Pack,
        Self::Cuirass,
        Self::Pauldron,
    ];

    pub const fn file(self) -> &'static str {
        match self {
            Self::Pallet => "pallet",
            Self::Axle => "axle",
            Self::Blocks => "blocks",
            Self::Pump => "pump",
            Self::Beam => "beam",
            Self::Rod => "rod",
            Self::Headlamp => "headlamp",
            Self::Side => "side",
            Self::Flat => "flat",
            Self::Uncoupler => "uncoupler",
            Self::Hose => "hose",
            Self::Chain => "chain",
            Self::Charger => "charger",
            Self::Harness => "harness",
            Self::Plate => "plate",
            Self::Coils => "coils",
            Self::Lens => "lens",
            Self::Gear => "gear",
            Self::Pinion => "pinion",
            Self::Drive => "drive",
            Self::Hanger => "hanger",
            Self::Breaker => "breaker",
            Self::Knife => "knife",
            Self::Slat => "slat",
            Self::Trolley => "trolley",
            Self::Fuse => "fuse",
            Self::FuseBoard => "fuse_board",
            Self::GateLeaf => "gate_leaf",
            Self::GateFrame => "gate_frame",
            Self::Winch => "winch",
            Self::Cable => "cable",
            Self::Beacon => "beacon",
            Self::Sole => "sole",
            Self::Toe => "toe",
            Self::Ram => "ram",
            Self::Pack => "pack",
            Self::Cuirass => "cuirass",
            Self::Pauldron => "pauldron",
        }
    }
}

/// What moves of them, on an entity of its own under the prop or the car.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
enum Moving {
    /// An axle of the handcar, which turns as it rolls.
    Axle,
    /// The blocks on an axle lying by itself, which its own turning leaves upright.
    Blocks,
    Beam,
    Rod,
}

/// On a player at the pump with nothing in its hands: where they hold its handle, in the world, the right one
/// first.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(super) struct Grips(pub [Vec3; 2]);

/// Marks the props drawn here.
#[derive(Component)]
struct Fitted;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (fit_props, (hold, wrench).run_if(in_state(AppState::InGame))),
    );
    app.add_systems(
        PostUpdate,
        (level, turn, rock).in_set(PresentationSystems::SyncTransforms),
    );
}

pub(super) fn piece(
    on: &mut ChildSpawnerCommands,
    models: &TrainModels,
    piece: Piece,
    at: Transform,
) {
    on.spawn((at, Visibility::default()))
        .with_children(|on| draw_parts(on, models.piece(piece)));
}

fn moving(
    on: &mut ChildSpawnerCommands,
    models: &TrainModels,
    (moves, piece): (Moving, Piece),
    at: Transform,
) {
    on.spawn((moves, at, Visibility::default()))
        .with_children(|on| draw_parts(on, models.piece(piece)));
}

/// How the axle's model, its pin along `z`, lies in the prop, whose pin is along `y`.
fn lying() -> Quat {
    Quat::from_rotation_x(-FRAC_PI_2)
}

fn fit_props(
    models: Res<TrainModels>,
    props: Query<(Entity, &PropKind), (With<Visibility>, Without<Fitted>)>,
    mut commands: Commands,
) {
    if !models.are_ready() {
        return;
    }
    for (prop, &kind) in props.iter().filter(|(_, kind)| is_fitted(**kind)) {
        let mut prop = commands.entity(prop);
        prop.insert(Fitted)
            .with_children(|on| draw_prop(on, &models, kind));
    }
}

/// Whether a prop of `kind` is drawn here, as the trains are (see [`draw_prop`]).
pub(super) fn is_fitted(kind: PropKind) -> bool {
    use PropKind::{Axle, Breaker, Headlamp, Pallet, Pump, Shutter, Side, Trolley};
    use PropKind::{Fuse, FuseBoard, GateLeaf, Upgrade};
    matches!(
        kind,
        Pallet | Axle | Pump | Headlamp | Side | Breaker | Shutter | Trolley
    ) || matches!(kind, Fuse | FuseBoard | GateLeaf | Upgrade(_))
}

/// Draws the prop `on` is given to, if it [`is_fitted`].
pub(super) fn draw_prop(on: &mut ChildSpawnerCommands, models: &TrainModels, kind: PropKind) {
    match kind {
        PropKind::Pallet => piece(on, models, Piece::Pallet, Transform::IDENTITY),
        PropKind::Axle => {
            piece(on, models, Piece::Axle, Transform::from_rotation(lying()));
            let blocks = (Moving::Blocks, Piece::Blocks);
            moving(on, models, blocks, Transform::from_rotation(lying()));
        }
        PropKind::Pump => {
            let foot = -Vec3::Y * kind.definition().shape.size().y / 2.0;
            let at = Transform::from_translation;
            piece(on, models, Piece::Pump, at(foot));
            let pivot = foot + Vec3::Y * PIVOT;
            moving(on, models, (Moving::Beam, Piece::Beam), at(pivot));
            moving(on, models, (Moving::Rod, Piece::Rod), at(pivot + ROD));
        }
        // Its glass goes out with it: a child of its own (see `carried_lamps`).
        PropKind::Headlamp => draw_parts(on, models.piece(Piece::Headlamp)),
        PropKind::Side => piece(on, models, Piece::Side, Transform::IDENTITY),
        PropKind::Fuse => piece(on, models, Piece::Fuse, Transform::IDENTITY),
        // The glass of its lamp goes out with it.
        PropKind::FuseBoard => draw_parts(on, models.piece(Piece::FuseBoard)),
        PropKind::GateLeaf => piece(on, models, Piece::GateLeaf, Transform::IDENTITY),
        PropKind::Breaker | PropKind::Shutter | PropKind::Trolley => store::draw(on, models, kind),
        PropKind::Upgrade(kit) => upgrades::draw(on, models, kit),
        _ => {}
    }
}

/// The bare handcar: the pallet on its axles.
pub(super) fn fit_car(on: &mut ChildSpawnerCommands, models: &TrainModels) {
    let kind = CarKind::Handcar;
    let thick = PropKind::Pallet.definition().shape.size().y;
    let deck = Vec3::Y * (kind.layout().floor() - thick / 2.0);
    piece(on, models, Piece::Pallet, Transform::from_translation(deck));
    for side in [-1.0, 1.0] {
        let at = Vec3::new(side * kind.bogies() / 2.0, WHEEL, 0.0);
        let at = Transform::from_translation(at);
        piece(on, models, Piece::Blocks, at);
        moving(on, models, (Moving::Axle, Piece::Axle), at);
    }
}

/// A flat wagon, on the same axles.
pub(super) fn fit_flat(on: &mut ChildSpawnerCommands, models: &TrainModels) {
    piece(on, models, Piece::Flat, Transform::IDENTITY);
    axles(
        on,
        models,
        &[-0.5, 0.5].map(|end| end * CarKind::Flat.bogies()),
    );
}

/// The axles under a car, turning as it rolls, this far along it.
pub(super) fn axles(on: &mut ChildSpawnerCommands, models: &TrainModels, along: &[f32]) {
    for &x in along {
        let at = Transform::from_xyz(x, WHEEL, 0.0);
        moving(on, models, (Moving::Axle, Piece::Axle), at);
    }
}

/// The wrench on the bolts of a piece, each time it bites.
fn wrench(
    pieces: Query<(&Bolted, &GlobalTransform), Changed<Bolted>>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut last: Local<f32>,
    time: Res<Time>,
    mut commands: Commands,
) {
    let now = time.elapsed_secs();
    let (Some(listener), true) = (listener, now - *last > BITES) else {
        return;
    };
    for (bolted, at) in pieces.iter().filter(|(bolted, _)| bolted.0 > 0.0) {
        *last = now;
        let at = at.translation();
        let volume = distance_volume(listener.translation(), at);
        // Higher as it comes loose.
        let sound = PlaySound::new(SoundEffect::Lever)
            .at(at)
            .with_volume(volume);
        commands.trigger(sound.with_speed(0.7 + 0.5 * bolted.0));
    }
}

/// How far a handcar's wheels have turned, and how far its beam leans, in radians, once it rolled `rolled`
/// meters towards its front.
pub(super) fn turned(rolled: f32) -> (f32, f32) {
    // Rolling to its front, along x, the top of its wheels goes there too.
    let wheels = -rolled / WHEEL;
    (wheels, ROCKS * ops::sin(wheels * GEAR))
}

/// How what stands on an axle turned by `axle` is turned in it: upright, along its pin.
fn upright(axle: Quat) -> Quat {
    let pin = (axle * Vec3::Y).with_y(0.0).normalize_or(Vec3::Z);
    let stands = Quat::from_mat3(&Mat3::from_cols(Vec3::Y.cross(pin), Vec3::Y, pin));
    axle.inverse() * stands
}

/// Keeps the blocks of the axles lying around upright.
fn level(
    axles: Query<(&Transform, &Children), (With<Fitted>, Without<Moving>)>,
    mut parts: Query<(&Moving, &mut Transform)>,
) {
    for (axle, children) in &axles {
        for &child in children {
            if let Ok((Moving::Blocks, mut blocks)) = parts.get_mut(child) {
                let next = blocks.with_rotation(upright(axle.rotation));
                blocks.set_if_neq(next);
            }
        }
    }
}

/// Turns the wheels of the handcars.
fn turn(
    cars: Query<(&Dressed, &Children), Without<Moving>>,
    mut parts: Query<(&Moving, &mut Transform)>,
) {
    for (dressed, children) in &cars {
        for &child in children {
            if let Ok((Moving::Axle, mut axle)) = parts.get_mut(child) {
                let next = axle.with_rotation(Quat::from_rotation_z(turned(dressed.rolled).0));
                axle.set_if_neq(next);
            }
        }
    }
}

/// Rocks the pump of every handcar that rolls.
fn rock(
    cars: Query<(&Dressed, &CarPlace)>,
    pumps: Query<(&PropKind, &Transform, &Children), (With<Fitted>, Without<Moving>)>,
    mut parts: Query<(&Moving, &mut Transform)>,
) {
    for (kind, at, children) in pumps.iter().filter(|(kind, ..)| **kind == PropKind::Pump) {
        let car = cars
            .iter()
            .find(|(_, place)| train::is_seated(place.kind, *kind, place.to_local(at.translation)));
        let Some((dressed, _)) = car else {
            continue;
        };
        let beam = Quat::from_rotation_z(turned(dressed.rolled).1);
        let pivot = Vec3::Y * (PIVOT - kind.definition().shape.size().y / 2.0);
        for &child in children {
            let Ok((moving, mut transform)) = parts.get_mut(child) else {
                continue;
            };
            let next = match moving {
                Moving::Beam => transform.with_rotation(beam),
                Moving::Rod => transform.with_translation(pivot + beam * ROD),
                _ => continue,
            };
            transform.set_if_neq(next);
        }
    }
}

/// Puts the hands of whoever stands at a pump, facing it, on its handle.
#[allow(clippy::type_complexity)]
fn hold(
    cars: Query<(&Car, &CarPlace, &Dressed)>,
    pumps: Query<(&PropKind, &Transform), With<Fitted>>,
    players: Query<
        (
            Entity,
            &FramePosition,
            &Transform,
            &Life,
            (&Inventory, &SelectedSlot),
            Option<&Grips>,
        ),
        With<PlayerVisuals>,
    >,
    mut commands: Commands,
) {
    for (player, frame, body, life, (carried, slot), was) in &players {
        let ride = cars.iter().find(|(car, ..)| frame.car == Some(**car));
        let grips = ride.and_then(|(_, place, dressed)| {
            let pivot = place.kind.layout().pump?;
            let from = frame.feet - pivot;
            let faces = place.to_local(place.position + body.rotation * Vec3::NEG_Z);
            let is_there = life.is_alive()
                && carried.get(slot.0).is_none()
                && STANDS.contains(&from.x.abs())
                && from.z.abs() < ASIDE
                && -faces.x * from.x.signum() > 0.6;
            let has_pump = (pumps.iter()).any(|(kind, at)| {
                *kind == PropKind::Pump
                    && train::is_seated(place.kind, *kind, place.to_local(at.translation))
            });
            (is_there && has_pump).then(|| {
                let beam = Quat::from_rotation_z(turned(dressed.rolled).1);
                // Its right is the car's, facing the front, and its left facing the rear.
                [-1.0, 1.0].map(|side| {
                    let across = HOLDS * side * from.x.signum();
                    let handle = Vec3::new(HANDLES * from.x.signum(), 0.0, across);
                    place.to_world(pivot + beam * handle)
                })
            })
        });
        let grips = grips.map(Grips);
        if grips.as_ref() != was {
            match grips {
                Some(grips) => commands.entity(player).insert(grips),
                None => commands.entity(player).remove::<Grips>(),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_wheels_roll_without_slipping_and_its_pump_rocks_with_them() {
        let (wheels, beam) = turned(core::f32::consts::TAU * WHEEL);
        assert!((wheels + core::f32::consts::TAU).abs() < 1e-5, "{wheels}");
        assert!(beam.abs() < 1e-5, "half a turn of its crank: level, {beam}");
        let widest = (0..200).map(|step| turned(step as f32 * 0.1).1);
        assert!((widest.fold(0.0, f32::max) - ROCKS).abs() < 0.01);
        assert_eq!(turned(0.0), (0.0, 0.0));
    }

    #[test]
    fn the_blocks_stay_upright_however_far_the_axle_has_rolled() {
        for step in 0..32 {
            let (yaw, rolled) = (step as f32 * 0.7, step as f32 * 0.4);
            let axle = Quat::from_rotation_y(yaw)
                * Quat::from_rotation_x(FRAC_PI_2)
                * Quat::from_rotation_y(rolled);
            let blocks = axle * upright(axle);
            assert!((blocks * Vec3::Y).distance(Vec3::Y) < 1e-4, "{step}");
            let along_the_pin = (blocks * Vec3::Z).dot(axle * Vec3::Y);
            assert!((along_the_pin - 1.0).abs() < 1e-4, "{step}");
        }
    }
}
