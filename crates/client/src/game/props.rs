//! Shows the props where the server says they are.
//!
//! They're interpolated: [`Position`] and [`Orientation`] hold the value to display (see
//! [`super::players`]), slightly in the past.

use super::PresentationSystems;
use super::blob_shadows::BlobShadow;
use super::draw_distance::DrawDistance;
use super::models::{ModelStyle, Models};
use super::npcs::CreatureModels;
use super::players::{Hand, PlayerVisuals};
use super::vehicles::VehicleLook;
use crate::AppState;
use bevy::prelude::*;
use sukid_shared::props::{Grabbed, PropKind, PropScale, PropShape};
use sukid_shared::protocol::{Orientation, PlayerId, Position};
use sukid_shared::ragdoll::{BodyPart, Corpse, HumanPart, Remains};

/// The line between a player and the prop it holds.
const GRAB_COLOR: Color = Color::srgba(0.55, 0.85, 1.0, 0.45);

/// Marks the props whose visuals were spawned.
#[derive(Component)]
struct PropVisuals;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Models>();
    app.add_systems(Update, spawn_visuals);
    app.add_systems(
        PostUpdate,
        sync_transforms.in_set(PresentationSystems::SyncTransforms),
    );
    app.add_systems(Update, draw_grabs.run_if(in_state(AppState::InGame)));
}

/// Gives props a model once their state is known (interpolated entities get their first state a
/// little after being spawned, when the interpolation timeline reaches it).
fn spawn_visuals(
    props: Query<
        (
            Entity,
            &PropKind,
            &Position,
            &Orientation,
            Option<&PropScale>,
            Option<&Corpse>,
        ),
        Without<PropVisuals>,
    >,
    models: Res<Models>,
    creatures: Res<CreatureModels>,
    mut commands: Commands,
) {
    for (entity, kind, position, orientation, scale, corpse) in &props {
        let scale = scale.map_or(1.0, |scale| scale.0);
        // The parts of an animal's body go at once, as far as the animal would.
        let size = match corpse {
            Some(Corpse {
                of: Remains::Npc(npc),
                ..
            }) => npc.kind.definition().body.height,
            _ => kind.definition().shape.size().max_element() * scale,
        };
        commands.entity(entity).insert((
            PropVisuals,
            DrawDistance::of_size(size),
            Transform::from_translation(position.0)
                .with_rotation(orientation.0)
                .with_scale(Vec3::splat(scale)),
            Visibility::default(),
        ));
        // A body gets one shadow, under its trunk, not one per limb.
        let shadowless = matches!(kind, PropKind::Body(part)
            if *part != part.skeleton().root() && *part != BodyPart::Human(HumanPart::Torso));
        if !shadowless {
            commands.entity(entity).insert(BlobShadow {
                radius: shadow_radius(*kind) * scale,
            });
        }
        // An animal's body is drawn part by part; a human one with the character's model (see
        // `super::corpses`).
        if let (
            PropKind::Body(part),
            Some(Corpse {
                of: Remains::Npc(npc),
                ..
            }),
        ) = (kind, corpse)
        {
            creatures.attach(&mut commands, entity, *part, *npc);
        } else if let PropKind::Vehicle(vehicle) = kind {
            // A Blender model (see `super::vehicles`).
            commands.entity(entity).insert(VehicleLook(*vehicle));
        } else {
            models.attach(&mut commands, entity, *kind, &ModelStyle::default());
        }
    }
}

/// About the size of the prop seen from above, whichever way it lies.
fn shadow_radius(kind: PropKind) -> f32 {
    match kind.definition().shape {
        PropShape::Cuboid { size } => size.max_element() * 0.55,
        PropShape::Sphere { radius } => radius,
        PropShape::Cylinder { radius, height } => radius.max(height * 0.5),
        PropShape::Capsule { radius, length } => radius + length * 0.5,
    }
}

fn sync_transforms(
    mut props: Query<
        (&Position, &Orientation, Option<&PropScale>, &mut Transform),
        With<PropVisuals>,
    >,
) {
    for (position, orientation, scale, mut transform) in &mut props {
        // Interpolation writes the state on every frame, even of props at rest. The scale may
        // arrive a little after the prop does.
        let scale = scale.map_or(1.0, |scale| scale.0);
        transform.set_if_neq(
            Transform::from_translation(position.0)
                .with_rotation(orientation.0)
                .with_scale(Vec3::splat(scale)),
        );
    }
}

/// Shows who holds what.
fn draw_grabs(
    props: Query<(&Grabbed, &Transform), With<PropVisuals>>,
    players: Query<(&PlayerId, &Hand), With<PlayerVisuals>>,
    hands: Query<&GlobalTransform>,
    mut gizmos: Gizmos,
) {
    for (grabbed, prop) in &props {
        let holder = players.iter().find(|(id, _)| id.0 == grabbed.by);
        if let Some((_, hand)) = holder
            && let Ok(hand) = hands.get(hand.0)
        {
            gizmos.line(
                hand.translation(),
                prop.translation + prop.rotation * grabbed.grip,
                GRAB_COLOR,
            );
        }
    }
}
