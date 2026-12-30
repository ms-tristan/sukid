//! What the animals look like: low-poly models drawn in the creature's space (feet at the origin,
//! facing `-Z`), cut along the parts of their skeleton. A living animal moves the parts with its
//! animation (see [`super::motion`]); its body, once dead, has the same parts, each following its
//! prop.
//!
//! Zombies, the Listener and Grandfather Frost are bodies on the players' skeleton (see [`super::super::outfits`]).

use super::super::models::{self, Finish, Look, ModelStyle, Part, PartAssets, PartShape};
use super::super::textures::Texture;
use bevy::math::Isometry3d;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use core::f32::consts::FRAC_PI_2;
use sukid_shared::npc::{Npc, NpcKind};
use sukid_shared::ragdoll::{BodyPart, CAT_SCALE, CatPart, PigeonPart, Skeleton};

/// The coats of cats, by variant: ginger, black, grey, cream.
const COATS: [Color; 4] = [
    Color::srgb(0.86, 0.5, 0.22),
    Color::srgb(0.13, 0.12, 0.13),
    Color::srgb(0.5, 0.5, 0.53),
    Color::srgb(0.92, 0.86, 0.74),
];
/// The plumages of pigeons, by variant: blue-grey, dark, pale.
const PLUMAGES: [Color; 3] = [
    Color::srgb(0.56, 0.59, 0.66),
    Color::srgb(0.36, 0.36, 0.4),
    Color::srgb(0.78, 0.76, 0.74),
];

/// The models of the parts of every animal's body, in each of its looks.
#[derive(Resource)]
pub(in super::super) struct CreatureModels(HashMap<(BodyPart, u8), Vec<PartAssets>>);

impl FromWorld for CreatureModels {
    fn from_world(world: &mut World) -> Self {
        let mut models = HashMap::default();
        for kind in NpcKind::ALL {
            let skeleton = kind.definition().skeleton;
            for variant in 0..kind.definition().variants {
                let Some(shapes) = shapes(kind, variant) else {
                    continue;
                };
                let mut by_part: HashMap<BodyPart, Vec<Part>> = HashMap::default();
                for (part, shape) in shapes {
                    by_part
                        .entry(part)
                        .or_default()
                        .push(shape.relative_to(part.rest()));
                }
                for &part in skeleton.parts() {
                    let parts = by_part.remove(&part).unwrap_or_default();
                    models.insert((part, variant), models::prepare(parts, world));
                }
            }
        }
        Self(models)
    }
}

impl CreatureModels {
    /// Adds the model of a part of `npc`'s body to `parent`, posed as the part is (its rest pose
    /// at the parent's origin). Nothing for a body drawn otherwise.
    pub fn attach(&self, commands: &mut Commands, parent: Entity, part: BodyPart, npc: Npc) {
        self.attach_styled(commands, parent, part, npc, &ModelStyle::default());
    }

    /// The same, drawn as `style` says.
    pub fn attach_styled(
        &self,
        commands: &mut Commands,
        parent: Entity,
        part: BodyPart,
        npc: Npc,
        style: &ModelStyle,
    ) {
        if let Some(parts) = self.0.get(&(part, npc.variant)) {
            models::attach(commands, parent, parts, style);
        }
    }
}

/// Whether an animal of this kind is drawn part by part (rather than as a character).
pub(super) fn is_modelled(kind: NpcKind) -> bool {
    kind.definition().skeleton != Skeleton::Human
}

/// The shapes of an animal, in its space, and the part of its body each one moves with. `None`
/// for those drawn otherwise.
fn shapes(kind: NpcKind, variant: u8) -> Option<Vec<(BodyPart, Part)>> {
    match kind {
        NpcKind::Cat => Some(cat(COATS[usize::from(variant) % COATS.len()])),
        NpcKind::Pigeon => Some(pigeon(PLUMAGES[usize::from(variant) % PLUMAGES.len()])),
        NpcKind::Zombie | NpcKind::Listener | NpcKind::Frost => None,
    }
}

