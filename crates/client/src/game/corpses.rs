//! The bodies of dead players and zombies: the character's model, its bones following the parts of
//! a ragdoll. The bodies of animals are drawn part by part (see [`super::npcs`]).
//!
//! The server simulates each body as props held together by joints (see
//! [`sukid_shared::ragdoll`]), interpolated here like any prop. The model isn't animated: each
//! frame, the bone each part stands for is put where the part is, and the bones in between (the
//! hands, the feet, the upper back) keep their place relative to their parent.
//!
//! The body of a downed player is still someone: its head turns to where the player looks, as far as
//! a neck goes. Only the drawing does: the ragdoll's head lies as it fell. The local player sees from
//! there, so its own body has no head in its view while it lies.

use super::PresentationSystems;
use super::draw_distance::DrawDistance;
use super::effects::Effects;
use super::outfits::{Outfit, Wardrobe};
use super::players::{CharacterAssets, LocalPlayer};
use super::voice::Talking;
use crate::AppState;
use crate::audio::{PlaySound, SoundEffect, distance_volume};
use bevy::math::{Affine3A, Isometry3d};
use bevy::prelude::*;
use bevy::world_serialization::{WorldAssetRoot, WorldInstanceReady};
use core::f32::consts::PI;
use std::collections::{HashMap, HashSet};
use sukid_shared::aim::Aiming;
use sukid_shared::items::Salvage;
use sukid_shared::life::Life;
use sukid_shared::player;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Orientation, Position};
use sukid_shared::ragdoll::{BodyPart, Corpse, HumanPart, Skeleton};

/// How far from straight ahead of its chest a downed player turns its head, in radians.
const NECK_REACH: f32 = 1.2;

/// The size of the head hidden from its owner: not 0, which couldn't be undone for its children.
const HIDDEN: f32 = 1e-3;
/// How much the loudest voice lifts that head, in radians.
const NOD: f32 = 0.25;

/// The bone each part of a body moves.
fn bone(part: HumanPart) -> &'static str {
    match part {
        HumanPart::Pelvis => "mixamorig:Hips",
        HumanPart::Torso => "mixamorig:Spine",
        HumanPart::Head => "mixamorig:Neck",
        HumanPart::LeftUpperArm => "mixamorig:LeftArm",
        HumanPart::LeftForearm => "mixamorig:LeftForeArm",
        HumanPart::RightUpperArm => "mixamorig:RightArm",
        HumanPart::RightForearm => "mixamorig:RightForeArm",
        HumanPart::LeftThigh => "mixamorig:LeftUpLeg",
        HumanPart::LeftShin => "mixamorig:LeftLeg",
        HumanPart::RightThigh => "mixamorig:RightUpLeg",
        HumanPart::RightShin => "mixamorig:RightLeg",
    }
}

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (spawn_models, despawn_models, strip).run_if(in_state(AppState::InGame)),
    );
    app.add_systems(
        PostUpdate,
        pose_bodies.in_set(PresentationSystems::SyncTransforms),
    );
    app.add_observer(rig_model);
}

/// The model of a body.
#[derive(Component)]
pub(super) struct CorpseModel(pub(super) Corpse);

/// Marks the pelvis whose body has a model.
#[derive(Component)]
struct Modelled;

/// The bones of a body's model, parents first, and how they follow its parts.
#[derive(Component)]
struct CorpseRig {
    /// Where the parent of the hips is, in the world: the model doesn't move.
    base: Affine3A,
    bones: Vec<RigBone>,
}

struct RigBone {
    entity: Entity,
    /// Its parent's index in the rig; the hips have none.
    parent: Option<usize>,
    /// Where it is relative to its parent in the model's T-pose.
    rest: Affine3A,
    /// The part it follows, and where it is relative to it.
    part: Option<(HumanPart, Affine3A)>,
}

