//! What a map brings (see `sukid_shared::pack`), made ready to draw: its models become meshes
//! with the colors of their file, and its textures become images in the game's own sampling.
//!
//! Reading a file takes a moment, and the city is built again at every edit of the editor: what
//! was read is kept, by the content of the file.

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use sukid_shared::model::{self, ModelData, Part};

use super::textures::image_from_png;

/// The files read so far.
#[derive(Resource, Default)]
pub(super) struct Imports {
    models: HashMap<u64, Option<Arc<ModelData>>>,
    images: HashMap<u64, Option<Handle<Image>>>,
}

fn fingerprint(bytes: &[u8]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

impl Imports {
    /// The model in a `.glb` file; `None` (and a warning, once) if the file is no good.
    pub fn model(&mut self, bytes: &[u8]) -> Option<Arc<ModelData>> {
        self.models
            .entry(fingerprint(bytes))
            .or_insert_with(|| match model::parse_glb(bytes) {
                Ok(model) => Some(Arc::new(model)),
                Err(error) => {
                    warn!("A model of the map can't be drawn: {error}");
                    None
                }
            })
            .clone()
    }

    /// The image of a PNG file, ready to tile on the ground and on models.
    pub fn image(&mut self, bytes: &[u8], images: &mut Assets<Image>) -> Option<Handle<Image>> {
        self.images
            .entry(fingerprint(bytes))
            .or_insert_with(|| {
                let image = image_from_png(bytes);
                if image.is_none() {
                    warn!("A texture of the map can't be drawn: it is not a PNG image");
                }
                image.map(|image| images.add(image))
            })
            .clone()
    }
}

/// A part of a model as a mesh: the city projects its textures by position, so it needs no UVs.
pub(super) fn mesh_of(part: &Part) -> Mesh {
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_POSITION,
        part.positions
            .iter()
            .map(|p| p.to_array())
            .collect::<Vec<_>>(),
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        part.normals
            .iter()
            .map(|n| n.to_array())
            .collect::<Vec<_>>(),
    );
    mesh.insert_indices(Indices::U32(part.indices.clone()));
    mesh
}
