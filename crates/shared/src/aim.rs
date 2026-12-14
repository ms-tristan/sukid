//! Where players aim, as sent in their inputs.

use crate::protocol::Heading;
use bevy::math::ops;
use bevy::prelude::*;
use core::f32::consts::{FRAC_PI_2, TAU};
use serde::{Deserialize, Serialize};

/// The direction a player aims at, from its eyes (see [`crate::player::eye_position`]).
///
/// It takes 4 bytes, precise to about 6 mm at 60 m. As with the rest of the inputs, integers make
/// non-finite values unrepresentable: any 4 bytes decode to a valid unit direction.
///
/// It's independent of the client's camera: the client aims from the player's eyes at whatever is
/// under its crosshair, so the server neither knows nor trusts where the camera is.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Reflect)]
// Fixed-size bytes: varints would take up to 6 bytes for these two values.
#[serde(from = "[u8; 4]", into = "[u8; 4]")]
pub struct Aim {
    /// Fraction of a turn around the vertical axis; `0` is Bevy's forward direction (`-Z`).
    yaw: u16,
    /// Fraction of a quarter turn above (positive) or below the horizon.
    pitch: i16,
}

impl Aim {
    const YAW_STEPS: f32 = 65_536.0;
    const PITCH_STEPS: f32 = i16::MAX as f32;

    /// Encodes a direction of any length. Directions that aren't one (zero, NaN...) aim forward.
    pub fn from_direction(direction: Vec3) -> Self {
        let Some(direction) = direction.try_normalize() else {
            return Self::default();
        };
        let yaw = ops::atan2(-direction.x, -direction.z).rem_euclid(TAU) / TAU;
        let pitch = ops::asin(direction.y.clamp(-1.0, 1.0)) / FRAC_PI_2;
        Self {
            // A full turn wraps around to 0.
            yaw: (yaw * Self::YAW_STEPS).round() as u32 as u16,
            pitch: (pitch * Self::PITCH_STEPS).round() as i16,
        }
    }

    /// The direction aimed at, of unit length.
    pub fn direction(self) -> Vec3 {
        let (sin_yaw, cos_yaw) = ops::sin_cos(self.yaw_radians());
        let pitch = (f32::from(self.pitch) / Self::PITCH_STEPS).clamp(-1.0, 1.0) * FRAC_PI_2;
        let (sin_pitch, cos_pitch) = ops::sin_cos(pitch);
        Vec3::new(-sin_yaw * cos_pitch, sin_pitch, -cos_yaw * cos_pitch).normalize()
    }

    /// The heading of a body facing the aimed direction.
    pub fn heading(self) -> Heading {
        Heading::new(self.yaw_radians())
    }

    fn yaw_radians(self) -> f32 {
        f32::from(self.yaw) / Self::YAW_STEPS * TAU
    }
}

/// Where a player aims while it aims or uses something, for everyone to see its arms follow.
///
/// The server sets it from the player's inputs, as the owner does in its prediction: it's `None`
/// the rest of the time, and only changes (and so is only sent) while the player aims.
#[derive(
    Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect, Deref,
)]
pub struct Aiming(pub Option<Aim>);

impl Aiming {
    /// Others see the aim turn smoothly between two updates, and start or stop aiming at once.
    pub(crate) fn interpolate(start: Self, end: Self, t: f32) -> Self {
        match (start.0, end.0) {
            (Some(from), Some(to)) => {
                // Aims are directions: the length of the blend doesn't matter.
                let direction = from.direction().lerp(to.direction(), t);
                Self(Some(Aim::from_direction(direction)))
            }
            _ if t < 1.0 => start,
            _ => end,
        }
    }
}

/// How far up or down a player looks, for everyone to see its head follow. Its heading already
/// says which way it faces: players face where they look (see [`crate::player::step`]).
///
/// One byte, a fraction of a quarter turn above (positive) or below the horizon: precise to less
/// than a degree, and only sent when it changes.
#[derive(
    Component, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect,
)]
pub struct Gaze(i8);

impl Gaze {
    const STEPS: f32 = i8::MAX as f32;

    /// How far up or down `aim` looks.
    pub fn of(aim: Aim) -> Self {
        let fraction = f32::from(aim.pitch) / Aim::PITCH_STEPS;
        Self((fraction.clamp(-1.0, 1.0) * Self::STEPS).round() as i8)
    }

    /// How far up (positive) or down the player looks, in radians.
    pub fn pitch(self) -> f32 {
        (f32::from(self.0) / Self::STEPS).clamp(-1.0, 1.0) * FRAC_PI_2
    }

