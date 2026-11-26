//! The bodies dead players leave: ragdolls of props held together by joints, there for good.

use crate::players::PlayerActionSystems;
use crate::props::PropSpawn;
use avian3d::prelude::{
    AngularInertia, CollisionLayers, JointCollisionDisabled, JointDamping, RevoluteJoint,
    SleepBody, Sleeping, SphericalJoint,
};
use bevy::math::Isometry3d;
use bevy::prelude::*;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::Position;
use sukid_shared::ragdoll::{BodyJoint, BodyPart, Corpse};

/// The part of a body that takes a hit gets this much of its push on its own: the body folds
/// around the blow instead of flying off in one piece.
const HIT_PART_SHARE: f32 = 0.3;
/// A push never adds more than this to the speed of a body, or of its part, in meters per second.
const MAX_PUSH_SPEED: f32 = 6.0;
/// Joints lose some of their spin: bodies settle instead of flailing.
const JOINT_DAMPING: f32 = 1.5;
/// The collision layer of the parts of bodies. They don't collide with one another: the parts of
/// a body overlap where they meet, and their contacts would fight the joints forever.
const BODY_LAYER: u32 = 1 << 8;
const BODY_PARTS: CollisionLayers = CollisionLayers::from_bits(BODY_LAYER, !BODY_LAYER);
/// A body none of whose parts moved more than [`SETTLE_DISTANCE`] meters in [`SETTLE_TIME`]
/// seconds is put to sleep.
const SETTLE_DISTANCE: f32 = 0.06;
const SETTLE_TIME: f32 = 0.75;

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(FixedUpdate, settle_bodies.in_set(PlayerActionSystems));
}

/// Where the parts of a body were when it was last checked, and how long ago, in seconds. On its
/// pelvis.
#[derive(Component, Default, Debug)]
struct Settling {
    elapsed: f32,
    parts: Vec<(Entity, Vec3)>,
}

/// Puts bodies that have stopped to sleep, so that they cost neither simulation nor bandwidth.
///
/// The joints and the contacts of a body lying on the ground never quite agree: left alone, it
/// keeps trembling and creeping by a few centimeters per second, and never sleeps on its own. So
/// it's judged by how far it goes, not by how fast it trembles. Anything pushing it (a player, a
/// hit, a grab, another prop) wakes it up again.
fn settle_bodies(
    time: Res<Time<Fixed>>,
    mut pelvises: Query<(Entity, &Corpse, &mut Settling), Without<Sleeping>>,
    parts: Query<(Entity, &Corpse, &Position)>,
    mut commands: Commands,
) {
    for (pelvis, corpse, mut settling) in &mut pelvises {
        settling.elapsed += time.delta_secs();
        if settling.elapsed < SETTLE_TIME {
            continue;
        }
        let now: Vec<(Entity, Vec3)> = parts
            .iter()
            .filter(|(_, part, _)| part.id == corpse.id)
            .map(|(entity, _, position)| (entity, position.0))
            .collect();
        let still = !settling.parts.is_empty()
            && now.iter().all(|(entity, position)| {
                settling.parts.iter().any(|(before, was)| {
                    before == entity && was.distance(*position) < SETTLE_DISTANCE
                })
            });
        if still {
            commands.queue(SleepBody(pelvis));
        }
        *settling = Settling {
            elapsed: 0.0,
            parts: now,
        };
    }
}

/// A body to leave in the world.
pub(crate) struct Fallen {
    pub corpse: Corpse,
    /// Where the player stood, and which way it faced.
    pub feet: Vec3,
    pub facing: Quat,
    /// How fast the player moved, in meters per second.
    pub velocity: Vec3,
    /// Where it was hit and how hard, in newton-seconds, if a hit killed it.
    pub push: Option<(Vec3, Vec3)>,
}

impl Fallen {
    /// Spawns the parts of the body, standing where the player stood, and their joints.
    pub fn spawn(self, commands: &mut Commands) {
        let body = Isometry3d::new(self.feet, self.facing);
        let poses = BodyPart::ALL.map(|part| body * part.fallen());
        let total_mass: f32 = BodyPart::ALL
            .iter()
            .map(|part| part.definition().mass)
            .sum();
        let hit_part = self.push.and_then(|(point, _)| {
            BodyPart::ALL
                .into_iter()
                .zip(poses)
                .min_by(|(_, a), (_, b)| {
                    let distance = |pose: &Isometry3d| Vec3::from(pose.translation).distance(point);
                    distance(a).total_cmp(&distance(b))
                })
        });
        let entities = BodyPart::ALL.map(|part| {
            let pose = poses[index(part)];
            let mut velocity = self.velocity;
            if let Some((_, impulse)) = self.push {
                velocity += (impulse / total_mass).clamp_length_max(MAX_PUSH_SPEED);
                if hit_part.is_some_and(|(hit, _)| hit == part) {
                    let own = impulse * HIT_PART_SHARE / part.definition().mass;
                    velocity += own.clamp_length_max(MAX_PUSH_SPEED);
                }
            }
            let spawn = PropSpawn {
                orientation: pose.rotation,
                velocity,
                ..PropSpawn::new(PropKind::Body(part), pose.translation.into())
            };
            let mut entity =
                commands.spawn((spawn.bundle(), self.corpse, BODY_PARTS, inertia(part)));
            if part == BodyPart::Pelvis {
                entity.insert(Settling::default());
            }
            entity.id()
        });
        for part in BodyPart::ALL {
            let Some((parent, anchor, joint)) = part.parent() else {
                continue;
            };
            let (body1, body2) = (entities[index(parent)], entities[index(part)]);
            // The joint's frame is the player's axes at the anchor, in the T-pose: its axes and
            // limits are given in that space (see `BodyPart::parent`).
            let frame = Isometry3d::from_translation(anchor);
            let frame1 = parent.rest().inverse() * frame;
            let frame2 = part.rest().inverse() * frame;
            let damping = JointDamping {
                linear: 0.0,
                angular: JOINT_DAMPING,
            };
            let mut joint_entity =
                commands.spawn((Name::new("Body joint"), JointCollisionDisabled, damping));
            match joint {
                BodyJoint::Ball { axis, swing, twist } => joint_entity.insert(
                    SphericalJoint::new(body1, body2)
                        .with_local_frame1(frame1)
                        .with_local_frame2(frame2)
                        .with_twist_axis(axis)
                        .with_swing_limits(0.0, swing)
                        .with_twist_limits(-twist, twist),
                ),
                BodyJoint::Hinge { axis, min, max } => joint_entity.insert(
                    RevoluteJoint::new(body1, body2)
                        .with_local_frame1(frame1)
                        .with_local_frame2(frame2)
                        .with_hinge_axis(axis)
                        .with_angle_limits(min, max),
                ),
            };
        }
    }
}

