//! How animals move: their parts posed by code, from what they do and how fast they go. Each part
//! turns around the joint it hangs from (see [`BodyPart::parent`]), as the parts of their body do
//! once dead.

use super::{NpcVisuals, Segments};
use bevy::math::{Affine3A, ops};
use bevy::prelude::*;
use bevy::transform::TransformSystems;
use core::f32::consts::TAU;
use sukid_shared::npc::{Activity, Npc, NpcKind};
use sukid_shared::ragdoll::{BodyPart, CAT_SCALE, CatPart, PigeonPart};

/// How fast postures (sitting, sleeping, flying...) take over, per second.
const POSTURE_SPEED: f32 = 6.0;
/// How fast the shown speed follows the measured one, per second.
const SPEED_SMOOTHING: f32 = 10.0;
/// How far a cat and a pigeon go in a stride, in meters.
const CAT_STRIDE: f32 = 0.45 * CAT_SCALE;
const PIGEON_STRIDE: f32 = 0.1;
/// How many times per second a pigeon beats its wings, and pecks.
const FLAPS: f32 = 9.0;
const PECKS: f32 = 3.0;
/// How much longer a pigeon's wings are spread than folded: the folded ones overlap.
const WING_SPAN: f32 = 2.4;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        PostUpdate,
        pose_animals
            .after(super::super::PresentationSystems::SyncTransforms)
            .before(TransformSystems::Propagate),
    );
}

/// How an animal is shown moving.
#[derive(Component, Debug, Default)]
struct Gait {
    last: Option<Vec3>,
    /// On the ground, in meters per second.
    speed: f32,
    /// Runs through the strides, in radians.
    stride: f32,
    /// Runs while it's alive, in seconds.
    clock: f32,
    /// How much each posture holds, from 0 to 1.
    sit: f32,
    sleep: f32,
    run: f32,
    fly: f32,
    peck: f32,
}

/// How a part is posed, relative to its rest pose: turned around its joint, and stretched along
/// its rest `Y` axis from it.
#[derive(Clone, Copy, Debug)]
struct Joint {
    turn: Quat,
    stretch: f32,
    offset: Vec3,
}

impl Default for Joint {
    fn default() -> Self {
        Self {
            turn: Quat::IDENTITY,
            stretch: 1.0,
            offset: Vec3::ZERO,
        }
    }
}

impl Joint {
    fn turned(turn: Quat) -> Self {
        Self { turn, ..default() }
    }
}

/// The whole body, turned around `pivot` and moved by `offset`.
#[derive(Clone, Copy, Debug)]
struct Posture {
    pivot: Vec3,
    turn: Quat,
    offset: Vec3,
}

fn pose_animals(
    time: Res<Time>,
    mut animals: Query<
        (
            &Npc,
            &Activity,
            &Transform,
            &Segments,
            Option<&mut Gait>,
            Entity,
        ),
        With<NpcVisuals>,
    >,
    mut transforms: Query<&mut Transform, Without<NpcVisuals>>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    for (npc, activity, transform, segments, gait, entity) in &mut animals {
        let Some(mut gait) = gait else {
            commands.entity(entity).insert(Gait::default());
            continue;
        };
        gait.advance(npc.kind, *activity, transform.translation, dt);
        let (posture, joints): (Posture, fn(&Gait, BodyPart) -> Joint) = match npc.kind {
            NpcKind::Cat => (cat_posture(&gait), cat_joint),
            NpcKind::Pigeon => (pigeon_posture(&gait), pigeon_joint),
            NpcKind::Zombie | NpcKind::Listener | NpcKind::Frost => continue,
        };
        let body = Affine3A::from_translation(posture.offset + posture.pivot)
            * Affine3A::from_quat(posture.turn)
            * Affine3A::from_translation(-posture.pivot);
        for &(part, segment) in &segments.0 {
            let rest = part.rest();
            let rest = Affine3A::from_rotation_translation(rest.rotation, rest.translation.into());
            let posed = match part.parent() {
                None => body * rest,
                Some((_, anchor, _)) => {
                    let joint = joints(&gait, part);
                    // Stretched along the part's own length, at rest.
                    let along = rest.transform_vector3(Vec3::Y).normalize_or(Vec3::Y);
                    let stretch = Affine3A::from_mat3(
                        Mat3::IDENTITY
                            + Mat3::from_cols(along * along.x, along * along.y, along * along.z)
                                * (joint.stretch - 1.0),
                    );
                    body * Affine3A::from_translation(anchor + joint.offset)
                        * Affine3A::from_quat(joint.turn)
                        * stretch
                        * Affine3A::from_translation(-anchor)
                        * rest
                }
            };
            if let Ok(mut transform) = transforms.get_mut(segment) {
                transform.set_if_neq(Transform::from_matrix(posed.into()));
            }
        }
    }
}

