//! The bodies the dead leave: ragdolls of props held together by joints. They stay until there
//! are too many of them ([`MAX_BODIES`]): then the oldest goes.

use crate::players::PlayerActionSystems;
use crate::props::PropSpawn;
use avian3d::prelude::{
    AngularInertia, CollisionLayers, JointCollisionDisabled, JointDamping, RevoluteJoint,
    SleepBody, Sleeping, SphericalJoint,
};
use bevy::ecs::system::SystemParam;
use bevy::math::Isometry3d;
use bevy::prelude::*;
use std::collections::BTreeSet;
use sukid_shared::items::Salvage;
use sukid_shared::life::Life;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{PlayerId, Position};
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
/// The most bodies left in the world. Each is a dozen simulated, replicated props and a skinned
/// character on every client: kept forever, they made both the server and the clients slower the
/// longer a game went on (creatures come back every half minute).
const MAX_BODIES: usize = 24;

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(
        FixedUpdate,
        (settle_bodies, clear_old_bodies).in_set(PlayerActionSystems),
    );
}

/// Marks the joints of a body, with its id: they go with it.
#[derive(Component, Debug)]
struct JointOf(u32);

/// The bodies in the world, by their id.
#[derive(SystemParam)]
pub(crate) struct Bodies<'w, 's> {
    parts: Query<
        'w,
        's,
        (
            Entity,
            &'static Corpse,
            &'static PropKind,
            &'static Position,
        ),
    >,
    joints: Query<'w, 's, (Entity, &'static JointOf)>,
}

impl Bodies<'_, '_> {
    /// Where the body `id` is: its root part.
    pub fn root(&self, id: u32) -> Option<Vec3> {
        self.parts
            .iter()
            .find(|(_, corpse, kind, _)| {
                corpse.id == id && **kind == PropKind::Body(corpse.of.skeleton().root())
            })
            .map(|(.., position)| position.0)
    }

    /// Which body `part` is of.
    pub fn of(&self, part: Entity) -> Option<u32> {
        self.parts.get(part).ok().map(|(_, corpse, ..)| corpse.id)
    }

    /// Where a player really is: its body, if it's downed, which may have been carried far from
    /// `feet`, where it fell.
    pub fn whereabouts(&self, life: &Life, feet: Vec3) -> Vec3 {
        life.down()
            .and_then(|down| self.root(down.corpse))
            .unwrap_or(feet)
    }

