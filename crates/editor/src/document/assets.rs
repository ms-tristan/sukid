//! What a map brings along: importing models and textures, placing the models, and covering
//! things with the textures.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use bevy::math::{Vec2, Vec3};
use sukid_shared::city::{Element, Imported, SCALES};
use sukid_shared::model::parse_glb;
use sukid_shared::pack::{Asset, AssetKind, MAX_ASSETS, MAX_NAME, valid_name};
use sukid_shared::terrain::Surface;

use super::identity::Slot;
use super::{Document, Selection};

/// The biggest file that can be imported, in bytes: the pack travels to every player.
pub const MAX_FILE: usize = 16 * 1024 * 1024;

/// The biggest picture that can be imported, in pixels on a side: the game is a PS2-era one.
pub const MAX_TEXTURE_SIDE: u32 = 512;

/// The boxes around the models of an asset list: reading a file takes a moment, and the ghost of
/// a model being placed asks for its box at every frame. It starts again when the assets change.
#[derive(Clone, Debug, Default)]
pub struct BoundsCache(Arc<Mutex<(usize, HashMap<usize, (Vec3, Vec3)>)>>);

impl Document {
    /// The corners of the box around the `n`th model, measured from its file.
    pub fn model_bounds(&self, n: usize) -> Option<(Vec3, Vec3)> {
        let asset = self.nth_asset(AssetKind::Model, n)?;
        let identity = Arc::as_ptr(&self.assets) as usize;
        let mut cache = self.bounds.0.lock().unwrap_or_else(PoisonError::into_inner);
        if cache.0 != identity {
            *cache = (identity, HashMap::new());
        }
        if let Some(&bounds) = cache.1.get(&n) {
            return Some(bounds);
        }
        let model = parse_glb(&asset.bytes).ok()?;
        cache.1.insert(n, (model.min, model.max));
        Some((model.min, model.max))
    }

    /// The assets of a kind, in the order the map numbers them.
    pub fn assets_of(&self, kind: AssetKind) -> impl Iterator<Item = &Asset> {
        self.assets.iter().filter(move |asset| asset.kind == kind)
    }

    /// The `n`th asset of a kind.
    pub fn nth_asset(&self, kind: AssetKind, n: usize) -> Option<&Asset> {
        self.assets_of(kind).nth(n)
    }

    /// Brings a file into the map: a `.glb` model or a `.png` texture. Returns what it is called.
    pub fn import_asset(&mut self, path: &Path) -> Result<String, String> {
        let kind = match path
            .extension()
            .and_then(|extension| extension.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("glb") => AssetKind::Model,
            Some("png") => AssetKind::Texture,
            _ => return Err("Only .glb models and .png textures can be imported".into()),
        };
        let bytes = std::fs::read(path).map_err(|error| format!("Can't read it: {error}"))?;
        if bytes.len() > MAX_FILE {
            return Err(format!(
                "That file is over {} MiB",
                MAX_FILE / (1024 * 1024)
            ));
        }
        match kind {
            AssetKind::Model => {
                let model = parse_glb(&bytes).map_err(|error| error.to_string())?;
                if !(model.max - model.min).is_finite() {
                    return Err("The model has no size".into());
                }
            }
            AssetKind::Texture => check_png(&bytes)?,
        }
        if self.assets.len() >= MAX_ASSETS {
            return Err(format!("A map brings at most {MAX_ASSETS} assets"));
        }
        let name = self.free_name(path);
        self.checkpoint_now();
        Arc::make_mut(&mut self.assets).push(Asset {
            name: name.clone(),
            kind,
            bytes,
        });
        self.touch_city();
        Ok(name)
    }

    /// A name for the file that no asset has yet: its own, cleaned, and numbered if it must be.
    fn free_name(&self, path: &Path) -> String {
        let file = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("asset");
        let mut clean: String = file
            .chars()
            .map(|c| if valid_name(&c.to_string()) { c } else { '_' })
            .collect();
        clean.truncate(MAX_NAME);
        let taken = |name: &str| self.assets.iter().any(|asset| asset.name == name);
        if !taken(&clean) {
            return clean;
        }
        let (stem, extension) = clean.rsplit_once('.').unwrap_or((&clean, ""));
        (2..)
            .map(|n| {
                let stem: String = stem.chars().take(MAX_NAME - 8).collect();
                format!("{stem}-{n}.{extension}")
            })
            .find(|name| !taken(name))
            .unwrap_or(clean)
    }

    /// How many elements and painted cells use the `n`th asset of a kind.
    pub fn uses_of(&self, kind: AssetKind, n: usize) -> usize {
        let mut uses = 0;
        for element in &self.map.elements {
            if let Element::Imported(model) = element {
                uses += match kind {
                    AssetKind::Model => usize::from(usize::from(model.asset) == n),
                    AssetKind::Texture => {
                        usize::from(model.texture.is_some_and(|t| usize::from(t) == n))
                    }
                };
            }
        }
        if kind == AssetKind::Texture
            && let Some(terrain) = &self.map.terrain
        {
            let slot = u8::try_from(n).ok();
            if slot.is_some() && terrain.highest_custom_slot() >= slot {
                for row in 0..terrain.rows() - 1 {
                    for column in 0..terrain.columns() - 1 {
                        uses += usize::from(
                            terrain.surface(column, row) == Surface::Custom(slot.unwrap_or(0)),
                        );
                    }
                }
            }
        }
        uses
    }

