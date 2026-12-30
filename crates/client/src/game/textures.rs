//! The world's textures: small (128 or 256 px), tiling, with few colors, as on a PS2. They're the
//! PNG files of `assets/textures/`, made by `tools/generate_textures.py`: replacing a file
//! replaces the texture.
//!
//! They're filtered like on the PS2 too: bilinear within a mip level, but no blending between
//! levels, so the distance shimmers a little. Bevy doesn't make mip levels for PNG files: they're
//! computed here once a texture is loaded.

use bevy::asset::AssetEvent;
use bevy::asset::RenderAssetUsages;
use bevy::image::{
    CompressedImageFormats, ImageAddressMode, ImageFilterMode, ImageLoaderSettings, ImageSampler,
    ImageSamplerDescriptor, ImageType,
};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Texture {
    Stone,
    Plaster,
    Wood,
    Planks,
    Slate,
    Tile,
    Cobbles,
    Flagstones,
    Foliage,
    Dirt,
    Sand,
    Bark,
    Iron,
    Canvas,
    Window,
    Water,
    Clouds,
    /// A light's corona.
    Glow,
    /// A cat's coat.
    Fur,
    /// A pigeon's plumage.
    Feathers,
    /// The hand that pets creatures (see `npcs::petting`).
    Hand,
    /// A splash of blood, or of oil, on the ground (see `wounds`).
    Blood,
    /// The same thrown on a wall, running down it.
    Spatter,
    /// A bullet's, in plaster or stone.
    BulletHole,
    /// The same in sheet metal.
    Dent,
    Flake,
    /// A puff of smoke (see `effects`).
    Smoke,
    /// A muzzle flash, or the fire of a blast (see `effects`).
    Flash,
    /// A fire burning, in eight frames (see [`super::flames`]).
    Fire,
    /// The mark a blast leaves on the ground (see `effects`).
    Scorch,
    /// A splat of spray paint (see `paint`), tinted by its colour.
    Spray,
    /// Cast concrete: panels, slabs, poles.
    Concrete,
    /// Courses of bricks, pale: tinted red or white.
    Bricks,
    /// Snow lying on things.
    Snow,
    Asphalt,
    /// Painted steel or wood, a little worn: tinted.
    Paint,
    Rust,
    /// Galvanised corrugated sheet.
    Corrugated,
    Linoleum,
    Parquet,
    Wallpaper,
    WallpaperAlt,
    /// A carpet hung on a wall, or on the floor.
    Carpet,
    /// Small square tiles: tinted terracotta.
    SmallTiles,
    /// Long tiles standing on end, glazed: the metro's walls, a kitchen's.
    GlazedTiles,
    /// Blocks of polished stone.
    Marble,
    Fabric,
    Coal,
    /// The needles of a pine.
    Needles,
    /// A birch's bark.
    Birch,
    /// Curtains drawn across a window.
    Curtain,
    /// Fast water and its foam, streaked along the flow (see `city`'s waters).
    Rapids,
    /// Boards long out in the weather, their grain along v: a single one, for boards drawn apart.
    Boards,
    /// Iron cast or forged, rusted through and through.
    CastIron,
    /// Green paint on steel, chipped, rust running from it.
    ChippedPaint,
    /// Old paint or gilding, crazed all over, neutral (tinted by what it is on).
    Crackle,
    /// The veneer of a fine piece of furniture, its grain along v.
    Rosewood,
}

impl Texture {
    const ALL: [Self; 57] = [
        Self::Stone,
        Self::Plaster,
        Self::Wood,
        Self::Planks,
        Self::Slate,
        Self::Tile,
        Self::Cobbles,
        Self::Flagstones,
        Self::Foliage,
        Self::Dirt,
        Self::Sand,
        Self::Bark,
        Self::Iron,
        Self::Canvas,
        Self::Window,
        Self::Water,
        Self::Clouds,
        Self::Glow,
        Self::Fur,
        Self::Feathers,
        Self::Hand,
        Self::Blood,
        Self::Spatter,
        Self::BulletHole,
        Self::Dent,
        Self::Flake,
        Self::Smoke,
        Self::Flash,
        Self::Fire,
        Self::Scorch,
        Self::Spray,
        Self::Concrete,
        Self::Bricks,
        Self::Snow,
        Self::Asphalt,
        Self::Paint,
        Self::Rust,
        Self::Corrugated,
        Self::Linoleum,
        Self::Parquet,
        Self::Wallpaper,
        Self::WallpaperAlt,
        Self::Carpet,
        Self::SmallTiles,
        Self::GlazedTiles,
        Self::Marble,
        Self::Fabric,
        Self::Coal,
        Self::Needles,
        Self::Birch,
        Self::Curtain,
        Self::Rapids,
        Self::Boards,
        Self::CastIron,
        Self::ChippedPaint,
        Self::Crackle,
        Self::Rosewood,
    ];

