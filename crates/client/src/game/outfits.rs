//! How characters are dressed: what each zone of their models is made of (a zone is a material of the
//! model, named by the script that builds it, see `tools/blender/bodies.py`).

use super::players::player_color;
use super::render::{Lighting, RetroMaterial, RetroWorld, flicker};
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
    /// Grandfather Frost, as it was made.
    Frost,
    /// Another kind of zombie, as its work wanted it.
    Kin(NpcKind),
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
            NpcKind::Frost => Self::Frost,
            NpcKind::Porter | NpcKind::Leech | NpcKind::Crawler => Self::Kin(npc.kind),
            _ => Self::Zombie(npc.variant),
        }
    }

    /// Tells outfits apart as a key: a `Color` can't be one.
    fn key(self) -> (u8, [u8; 4]) {
        match self {
            Self::Player(plates) => (0, plates.to_srgba().to_u8_array()),
            Self::Zombie(variant) => (1, [variant, 0, 0, 0]),
            Self::Listener => (2, [0; 4]),
            Self::Frost => (3, [0; 4]),
            Self::Kin(kind) => (4, [kind as u8, 0, 0, 0]),
        }
    }

    /// What a zone of its model is made of; `None` for what this one doesn't wear.
    fn surface(self, zone: &str) -> Option<Surface> {
        match self {
            Self::Player(plates) => Some(robot(zone, plates)),
            Self::Zombie(variant) => zombie(zone, variant),
            Self::Listener => Some(listener(zone)),
            Self::Frost => Some(frost(zone)),
            Self::Kin(kind) => Some(kin(kind, zone)),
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

/// How many looks zombies have: each what it has on its head, and its enamel's color.
const ZOMBIES: usize = 3;
/// The one eye a zombie has left, and the Listener's light. Red is kept in every zone's inks, where a
/// player's visor takes the lamps' color.
const EYE: Color = Color::linear_rgb(1.0, 0.07, 0.035);
/// Sheet metal eaten away, browner than the city's (in the sun, the inks would set it on fire), and what it
/// is bolted on: bare steel, gone dull.
const RUST: Surface = of(Texture::Rust, Color::linear_rgb(0.95, 1.5, 2.6));
const STEEL: Surface = of(Texture::Iron, Color::linear_rgb(1.25, 1.2, 1.1));
/// What is hollow, and rubber.
const HOLLOW: Surface = plain(Color::srgb(0.06, 0.055, 0.055));

/// The zombies: machines of an older series, what is left of their enamel over the rust.
fn zombie(zone: &str, variant: u8) -> Option<Surface> {
    let look = usize::from(variant) % ZOMBIES;
    if let Some(head) = zone.strip_prefix("head") {
        let heads = [
            plain(Color::srgb(0.46, 0.31, 0.2)), // torn wires
            of(Texture::Paint, Color::srgb(0.6, 0.57, 0.46)),
            RUST,
        ];
        return (head.parse() == Ok(look)).then_some(heads[look]);
    }
    let enamel = [
        Color::srgb(0.4, 0.47, 0.37),
        Color::srgb(0.66, 0.5, 0.28),
        Color::srgb(0.58, 0.66, 0.69),
    ][look];
    Some(match zone {
        "rust" => RUST,
        "steel" => STEEL,
        "dark" => HOLLOW,
        "wire" => plain(Color::srgb(0.52, 0.37, 0.2)),
        "gaze" => shining(EYE),
        _ => of(Texture::Paint, enamel),
    })
}

/// The zombies' kin: the metro's own colours, on what each had to work with. What a Leech drank shines in its jar, as
/// no lamp does.
fn kin(kind: NpcKind, zone: &str) -> Surface {
    match zone {
        "rust" => RUST,
        "steel" => STEEL,
        "dark" => HOLLOW,
        "wire" => plain(Color::srgb(0.52, 0.37, 0.2)),
        "gaze" => shining(EYE),
        "cloth" => of(Texture::Canvas, Color::linear_rgb(0.1, 0.14, 0.3)),
        "band" => of(Texture::Paint, Color::srgb(0.78, 0.56, 0.2)),
        "brass" => of(Texture::Iron, Color::linear_rgb(2.6, 1.7, 0.6)),
        "copper" => of(Texture::Iron, Color::linear_rgb(2.5, 1.05, 0.5)),
        "hide" => of(Texture::Canvas, Color::linear_rgb(0.42, 0.2, 0.09)),
        "board" => of(Texture::Wood, Color::linear_rgb(1.2, 0.95, 0.7)),
        // The glass of the lamp on its brow, where the Leech has its dial.
        "dial" if kind == NpcKind::Crawler => shining(Color::srgb(1.0, 0.86, 0.6)),
        "dial" => plain(Color::srgb(0.84, 0.8, 0.68)),
        "rubber" => plain(Color::srgb(0.13, 0.13, 0.135)),
        "glass" => shining(Color::linear_rgb(0.16, 0.75, 0.52)),
        _ => of(
            Texture::Paint,
            match kind {
                NpcKind::Porter => Color::srgb(0.28, 0.4, 0.42),
                NpcKind::Leech => Color::srgb(0.72, 0.6, 0.3),
                _ => Color::srgb(0.4, 0.47, 0.37),
            },
        ),
    }
}

/// The Listener: a station's announcer, its casing blackened, its horns still brass.
fn listener(zone: &str) -> Surface {
    match zone {
        "rust" => RUST,
        "steel" => STEEL,
        "ceramic" => plain(Color::srgb(0.72, 0.69, 0.6)),
        "horn" => of(Texture::Paint, Color::srgb(0.8, 0.66, 0.42)),
        "wire" => plain(Color::srgb(0.46, 0.31, 0.2)),
        "dark" => HOLLOW,
        "lamp" => shining(EYE),
        _ => of(Texture::Paint, Color::srgb(0.34, 0.36, 0.38)), // its casing
    }
}

/// The light of Grandfather Frost's eyes and star: no other machine's is that cold.
pub(super) const ICE: Color = Color::linear_rgb(0.3, 0.85, 1.7);

/// Grandfather Frost: a shop's finest work, faded by the years.
fn frost(zone: &str) -> Surface {
    match zone {
        "coat" => of(Texture::Canvas, Color::linear_rgb(0.07, 0.2, 0.72)),
        "fur" => of(Texture::Fur, Color::linear_rgb(2.0, 2.0, 2.0)),
        "beard" => of(Texture::Fur, Color::linear_rgb(2.4, 2.4, 2.3)),
        "porcelain" => plain(Color::srgb(0.88, 0.8, 0.72)),
        "blush" => plain(Color::srgb(0.75, 0.26, 0.2)),
        "felt" => of(Texture::Canvas, Color::srgb(0.5, 0.45, 0.38)),
        "sack" => of(Texture::Canvas, Color::srgb(0.6, 0.2, 0.14)),
        "rope" => of(Texture::Canvas, Color::srgb(0.75, 0.62, 0.42)),
        "staff" => of(Texture::Wood, Color::linear_rgb(1.6, 1.15, 0.8)),
        "silver" => of(Texture::Iron, Color::linear_rgb(3.0, 3.1, 3.3)),
        "brass" => of(Texture::Iron, Color::linear_rgb(2.6, 1.7, 0.6)),
        "dark" => HOLLOW,
        "eye" | "star" => shining(ICE),
        _ => STEEL,
    }
}

/// What shines on a character without power, or with its eyes dazzled: dull glass.
const OUT: Surface = plain(Color::srgb(0.16, 0.17, 0.18));

/// The eyes of what is worn out come and go, as the city's failing lamps do; those dressed alike together.
pub(super) fn fail(
    time: Res<Time>,
    looks: Res<Looks>,
    mut materials: ResMut<Assets<RetroMaterial>>,
) {
    for ((outfit, zone), handle) in &looks.0 {
        if zone != "gaze" && zone != "lamp" {
            continue;
        }
        let seed = u32::from(outfit.0) << 8 | u32::from(outfit.1[0]);
        let tint = (EYE.to_linear() * flicker(seed, time.elapsed_secs_wrapped())).with_alpha(1.0);
        // Written when it changes only: a material written to is sent to the graphics card again.
        if materials.get(handle).is_some_and(|eye| eye.tint != tint)
            && let Some(mut eye) = materials.get_mut(handle)
        {
            eye.tint = tint;
        }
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
        let model: Vec<Entity> = self.children.iter_descendants(model).collect();
        for entity in model {
            let Ok(zone) = self.zones.get(entity) else {
                continue;
            };
            let Some(surface) = outfit.surface(&zone.0) else {
                commands.entity(entity).despawn();
                continue;
            };
            let handle = self.material((outfit.key(), zone.0.clone()), surface);
            commands
                .entity(entity)
                .remove::<MeshMaterial3d<StandardMaterial>>()
                .insert(MeshMaterial3d(handle));
        }
    }

    /// Lights what shines on the model under `model`, dressed already, or puts it out. Whether it has any: it has
    /// none until it is loaded.
    pub fn light(
        &mut self,
        model: Entity,
        outfit: Outfit,
        lit: bool,
        commands: &mut Commands,
    ) -> bool {
        let mut any = false;
        let model: Vec<Entity> = self.children.iter_descendants(model).collect();
        for entity in model {
            let Ok(zone) = self.zones.get(entity) else {
                continue;
            };
            let Some(shining) = (outfit.surface(&zone.0))
                .filter(|surface| matches!(surface.lighting, Lighting::Fullbright))
            else {
                continue;
            };
            let handle = match lit {
                true => self.material((outfit.key(), zone.0.clone()), shining),
                false => self.material((outfit.key(), format!("{} out", zone.0)), OUT),
            };
            commands.entity(entity).insert(MeshMaterial3d(handle));
            any = true;
        }
        any
    }

    /// The material of a zone, shared by all who wear it.
    fn material(
        &mut self,
        zone: ((u8, [u8; 4]), String),
        surface: Surface,
    ) -> Handle<RetroMaterial> {
        let material = || {
            let texture = surface.texture;
            self.world
                .material(surface.color, surface.lighting)
                .with_texture(texture.map(|texture| self.textures.get(texture)))
                .with_finish_of(texture)
        };
        (self.looks.0)
            .entry(zone)
            .or_insert_with(|| self.materials.add(material()))
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_zombie_has_one_head() {
        for variant in 0..=u8::MAX {
            let shown = ["head0", "head1", "head2"]
                .iter()
                .filter(|head| zombie(head, variant).is_some())
                .count();
            assert_eq!(shown, 1, "{variant}");
            assert!(zombie("paint", variant).is_some());
        }
    }
}
