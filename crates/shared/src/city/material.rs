//! The materials the parts of a map are made of: the names the fixtures' kit gives its meshes
//! (`tools/blender/fixtures/kit.py`), which the client maps to its palette. A part holds one by
//! value, so the list is closed: a new material is added here, and to the client's palette.

use serde::{Deserialize, Serialize};

macro_rules! materials {
    ($($material:ident: $name:literal,)*) => {
        /// A material of the fixtures, by the name its files give it.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum Material {
            $($material,)*
        }

        impl Material {
            /// Every one, in the order of the editor's list.
            pub const ALL: &[Self] = &[$(Self::$material,)*];

            /// The name of its meshes in the fixtures' models, and in the map's files.
            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$material => $name,)*
                }
            }

            /// Whether it is glass, which breaks (see [`crate::glass`]).
            pub const fn is_glass(self) -> bool {
                matches!(
                    self,
                    Self::Glass | Self::GlassClear | Self::LitWindow | Self::Mirror
                )
            }

            /// Whether it is what shines in a lamp, a fire or a sign (see [`crate::city::Canvas::glow`]).
            pub const fn shines(self) -> bool {
                matches!(
                    self,
                    Self::Sodium | Self::Bulb | Self::Tube | Self::RedLight | Self::Flame
                        | Self::NeonRed | Self::NeonPink | Self::NeonCyan | Self::NeonGreen | Self::NeonGold
                )
            }

            /// The material carrying this name, if there is one.
            pub fn named(name: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|material| material.name() == name)
            }
        }
    };
}

materials! {
    Concrete: "concrete",
    ConcreteDark: "concrete_dark",
    ConcreteWarm: "concrete_warm",
    Brick: "brick",
    BrickWhite: "brick_white",
    Stone: "stone",
    Rock: "rock",
    Marble: "marble",
    MarbleDark: "marble_dark",
    MarbleRed: "marble_red",
    Snow: "snow",
    Ice: "ice",
    Asphalt: "asphalt",
    Whitewash: "whitewash",
    PaintWhite: "paint_white",
    PaintGreen: "paint_green",
    PaintBlue: "paint_blue",
    PaintCream: "paint_cream",
    PaintBrown: "paint_brown",
    MetalGrey: "metal_grey",
    MetalDark: "metal_dark",
    MetalGreen: "metal_green",
    MetalBlue: "metal_blue",
    MetalRed: "metal_red",
    MetalYellow: "metal_yellow",
    Iron: "iron",
    Rust: "rust",
    Corrugated: "corrugated",
    Brass: "brass",
    Gilt: "gilt",
    Porcelain: "porcelain",
    EnamelRed: "enamel_red",
    EnamelGreen: "enamel_green",
    EnamelCream: "enamel_cream",
    Lacquer: "lacquer",
    Wood: "wood",
    WoodDark: "wood_dark",
    Rosewood: "rosewood",
    Planks: "planks",
    PlanksGrey: "planks_grey",
    Bark: "bark",
    Birch: "birch",
    Needles: "needles",
    Foliage: "foliage",
    Linoleum: "linoleum",
    Parquet: "parquet",
    Carpet: "carpet",
    WallpaperA: "wallpaper_a",
    WallpaperB: "wallpaper_b",
    TileWhite: "tile_white",
    TileFloor: "tile_floor",
    Fabric: "fabric",
    FabricGreen: "fabric_green",
    Serge: "serge",
    Leather: "leather",
    Paper: "paper",
    CurtainDark: "curtain_dark",
    CurtainLit: "curtain_lit",
    CurtainLitGreen: "curtain_lit_green",
    CurtainLitRed: "curtain_lit_red",
    Rubber: "rubber",
    Coal: "coal",
    Soot: "soot",
    Water: "water",
    Glass: "glass",
    GlassClear: "glass_clear",
    LitWindow: "lit_window",
    Mirror: "mirror",
    Sodium: "sodium",
    Bulb: "bulb",
    Tube: "tube",
    RedLight: "red_light",
    NeonRed: "neon_red",
    NeonPink: "neon_pink",
    NeonCyan: "neon_cyan",
    NeonGreen: "neon_green",
    NeonGold: "neon_gold",
    Flame: "flame",
    Screen: "screen",
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_what_the_files_write() {
        for &material in Material::ALL {
            let written = ron::to_string(&material).unwrap();
            assert_eq!(written, material.name(), "{material:?}");
            assert_eq!(Material::named(material.name()), Some(material));
        }
    }
}