    /// The file, relative to the `assets` folder.
    fn path(self) -> &'static str {
        match self {
            Self::Stone => "textures/stone.png",
            Self::Plaster => "textures/plaster.png",
            Self::Wood => "textures/wood.png",
            Self::Planks => "textures/planks.png",
            Self::Slate => "textures/slate.png",
            Self::Tile => "textures/tile.png",
            Self::Cobbles => "textures/cobbles.png",
            Self::Flagstones => "textures/flagstones.png",
            Self::Foliage => "textures/foliage.png",
            Self::Dirt => "textures/dirt.png",
            Self::Sand => "textures/sand.png",
            Self::Bark => "textures/bark.png",
            Self::Iron => "textures/iron.png",
            Self::Canvas => "textures/canvas.png",
            Self::Window => "textures/window.png",
            Self::Water => "textures/water.png",
            Self::Clouds => "textures/clouds.png",
            Self::Glow => "textures/glow.png",
            Self::Fur => "textures/fur.png",
            Self::Feathers => "textures/feathers.png",
            Self::Hand => "textures/hand.png",
            Self::Blood => "textures/blood.png",
            Self::Spatter => "textures/spatter.png",
            Self::BulletHole => "textures/bullet_hole.png",
            Self::Dent => "textures/dent.png",
            Self::Flake => "textures/flake.png",
            Self::Smoke => "textures/smoke.png",
            Self::Flash => "textures/flash.png",
            Self::Fire => "textures/fire.png",
            Self::Scorch => "textures/scorch.png",
            Self::Spray => "textures/spray.png",
            Self::Concrete => "textures/concrete.png",
            Self::Bricks => "textures/bricks.png",
            Self::Snow => "textures/snow.png",
            Self::Asphalt => "textures/asphalt.png",
            Self::Paint => "textures/paint.png",
            Self::Rust => "textures/rust.png",
            Self::Corrugated => "textures/corrugated.png",
            Self::Linoleum => "textures/linoleum.png",
            Self::Parquet => "textures/parquet.png",
            Self::Wallpaper => "textures/wallpaper.png",
            Self::WallpaperAlt => "textures/wallpaper_alt.png",
            Self::Carpet => "textures/carpet.png",
            Self::SmallTiles => "textures/small_tiles.png",
            Self::GlazedTiles => "textures/glazed_tiles.png",
            Self::Marble => "textures/marble.png",
            Self::Fabric => "textures/fabric.png",
            Self::Coal => "textures/coal.png",
            Self::Needles => "textures/needles.png",
            Self::Birch => "textures/birch.png",
            Self::Curtain => "textures/curtain.png",
            Self::Rapids => "textures/rapids.png",
            Self::Boards => "textures/boards.png",
            Self::CastIron => "textures/cast_iron.png",
            Self::ChippedPaint => "textures/chipped_paint.png",
            Self::Crackle => "textures/crackle.png",
            Self::Rosewood => "textures/rosewood.png",
        }
    }

    /// How polished what it pictures is, from 0 to 1 (over 0.45, a floor mirrors), and how much its
    /// light parts stand out over its dark ones.
    pub const fn finish(self) -> (f32, f32) {
        match self {
            Self::Flagstones => (0.45, 0.9),
            Self::SmallTiles => (0.7, 1.0),
            Self::GlazedTiles => (0.8, 1.2),
            Self::Marble => (0.6, 0.6),
            Self::Linoleum => (0.62, 0.4),
            Self::Parquet => (0.6, 0.5),
            Self::Paint => (0.42, 0.5),
            Self::Iron | Self::Corrugated => (0.5, 0.8),
            Self::Window => (super::render::GLASS, 0.3),
            Self::Water | Self::Rapids => (0.8, 0.3),
            Self::Asphalt | Self::Cobbles | Self::Slate | Self::Tile => (0.35, 1.1),
            Self::Stone | Self::Bricks | Self::Concrete => (0.2, 1.3),
            Self::Rust | Self::Coal => (0.3, 1.4),
            Self::Boards => (0.2, 1.6),
            Self::CastIron => (0.4, 1.0),
            Self::ChippedPaint => (0.45, 0.7),
            Self::Crackle => (0.6, 0.8),
            Self::Rosewood => (0.6, 0.3),
            Self::Wood | Self::Planks => (0.25, 0.9),
            Self::Snow => (0.4, 0.8),
            Self::Plaster | Self::Dirt | Self::Sand | Self::Bark | Self::Birch => (0.05, 1.2),
            Self::Fabric | Self::Carpet | Self::Canvas | Self::Curtain => (0.0, 0.8),
            Self::Wallpaper | Self::WallpaperAlt => (0.1, 0.3),
            _ => (0.0, 0.0),
        }
    }

    /// How many meters one repetition of the texture covers on the city's surfaces.
    pub fn metres(self) -> f32 {
        match self {
            Self::Stone => 2.0,
            Self::Plaster => 3.0,
            Self::Wood | Self::Planks | Self::Bark => 1.5,
            Self::Slate | Self::Tile => 2.0,
            Self::Cobbles => 2.5,
            Self::Flagstones => 4.0,
            Self::Foliage | Self::Dirt | Self::Sand => 2.0,
            Self::Iron => 1.0,
            Self::Canvas => 2.0,
            Self::Window => 1.0,
            Self::Water => 3.0,
            Self::Rapids => 4.0,
            Self::Clouds
            | Self::Glow
            | Self::Hand
            | Self::Blood
            | Self::Spatter
            | Self::BulletHole
            | Self::Dent
            | Self::Flake
            | Self::Smoke
            | Self::Flash
            | Self::Fire
            | Self::Scorch
            | Self::Spray => 1.0,
            Self::Fur | Self::Feathers => 0.25,
            Self::Concrete | Self::Snow => 3.0,
            Self::Bricks
            | Self::Paint
            | Self::Rust
            | Self::Linoleum
            | Self::GlazedTiles
            | Self::Marble
            | Self::Carpet
            | Self::Coal
            | Self::Needles => 2.0,
            Self::Asphalt => 4.0,
            Self::Boards | Self::CastIron | Self::ChippedPaint | Self::Rosewood => 1.2,
            Self::Corrugated | Self::Parquet | Self::Birch | Self::Curtain => 1.5,
            Self::Wallpaper
            | Self::WallpaperAlt
            | Self::SmallTiles
            | Self::Fabric
            | Self::Crackle => 1.0,
        }
    }
}