/// Gives a human body a model once its pelvis is shown.
fn spawn_models(
    pelvises: Query<(Entity, &Corpse, &PropKind), (With<Transform>, Without<Modelled>)>,
    character: Res<CharacterAssets>,
    mut commands: Commands,
) {
    for (pelvis, corpse, kind) in &pelvises {
        let skeleton = corpse.of.skeleton();
        if skeleton != Skeleton::Human || *kind != PropKind::Body(skeleton.root()) {
            continue;
        }
        commands.entity(pelvis).insert(Modelled);
        commands.spawn((
            Name::new("Body"),
            CorpseModel(*corpse),
            // The model stays at the origin while its bones follow the parts.
            DrawDistance::of_size(player::HEIGHT * corpse.of.size()).measured_from_bounds(),
            WorldAssetRoot(character.scene(Outfit::of(corpse.of))),
            // At the origin, facing as players do (the model faces +Z): its T-pose is then in the
            // space the ragdoll's parts are laid out in.
            Transform::from_rotation(Quat::from_rotation_y(PI))
                .with_scale(Vec3::splat(player::SIZE * corpse.of.size())),
            Visibility::default(),
            DespawnOnExit(AppState::InGame),
        ));
    }
}

/// A body's model goes with its parts.
fn despawn_models(
    models: Query<(Entity, &CorpseModel)>,
    parts: Query<&Corpse, With<PropKind>>,
    mut commands: Commands,
) {
    let shown: HashSet<u32> = parts.iter().map(|part| part.id).collect();
    for (model, CorpseModel(corpse)) in &models {
        if !shown.contains(&corpse.id) {
            commands.entity(model).despawn();
        }
    }
}

/// A body being stripped: its works tear out bit by bit, sparking, then the part they were after.
fn strip(
    bodies: Query<(Entity, &Salvage, &Position)>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    mut last: Local<HashMap<Entity, (f32, Vec3)>>,
    mut effects: Effects,
    mut commands: Commands,
) {
    let mut heard = |at: Vec3, effect, speed, sparks| {
        effects.sparks(at + Vec3::Y * 0.15, sparks);
        let volume = (listener.as_ref()).map_or(0.0, |ear| distance_volume(ear.translation(), at));
        let sound = PlaySound::new(effect).at(at).with_volume(volume);
        commands.trigger(sound.with_speed(speed));
    };
    let pulled = |out: f32| (out * Salvage::PULLS).floor();
    last.retain(|body, (was, at)| {
        let Ok((_, now, position)) = bodies.get(*body) else {
            // Out, unless the body went away.
            if pulled(*was) == Salvage::PULLS - 1.0 {
                heard(*at, SoundEffect::HitRobot, 0.8, 14);
            }
            return false;
        };
        if pulled(*was) < pulled(now.0) {
            heard(*at, SoundEffect::Lever, 1.5, 5);
        }
        (*was, *at) = (now.0, position.0);
        true
    });
    for (body, salvage, at) in &bodies {
        last.entry(body).or_insert((salvage.0, at.0));
    }
}