/// The same resistance to turning around every axis: that of the part around its widest one.
///
/// A limb is a thin capsule, and barely resists turning around its own length: what the joints
/// correct sets it spinning that way forever. Real limbs are bones in flesh, and don't.
fn inertia(part: BodyPart) -> AngularInertia {
    let definition = part.definition();
    let length = definition.shape.size().max_element();
    AngularInertia::new(Vec3::splat(definition.mass * length * length / 12.0))
}

fn index(part: BodyPart) -> usize {
    BodyPart::ALL
        .iter()
        .position(|other| *other == part)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use avian3d::prelude::{Position as BodyPosition, Rotation as BodyRotation};
    use bevy::state::app::StatesPlugin;
    use bevy::time::TimeUpdateStrategy;
    use lightyear::prelude::PeerId;
    use sukid_shared::config::TICK_DURATION;
    use sukid_shared::props::PropPlugin;

    fn simulation() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin));
        app.insert_resource(TimeUpdateStrategy::ManualDuration(TICK_DURATION));
        app.insert_resource(Time::<Fixed>::from_duration(TICK_DURATION));
        app.add_plugins((crate::physics::plugin, PropPlugin, plugin));
        app.finish();
        app.cleanup();
        app
    }

    fn parts(app: &mut App) -> Vec<(BodyPart, Isometry3d, bool)> {
        let world = app.world_mut();
        let mut query = world.query::<(&PropKind, &BodyPosition, &BodyRotation, Has<Sleeping>)>();
        query
            .iter(world)
            .filter_map(|(kind, position, rotation, sleeping)| match kind {
                PropKind::Body(part) => {
                    Some((*part, Isometry3d::new(position.0, rotation.0), sleeping))
                }
                _ => None,
            })
            .collect()
    }

    /// A body left standing after a blow collapses, stays in one piece, bends its knees the right
    /// way and comes to rest, costing nothing anymore.
    #[test]
    fn bodies_collapse_in_one_piece_and_rest() {
        let mut app = simulation();
        let feet = Vec3::new(2.0, 0.0, 110.0);
        let fallen = Fallen {
            corpse: Corpse {
                id: 0,
                player: PeerId::Local(1),
            },
            feet,
            facing: Quat::from_rotation_y(0.7),
            velocity: Vec3::new(1.0, 0.0, 0.0),
            push: Some((feet + Vec3::Y * 1.4, Vec3::new(0.0, 0.0, -120.0))),
        };
        fallen.spawn(&mut app.world_mut().commands());
        app.world_mut().flush();
        for _ in 0..64 * 6 {
            app.update();
        }
        let parts = parts(&mut app);
        assert_eq!(parts.len(), BodyPart::ALL.len());
        let pose = |part: BodyPart| parts.iter().find(|(p, ..)| *p == part).unwrap().1;
        for &(part, isometry, sleeping) in &parts {
            let position = Vec3::from(isometry.translation);
            assert!(sleeping, "{part:?} still moves at {position}");
            assert!(
                position.y > 0.0 && position.y < 0.5,
                "{part:?} at {position}"
            );
            assert!(position.distance(feet) < 2.5, "{part:?} at {position}");
            // Every joint holds: the parts stay where they meet their parent.
            if let Some((parent, anchor, _)) = part.parent() {
                let frame = Isometry3d::from_translation(anchor);
                let on_part = pose(part) * (part.rest().inverse() * frame);
                let on_parent = pose(parent) * (parent.rest().inverse() * frame);
                let gap = Vec3::from(on_part.translation).distance(on_parent.translation.into());
                assert!(gap < 0.05, "{part:?} is {gap} m off its {parent:?}");
            }
        }
        // Knees bend backwards: the shins turn negatively around the thighs' X axis.
        for (thigh, shin) in [
            (BodyPart::LeftThigh, BodyPart::LeftShin),
            (BodyPart::RightThigh, BodyPart::RightShin),
        ] {
            let turned = |part: BodyPart| pose(part).rotation * part.rest().rotation.inverse();
            let (axis, angle) = (turned(thigh).inverse() * turned(shin)).to_axis_angle();
            let bend = axis.x * angle;
            assert!(bend < 0.05, "{shin:?} bends {bend} rad the wrong way");
        }
    }
}
