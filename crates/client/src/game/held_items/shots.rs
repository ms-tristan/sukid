//! What a shot shows: the fire at the muzzle, the trail to what it hit, the smoke, the case thrown out,
//! and the hole it leaves.
//!
//! It shows a frame after the shot: the arm has then brought the gun up (see [`super::pose_arms`]), which
//! hangs at the hip until it fires.

use super::{Gun, ShownUse, held_by};
use crate::game::effects::{Blink, Effects, Glare};
use crate::game::marks::Marks;
use crate::game::players::Hand;
use bevy::prelude::*;
use sukid_shared::items::ItemKind;

/// A shot of `gun`, from the eyes at `eye`, stopped at `to`.
pub(super) struct Shot {
    pub item: ItemKind,
    pub gun: Gun,
    pub eye: Vec3,
    pub to: Vec3,
    /// Whether it leaves a mark there.
    pub marks: bool,
}

/// How a shot lights the place, for a flash a meter wide. It burns until the next round of a burst, which
/// lights it steadily: the whole picture never flashes many times a second, for photosensitive players.
const GLARE: Glare = Glare {
    brightness: 0.6,
    range: 8.0,
    burns: 0.12,
    dies: 0.12,
    white: false,
};

/// Shows the shots of the last frame.
pub(super) fn fire(
    mut shooters: Query<(Entity, &mut ShownUse, Option<&Hand>)>,
    places: Query<&GlobalTransform>,
    mut lights: Query<(&mut Blink, &mut Transform)>,
    mut effects: Effects,
    mut marks: Marks,
) {
    for (shooter, mut shown, hand) in &mut shooters {
        let Some(shot) = shown.fired.take() else {
            continue;
        };
        let (holder, middle) = held_by(shooter, hand, shot.item);
        let Ok(place) = places.get(holder) else {
            continue;
        };
        let muzzle = middle + shot.gun.muzzle;
        let from = place.transform_point(muzzle);
        let direction = (shot.to - shot.eye).normalize_or(Vec3::NEG_Z);
        effects.tracer(from, shot.to);
        effects.muzzle_flash(from, direction, shot.gun.flash);
        let ahead = from + direction * 0.25;
        let lit = lights
            .iter_mut()
            .find(|(light, _)| light.hand == Some(holder));
        if let Some((mut light, mut place)) = lit {
            light.renew();
            place.translation = ahead;
        } else {
            let brightness = GLARE.brightness * shot.gun.flash;
            effects.light(
                ahead,
                Glare {
                    brightness,
                    ..GLARE
                },
                Some(holder),
            );
        }
        effects.gun_smoke(from, direction, holder, muzzle);
        effects.spent_case(
            place.transform_point(middle + shot.gun.port),
            place.right().into(),
        );
        if shot.marks {
            marks.bullet(shot.eye, shot.to, &mut effects);
        }
    }
}