    /// Takes the `n`th asset of a kind out of the map, if nothing uses it (what comes after it
    /// moves up one place, and what points at those follows).
    pub fn remove_asset(&mut self, kind: AssetKind, n: usize) -> Result<(), String> {
        if self.nth_asset(kind, n).is_none() {
            return Ok(());
        }
        if self.uses_of(kind, n) > 0 {
            return Err("It is still used: take what uses it away first".into());
        }
        self.checkpoint_now();
        let index = self
            .assets
            .iter()
            .enumerate()
            .filter(|(_, asset)| asset.kind == kind)
            .nth(n)
            .map(|(index, _)| index);
        if let Some(index) = index {
            Arc::make_mut(&mut self.assets).remove(index);
        }
        let after = |place: u8| {
            if usize::from(place) > n {
                place - 1
            } else {
                place
            }
        };
        for element in &mut self.map.elements {
            if let Element::Imported(model) = element {
                match kind {
                    AssetKind::Model => model.asset = after(model.asset),
                    AssetKind::Texture => model.texture = model.texture.map(after),
                }
            }
        }
        if kind == AssetKind::Texture
            && let Some(terrain) = self.map.terrain.as_mut()
        {
            for row in 0..terrain.rows() - 1 {
                for column in 0..terrain.columns() - 1 {
                    if let Surface::Custom(slot) = terrain.surface(column, row) {
                        terrain.set_surface(column, row, Surface::Custom(after(slot)));
                    }
                }
            }
        }
        self.touch_city();
        Ok(())
    }

    /// The element for the `n`th model of the map, standing at `at`, turned by `yaw`: its box is
    /// measured from the file.
    pub fn imported_element(&self, n: usize, at: Vec2, yaw: f32) -> Option<Element> {
        let (min, max) = self.model_bounds(n)?;
        let mut imported = Imported::new(u8::try_from(n).ok()?, at, min, max);
        imported.yaw = yaw;
        // A model bigger than the map would hide it all: it comes in at a sensible size.
        let size = max - min;
        let longest = size.x.max(size.z).max(size.y);
        if longest > 60.0 {
            imported.scale = (60.0 / longest).max(*SCALES.start());
        }
        Some(Element::Imported(imported))
    }

    /// Puts the `n`th model of the map on it.
    pub fn add_imported(&mut self, n: usize, at: Vec2, yaw: f32) -> Option<Selection> {
        let element = self.imported_element(n, at, yaw)?;
        Some(self.add_element(element))
    }

    /// The imported model at an index of the elements.
    pub fn imported(&self, selection: Selection) -> Option<&Imported> {
        match self.slot(selection)? {
            Slot::Element(i) => match self.map.elements.get(i)? {
                Element::Imported(model) => Some(model),
                _ => None,
            },
            _ => None,
        }
    }

    /// How many times bigger than it is laid out something is, if it can be scaled.
    pub fn scale(&self, selection: Selection) -> Option<f32> {
        match self.slot(selection)? {
            Slot::Element(i) => self.map.elements.get(i)?.scale(),
            Slot::Prop(i) => Some(self.map.props.get(i)?.scale),
            _ => None,
        }
    }

    /// Scales what can be (within the limits the game accepts), around its middle. Returns
    /// whether it changed.
    pub fn set_scale(&mut self, selection: Selection, scale: f32) -> bool {
        let scale = scale.clamp(*SCALES.start(), *SCALES.end());
        let Some(slot) = self.slot(selection) else {
            return false;
        };
        match slot {
            Slot::Element(i) => {
                let Some(current) = self
                    .map
                    .elements
                    .get_mut(i)
                    .and_then(|element| element.scale_mut())
                else {
                    return false;
                };
                if scale == *current {
                    return false;
                }
                *current = scale;
                self.touch_city();
            }
            Slot::Prop(i) => {
                let Some(prop) = self.map.props.get_mut(i) else {
                    return false;
                };
                if scale == prop.scale {
                    return false;
                }
                prop.scale = scale;
                self.touch_objects();
            }
            _ => return false,
        }
        true
    }

    /// Covers an imported model with the `n`th texture (`None`: its own colors).
    pub fn set_texture(&mut self, selection: Selection, texture: Option<u8>) {
        let Some(Slot::Element(i)) = self.slot(selection) else {
            return;
        };
        if let Some(Element::Imported(model)) = self.map.elements.get_mut(i)
            && model.texture != texture
        {
            model.texture = texture;
            self.touch_city();
        }
    }
}

