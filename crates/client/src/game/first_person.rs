//! The local player's own body, as seen through its eyes (see [`super::camera`]).
//!
//! It's the same body the others see, with the same clips: only two things differ. It turns with
//! the camera at the display's rate rather than at the simulation's, so that the arms and what
//! they hold never lag behind the view; and its head is hidden, by shrinking the head's bone to
//! nothing after the clips posed it. The head's vertices then gather where the neck ends, so the
//! camera never sees the inside of the face, while the other clients, which run this for their own
//! player only, still see it whole.

use super::held_items::ArmPoseSystems;
use super::mirrors::ReflectedHead;
use super::players::{GestureBones, LocalPlayer};
use super::{PresentationSystems, camera::PlayerCamera};
use crate::AppState;
use bevy::app::AnimationSystems;
use bevy::prelude::*;
use bevy::transform::TransformSystems;
use sukid_shared::life::Life;
use sukid_shared::protocol::{Heading, Stance, Traversal};

/// The scale of a hidden head: not zero, which would leave the skinning's matrices without an
/// inverse.
const HIDDEN: f32 = 1e-3;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        PostUpdate,
        face_the_view
            .in_set(PresentationSystems::SyncTransforms)
            .after(super::players::sync_transforms),
    );
    app.add_systems(
        PostUpdate,
        hide_own_head
            .after(AnimationSystems)
            .after(ArmPoseSystems)
            .before(TransformSystems::Propagate)
            .run_if(in_state(AppState::InGame)),
    );
}

/// Whether a player's body faces where it looks: always, but feet first in a slide and against
/// the wall it climbs (see [`sukid_shared::player::step`]).
pub(super) fn faces_the_view(stance: Stance, traversal: Traversal) -> bool {
    stance != Stance::Sliding && matches!(traversal, Traversal::Free | Traversal::Flying)
}

/// Turns the local player's body with the camera, every frame: the simulation turns it the same
/// way, but only at its ticks.
fn face_the_view(
    camera: Option<Single<&PlayerCamera>>,
    mut player: Query<(&Heading, &Stance, &Traversal, &Life, &mut Transform), LocalPlayer>,
) {
    let (Some(camera), Ok((heading, stance, traversal, life, mut transform))) =
        (camera, player.single_mut())
    else {
        return;
    };
    let rotation = if life.is_alive() && faces_the_view(*stance, *traversal) {
        Quat::from_rotation_y(camera.yaw)
    } else {
        heading.to_quat()
    };
    if transform.rotation != rotation {
        transform.rotation = rotation;
    }
}

/// A head's place, its scale what it was before it was hidden.
pub(super) fn whole(head: Transform) -> Transform {
    head.with_scale(Vec3::ONE)
}

/// Shrinks the head of the local player's body, once the clips and gestures have posed it, and poses
/// the one its mirrors show.
fn hide_own_head(
    player: Query<(&GestureBones, Option<&ReflectedHead>), LocalPlayer>,
    mut transforms: Query<&mut Transform>,
) {
    let Ok((bones, reflected)) = player.single() else {
        return;
    };
    let Ok(mut head) = transforms.get_mut(bones.head) else {
        return;
    };
    let posed = whole(*head);
    head.scale = Vec3::splat(HIDDEN);
    if let Some(mut head) = reflected.and_then(|twin| transforms.get_mut(twin.0).ok()) {
        *head = posed;
    }
}