impl Texture {
    /// Whether the texture gets mip levels. Coronas are soft gradients that don't
    /// shimmer; they were drawn blank with generated mip levels, and so are the other sprites
    /// (smoke, flashes). The hand, the blood and the scorch marks are cut out along their
    /// transparency, which averaged mip levels would blur.
    fn mipmapped(self) -> bool {
        !matches!(
            self,
            Self::Glow
                | Self::Hand
                | Self::Blood
                | Self::Spatter
                | Self::BulletHole
                | Self::Dent
                | Self::Flake
                | Self::Smoke
                | Self::Flash
                | Self::Fire
                | Self::Scorch
                | Self::Spray
        )
    }
}

/// Every texture, loaded at startup.
#[derive(Resource)]
pub(super) struct TextureLibrary(HashMap<Texture, Handle<Image>>);

impl TextureLibrary {
    pub fn get(&self, texture: Texture) -> Handle<Image> {
        self.0.get(&texture).cloned().unwrap_or_default()
    }
}

impl FromWorld for TextureLibrary {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>();
        let textures = Texture::ALL
            .into_iter()
            .map(|texture| {
                let handle = assets
                    .load_builder()
                    .with_settings(|settings: &mut ImageLoaderSettings| {
                        settings.sampler = ImageSampler::Descriptor(sampler());
                    })
                    .load(texture.path());
                (texture, handle)
            })
            .collect();
        Self(textures)
    }
}