    /// Takes the body `id` out of the world.
    pub fn take_away(&self, id: u32, commands: &mut Commands) {
        let parts = (self.parts.iter())
            .filter(|(_, corpse, ..)| corpse.id == id)
            .map(|(entity, ..)| entity);
        let joints = (self.joints.iter())
            .filter(|(_, joint)| joint.0 == id)
            .map(|(entity, _)| entity);
        for entity in parts.chain(joints) {
            commands.entity(entity).despawn();
        }
    }
}

/// Takes the oldest bodies away once there are more than [`MAX_BODIES`] (see [`to_clear`]).
fn clear_old_bodies(
    parts: Query<(Entity, &Corpse)>,
    joints: Query<(Entity, &JointOf)>,
    players: Query<&Life, With<PlayerId>>,
    mut commands: Commands,
) {
    let bodies: BTreeSet<u32> = parts.iter().map(|(_, corpse)| corpse.id).collect();
    if bodies.len() <= MAX_BODIES {
        return;
    }
    let watched: Vec<u32> = players.iter().filter_map(Life::corpse).collect();
    let gone = to_clear(bodies, &watched);
    for (entity, corpse) in &parts {
        if gone.contains(&corpse.id) {
            commands.entity(entity).despawn();
        }
    }
    for (entity, JointOf(id)) in &joints {
        if gone.contains(id) {
            commands.entity(entity).despawn();
        }
    }
}

/// The bodies to take away, among `bodies` (their ids), to keep [`MAX_BODIES`]: the oldest, but
/// never one in `watched`, the bodies of players still dead or downed (their camera looks at it). Ids are
/// given in order (see `combat::kill`): the smallest is the oldest.
fn to_clear(bodies: BTreeSet<u32>, watched: &[u32]) -> BTreeSet<u32> {
    let excess = bodies.len().saturating_sub(MAX_BODIES);
    bodies
        .into_iter()
        .filter(|id| !watched.contains(id))
        .take(excess)
        .collect()
}

/// Where the parts of a body were when it was last checked, and how long ago, in seconds. On its
/// root part (the pelvis of a human).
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
    mut roots: Query<(Entity, &Corpse, &mut Settling), Without<Sleeping>>,
    parts: Query<(Entity, &Corpse, &Position)>,
    mut commands: Commands,
) {
    for (root, corpse, mut settling) in &mut roots {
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
            commands.queue(SleepBody(root));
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
    /// Where the dead stood, and which way it faced.
    pub feet: Vec3,
    pub facing: Quat,
    /// How fast it moved, in meters per second.
    pub velocity: Vec3,
    /// Where it was hit and how hard, in newton-seconds, if a hit killed it.
    pub push: Option<(Vec3, Vec3)>,
}

impl Fallen {
    /// Spawns the parts of the body, standing where the dead stood, and their joints.
    pub fn spawn(self, commands: &mut Commands) {
        let skeleton = self.corpse.of.skeleton();
        let parts: Vec<BodyPart> = self.corpse.of.body().collect();
        let size = self.corpse.of.size();
        let body = Isometry3d::new(self.feet, self.facing) * self.corpse.of.stance();
        let poses: Vec<Isometry3d> = parts
            .iter()
            .map(|part| body * sized(part.fallen(), size))
            .collect();
        let mass = |part: &BodyPart| part.definition().mass * size.powi(3);
        let total_mass: f32 = parts.iter().map(mass).sum();
        let hit_part = self.push.and_then(|(point, _)| {
            parts.iter().zip(&poses).min_by(|(_, a), (_, b)| {
                let distance = |pose: &Isometry3d| Vec3::from(pose.translation).distance(point);
                distance(a).total_cmp(&distance(b))
            })
        });
        let entities: Vec<Entity> = parts
            .iter()
            .zip(&poses)
            .map(|(&part, pose)| {
                let mut velocity = self.velocity;
                if let Some((_, impulse)) = self.push {
                    velocity += (impulse / total_mass).clamp_length_max(MAX_PUSH_SPEED);
                    if hit_part.is_some_and(|(hit, _)| *hit == part) {
                        let own = impulse * HIT_PART_SHARE / mass(&part);
                        velocity += own.clamp_length_max(MAX_PUSH_SPEED);
                    }
                }
                let spawn = PropSpawn {
                    orientation: pose.rotation,
                    velocity,
                    scale: size,
                    ..PropSpawn::new(PropKind::Body(part), pose.translation.into())
                };
                let mut entity =
                    commands.spawn((spawn.bundle(), self.corpse, BODY_PARTS, inertia(part, size)));
                if part == skeleton.root() {
                    entity.insert(Settling::default());
                    if self.corpse.of.parts() > 0 {
                        entity.insert(Salvage::default());
                    }
                }
                entity.id()
            })
            .collect();
        for &part in &parts {
            let Some((parent, anchor, joint)) = part.parent() else {
                continue;
            };
            let (Some(&body1), Some(&body2)) =
                (entities.get(parent.index()), entities.get(part.index()))
            else {
                continue;
            };
            // The joint's frame is the player's axes at the anchor, in the T-pose: its axes and
            // limits are given in that space (see `BodyPart::parent`).
            let frame = Isometry3d::from_translation(anchor);
            let frame1 = sized(parent.rest().inverse() * frame, size);
            let frame2 = sized(part.rest().inverse() * frame, size);
            let damping = JointDamping {
                linear: 0.0,
                angular: JOINT_DAMPING,
            };
            let mut joint_entity = commands.spawn((
                Name::new("Body joint"),
                JointOf(self.corpse.id),
                JointCollisionDisabled,
                damping,
            ));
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
fn inertia(part: BodyPart, size: f32) -> AngularInertia {
    let definition = part.definition();
    let length = definition.shape.size().max_element() * size;
    let mass = definition.mass * size.powi(3);
    AngularInertia::new(Vec3::splat(mass * length * length / 12.0))
}

/// Where a part of a body is, in a body `size` times bigger.
fn sized(place: Isometry3d, size: f32) -> Isometry3d {
    Isometry3d {
        translation: place.translation * size,
        ..place
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use avian3d::prelude::{Position as BodyPosition, Rotation as BodyRotation};
    use bevy::state::app::StatesPlugin;
    use bevy::time::TimeUpdateStrategy;
    use lightyear::prelude::PeerId;
    use sukid_shared::config::TICK_DURATION;
    use sukid_shared::map::{LoadMap, Map};
    use sukid_shared::npc::Npc;
    use sukid_shared::npc::NpcKind;
    use sukid_shared::props::PropPlugin;
    use sukid_shared::ragdoll::Remains;
    use sukid_shared::ragdoll::{HumanPart, Skeleton};

    fn simulation() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin));
        app.insert_resource(TimeUpdateStrategy::ManualDuration(TICK_DURATION));
        app.insert_resource(Time::<Fixed>::from_duration(TICK_DURATION));
        app.add_plugins((crate::physics::plugin, PropPlugin, plugin));
        // Open, flat ground: bodies fall on the floor and nothing else.
        LoadMap(Map::empty(Vec2::splat(200.0))).apply(app.world_mut());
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

    /// A body left standing after a blow collapses, stays in one piece and comes to rest, costing
    /// nothing anymore. Returns its parts.
    fn collapse(of: Remains, hit_at: f32, push: Vec3) -> Vec<(BodyPart, Isometry3d, bool)> {
        let mut app = simulation();
        let feet = Vec3::new(2.0, 0.0, 110.0);
        let fallen = Fallen {
            corpse: Corpse { id: 0, of },
            feet,
            facing: Quat::from_rotation_y(0.7),
            velocity: Vec3::new(1.0, 0.0, 0.0),
            push: Some((feet + Vec3::Y * hit_at, push)),
        };
        fallen.spawn(&mut app.world_mut().commands());
        app.world_mut().flush();
        for _ in 0..64 * 6 {
            app.update();
        }
        let parts = parts(&mut app);
        assert_eq!(parts.len(), of.skeleton().parts().len());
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
        parts
    }

    #[test]
    fn human_bodies_collapse_and_bend_their_knees_the_right_way() {
        let parts = collapse(
            Remains::Player(PeerId::Local(1)),
            1.4,
            Vec3::new(0.0, 0.0, -120.0),
        );
        let pose = |part: HumanPart| {
            parts
                .iter()
                .find(|(p, ..)| *p == BodyPart::Human(part))
                .unwrap()
                .1
        };
        // Knees bend backwards: the shins turn negatively around the thighs' X axis.
        for (thigh, shin) in [
            (HumanPart::LeftThigh, HumanPart::LeftShin),
            (HumanPart::RightThigh, HumanPart::RightShin),
        ] {
            let turned = |part: HumanPart| pose(part).rotation * part.rest().rotation.inverse();
            let (axis, angle) = (turned(thigh).inverse() * turned(shin)).to_axis_angle();
            let bend = axis.x * angle;
            assert!(bend < 0.05, "{shin:?} bends {bend} rad the wrong way");
        }
    }

    #[test]
    fn the_oldest_bodies_go_but_not_those_players_watch() {
        let count = u32::try_from(MAX_BODIES).unwrap() + 3;
        let gone = to_clear((0..count).collect(), &[0, 2]);
        assert_eq!(gone, BTreeSet::from([1, 3, 4]));
        assert!(to_clear((0..count - 3).collect(), &[]).is_empty());
    }

    #[test]
    fn animal_bodies_collapse_and_rest_too() {
        for kind in [NpcKind::Cat, NpcKind::Pigeon] {
            let of = Remains::Npc(Npc { kind, variant: 0 });
            assert_ne!(of.skeleton(), Skeleton::Human);
            collapse(of, 0.15, Vec3::new(0.0, 0.0, -2.0));
        }
    }
}
