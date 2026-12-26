//! How characters are dressed: what each zone of their models is made of (a zone is a material of the
//! model, named by the script that builds it, see `tools/blender/bodies.py`).

use super::players::player_color;
use super::render::{Lighting, RetroMaterial, RetroWorld};
use super::textures::{Texture, TextureLibrary};
use bevy::ecs::system::SystemParam;
use bevy::gltf::GltfMaterialName;
use bevy::prelude::*;
use std::collections::HashMap;
use sukid_shared::npc::{Npc, NpcKind};
use sukid_shared::ragdoll::Remains;

/// How a character is dressed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Outfit {
    /// A player: its color is on its robot's plates.
    Player(Color),
    /// A zombie, in one of its looks.
    Zombie(u8),
    /// The Listener, as it is.
    Listener,
}

/// What a zone is made of: a color, over a texture if it has one. Dark textures need a color over 1.
#[derive(Clone, Copy, Debug)]
struct Surface {
    color: Color,
    texture: Option<Texture>,
    lighting: Lighting,
}

const fn plain(color: Color) -> Surface {
    Surface {
        color,
        texture: None,
        lighting: Lighting::Moving,
    }
}

const fn of(texture: Texture, color: Color) -> Surface {
    Surface {
        color,
        texture: Some(texture),
        lighting: Lighting::Moving,
    }
}

/// A light of its own: a visor, eyes.
const fn shining(color: Color) -> Surface {
    Surface {
        color,
        texture: None,
        lighting: Lighting::Fullbright,
    }
}

impl Outfit {
    /// The outfit of whoever left a body.
    pub fn of(remains: Remains) -> Self {
        match remains {
            Remains::Player(peer) => Self::Player(player_color(peer)),
            Remains::Npc(npc) => Self::of_creature(npc),
        }
    }

    /// The outfit of a creature drawn as a character.
    pub fn of_creature(npc: Npc) -> Self {
        match npc.kind {
            NpcKind::Listener => Self::Listener,
            _ => Self::Zombie(npc.variant),
        }
    }

    /// Tells outfits apart as a key: a `Color` can't be one.
    fn key(self) -> (u8, [u8; 4]) {
        match self {
            Self::Player(plates) => (0, plates.to_srgba().to_u8_array()),
            Self::Zombie(variant) => (1, [variant, 0, 0, 0]),
            Self::Listener => (2, [0; 4]),
        }
    }

    /// What a zone of its model is made of; `None` for what this one doesn't wear.
    fn surface(self, zone: &str) -> Option<Surface> {
        match self {
            Self::Player(plates) => Some(robot(zone, plates)),
            Self::Zombie(variant) => zombie(zone, variant),
            Self::Listener => Some(plain(listener(zone))),
        }
    }
}

/// The players' robot: its plates in the player's color, worn paint over steel.
fn robot(zone: &str, plates: Color) -> Surface {
    match zone {
        "cape" => of(Texture::Paint, plates),
        "trim" => of(Texture::Paint, Color::srgb(0.9, 0.84, 0.68)),
        "cloth" => of(Texture::Canvas, Color::srgb(0.52, 0.44, 0.32)),
        "joint" => plain(Color::srgb(0.17, 0.17, 0.18)),
        "visor" => shining(Color::srgb(1.0, 0.8, 0.36)),
        _ => of(Texture::Iron, Color::linear_rgb(2.1, 2.1, 2.1)), // the steel
    }
}

/// How many looks zombies have: each its hat, and its clothes' color.
const ZOMBIES: usize = 3;