impl Gait {
    fn advance(&mut self, kind: NpcKind, activity: Activity, position: Vec3, dt: f32) {
        let moved = self
            .last
            .map_or(0.0, |last| (position - last).xz().length());
        self.last = Some(position);
        let measured = moved / dt;
        self.speed += (measured - self.speed) * (1.0 - ops::exp(-SPEED_SMOOTHING * dt));
        let stride = match kind {
            NpcKind::Pigeon => PIGEON_STRIDE,
            _ => CAT_STRIDE,
        };
        self.stride = (self.stride + self.speed * dt * TAU / stride) % TAU;
        self.clock += dt;
        let blend = 1.0 - ops::exp(-POSTURE_SPEED * dt);
        let towards = |weight: &mut f32, on: bool| {
            *weight += (f32::from(u8::from(on)) - *weight) * blend;
        };
        // An idle cat sits.
        towards(
            &mut self.sit,
            kind == NpcKind::Cat && activity == Activity::Idle,
        );
        towards(&mut self.sleep, activity == Activity::Sleep);
        towards(&mut self.run, activity == Activity::Run);
        towards(&mut self.fly, activity == Activity::Fly);
        towards(&mut self.peck, activity == Activity::Peck);
    }

    /// How much the legs swing, from 0 (still) to 1 (full stride).
    fn walking(&self, full_speed: f32) -> f32 {
        (self.speed / full_speed).clamp(0.0, 1.0)
    }
}

fn cat_posture(gait: &Gait) -> Posture {
    // Sitting tips the body up around the hips; sleeping lays it down, rolled on a side.
    let breathing = 0.004 * ops::sin(gait.clock * 2.2) * gait.sleep;
    let bob = 0.012 * ops::abs(ops::sin(gait.stride)) * gait.walking(1.0);
    Posture {
        pivot: Vec3::new(0.0, 0.14, 0.12) * CAT_SCALE,
        turn: Quat::from_rotation_x(0.55 * gait.sit) * Quat::from_rotation_z(0.3 * gait.sleep),
        offset: Vec3::Y * (-0.03 * gait.sit - 0.1 * gait.sleep + breathing + bob) * CAT_SCALE,
    }
}

fn cat_joint(gait: &Gait, part: BodyPart) -> Joint {
    let BodyPart::Cat(part) = part else {
        return Joint::default();
    };
    let swing = (0.5 + 0.4 * gait.run) * gait.walking(1.0);
    let still = 1.0 - gait.sleep;
    match part {
        CatPart::Trunk => Joint::default(),
        CatPart::Head => {
            // Looking around while sitting, resting on the paws while asleep.
            let look = 0.45 * ops::sin(gait.clock * 0.37) * gait.sit * still;
            Joint::turned(
                Quat::from_rotation_y(look + 0.6 * gait.sleep)
                    * Quat::from_rotation_x(-0.45 * gait.sit - 0.5 * gait.sleep),
            )
        }
        CatPart::FrontLeftLeg
        | CatPart::FrontRightLeg
        | CatPart::HindLeftLeg
        | CatPart::HindRightLeg => {
            let front = matches!(part, CatPart::FrontLeftLeg | CatPart::FrontRightLeg);
            // A trot: each leg in step with the opposite one.
            let diagonal = matches!(part, CatPart::FrontLeftLeg | CatPart::HindRightLeg);
            let phase = gait.stride + if diagonal { 0.0 } else { core::f32::consts::PI };
            let stride = swing * ops::sin(phase);
            // Front legs stay upright under a sitting body; hind ones fold forward under it.
            // Asleep, all of them tuck under the body.
            let posture = if front {
                -0.55 * gait.sit + 1.4 * gait.sleep
            } else {
                1.3 * gait.sit + 1.2 * gait.sleep
            };
            Joint::turned(Quat::from_rotation_x(stride + posture))
        }
        CatPart::Tail => {
            // Swaying while still, straight back while running, curled round while asleep.
            let sway = 0.35 * ops::sin(gait.clock * 1.6) * (1.0 - gait.run) * still;
            Joint::turned(
                Quat::from_rotation_y(sway + 1.6 * gait.sleep)
                    * Quat::from_rotation_x(-0.7 * gait.run - 0.6 * gait.sleep + 0.5 * gait.sit),
            )
        }
    }
}

