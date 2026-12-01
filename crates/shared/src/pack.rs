//! The map file: a [`Map`] and the assets it brings (3D models, textures), in one compressed
//! container.
//!
//! A pack is what the server loads and what it sends to every client, so a map is one file to
//! share. The map is kept as the RON text its authors read and diff; the whole is deflated, which
//! makes the RON (terrain rows especially) a small fraction of its size. A file starting with
//! anything else than the container's magic is read as plain RON, so older maps keep working.

use std::io::Read;
use std::path::Path;
use std::sync::Arc;

use bevy::ecs::resource::Resource;
use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use serde::{Deserialize, Serialize};
use std::io::Write;

use crate::city::Element;
use crate::map::{Map, MapError};

/// What a pack starts with: its name and its format version.
const MAGIC: &[u8; 8] = b"SUKMAP\x01\0";

/// The extension of a pack, without the dot.
pub const EXTENSION: &str = "sukmap";

/// The biggest pack, compressed, that is read or sent, in bytes.
pub const MAX_PACK_LEN: usize = 48 * 1024 * 1024;

/// The most a pack may hold once unpacked: what bounds a malicious file that squeezes a lot into
/// a few bytes.
const MAX_UNPACKED: u64 = 128 * 1024 * 1024;

/// The most assets a map may bring.
pub const MAX_ASSETS: usize = 64;

/// The longest name of an asset, in characters.
pub const MAX_NAME: usize = 48;

/// What an asset is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AssetKind {
    /// A binary glTF (`.glb`) model, drawn as a static object.
    Model,
    /// A PNG image, to paint the ground or cover a model with.
    Texture,
}

/// A file a map brings along, named so that the map's elements can refer to it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asset {
    pub name: String,
    pub kind: AssetKind,
    pub bytes: Vec<u8>,
}

/// The assets of the map being played or edited, where the game and the editor draw them from.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct MapAssets(pub Arc<Vec<Asset>>);

impl MapAssets {
    /// The `n`th asset of a kind: how the map's models and textures are numbered.
    pub fn nth(&self, kind: AssetKind, n: usize) -> Option<&Asset> {
        self.0.iter().filter(|asset| asset.kind == kind).nth(n)
    }

    /// The asset called `name`, if it is a `kind`.
    pub fn get(&self, name: &str, kind: AssetKind) -> Option<&Asset> {
        self.0
            .iter()
            .find(|asset| asset.name == name && asset.kind == kind)
    }
}

/// A map and its assets.
#[derive(Clone, Debug, PartialEq)]
pub struct MapPack {
    pub map: Map,
    pub assets: Vec<Asset>,
}

/// What goes into the compressed part of the container.
#[derive(Serialize, Deserialize)]
struct Body {
    description: String,
    assets: Vec<Asset>,
}

/// Why a pack can't be used.
#[derive(Debug, thiserror::Error)]
pub enum PackError {
    #[error(transparent)]
    Map(#[from] MapError),
    #[error("can't read the map file: {0}")]
    Io(#[from] std::io::Error),
    #[error("the map file is damaged: {0}")]
    Damaged(String),
    #[error("the map file unpacks to more than {} MiB", MAX_UNPACKED / (1024 * 1024))]
    TooBig,
    #[error("the map file is over {} MiB packed: players couldn't download it", MAX_PACK_LEN / (1024 * 1024))]
    TooLong,
    #[error("a map may bring at most {MAX_ASSETS} assets")]
    TooManyAssets,
    #[error(
        "`{0}` is not a valid name for an asset: letters, digits, `.`, `_` and `-`, at most {MAX_NAME}"
    )]
    BadName(String),
    #[error("a map that brings assets must be saved as a .sukmap pack, not as RON text")]
    NeedsPack,
    #[error("two assets are called `{0}`")]
    Duplicate(String),
    #[error("the map uses {what} that it doesn't bring")]
    Missing { what: &'static str },
}

/// Refuses a pack that is too big, unpacked or packed.
fn within_limits(unpacked: usize, packed: usize) -> Result<(), PackError> {
    if unpacked as u64 > MAX_UNPACKED {
        Err(PackError::TooBig)
    } else if packed > MAX_PACK_LEN {
        Err(PackError::TooLong)
    } else {
        Ok(())
    }
}

/// Whether `name` can name an asset.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= MAX_NAME
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

impl MapPack {
    /// A pack of a map alone.
    pub fn of(map: Map) -> Self {
        Self {
            map,
            assets: Vec::new(),
        }
    }

    /// Refuses what can't be shared: a map the rules refuse, assets without a good name.
    pub fn check(&self) -> Result<(), PackError> {
        self.map.check()?;
        if self.assets.len() > MAX_ASSETS {
            return Err(PackError::TooManyAssets);
        }
        self.check_references()?;
        for (i, asset) in self.assets.iter().enumerate() {
            if !valid_name(&asset.name) {
                return Err(PackError::BadName(asset.name.clone()));
            }
            if self.assets[..i]
                .iter()
                .any(|other| other.name == asset.name)
            {
                return Err(PackError::Duplicate(asset.name.clone()));
            }
        }
        Ok(())
    }