/// The zombies: a corpse's skin, what is raw under it, rags that were once a uniform.
fn zombie(zone: &str, variant: u8) -> Option<Surface> {
    let look = usize::from(variant) % ZOMBIES;
    if let Some(hat) = zone.strip_prefix("head") {
        let hats = [
            plain(Color::srgb(0.2, 0.17, 0.13)),
            of(Texture::Paint, Color::srgb(0.86, 0.52, 0.16)),
            of(Texture::Fur, Color::srgb(0.42, 0.34, 0.27)),
        ];
        return (hat.parse() == Ok(look)).then_some(hats[look]);
    }
    let (coat, trousers, skin) = [
        ((0.6, 0.58, 0.38), (0.44, 0.4, 0.38), (0.68, 0.7, 0.56)),
        ((0.72, 0.4, 0.24), (0.38, 0.42, 0.52), (0.72, 0.66, 0.58)),
        ((0.42, 0.56, 0.7), (0.5, 0.4, 0.3), (0.6, 0.68, 0.68)),
    ][look];
    let color = |(red, green, blue)| Color::srgb(red, green, blue);
    Some(match zone {
        "skin" => of(Texture::Plaster, color(skin)),
        "gore" => Surface {
            // Wet: it shines as what is polished does.
            texture: Some(Texture::Marble),
            ..plain(Color::srgb(0.56, 0.1, 0.08))
        },
        "bone" => plain(Color::srgb(0.78, 0.72, 0.58)),
        "dark" => plain(Color::srgb(0.07, 0.04, 0.04)),
        "gaze" => shining(Color::srgb(1.0, 0.9, 0.55)),
        "lining" => of(Texture::Canvas, color(coat).mix(&Color::BLACK, 0.4)),
        "trousers" => of(Texture::Fabric, color(trousers)),
        "boots" => plain(Color::srgb(0.3, 0.22, 0.17)),
        _ => of(Texture::Fabric, color(coat)),
    })
}

/// The Listener: a corpse's skin, bone, and the rags of a coat.
fn listener(zone: &str) -> Color {
    match zone {
        "bone" => Color::srgb(0.72, 0.68, 0.58),
        "ear" => Color::srgb(0.96, 0.86, 0.78),
        "maw" => Color::srgb(0.1, 0.04, 0.05),
        "cloth" => Color::srgb(0.17, 0.18, 0.21),
        _ => Color::srgb(0.4, 0.4, 0.42), // the skin
    }
}

/// Puts the game's materials on the meshes of a character's model.
#[derive(SystemParam)]
pub(super) struct Wardrobe<'w, 's> {
    children: Query<'w, 's, &'static Children>,
    zones: Query<'w, 's, &'static GltfMaterialName, With<Mesh3d>>,
    world: Res<'w, RetroWorld>,
    textures: Res<'w, TextureLibrary>,
    materials: ResMut<'w, Assets<RetroMaterial>>,
    looks: ResMut<'w, Looks>,
}

/// The materials of the characters' zones, by outfit and zone: those dressed alike (zombies, the
/// bodies of the dead) share them. Each would otherwise be a new asset, drawn on its own.
#[derive(Resource, Default)]
pub(super) struct Looks(HashMap<((u8, [u8; 4]), String), Handle<RetroMaterial>>);

impl Wardrobe<'_, '_> {
    /// Dresses the model spawned under `model`.
    pub fn dress(&mut self, model: Entity, outfit: Outfit, commands: &mut Commands) {
        for entity in self.children.iter_descendants(model) {
            let Ok(zone) = self.zones.get(entity) else {
                continue;
            };
            let Some(surface) = outfit.surface(&zone.0) else {
                commands.entity(entity).despawn();
                continue;
            };
            let material = || {
                let texture = surface.texture;
                self.world
                    .material(surface.color, surface.lighting)
                    .with_texture(texture.map(|texture| self.textures.get(texture)))
                    .with_finish_of(texture)
            };
            let handle = (self.looks.0)
                .entry((outfit.key(), zone.0.clone()))
                .or_insert_with(|| self.materials.add(material()))
                .clone();
            commands
                .entity(entity)
                .remove::<MeshMaterial3d<StandardMaterial>>()
                .insert(MeshMaterial3d(handle));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_zombie_wears_one_hat() {
        for variant in 0..=u8::MAX {
            let worn = ["head0", "head1", "head2"]
                .iter()
                .filter(|hat| zombie(hat, variant).is_some())
                .count();
            assert_eq!(worn, 1, "{variant}");
            assert!(zombie("coat", variant).is_some());
        }
    }
}