/// Once a body's model is spawned: dresses it, and works out how its bones follow the parts.
fn rig_model(
    ready: On<WorldInstanceReady>,
    models: Query<(&CorpseModel, &Transform)>,
    children: Query<&Children>,
    parents: Query<&ChildOf>,
    names: Query<&Name>,
    transforms: Query<&Transform>,
    mut wardrobe: Wardrobe,
    mut commands: Commands,
) {
    let Ok((CorpseModel(corpse), model_transform)) = models.get(ready.entity) else {
        return;
    };
    // Its bounds follow its bones (Bevy's dynamic skinned bounds, as glTF models get them), so
    // it's skipped off screen like any model.
    wardrobe.dress(ready.entity, Outfit::of(corpse.of), &mut commands);
    let named = |name: &str| {
        children
            .iter_descendants(ready.entity)
            .find(|entity| names.get(*entity).is_ok_and(|n| n.as_str() == name))
    };
    let Some(hips) = named(bone(HumanPart::Pelvis)) else {
        return;
    };
    // Where the hips' parent is: the model's own transform, and those down to it.
    let mut chain = Vec::new();
    let mut current = hips;
    while let Ok(&ChildOf(parent)) = parents.get(current)
        && parent != ready.entity
    {
        chain.push(parent);
        current = parent;
    }
    let base = chain
        .iter()
        .rev()
        .filter_map(|entity| transforms.get(*entity).ok())
        .fold(model_transform.compute_affine(), |space, local| {
            space * local.compute_affine()
        });

    // Every bone under the hips, parents first, where the T-pose has it.
    let mut bones: Vec<RigBone> = Vec::new();
    let mut rest_globals: Vec<Affine3A> = Vec::new();
    let mut pending = vec![(hips, None)];
    while let Some((entity, parent)) = pending.pop() {
        let Ok(local) = transforms.get(entity) else {
            continue;
        };
        let rest = local.compute_affine();
        let global = parent.map_or(base, |index: usize| rest_globals[index]) * rest;
        let index = bones.len();
        bones.push(RigBone {
            entity,
            parent,
            rest,
            part: None,
        });
        rest_globals.push(global);
        for child in children.get(entity).into_iter().flatten() {
            pending.push((*child, Some(index)));
        }
    }

    // The model's T-pose stands lower than the parts are laid out (its clips lift it): align the
    // waist, where the pelvis and the torso meet.
    let Some((_, waist, _)) = HumanPart::Torso.parent() else {
        return;
    };
    let Some(spine) = bones.iter().position(|bone| {
        names
            .get(bone.entity)
            .is_ok_and(|n| n.as_str() == "mixamorig:Spine")
    }) else {
        return;
    };
    let size = corpse.of.size();
    let waist = waist * size;
    let lift = Affine3A::from_translation(waist - Vec3::from(rest_globals[spine].translation));
    for part in HumanPart::ALL {
        let Some(index) = bones.iter().position(|bone| {
            names
                .get(bone.entity)
                .is_ok_and(|n| n.as_str() == self::bone(part))
        }) else {
            continue;
        };
        let mut rest = isometry_affine(part.rest());
        rest.translation *= size;
        bones[index].part = Some((part, rest.inverse() * lift * rest_globals[index]));
    }
    commands
        .entity(ready.entity)
        .insert(CorpseRig { base, bones });
}

fn isometry_affine(isometry: Isometry3d) -> Affine3A {
    Affine3A::from_rotation_translation(isometry.rotation, isometry.translation.into())
}

/// The head of a body whose chest is at `torso`, turned towards `looks` (a unit vector) about the
/// neck, as far as it goes.
fn turned_head(torso: Isometry3d, looks: Vec3) -> Isometry3d {
    let (chest, head) = (HumanPart::Torso.rest(), HumanPart::Head.rest());
    let neck = HumanPart::Head
        .parent()
        .map_or(Vec3::ZERO, |(_, neck, _)| neck);
    // The chest's axes, as the player's: `-Z` ahead.
    let ahead = torso * chest.inverse();
    let turn = Quat::from_rotation_arc(Vec3::NEG_Z, ahead.rotation.inverse() * looks);
    let turn = Quat::IDENTITY.rotate_towards(turn, NECK_REACH);
    ahead
        * Isometry3d::from_translation(neck)
        * Isometry3d::from_rotation(turn)
        * Isometry3d::from_translation(-neck)
        * head
}

