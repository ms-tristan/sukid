//! The 3D models a map brings: read from a binary glTF (`.glb`) into plain data, the same way on
//! the editor (which measures them when they are imported) and in the game (which draws them).
//!
//! Only what the game's look needs is read: the triangles, with their normals, and the base color
//! of each material. Textures inside the file are left aside: the city's surfaces are projected
//! from the map's own textures, so that an imported model looks like the rest of the world.

use bevy::math::{Mat3, Mat4, Vec3, Vec4};
use gltf::{Gltf, Node, buffer::Source};

/// The most triangles an imported model may have: a few thousand for a building is the game's
/// look, and this leaves room.
pub const MAX_TRIANGLES: usize = 60_000;

/// A part of a model: triangles that share a material.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    /// Three indices of `positions` per triangle.
    pub indices: Vec<u32>,
    /// The base color of its material, linear RGBA.
    pub color: Vec4,
}

/// A model, in meters, `y` up, as the file's scene lays it out.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelData {
    pub parts: Vec<Part>,
    /// The corners of the box around all of it.
    pub min: Vec3,
    pub max: Vec3,
}

impl ModelData {
    /// How many triangles it has.
    pub fn triangles(&self) -> usize {
        self.parts.iter().map(|part| part.indices.len() / 3).sum()
    }
}

/// Why a model can't be used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ModelError {
    #[error("not a binary glTF (.glb) file: {0}")]
    NotGltf(String),
    #[error("the model has nothing to draw")]
    Empty,
    #[error("the model has {0} triangles: at most {MAX_TRIANGLES}")]
    TooHeavy(usize),
    #[error("the model's nodes are nested more than {MAX_DEPTH} deep (or lead back to themselves)")]
    TooDeep,
    #[error("the model has a value that isn't a finite number")]
    NotFinite,
}

/// Reads the default scene of a `.glb`.
pub fn parse_glb(bytes: &[u8]) -> Result<ModelData, ModelError> {
    let gltf = Gltf::from_slice(bytes).map_err(|error| ModelError::NotGltf(error.to_string()))?;
    let scene = gltf
        .default_scene()
        .or_else(|| gltf.scenes().next())
        .ok_or(ModelError::Empty)?;
    let mut parts = Vec::new();
    let mut triangles = 0;
    for node in scene.nodes() {
        collect(&gltf, node, Mat4::IDENTITY, 0, &mut parts, &mut triangles)?;
    }
    let (mut min, mut max) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for position in parts.iter().flat_map(|part| &part.positions) {
        if !position.is_finite() {
            return Err(ModelError::NotFinite);
        }
        min = min.min(*position);
        max = max.max(*position);
    }
    if parts.is_empty() || min.x > max.x {
        return Err(ModelError::Empty);
    }
    Ok(ModelData { parts, min, max })
}

/// How deep the nodes of a model may be nested: a file whose nodes lead back to themselves would
/// never end.
const MAX_DEPTH: usize = 64;

fn collect(
    gltf: &Gltf,
    node: Node<'_>,
    parent: Mat4,
    depth: usize,
    parts: &mut Vec<Part>,
    triangles: &mut usize,
) -> Result<(), ModelError> {
    if depth > MAX_DEPTH {
        return Err(ModelError::TooDeep);
    }
    let matrix = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
    let normal_matrix = Mat3::from_mat4(matrix).inverse().transpose();
    if let Some(mesh) = node.mesh() {
        for primitive in mesh.primitives() {
            if primitive.mode() != gltf::mesh::Mode::Triangles {
                continue;
            }
            let reader = primitive.reader(|buffer| match buffer.source() {
                Source::Bin => gltf.blob.as_deref(),
                Source::Uri(_) => None,
            });
            let Some(positions) = reader.read_positions() else {
                continue;
            };
            let positions: Vec<Vec3> = positions
                .map(|p| matrix.transform_point3(Vec3::from(p)))
                .collect();
            let indices: Vec<u32> = match reader.read_indices() {
                Some(indices) => indices.into_u32().collect(),
                None => (0..positions.len() as u32).collect(),
            };
            if !indices.len().is_multiple_of(3)
                || indices.iter().any(|&i| i as usize >= positions.len())
            {
                return Err(ModelError::NotGltf(
                    "a mesh points outside its vertices".into(),
                ));
            }
            *triangles += indices.len() / 3;
            if *triangles > MAX_TRIANGLES {
                return Err(ModelError::TooHeavy(*triangles));
            }
            let normals: Vec<Vec3> = match reader.read_normals() {
                Some(normals) => normals
                    .map(|n| (normal_matrix * Vec3::from(n)).normalize_or_zero())
                    .collect(),
                None => flat_normals(&positions, &indices),
            };
            let color = Vec4::from(
                primitive
                    .material()
                    .pbr_metallic_roughness()
                    .base_color_factor(),
            );
            parts.push(Part {
                positions,
                normals,
                indices,
                color,
            });
        }
    }
    for child in node.children() {
        collect(gltf, child, matrix, depth + 1, parts, triangles)?;
    }
    Ok(())
}

