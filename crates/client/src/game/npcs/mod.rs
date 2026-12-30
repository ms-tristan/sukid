//! How the creatures of the city look, move and sound. The server decides what they do; they're
//! interpolated like the other players, so [`Position`], [`Heading`] and [`Activity`] hold what
//! to show, a little in the past.
//!
//! - Animals (pigeons, cats) are low-poly models cut along their skeleton ([`looks`]), posed by
//!   code from what they do ([`motion`]): their body, once dead, is made of the same parts.
//! - Zombies are worn-out robots on the players' skeleton, shambling with its clips, and the Listener
//!   is another one ([`zombies`]). So are the zombies' kin, which work as they were made to ([`kin`]), and
//!   Grandfather Frost, with a staff ([`frost`]).
//! - They call, take off, hiss and groan ([`sounds`]), and cats squish when petted ([`petting`]).
//!
//! Adding a kind is giving it a look here: shapes in [`looks`] and a posture in [`motion`] for
//! an animal, or an outfit for a character.

mod frost;
mod kin;
mod looks;
mod motion;
mod petting;
mod sounds;
mod zombies;

pub(super) use looks::CreatureModels;

use super::PresentationSystems;
use super::draw_distance::DrawDistance;
use super::outfits::Outfit;
use super::players::{Body, CharacterAssets, LeavesABody};
use super::render::Stands;
use bevy::prelude::*;
use bevy::world_serialization::WorldAssetRoot;
use core::f32::consts::PI;
use looks::is_modelled;
use sukid_shared::npc::Npc;
use sukid_shared::player;
use sukid_shared::protocol::{Heading, Position};
use sukid_shared::ragdoll::BodyPart;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<CreatureModels>();
    app.add_systems(Update, spawn_visuals);
    app.add_systems(
        PostUpdate,
        sync_transforms.in_set(PresentationSystems::SyncTransforms),
    );
    app.add_plugins((
        motion::plugin,
        zombies::plugin,
        frost::plugin,
        kin::plugin,
        sounds::plugin,
        petting::plugin,
    ));
}

/// Marks the creatures whose visuals were spawned.
#[derive(Component)]
pub(super) struct NpcVisuals;

/// The model of an animal, a child of the creature: what the parts of its body hang from. Petting
/// squishes it.
#[derive(Component, Clone, Copy, Debug)]
struct Figure(Entity);

/// The parts of an animal's model, children of its [`Figure`], each where its animation puts it.
#[derive(Component, Clone, Debug)]
struct Segments(Vec<(BodyPart, Entity)>);

/// Gives creatures a body once their state is known (they get their first state a little after
/// being spawned, when the interpolation timeline reaches it).
fn spawn_visuals(
    creatures: Query<(Entity, &Npc, &Position, &Heading), Without<NpcVisuals>>,
    models: Res<CreatureModels>,
    character: Res<CharacterAssets>,
    mut commands: Commands,
) {
    for (entity, npc, position, heading) in &creatures {
        let definition = npc.kind.definition();
        commands.entity(entity).insert((
            NpcVisuals,
            LeavesABody,
            DrawDistance::of_size(definition.body.height),
            Stands {
                radius: definition.body.radius,
                height: definition.body.height,
                middle: 0.0,
            },
            Transform::from_translation(position.0).with_rotation(heading.to_quat()),
            Visibility::default(),
        ));
        if !is_modelled(npc.kind) {
            commands.spawn((
                ChildOf(entity),
                Body {
                    outfit: Outfit::of_creature(*npc),
                },
                WorldAssetRoot(character.scene(Outfit::of_creature(*npc))),
                // The model faces +Z, characters face -Z.
                Transform::from_isometry(
                    npc.kind.stance() * Isometry3d::from_rotation(Quat::from_rotation_y(PI)),
                )
                .with_scale(Vec3::splat(player::SIZE * definition.size)),
            ));
            continue;
        }
        let figure = commands
            .spawn((
                Name::new("Figure"),
                ChildOf(entity),
                Transform::default(),
                Visibility::default(),
            ))
            .id();
        let segments = definition
            .skeleton
            .parts()
            .iter()
            .map(|&part| {
                let rest = part.rest();
                let segment = commands
                    .spawn((
                        ChildOf(figure),
                        Transform::from_translation(rest.translation.into())
                            .with_rotation(rest.rotation),
                        Visibility::default(),
                    ))
                    .id();
                models.attach(&mut commands, segment, part, *npc);
                (part, segment)
            })
            .collect();
        commands
            .entity(entity)
            .insert((Figure(figure), Segments(segments)));
    }
}

fn sync_transforms(
    mut creatures: Query<
        (&Position, &Heading, &mut Transform),
        (With<NpcVisuals>, Or<(Changed<Position>, Changed<Heading>)>),
    >,
) {
    // Interpolation writes the state on every frame, even of creatures standing still: only a
    // real change is propagated to their (skinned) models.
    for (position, heading, mut transform) in &mut creatures {
        transform.set_if_neq(
            Transform::from_translation(position.0)
                .with_rotation(heading.to_quat())
                .with_scale(transform.scale),
        );
    }
}