/// Puts the bones of every body where its parts are. Only bodies that moved, or were just rigged:
/// those lying still (most of them) cost nothing. And those of the downed, who look around.
fn pose_bodies(
    rigs: Query<(&CorpseModel, &CorpseRig, Ref<CorpseRig>)>,
    parts: Query<(&Corpse, &PropKind, &Position, &Orientation)>,
    // Interpolation writes `Position` every frame: a part's transform only changes when it moves.
    moved: Query<&Corpse, (With<PropKind>, Changed<Transform>)>,
    downed: Query<(&Life, &Aiming, Option<&Talking>)>,
    me: Query<&Life, LocalPlayer>,
    mut mine: Local<Option<u32>>,
    // The bones: never parts, which `moved` reads.
    mut transforms: Query<&mut Transform, Without<Corpse>>,
) {
    let mut posed: HashSet<u32> = moved.iter().map(|corpse| corpse.id).collect();
    posed.extend(
        rigs.iter()
            .filter(|(.., rig)| rig.is_added())
            .map(|(CorpseModel(corpse), ..)| corpse.id),
    );
    let looks: HashMap<u32, Vec3> = downed
        .iter()
        .filter_map(|(life, aiming, talking)| {
            // It bobs with the voice, as a standing player's does: that shows who talks.
            let nod = talking.map_or(0.0, |talking| talking.level * NOD);
            let looks = aiming.0?.direction() + Vec3::Y * nod;
            Some((life.down()?.corpse, looks.normalize_or(Vec3::Y)))
        })
        .collect();
    posed.extend(looks.keys());
    // The local player's own body, whose head is hidden; the one it leaves gets it back.
    let own = me.single().ok().and_then(Life::corpse);
    if *mine != own {
        posed.extend(mine.iter().chain(&own));
        *mine = own;
    }
    if posed.is_empty() {
        return;
    }
    let mut poses: HashMap<u32, HashMap<HumanPart, Affine3A>> = HashMap::new();
    for (corpse, kind, position, orientation) in &parts {
        if let PropKind::Body(BodyPart::Human(part)) = kind
            && posed.contains(&corpse.id)
        {
            let pose = Affine3A::from_rotation_translation(orientation.0, position.0);
            poses.entry(corpse.id).or_default().insert(*part, pose);
        }
    }
    for (id, &looks) in &looks {
        if let Some(poses) = poses.get_mut(id)
            && let Some(torso) = poses.get(&HumanPart::Torso)
        {
            let (_, turn, at) = torso.to_scale_rotation_translation();
            let head = turned_head(Isometry3d::new(at, turn), looks);
            poses.insert(HumanPart::Head, isometry_affine(head));
        }
    }
    if let Some(head) = own
        .and_then(|id| poses.get_mut(&id))
        .and_then(|poses| poses.get_mut(&HumanPart::Head))
    {
        *head *= Affine3A::from_scale(Vec3::splat(HIDDEN));
    }
    for (CorpseModel(corpse), rig, _) in &rigs {
        let Some(poses) = poses.get(&corpse.id) else {
            continue;
        };
        let mut globals: Vec<Affine3A> = Vec::with_capacity(rig.bones.len());
        for bone in &rig.bones {
            let parent = bone.parent.map_or(rig.base, |index| globals[index]);
            let global = bone
                .part
                .and_then(|(part, offset)| Some(*poses.get(&part)? * offset))
                .unwrap_or(parent * bone.rest);
            globals.push(global);
            if let Ok(mut transform) = transforms.get_mut(bone.entity) {
                let local = Transform::from_matrix((parent.inverse() * global).into());
                transform.set_if_neq(local);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_downed_look_around_as_far_as_their_neck_goes() {
        // On its back, its feet towards -Z.
        let fallen = Isometry3d::new(
            Vec3::new(3.0, 0.2, -2.0),
            Quat::from_rotation_x(core::f32::consts::FRAC_PI_2),
        );
        let torso = fallen * HumanPart::Torso.rest();
        let ahead = fallen.rotation * Vec3::NEG_Z;
        let face = |looks: Vec3| turned_head(torso, looks).rotation * Vec3::NEG_Z;
        // Straight ahead, the head is where the T-pose has it.
        let straight = turned_head(torso, ahead);
        let rest = fallen * HumanPart::Head.rest();
        assert!(straight.translation.distance(rest.translation) < 1e-4);
        assert!(face(ahead).distance(ahead) < 1e-3);
        // At someone beside it; then behind it, further than its neck goes.
        let aside = (ahead + Vec3::X * 0.8).normalize();
        assert!(face(aside).distance(aside) < 1e-3);
        assert!((face(-ahead).angle_between(ahead) - NECK_REACH).abs() < 1e-3);
        // The head stays on the neck.
        let turned = turned_head(torso, aside);
        assert!(turned.translation.distance(rest.translation) < 0.3);
    }
}