    /// Whether every model and texture the map points at is in the pack.
    fn check_references(&self) -> Result<(), PackError> {
        let count = |kind| {
            self.assets
                .iter()
                .filter(|asset| asset.kind == kind)
                .count()
        };
        let (models, textures) = (count(AssetKind::Model), count(AssetKind::Texture));
        for element in &self.map.elements {
            if let Element::Imported(model) = element {
                if usize::from(model.asset) >= models {
                    return Err(PackError::Missing { what: "a model" });
                }
                if model.texture.is_some_and(|t| usize::from(t) >= textures) {
                    return Err(PackError::Missing { what: "a texture" });
                }
            }
        }
        let painted = self
            .map
            .terrain
            .as_ref()
            .and_then(|t| t.highest_custom_slot());
        if painted.is_some_and(|slot| usize::from(slot) >= textures) {
            return Err(PackError::Missing { what: "a texture" });
        }
        Ok(())
    }

    /// The container: the magic, then the deflated map and assets.
    pub fn to_bytes(&self) -> Result<Vec<u8>, PackError> {
        self.check()?;
        let body = Body {
            description: self.map.to_ron()?,
            assets: self.assets.clone(),
        };
        let raw = postcard::to_stdvec(&body).map_err(|e| PackError::Damaged(e.to_string()))?;
        let mut encoder = DeflateEncoder::new(MAGIC.to_vec(), Compression::best());
        encoder.write_all(&raw)?;
        let bytes = encoder.finish()?;
        // The mistake is told where it is made, not by every player's client.
        within_limits(raw.len(), bytes.len())?;
        Ok(bytes)
    }

    /// Reads a container, or a plain RON map (what the maps were before).
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, PackError> {
        let Some(packed) = bytes.strip_prefix(MAGIC) else {
            let text = core::str::from_utf8(bytes)
                .map_err(|_| PackError::Damaged("neither a pack nor RON text".into()))?;
            let pack = Self::of(Map::from_ron(text)?);
            // The same checks as for a pack: a map that points at assets it doesn't bring is
            // refused when it is read.
            pack.check()?;
            return Ok(pack);
        };
        let mut raw = Vec::new();
        DeflateDecoder::new(packed)
            .take(MAX_UNPACKED + 1)
            .read_to_end(&mut raw)
            .map_err(|e| PackError::Damaged(e.to_string()))?;
        if raw.len() as u64 > MAX_UNPACKED {
            return Err(PackError::TooBig);
        }
        let Body {
            description,
            assets,
        } = postcard::from_bytes(&raw).map_err(|e| PackError::Damaged(e.to_string()))?;
        let pack = Self {
            map: Map::from_ron(&description)?,
            assets,
        };
        pack.check()?;
        Ok(pack)
    }

    /// Opens a map file: a pack, or a RON map.
    pub fn load(path: &Path) -> Result<Self, PackError> {
        Self::from_bytes(&std::fs::read(path)?)
    }

    /// Writes the map alone as RON text, all at once. Refuses a map that brings assets.
    pub fn save_ron(&self, path: &Path) -> Result<(), PackError> {
        if !self.assets.is_empty() {
            return Err(PackError::NeedsPack);
        }
        self.check()?;
        write_beside(path, self.map.to_ron()?.as_bytes())
    }