fn pigeon_posture(gait: &Gait) -> Posture {
    let sway = 0.06 * ops::sin(gait.stride) * gait.walking(0.3);
    Posture {
        pivot: Vec3::new(0.0, 0.03, 0.0),
        // Leaning forward to peck and to fly.
        turn: Quat::from_rotation_x(-0.25 * gait.peck - 0.2 * gait.fly)
            * Quat::from_rotation_z(sway),
        offset: Vec3::ZERO,
    }
}

fn pigeon_joint(gait: &Gait, part: BodyPart) -> Joint {
    let BodyPart::Pigeon(part) = part else {
        return Joint::default();
    };
    match part {
        PigeonPart::Trunk => Joint::default(),
        PigeonPart::Head => {
            // Walking, the head thrusts forward and holds, step after step.
            let thrust = ops::sin(gait.stride).max(0.0) * gait.walking(0.3);
            // Pecking, it dips down to the ground and back, quickly.
            let peck = ops::sin(gait.clock * PECKS * TAU).max(0.0) * gait.peck;
            // Looking around in jerks.
            let jerk = ops::sin((gait.clock * 1.5).floor() * 2.1) * 0.5 * (1.0 - gait.fly);
            Joint {
                turn: Quat::from_rotation_y(jerk) * Quat::from_rotation_x(-1.1 * peck),
                offset: Vec3::NEG_Z * 0.025 * thrust,
                ..default()
            }
        }
        PigeonPart::LeftWing | PigeonPart::RightWing => {
            let side = if part == PigeonPart::LeftWing {
                -1.0
            } else {
                1.0
            };
            let beat = 0.5 + 0.5 * ops::sin(gait.clock * FLAPS * TAU);
            let spread = gait.fly * (0.6 + 1.1 * beat);
            Joint {
                turn: Quat::from_rotation_z(side * spread),
                stretch: 1.0 + (WING_SPAN - 1.0) * gait.fly,
                offset: Vec3::ZERO,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn postures_follow_what_animals_do() {
        let mut gait = Gait::default();
        for _ in 0..120 {
            gait.advance(NpcKind::Cat, Activity::Sleep, Vec3::ZERO, 1.0 / 60.0);
        }
        assert!(gait.sleep > 0.99 && gait.sit < 0.01, "{gait:?}");
        let mut gait = Gait::default();
        for frame in 0..120 {
            let position = Vec3::X * frame as f32 * 6.0 / 60.0;
            gait.advance(NpcKind::Pigeon, Activity::Fly, position, 1.0 / 60.0);
        }
        assert!(
            gait.fly > 0.99 && (gait.speed - 6.0).abs() < 0.1,
            "{gait:?}"
        );
        // Spread wings span further out than folded ones.
        let wing = BodyPart::Pigeon(PigeonPart::RightWing);
        let joint = pigeon_joint(&gait, wing);
        assert!(joint.stretch > 2.0);
        let folded = pigeon_joint(&Gait::default(), wing);
        assert_eq!(folded.turn, Quat::IDENTITY);
    }
}