fn cat(coat: Color) -> Vec<(BodyPart, Part)> {
    let fur = Look::textured(coat, Texture::Fur);
    let light = Look::textured(coat.mix(&Color::srgb(0.95, 0.92, 0.86), 0.45), Texture::Fur);
    let pink = Look::flat(Color::srgb(0.85, 0.5, 0.5));
    // Cats' eyes catch the light.
    let eyes = Look::flat(Color::srgb(0.75, 0.85, 0.3));
    let ellipsoid = |radii, center, look| Part::new(PartShape::Ellipsoid(radii), center, look);
    let trunk = BodyPart::Cat(CatPart::Trunk);
    let head = BodyPart::Cat(CatPart::Head);
    let mut shapes = vec![
        (
            trunk,
            ellipsoid(Vec3::new(0.085, 0.09, 0.2), Vec3::new(0.0, 0.2, 0.0), fur),
        ),
        (
            trunk,
            ellipsoid(
                Vec3::new(0.06, 0.05, 0.13),
                Vec3::new(0.0, 0.15, -0.02),
                light,
            ),
        ),
        (
            head,
            ellipsoid(
                Vec3::new(0.075, 0.066, 0.07),
                Vec3::new(0.0, 0.29, -0.235),
                fur,
            ),
        ),
        // The muzzle, the nose, the eyes.
        (
            head,
            ellipsoid(
                Vec3::new(0.038, 0.026, 0.03),
                Vec3::new(0.0, 0.268, -0.29),
                light,
            ),
        ),
        (
            head,
            Part::new(
                PartShape::Sphere { radius: 0.009 },
                Vec3::new(0.0, 0.283, -0.32),
                pink,
            ),
        ),
        (
            head,
            Part::new(
                PartShape::Sphere { radius: 0.012 },
                Vec3::new(-0.03, 0.302, -0.292),
                eyes,
            )
            .finish(Finish::Glowing),
        ),
        (
            head,
            Part::new(
                PartShape::Sphere { radius: 0.012 },
                Vec3::new(0.03, 0.302, -0.292),
                eyes,
            )
            .finish(Finish::Glowing),
        ),
    ];
    for side in [-1.0, 1.0] {
        let ear = Part::new(
            PartShape::Cone {
                radius: 0.028,
                height: 0.055,
            },
            Vec3::new(0.042 * side, 0.355, -0.225),
            fur,
        )
        .rotated(Quat::from_rotation_z(-0.35 * side));
        shapes.push((head, ear));
    }
    for leg in [
        CatPart::FrontLeftLeg,
        CatPart::FrontRightLeg,
        CatPart::HindLeftLeg,
        CatPart::HindRightLeg,
    ] {
        let part = BodyPart::Cat(leg);
        let rest = Vec3::from(part.rest().translation) / CAT_SCALE;
        shapes.push((part, Part::cylinder(0.024, 0.15, rest.with_y(0.085), fur)));
        shapes.push((
            part,
            ellipsoid(Vec3::new(0.03, 0.02, 0.035), rest.with_y(0.018), light),
        ));
    }
    let tail = BodyPart::Cat(CatPart::Tail);
    let rest = tail.rest();
    let rest = Isometry3d::new(Vec3::from(rest.translation) / CAT_SCALE, rest.rotation);
    shapes.push((
        tail,
        Part::new(
            PartShape::Frustum {
                bottom: 0.024,
                top: 0.016,
                height: 0.26,
            },
            rest.translation.into(),
            fur,
        )
        .rotated(rest.rotation),
    ));
    // Drawn for a common cat, like its skeleton.
    shapes
        .into_iter()
        .map(|(part, shape)| (part, shape.scaled(CAT_SCALE)))
        .collect()
}

fn pigeon(plumage: Color) -> Vec<(BodyPart, Part)> {
    let feathers = Look::textured(plumage, Texture::Feathers);
    let dark = Look::textured(plumage.mix(&Color::BLACK, 0.45), Texture::Feathers);
    // The sheen of the neck, green and purple.
    let neck = Look::textured(Color::srgb(0.36, 0.48, 0.44), Texture::Feathers);
    let red = Look::flat(Color::srgb(0.78, 0.36, 0.34));
    let beak = Look::flat(Color::srgb(0.25, 0.22, 0.22));
    let eye = Look::flat(Color::srgb(0.95, 0.5, 0.15));
    let ellipsoid = |radii, center, look| Part::new(PartShape::Ellipsoid(radii), center, look);
    let trunk = BodyPart::Pigeon(PigeonPart::Trunk);
    let head = BodyPart::Pigeon(PigeonPart::Head);
    let mut shapes = vec![
        (
            trunk,
            ellipsoid(
                Vec3::new(0.062, 0.065, 0.115),
                Vec3::new(0.0, 0.1, 0.0),
                feathers,
            ),
        ),
        (
            trunk,
            ellipsoid(
                Vec3::new(0.048, 0.06, 0.05),
                Vec3::new(0.0, 0.13, -0.06),
                neck,
            ),
        ),
        (
            trunk,
            Part::cuboid(
                Vec3::new(0.075, 0.016, 0.11),
                Vec3::new(0.0, 0.09, 0.14),
                dark,
            )
            .rotated(Quat::from_rotation_x(0.25)),
        ),
        (
            head,
            Part::new(
                PartShape::Sphere { radius: 0.036 },
                Vec3::new(0.0, 0.2, -0.08),
                dark,
            ),
        ),
        (
            head,
            Part::new(
                PartShape::Cone {
                    radius: 0.011,
                    height: 0.035,
                },
                Vec3::new(0.0, 0.195, -0.125),
                beak,
            )
            .rotated(Quat::from_rotation_x(-FRAC_PI_2)),
        ),
    ];
    for side in [-1.0, 1.0] {
        let at = Vec3::new(0.026 * side, 0.21, -0.1);
        shapes.push((
            head,
            Part::new(PartShape::Sphere { radius: 0.008 }, at, eye),
        ));
        let leg = Vec3::new(0.022 * side, 0.025, 0.0);
        shapes.push((trunk, Part::cylinder(0.007, 0.05, leg, red)));
        let wing = BodyPart::Pigeon(if side < 0.0 {
            PigeonPart::LeftWing
        } else {
            PigeonPart::RightWing
        });
        let rest = Vec3::from(wing.rest().translation);
        let size = wing.definition().shape.size();
        shapes.push((wing, Part::cuboid(size, rest, feathers)));
        // Two dark bars across it.
        for z in [0.01, 0.05] {
            let bar = Vec3::new(size.x * 1.1, 0.014, 0.03);
            shapes.push((
                wing,
                Part::cuboid(bar, rest + Vec3::new(0.0, -0.01, z), dark),
            ));
        }
    }
    shapes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_of_an_animal_has_shapes() {
        for kind in NpcKind::ALL.into_iter().filter(|kind| is_modelled(*kind)) {
            let definition = kind.definition();
            for variant in 0..definition.variants {
                let shapes = shapes(kind, variant).unwrap();
                for part in definition.skeleton.parts() {
                    assert!(
                        shapes.iter().any(|(owner, _)| owner == part),
                        "{kind:?}: {part:?}"
                    );
                }
            }
        }
    }
}
