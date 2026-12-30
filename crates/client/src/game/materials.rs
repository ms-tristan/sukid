//! The materials the fixtures are made of, by the name Blender gives them (see
//! `tools/blender/fixtures/kit.py`): a tint, a texture, and how they are lit.

use super::city::{Surface, SurfaceMaker};
use super::render::Lighting;
use super::textures::Texture;
use bevy::prelude::*;
use std::collections::HashMap;

/// Every material a fixture may use, but clear glass (see [`named_surfaces`]).
#[rustfmt::skip]
const MATERIALS: &[(&str, [f32; 3], Option<Texture>, Lighting)] = &[
    ("concrete", [0.84, 0.84, 0.82], Some(Texture::Concrete), Lighting::Still),
    ("concrete_dark", [0.56, 0.56, 0.57], Some(Texture::Concrete), Lighting::Still),
    ("concrete_warm", [0.88, 0.8, 0.7], Some(Texture::Concrete), Lighting::Still),
    ("brick", [0.9, 0.5, 0.4], Some(Texture::Bricks), Lighting::Still),
    ("brick_white", [1.0, 0.98, 0.93], Some(Texture::Bricks), Lighting::Still),
    ("snow", [0.96, 0.98, 1.0], Some(Texture::Snow), Lighting::Still),
    ("ice", [0.58, 0.7, 0.84], Some(Texture::Snow), Lighting::Still),
    ("asphalt", [1.0, 1.0, 1.0], Some(Texture::Asphalt), Lighting::Still),
    ("metal_grey", [0.64, 0.66, 0.68], Some(Texture::Paint), Lighting::Still),
    ("metal_dark", [0.3, 0.31, 0.33], Some(Texture::Paint), Lighting::Still),
    ("metal_green", [0.33, 0.52, 0.36], Some(Texture::Paint), Lighting::Still),
    ("metal_blue", [0.3, 0.43, 0.62], Some(Texture::Paint), Lighting::Still),
    ("metal_red", [0.72, 0.2, 0.16], Some(Texture::Paint), Lighting::Still),
    ("metal_yellow", [0.9, 0.72, 0.18], Some(Texture::Paint), Lighting::Still),
    ("rust", [1.0, 1.0, 1.0], Some(Texture::Rust), Lighting::Still),
    ("corrugated", [0.72, 0.74, 0.76], Some(Texture::Corrugated), Lighting::Still),
    ("paint_white", [0.93, 0.93, 0.9], Some(Texture::Paint), Lighting::Still),
    ("paint_green", [0.46, 0.64, 0.52], Some(Texture::Paint), Lighting::Still),
    ("paint_blue", [0.46, 0.6, 0.74], Some(Texture::Paint), Lighting::Still),
    ("paint_cream", [0.9, 0.84, 0.68], Some(Texture::Paint), Lighting::Still),
    ("paint_brown", [0.5, 0.32, 0.22], Some(Texture::Paint), Lighting::Still),
    ("whitewash", [0.92, 0.92, 0.88], Some(Texture::Plaster), Lighting::Still),
    ("linoleum", [1.0, 1.0, 1.0], Some(Texture::Linoleum), Lighting::Still),
    ("parquet", [1.0, 1.0, 1.0], Some(Texture::Parquet), Lighting::Still),
    ("wallpaper_a", [1.0, 1.0, 1.0], Some(Texture::Wallpaper), Lighting::Still),
    ("wallpaper_b", [1.0, 1.0, 1.0], Some(Texture::WallpaperAlt), Lighting::Still),
    ("carpet", [1.0, 1.0, 1.0], Some(Texture::Carpet), Lighting::Still),
    ("tile_white", [0.96, 0.96, 0.96], Some(Texture::GlazedTiles), Lighting::Still),
    ("tile_floor", [0.82, 0.6, 0.48], Some(Texture::SmallTiles), Lighting::Still),
    ("wood_dark", [0.6, 0.44, 0.34], Some(Texture::Wood), Lighting::Still),
    ("planks", [1.0, 1.0, 1.0], Some(Texture::Planks), Lighting::Still),
    ("planks_grey", [0.66, 0.66, 0.66], Some(Texture::Planks), Lighting::Still),
    ("boards", [0.86, 0.86, 0.86], Some(Texture::Boards), Lighting::Still),
    ("boards_new", [1.0, 0.84, 0.62], Some(Texture::Boards), Lighting::Still),
    ("timber", [0.62, 0.54, 0.46], Some(Texture::Boards), Lighting::Still),
    ("sleeper", [0.44, 0.36, 0.3], Some(Texture::Boards), Lighting::Still),
    ("grip", [0.82, 0.6, 0.42], Some(Texture::Boards), Lighting::Still),
    ("stencil", [0.82, 0.82, 0.78], Some(Texture::Paint), Lighting::Still),
    ("worn_steel", [0.86, 0.87, 0.9], Some(Texture::Iron), Lighting::Still),
    ("cast_iron", [1.0, 1.0, 1.0], Some(Texture::CastIron), Lighting::Still),
    ("paint_chipped", [1.0, 1.0, 1.0], Some(Texture::ChippedPaint), Lighting::Still),
    ("rubber", [0.13, 0.13, 0.14], None, Lighting::Still),
    ("fabric", [0.62, 0.46, 0.36], Some(Texture::Fabric), Lighting::Still),
    ("fabric_green", [0.4, 0.55, 0.42], Some(Texture::Fabric), Lighting::Still),
    ("coal", [1.0, 1.0, 1.0], Some(Texture::Coal), Lighting::Still),
    ("soot", [0.18, 0.17, 0.17], Some(Texture::Concrete), Lighting::Still),
    ("marble", [0.92, 0.9, 0.88], Some(Texture::Marble), Lighting::Still),
    ("marble_dark", [0.3, 0.32, 0.34], Some(Texture::Marble), Lighting::Still),
    ("marble_red", [0.62, 0.27, 0.23], Some(Texture::Marble), Lighting::Still),
    ("rock", [0.6, 0.6, 0.63], Some(Texture::Stone), Lighting::Still),
    ("needles", [1.0, 1.0, 1.0], Some(Texture::Needles), Lighting::Still),
    ("birch", [1.0, 1.0, 1.0], Some(Texture::Birch), Lighting::Still),
    ("paper", [0.92, 0.9, 0.82], Some(Texture::Plaster), Lighting::Still),
    ("curtain_dark", [0.36, 0.3, 0.3], Some(Texture::Curtain), Lighting::Still),
    ("curtain_lit", [1.0, 0.76, 0.42], Some(Texture::Curtain), Lighting::Fullbright),
    ("curtain_lit_green", [0.72, 0.9, 0.5], Some(Texture::Curtain), Lighting::Fullbright),
    ("curtain_lit_red", [1.0, 0.5, 0.36], Some(Texture::Curtain), Lighting::Fullbright),
    ("sodium", [1.0, 0.72, 0.36], None, Lighting::Fullbright),
    ("bulb", [1.0, 0.93, 0.72], None, Lighting::Fullbright),
    ("tube", [0.88, 0.98, 1.0], None, Lighting::Fullbright),
    ("red_light", [1.0, 0.16, 0.1], None, Lighting::Fullbright),
    ("flame", [1.0, 0.62, 0.2], None, Lighting::Fullbright),
    ("neon_red", [1.0, 0.24, 0.2], None, Lighting::Fullbright),
    ("neon_pink", [1.0, 0.42, 0.68], None, Lighting::Fullbright),
    ("neon_cyan", [0.36, 0.9, 1.0], None, Lighting::Fullbright),
    ("neon_green", [0.42, 1.0, 0.56], None, Lighting::Fullbright),
    ("neon_gold", [1.0, 0.76, 0.3], None, Lighting::Fullbright),
    ("screen", [0.58, 0.72, 0.92], None, Lighting::Fullbright),
    // A mirror's edges: its face shows the world (see `mirrors`).
    ("mirror", [0.5, 0.56, 0.6], None, Lighting::Still),
    ("leather", [0.44, 0.2, 0.17], Some(Texture::Fabric), Lighting::Still),
    ("brass", [0.86, 0.68, 0.3], Some(Texture::Paint), Lighting::Still),
    ("copper", [0.95, 0.5, 0.32], Some(Texture::Paint), Lighting::Still),
    // The merchant's: old paint, gilding and fine woods.
    ("porcelain", [1.0, 0.92, 0.78], Some(Texture::Crackle), Lighting::Still),
    ("gilt", [1.0, 0.72, 0.26], Some(Texture::Crackle), Lighting::Still),
    ("enamel_red", [0.72, 0.13, 0.1], Some(Texture::Crackle), Lighting::Still),
    ("enamel_green", [0.2, 0.52, 0.34], Some(Texture::Crackle), Lighting::Still),
    ("enamel_cream", [1.0, 0.91, 0.7], Some(Texture::Crackle), Lighting::Still),
    ("rosewood", [1.0, 1.0, 1.0], Some(Texture::Rosewood), Lighting::Still),
    ("bear", [0.4, 0.27, 0.18], Some(Texture::Fabric), Lighting::Still),
    ("serge", [0.2, 0.25, 0.36], Some(Texture::Fabric), Lighting::Still),
    ("lacquer", [0.1, 0.09, 0.1], Some(Texture::Paint), Lighting::Still),
];