/// An image of a map's own, from the bytes of a PNG file: sampled like the game's textures, with
/// their mip levels. `None` if it is not a PNG, or not one the game can draw.
pub(super) fn image_from_png(bytes: &[u8]) -> Option<Image> {
    let mut image = Image::from_buffer(
        bytes,
        ImageType::Extension("png"),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::Descriptor(sampler()),
        RenderAssetUsages::default(),
    )
    .ok()?;
    if !matches!(
        image.texture_descriptor.format,
        TextureFormat::Rgba8UnormSrgb | TextureFormat::Rgba8Unorm
    ) {
        return None;
    }
    let (data, levels) = with_mip_levels(image.data.as_deref()?, image.size());
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = levels;
    Some(image)
}

/// Repeating, bilinear, nearest mip level.
fn sampler() -> ImageSamplerDescriptor {
    ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Nearest,
        ..default()
    }
}

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<TextureLibrary>();
    app.add_systems(Update, add_mip_levels);
}

fn add_mip_levels(
    mut events: MessageReader<AssetEvent<Image>>,
    library: Res<TextureLibrary>,
    mut images: ResMut<Assets<Image>>,
) {
    for event in events.read() {
        let AssetEvent::LoadedWithDependencies { id } = event else {
            continue;
        };
        let mipmapped = library
            .0
            .iter()
            .any(|(texture, handle)| handle.id() == *id && texture.mipmapped());
        if !mipmapped {
            continue;
        }
        let Some(image) = images.get(*id) else {
            continue;
        };
        let format = image.texture_descriptor.format;
        if image.texture_descriptor.mip_level_count > 1
            || !matches!(
                format,
                TextureFormat::Rgba8UnormSrgb | TextureFormat::Rgba8Unorm
            )
        {
            continue;
        }
        let size = image.size();
        let Some(data) = image.data.as_deref() else {
            continue;
        };
        let (data, levels) = with_mip_levels(data, size);
        if let Some(mut image) = images.get_mut(*id) {
            image.data = Some(data);
            image.texture_descriptor.mip_level_count = levels;
        }
    }
}

/// The RGBA8 pixels of an image followed by its smaller mip levels, each half the size of the one
/// before (a 2×2 average), down to 1×1; and the number of levels.
fn with_mip_levels(pixels: &[u8], size: UVec2) -> (Vec<u8>, u32) {
    let mut data = pixels.to_vec();
    let mut level = pixels.to_vec();
    let mut size = size;
    let mut levels = 1;
    while size.x > 1 || size.y > 1 {
        let next = (size / 2).max(UVec2::ONE);
        let mut smaller = Vec::with_capacity((next.x * next.y * 4) as usize);
        for y in 0..next.y {
            for x in 0..next.x {
                for channel in 0..4 {
                    let mut sum = 0u32;
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let sx = (x * 2 + dx).min(size.x - 1);
                        let sy = (y * 2 + dy).min(size.y - 1);
                        sum += u32::from(level[((sy * size.x + sx) * 4 + channel) as usize]);
                    }
                    smaller.push(((sum + 2) / 4) as u8);
                }
            }
        }
        data.extend_from_slice(&smaller);
        level = smaller;
        size = next;
        levels += 1;
    }
    (data, levels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mip_levels_go_down_to_one_pixel() {
        let pixels = vec![200; 8 * 4 * 4];
        let (data, levels) = with_mip_levels(&pixels, UVec2::new(8, 4));
        // 8×4, 4×2, 2×1, 1×1.
        assert_eq!(levels, 4);
        assert_eq!(data.len(), (32 + 8 + 2 + 1) * 4);
        assert!(data.iter().all(|&value| value == 200));
    }

    #[test]
    fn mip_levels_average_the_pixels() {
        // A black and white checkerboard turns grey.
        let pixels: Vec<u8> = (0..4)
            .flat_map(|i| {
                let value = if i == 0 || i == 3 { 255 } else { 0 };
                [value; 4]
            })
            .collect();
        let (data, levels) = with_mip_levels(&pixels, UVec2::new(2, 2));
        assert_eq!(levels, 2);
        assert_eq!(&data[16..], &[128, 128, 128, 128]);
    }

    #[test]
    fn texture_files_exist() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        for texture in Texture::ALL {
            let path = assets.join(texture.path());
            assert!(path.is_file(), "missing {}", path.display());
        }
    }
}
