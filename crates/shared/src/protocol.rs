//! The network protocol: what the server replicates to the clients, and what the clients send.
//!
//! The server is the only authority. Clients never replicate anything: the only way they can act
//! on the world is by sending a [`PlayerInput`] every tick, which the server validates and applies.

use bevy::curve::{Curve, Ease, FunctionCurve, Interval};
use bevy::ecs::entity::MapEntities;
use bevy::math::ops;
use bevy::prelude::*;
use core::f32::consts::{PI, TAU};
use lightyear::prelude::*;
use serde::{Deserialize, Serialize};

/// Registers every networked type. Must be added identically on the client and the server.
pub struct ProtocolPlugin;

impl Plugin for ProtocolPlugin {
    fn build(&self, app: &mut App) {
        // Client -> server: inputs, sent every tick with redundancy to survive packet loss.
        app.add_plugins(lightyear::prelude::input::native::InputPlugin::<PlayerInput>::default());

        // Server -> clients. The owning client predicts its player (rolling back when the server
        // disagrees, with a smoothed visual correction); other clients interpolate between updates.
        app.component::<PlayerId>().replicate_once();
        app.component::<Position>()
            .replicate()
            .predict()
            .with_rollback_condition(Position::should_rollback)
            .add_linear_interpolation()
            .add_correction();
        app.component::<Heading>()
            .replicate()
            .predict()
            .with_rollback_condition(Heading::should_rollback)
            .add_linear_interpolation()
            .add_correction();
    }
}

/// Identifies the client controlling a player entity (its id is assigned by the server).
#[derive(Component, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
pub struct PlayerId(pub PeerId);

/// Where an entity stands on the arena floor, in meters.
#[derive(
    Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Reflect, Deref, DerefMut,
)]
pub struct Position(pub Vec3);

impl Position {
    /// Predicted and authoritative positions closer than this are considered identical, so that
    /// floating-point noise between platforms never triggers a rollback.
    const TOLERANCE: f32 = 1e-3;

    fn should_rollback(confirmed: &Self, predicted: &Self) -> bool {
        confirmed.distance_squared(predicted.0) > Self::TOLERANCE * Self::TOLERANCE
    }
}

impl Ease for Position {
    fn interpolating_curve_unbounded(start: Self, end: Self) -> impl Curve<Self> {
        FunctionCurve::new(Interval::EVERYWHERE, move |t| Self(start.lerp(end.0, t)))
    }
}

impl Diffable for Position {
    fn base_value() -> Self {
        Self::default()
    }

    fn diff(&self, new: &Self) -> Self {
        Self(new.0 - self.0)
    }

    fn apply_diff(&mut self, delta: &Self) {
        self.0 += delta.0;
    }
}

/// Which way an entity faces: a rotation around the vertical axis, in radians, kept in `[-π, π)`.
///
/// `0` faces Bevy's forward direction (`-Z`).
#[derive(
    Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Reflect, Deref, DerefMut,
)]
pub struct Heading(pub f32);

impl Heading {
    const TOLERANCE: f32 = 1e-3;

    /// Creates a heading from any angle in radians.
    pub fn new(radians: f32) -> Self {
        Self(wrap_angle(radians))
    }

    /// The heading that faces `direction`, a vector on the ground plane (`x`, `z`).
    pub fn facing(direction: Vec2) -> Self {
        Self::new(ops::atan2(-direction.x, -direction.y))
    }

    /// Turns towards `target` along the shortest arc, by at most `max_delta` radians.
    pub fn rotated_towards(self, target: Self, max_delta: f32) -> Self {
        let delta = wrap_angle(target.0 - self.0);
        if delta.abs() <= max_delta {
            target
        } else {
            Self::new(self.0 + max_delta.copysign(delta))
        }
    }

    /// The world-space rotation corresponding to this heading.
    pub fn to_quat(self) -> Quat {
        Quat::from_rotation_y(self.0)
    }

    fn should_rollback(confirmed: &Self, predicted: &Self) -> bool {
        wrap_angle(confirmed.0 - predicted.0).abs() > Self::TOLERANCE
    }
}

impl Ease for Heading {
    fn interpolating_curve_unbounded(start: Self, end: Self) -> impl Curve<Self> {
        // Interpolate along the shortest arc, so that turning across ±π doesn't spin the long way.
        let delta = wrap_angle(end.0 - start.0);
        FunctionCurve::new(Interval::EVERYWHERE, move |t| Self::new(start.0 + delta * t))
    }
}