/// How a material of the fixtures looks: its tint, its texture and how it is lit; `None` for a
/// name nobody gave.
pub(super) fn material_look(name: &str) -> Option<(Color, Option<Texture>, Lighting)> {
    MATERIALS
        .iter()
        .find(|(known, ..)| *known == name)
        .map(|&(_, [r, g, b], texture, lighting)| (Color::srgb(r, g, b), texture, lighting))
}

/// Whether the fixtures may use a material of this name.
#[cfg(test)]
pub(super) fn is_known(name: &str) -> bool {
    // The town square's materials, which the palette has by name too (see `city`).
    const BUILT_IN: [&str; 13] = [
        "stone",
        "dark_stone",
        "light_stone",
        "wood",
        "bark",
        "slate",
        "tile",
        "glass",
        "lit_window",
        "iron",
        "water",
        "bronze",
        "foliage",
    ];
    name == "glass_clear" || BUILT_IN.contains(&name) || material_look(name).is_some()
}

/// The fixtures' materials (see [`MATERIALS`]), and clear glass, which shows what is behind it.
pub(super) fn named_surfaces(s: &mut SurfaceMaker) -> HashMap<&'static str, Surface> {
    let mut named: HashMap<&'static str, Surface> = MATERIALS
        .iter()
        .map(|&(name, [r, g, b], texture, lighting)| {
            (name, s.make(Color::srgb(r, g, b), texture, lighting))
        })
        .collect();
    let clear = s
        .world
        .glass(Color::srgba(0.5, 0.6, 0.72, 0.32), Lighting::Still);
    named.insert("glass_clear", s.add(clear, Lighting::Still, None));
    named
}

/// The names of the materials of a `.glb` file, from its JSON chunk.
#[cfg(test)]
pub(super) fn material_names(path: &std::path::Path) -> Vec<String> {
    let bytes = std::fs::read(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let length = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let json: serde_json::Value = serde_json::from_slice(&bytes[20..20 + length]).unwrap();
    json["materials"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|material| material["name"].as_str().map(str::to_owned))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sukid_shared::city::FixtureKind;
    use sukid_shared::doors::DoorStyle;

    #[test]
    fn every_material_of_the_fixtures_is_known() {
        let models =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/models/fixtures");
        let files = FixtureKind::ALL
            .iter()
            .map(|kind| kind.name().to_owned())
            .chain(
                DoorStyle::ALL
                    .iter()
                    .map(|style| format!("door_{}", style.name())),
            );
        for file in files {
            let names = material_names(&models.join(format!("{file}.glb")));
            assert!(!names.is_empty(), "{file} has no materials");
            for name in names {
                assert!(is_known(&name), "{file} uses an unknown material, {name}");
            }
        }
    }
}