/// Checks that bytes are a PNG picture of a size the game can draw, from its header alone.
pub fn check_png(bytes: &[u8]) -> Result<(), String> {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 33 || !bytes.starts_with(SIGNATURE) || &bytes[12..16] != b"IHDR" {
        return Err("That is not a PNG picture".into());
    }
    let side =
        |at: usize| u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    let (width, height) = (side(16), side(20));
    if width == 0 || height == 0 || width > MAX_TEXTURE_SIDE || height > MAX_TEXTURE_SIDE {
        return Err(format!(
            "Textures are at most {MAX_TEXTURE_SIDE} x {MAX_TEXTURE_SIDE} pixels (this one is {width} x {height}): the game looks like a PS2 one"
        ));
    }
    Ok(())
}

/// The box around the model a file holds, for the editor's help text.
pub fn describe_bounds(min: Vec3, max: Vec3) -> String {
    let size = max - min;
    format!("{:.1} x {:.1} x {:.1} m", size.x, size.y, size.z)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use sukid_shared::model::sample_glb;

    /// A folder of its own, with a model and a texture in it.
    fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("sukid-editor-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("rock.glb"), sample_glb()).unwrap();
        let dirt = Path::new(env!("CARGO_MANIFEST_DIR")).join("../client/assets/textures/dirt.png");
        std::fs::copy(dirt, folder.join("moss.png")).unwrap();
        std::fs::write(folder.join("notes.txt"), "hello").unwrap();
        folder
    }

    fn document() -> Document {
        Document::blank(Vec2::splat(100.0), true)
    }

    #[test]
    fn models_and_textures_come_in_and_nothing_else() {
        let folder = folder("import");
        let mut doc = document();
        assert_eq!(
            doc.import_asset(&folder.join("rock.glb")).unwrap(),
            "rock.glb"
        );
        assert_eq!(
            doc.import_asset(&folder.join("moss.png")).unwrap(),
            "moss.png"
        );
        assert!(doc.import_asset(&folder.join("notes.txt")).is_err());
        assert!(doc.import_asset(&folder.join("missing.glb")).is_err());
        // The same file again gets a name of its own.
        assert_eq!(
            doc.import_asset(&folder.join("rock.glb")).unwrap(),
            "rock-2.glb"
        );
        assert_eq!(doc.assets_of(AssetKind::Model).count(), 2);
        assert_eq!(doc.assets_of(AssetKind::Texture).count(), 1);
        // It is a change to undo, and the map is not sound until it is saved with them.
        assert!(doc.is_dirty());
        assert!(doc.undo());
        assert_eq!(doc.assets.len(), 2);
        std::fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn pictures_must_be_small_and_real() {
        assert!(check_png(b"GIF89a....").is_err());
        let mut header = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        header.extend(2048u32.to_be_bytes());
        header.extend(16u32.to_be_bytes());
        header.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
        assert!(check_png(&header).unwrap_err().contains("512"));
    }

    #[test]
    fn a_model_is_placed_with_its_box_and_saved_with_the_map() {
        let folder = folder("place");
        let mut doc = document();
        doc.import_asset(&folder.join("rock.glb")).unwrap();
        let placed = doc.add_imported(0, Vec2::new(5.0, 6.0), 0.5).unwrap();
        let model = *doc.imported(placed).unwrap();
        assert_eq!(
            (model.asset, model.at, model.yaw),
            (0, Vec2::new(5.0, 6.0), 0.5)
        );
        assert_eq!(model.max - model.min, Vec3::new(2.0, 3.0, 0.0));
        // It is a thing of the map like any other: it moves, turns and is found where it stands.
        assert_eq!(doc.turns(placed), Some(crate::document::Turns::Free));
        assert!(doc.footprint(placed).is_some());
        let path = folder.join("test.sukmap");
        doc.save(&path).unwrap();
        let again = Document::open(&path).unwrap();
        assert_eq!(again.map, doc.map);
        assert_eq!(again.assets, doc.assets);
        assert!(!again.is_dirty());
        std::fs::remove_dir_all(folder).ok();
    }

    #[test]
    fn what_is_in_use_stays_and_the_rest_moves_up() {
        let folder = folder("remove");
        let mut doc = document();
        doc.import_asset(&folder.join("rock.glb")).unwrap();
        doc.import_asset(&folder.join("moss.png")).unwrap();
        let placed = doc.add_imported(0, Vec2::ZERO, 0.0).unwrap();
        assert!(doc.remove_asset(AssetKind::Model, 0).is_err());
        // A texture painted on the ground, then another one: removing the first is refused.
        doc.import_asset(&folder.join("moss.png")).unwrap();
        let terrain = doc.map.terrain.as_mut().unwrap();
        terrain.set_surface(2, 2, Surface::Custom(1));
        assert!(doc.remove_asset(AssetKind::Texture, 1).is_err());
        assert!(doc.remove_asset(AssetKind::Texture, 0).is_ok());
        // The second texture is now the first, and what was painted with it follows.
        assert_eq!(
            doc.map.terrain.as_ref().unwrap().surface(2, 2),
            Surface::Custom(0)
        );
        doc.set_texture(placed, Some(0));
        assert_eq!(doc.imported(placed).unwrap().texture, Some(0));
        assert!(doc.problem().is_none(), "{:?}", doc.problem());
        std::fs::remove_dir_all(folder).ok();
    }
}