/// The normals of a mesh that came without: each vertex takes the sum of the faces it is in.
fn flat_normals(positions: &[Vec3], indices: &[u32]) -> Vec<Vec3> {
    let mut normals = vec![Vec3::ZERO; positions.len()];
    for triangle in indices.as_chunks::<3>().0 {
        let [a, b, c] = triangle.map(|i| i as usize);
        let face = (positions[b] - positions[a]).cross(positions[c] - positions[a]);
        normals[a] += face;
        normals[b] += face;
        normals[c] += face;
    }
    normals
        .into_iter()
        .map(|n| n.try_normalize().unwrap_or(Vec3::Y))
        .collect()
}

/// A binary glTF of one triangle, `x` from 0 to 2, `y` from 0 to 3, on the plane `z = 1`,
/// under a node that moves it 10 m along `x`: made by hand, for the tests that need a model.
pub fn sample_glb() -> Vec<u8> {
    let mut bin = Vec::new();
    for value in [0.0f32, 0.0, 1.0, 2.0, 0.0, 1.0, 0.0, 3.0, 1.0] {
        bin.extend(value.to_le_bytes());
    }
    let json = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],
        "nodes":[{{"mesh":0,"translation":[10,0,0]}}],
        "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"material":0}}]}}],
        "materials":[{{"pbrMetallicRoughness":{{"baseColorFactor":[1,0.5,0.25,1]}}}}],
        "accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3",
                       "min":[0,0,1],"max":[2,3,1]}}],
        "bufferViews":[{{"buffer":0,"byteLength":{len}}}],
        "buffers":[{{"byteLength":{len}}}]}}"#,
        len = bin.len()
    );
    glb_of(&json, &bin)
}

/// A binary glTF made of a JSON description and a binary chunk.
fn glb_of(json: &str, bin: &[u8]) -> Vec<u8> {
    let mut json = json.as_bytes().to_vec();
    while !json.len().is_multiple_of(4) {
        json.push(b' ');
    }
    let total = 12 + 8 + json.len() + 8 + bin.len();
    let mut glb = Vec::new();
    glb.extend(b"glTF");
    glb.extend(2u32.to_le_bytes());
    glb.extend((total as u32).to_le_bytes());
    glb.extend((json.len() as u32).to_le_bytes());
    glb.extend(b"JSON");
    glb.extend(&json);
    glb.extend((bin.len() as u32).to_le_bytes());
    glb.extend(b"BIN\0");
    glb.extend(bin);
    glb
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_is_read_with_its_nodes_applied() {
        let model = parse_glb(&sample_glb()).unwrap();
        assert_eq!(model.triangles(), 1);
        assert_eq!(model.min, Vec3::new(10.0, 0.0, 1.0));
        assert_eq!(model.max, Vec3::new(12.0, 3.0, 1.0));
        let part = &model.parts[0];
        assert_eq!(part.color, Vec4::new(1.0, 0.5, 0.25, 1.0));
        // No normals in the file: the face's own, which looks along +z or -z.
        assert!(part.normals.iter().all(|n| n.z.abs() > 0.99));
    }

    #[test]
    fn nodes_that_lead_back_to_themselves_are_refused_not_followed_for_ever() {
        let cycle = r#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],
                        "nodes":[{"children":[0]}]}"#;
        assert_eq!(parse_glb(&glb_of(cycle, &[])), Err(ModelError::TooDeep));
    }

    #[test]
    fn what_is_not_a_model_is_refused() {
        assert!(matches!(
            parse_glb(b"not a model"),
            Err(ModelError::NotGltf(_))
        ));
        assert!(parse_glb(&[]).is_err());
    }
}