    /// Writes the container, all at once: a file that is half written never replaces a good one.
    pub fn save(&self, path: &Path) -> Result<(), PackError> {
        write_beside(path, &self.to_bytes()?)
    }
}

/// Writes beside, then moves over the old file: a crash while saving can't leave half a map.
fn write_beside(path: &Path, bytes: &[u8]) -> Result<(), PackError> {
    let mut partial = path.as_os_str().to_owned();
    partial.push(".part");
    std::fs::write(&partial, bytes)?;
    std::fs::rename(&partial, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::Vec2;

    fn texture(name: &str, len: usize) -> Asset {
        Asset {
            name: name.into(),
            kind: AssetKind::Texture,
            bytes: (0..len).map(|i| (i * 7 % 251) as u8).collect(),
        }
    }

    #[test]
    fn a_pack_keeps_the_map_and_its_assets() {
        let mut pack = MapPack::of(Map::town_square());
        pack.assets = vec![texture("moss.png", 5_000), texture("brick.png", 70_000)];
        let bytes = pack.to_bytes().unwrap();
        assert!(bytes.starts_with(MAGIC));
        assert_eq!(MapPack::from_bytes(&bytes).unwrap(), pack);
    }

    #[test]
    fn the_container_is_much_smaller_than_the_text() {
        let text = Map::town_square().to_ron().unwrap();
        let bytes = MapPack::of(Map::town_square()).to_bytes().unwrap();
        assert!(
            bytes.len() * 2 < text.len(),
            "{} vs {}",
            bytes.len(),
            text.len()
        );
    }

    #[test]
    fn a_ron_file_stays_text_and_cannot_hold_assets() {
        let folder = std::env::temp_dir().join(format!("sukid-pack-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("plain.ron");
        let mut pack = MapPack::of(Map::empty(Vec2::splat(30.0)));
        pack.save_ron(&path).unwrap();
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("half_extent")
        );
        assert_eq!(MapPack::load(&path).unwrap(), pack);
        pack.assets.push(texture("moss.png", 4));
        assert!(matches!(pack.save_ron(&path), Err(PackError::NeedsPack)));
        std::fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn the_town_square_pack_opens() {
        // A map to try the pack with: it is edited like any other, so it only has to be sound.
        let pack = MapPack::from_bytes(include_bytes!("../maps/town_square.sukmap")).unwrap();
        assert!(pack.check().is_ok());
        assert!(pack.map.elements.contains(&Element::Ground));
        assert!(!pack.map.spawns.is_empty());
    }

    #[test]
    fn plain_ron_maps_still_open() {
        let map = Map::empty(Vec2::splat(30.0));
        let pack = MapPack::from_bytes(map.to_ron().unwrap().as_bytes()).unwrap();
        assert_eq!(pack, MapPack::of(map));
    }

    #[test]
    fn damaged_and_dishonest_files_are_refused() {
        let mut bytes = MapPack::of(Map::town_square()).to_bytes().unwrap();
        let cut = bytes.len() / 2;
        bytes.truncate(cut);
        assert!(MapPack::from_bytes(&bytes).is_err());
        assert!(MapPack::from_bytes(b"\xff\xfe nonsense").is_err());
        // A tiny file that unpacks to far more than allowed.
        let mut bomb = MAGIC.to_vec();
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::best());
        let zeros = vec![0u8; 1 << 20];
        for _ in 0..(MAX_UNPACKED >> 20) + 2 {
            encoder.write_all(&zeros).unwrap();
        }
        bomb.extend(encoder.finish().unwrap());
        assert!(matches!(MapPack::from_bytes(&bomb), Err(PackError::TooBig)));
    }

    #[test]
    fn a_map_can_only_use_what_its_pack_brings() {
        use crate::city::{Element, Imported};
        use crate::terrain::{Surface, Terrain};
        use bevy::math::Vec3;
        let mut pack = MapPack::of(Map::empty(Vec2::splat(10.0)));
        pack.map.elements.push(Element::Imported(Imported::new(
            0,
            Vec2::ZERO,
            Vec3::ZERO,
            Vec3::ONE,
        )));
        assert!(matches!(pack.check(), Err(PackError::Missing { .. })));
        pack.assets.push(Asset {
            name: "rock.glb".into(),
            kind: AssetKind::Model,
            bytes: vec![1],
        });
        assert!(pack.check().is_ok());
        // The ground painted with a texture needs the texture.
        let mut terrain = Terrain::flat(4.0, 4, 4).unwrap();
        terrain.set_surface(0, 0, Surface::Custom(0));
        pack.map.terrain = Some(terrain);
        assert!(matches!(pack.check(), Err(PackError::Missing { .. })));
        pack.assets.push(texture("moss.png", 10));
        assert!(pack.check().is_ok());
        assert_eq!(pack.assets.len(), 2);
    }

    #[test]
    fn a_pack_too_big_to_send_is_refused_where_it_is_made() {
        assert!(within_limits(1_000, 1_000).is_ok());
        assert!(matches!(
            within_limits(MAX_UNPACKED as usize + 1, 10),
            Err(PackError::TooBig)
        ));
        assert!(matches!(
            within_limits(10, MAX_PACK_LEN + 1),
            Err(PackError::TooLong)
        ));
    }

    #[test]
    fn a_ron_map_that_points_at_missing_assets_is_refused_when_read() {
        let text = "#![enable(unwrap_variant_newtypes)]
            (seed: 1, half_extent: (50.0, 50.0), spawns: [(0.0, 0.0, 0.0)], props: [],
             elements: [Imported(asset: 0, at: (1.0, 2.0), min: (0.0, 0.0, 0.0), max: (1.0, 1.0, 1.0))])";
        assert!(matches!(
            MapPack::from_bytes(text.as_bytes()),
            Err(PackError::Missing { .. })
        ));
    }

    #[test]
    fn assets_need_good_unique_names() {
        let mut pack = MapPack::of(Map::empty(Vec2::splat(10.0)));
        pack.assets = vec![texture("a b.png", 1)];
        assert!(matches!(pack.to_bytes(), Err(PackError::BadName(_))));
        pack.assets = vec![texture("a.png", 1), texture("a.png", 2)];
        assert!(matches!(pack.to_bytes(), Err(PackError::Duplicate(_))));
        pack.assets = vec![texture("../etc", 1)];
        assert!(pack.check().is_err());
    }
}