impl Diffable for Heading {
    fn base_value() -> Self {
        Self::default()
    }

    fn diff(&self, new: &Self) -> Self {
        Self::new(new.0 - self.0)
    }

    fn apply_diff(&mut self, delta: &Self) {
        *self = Self::new(self.0 + delta.0);
    }
}

/// Wraps an angle into `[-π, π)`.
fn wrap_angle(radians: f32) -> f32 {
    (radians + PI).rem_euclid(TAU) - PI
}

/// What a player wants to do during one tick. This is the only data clients send to the server.
///
/// The movement intent is a world-space direction on the ground plane, quantized to one byte per
/// axis. Besides being compact (and therefore cheap to send redundantly every tick), integers make
/// non-finite values unrepresentable, and [`PlayerInput::direction`] clamps the decoded vector to
/// the unit disc: no input, however crafted, can move a player faster than allowed.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Reflect)]
pub struct PlayerInput {
    move_x: i8,
    move_z: i8,
}

impl PlayerInput {
    const SCALE: f32 = i8::MAX as f32;

    /// Encodes a movement direction on the ground plane (`x`, `z`), clamped to a length of 1.
    pub fn from_direction(direction: Vec2) -> Self {
        let scaled = direction.clamp_length_max(1.0) * Self::SCALE;
        // `as` saturates and maps NaN to 0, so this never panics or wraps.
        Self {
            move_x: scaled.x.round() as i8,
            move_z: scaled.y.round() as i8,
        }
    }

    /// The requested movement direction (`x`, `z`), with a length of at most 1.
    pub fn direction(self) -> Vec2 {
        (Vec2::new(self.move_x.into(), self.move_z.into()) / Self::SCALE).clamp_length_max(1.0)
    }
}

// Inputs must support entity mapping; this one doesn't reference any entity.
impl MapEntities for PlayerInput {
    fn map_entities<E: EntityMapper>(&mut self, _entity_mapper: &mut E) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_round_trips_directions() {
        for direction in [Vec2::ZERO, Vec2::X, Vec2::NEG_Y, Vec2::new(0.6, -0.8)] {
            let decoded = PlayerInput::from_direction(direction).direction();
            assert!(decoded.distance(direction) < 0.01, "{direction} -> {decoded}");
        }
    }

    #[test]
    fn input_can_never_exceed_unit_length() {
        // Saturated diagonal: what a malicious client could send.
        let crafted = PlayerInput {
            move_x: i8::MIN,
            move_z: i8::MIN,
        };
        assert!(crafted.direction().length() <= 1.0 + f32::EPSILON);
        assert!(PlayerInput::from_direction(Vec2::splat(1e9)).direction().length() <= 1.0 + 1e-6);
        assert_eq!(PlayerInput::from_direction(Vec2::NAN), PlayerInput::default());
    }

    #[test]
    fn heading_faces_movement_direction() {
        for direction in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y, Vec2::new(1.0, 1.0)] {
            let forward = Heading::facing(direction).to_quat() * Vec3::NEG_Z;
            let expected = direction.normalize();
            let forward_on_ground = Vec2::new(forward.x, forward.z);
            assert!(forward_on_ground.distance(expected) < 1e-5, "{direction}: {forward}");
        }
    }

    #[test]
    fn heading_rotates_along_shortest_arc() {
        let start = Heading::new(PI - 0.1);
        let target = Heading::new(-PI + 0.1);
        // The short way crosses ±π: 0.2 rad.
        assert_eq!(start.rotated_towards(target, 0.5), target);
        let halfway = start.rotated_towards(target, 0.1);
        assert!(wrap_angle(halfway.0 - PI).abs() < 1e-5);
    }

    #[test]
    fn heading_interpolation_crosses_pi() {
        let curve = Heading::interpolating_curve_unbounded(Heading::new(3.0), Heading::new(-3.0));
        let midpoint = curve.sample_unchecked(0.5);
        assert!(wrap_angle(midpoint.0 - PI).abs() < 1e-5, "{midpoint:?}");
    }

    #[test]
    fn rollback_ignores_float_noise() {
        let a = Position(Vec3::new(1.0, 0.0, 2.0));
        let b = Position(a.0 + Vec3::splat(1e-5));
        assert!(!Position::should_rollback(&a, &b));
        assert!(Position::should_rollback(&a, &Position(a.0 + Vec3::X)));
        assert!(!Heading::should_rollback(&Heading::new(PI - 1e-5), &Heading::new(-PI)));
    }
}