    /// Others see the head turn smoothly between two updates.
    pub(crate) fn interpolate(start: Self, end: Self, t: f32) -> Self {
        let pitch = f32::from(start.0) + (f32::from(end.0) - f32::from(start.0)) * t;
        Self(pitch.round() as i8)
    }
}

impl From<[u8; 4]> for Aim {
    fn from([yaw_low, yaw_high, pitch_low, pitch_high]: [u8; 4]) -> Self {
        Self {
            yaw: u16::from_le_bytes([yaw_low, yaw_high]),
            pitch: i16::from_le_bytes([pitch_low, pitch_high]),
        }
    }
}

impl From<Aim> for [u8; 4] {
    fn from(aim: Aim) -> Self {
        let [yaw_low, yaw_high] = aim.yaw.to_le_bytes();
        let [pitch_low, pitch_high] = aim.pitch.to_le_bytes();
        [yaw_low, yaw_high, pitch_low, pitch_high]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directions_round_trip() {
        for direction in [
            Vec3::X,
            Vec3::NEG_X,
            Vec3::Z,
            Vec3::NEG_Z,
            Vec3::Y,
            Vec3::NEG_Y,
            Vec3::new(1.0, -0.4, 2.0),
            Vec3::new(-0.001, 0.8, -3.0),
        ] {
            let decoded = Aim::from_direction(direction).direction();
            let expected = direction.normalize();
            assert!(decoded.distance(expected) < 2e-4, "{expected} -> {decoded}");
        }
    }

    #[test]
    fn invalid_directions_aim_forward() {
        for direction in [Vec3::ZERO, Vec3::NAN, Vec3::INFINITY] {
            assert_eq!(Aim::from_direction(direction), Aim::default());
        }
        assert!(Aim::default().direction().distance(Vec3::NEG_Z) < 1e-6);
    }

    #[test]
    fn any_bytes_decode_to_a_unit_direction() {
        for bytes in [
            [0; 4],
            [0xff; 4],
            [0xff, 0xff, 0x00, 0x80],
            [0x12, 0x34, 0xff, 0x7f],
        ] {
            let aim: Aim = postcard::from_bytes(&bytes).unwrap();
            let direction = aim.direction();
            assert!((direction.length() - 1.0).abs() < 1e-5, "{direction}");
            assert_eq!(postcard::to_stdvec(&aim).unwrap(), bytes);
        }
    }

    #[test]
    fn aiming_turns_smoothly_and_starts_at_once() {
        let left = Aiming(Some(Aim::from_direction(Vec3::NEG_X)));
        let ahead = Aiming(Some(Aim::from_direction(Vec3::NEG_Z)));
        let halfway = Aiming::interpolate(left, ahead, 0.5).0.unwrap().direction();
        let expected = Vec3::new(-1.0, 0.0, -1.0).normalize();
        assert!(halfway.distance(expected) < 1e-3, "{halfway}");
        assert_eq!(Aiming::interpolate(Aiming(None), ahead, 0.9), Aiming(None));
        assert_eq!(Aiming::interpolate(Aiming(None), ahead, 1.0), ahead);
    }

    #[test]
    fn gazes_say_how_far_up_or_down_players_look_in_a_byte() {
        for y in [-1.0, -0.5, 0.0, 0.3, 1.0] {
            let direction = Vec3::new(0.2, y, -1.0);
            let expected = ops::asin(direction.normalize().y);
            let pitch = Gaze::of(Aim::from_direction(direction)).pitch();
            assert!((pitch - expected).abs() < 0.01, "{expected} -> {pitch}");
        }
        assert_eq!(
            Gaze::of(Aim::from_direction(Vec3::NEG_Y)).pitch(),
            -FRAC_PI_2
        );
        assert_eq!(postcard::to_stdvec(&Gaze(-5)).unwrap().len(), 1);
        // Any byte decodes to a pitch between straight down and straight up.
        assert_eq!(Gaze(i8::MIN).pitch(), -FRAC_PI_2);
        let halfway = Gaze::interpolate(Gaze(-10), Gaze(30), 0.5);
        assert_eq!(halfway, Gaze(10));
    }

    #[test]
    fn headings_face_the_aim() {
        let direction = Vec3::new(2.0, 0.5, 1.0);
        let forward = Aim::from_direction(direction).heading().to_quat() * Vec3::NEG_Z;
        let expected = Vec3::new(2.0, 0.0, 1.0).normalize();
        assert!(forward.distance(expected) < 2e-4, "{forward}");
    }
}
