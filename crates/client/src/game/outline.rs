//! Ink lines, by inverted hull: an inked mesh is drawn a second time with its front faces culled
//! and its vertices pushed outwards, so only the rim of that shell shows around it (see
//! hull.wesl). Add [`Inked`] to an entity with a mesh to outline it.

use super::camera::OrbitCamera;
use bevy::camera::visibility::RenderLayers;
use bevy::light::NotShadowCaster;
use bevy::mesh::skinning::SkinnedMesh;
use bevy::mesh::{MeshVertexBufferLayoutRef, VertexAttributeValues};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, Face, RenderPipelineDescriptor, SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;

/// The color of the lines.
const INK: Color = Color::srgb(0.04, 0.035, 0.045);

pub(super) fn plugin(app: &mut App) {
    app.add_plugins(MaterialPlugin::<Hull>::default())
        .add_systems(PreStartup, load_inks)
        .add_systems(Update, fit_screen_line)
        .add_observer(draw_outline);
}

/// The ink outline material: see hull.wesl.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct Hull {
    #[uniform(0)]
    colour: LinearRgba,
    /// Half of the line's width, in pixels.
    #[uniform(0)]
    width: f32,
}

impl Material for Hull {
    fn vertex_shader() -> ShaderRef {
        "shaders/hull.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "shaders/hull.wesl".into()
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // Only the back of the shell is drawn: its rim shows around the model.
        descriptor.primitive.cull_mode = Some(Face::Front);
        Ok(())
    }
}

/// Outlines the entity's mesh with an ink line.
#[derive(Component, Clone, Debug, Default)]
pub(super) struct Inked {
    /// The mesh the line is drawn from, if not the entity's own: see [`smoothed`].
    pub hull: Option<Handle<Mesh>>,
    /// A width in pixels, for what isn't drawn for the screen (the item icons). By default, the
    /// line of the screen.
    pub pixels: Option<f32>,
}

/// The width of the screen's ink line, in logical pixels.
const LINE_WIDTH: f32 = 2.0;

#[derive(Resource)]
struct Inks {
    screen: Handle<Hull>,
    /// The other ones, by width.
    fixed: HashMap<u32, Handle<Hull>>,
}

fn load_inks(mut commands: Commands, mut hulls: ResMut<Assets<Hull>>) {
    commands.insert_resource(Inks {
        screen: hulls.add(Hull {
            colour: INK.into(),
            width: LINE_WIDTH,
        }),
        fixed: HashMap::default(),
    });
}

/// Draws the line of an inked mesh: a child entity, deformed by the same skeleton if any.
fn draw_outline(
    add: On<Add<Inked>>,
    inked: Query<(&Inked, &Mesh3d, Option<&RenderLayers>, Option<&SkinnedMesh>)>,
    mut inks: ResMut<Inks>,
    mut hulls: ResMut<Assets<Hull>>,
    mut commands: Commands,
) {
    let Ok((ink, mesh, layers, skin)) = inked.get(add.entity) else {
        return;
    };
    let material = match ink.pixels {
        Some(width) => inks
            .fixed
            .entry(width.to_bits())
            .or_insert_with(|| {
                hulls.add(Hull {
                    colour: INK.into(),
                    width,
                })
            })
            .clone(),
        None => inks.screen.clone(),
    };
    let mut line = commands.spawn((
        ChildOf(add.entity),
        Mesh3d(ink.hull.clone().unwrap_or_else(|| mesh.0.clone())),
        MeshMaterial3d(material),
        NotShadowCaster,
    ));
    if let Some(layers) = layers {
        line.insert(layers.clone());
    }
    if let Some(skin) = skin {
        line.insert(skin.clone());
    }
}

/// The line keeps its width on screen: the shader counts in pixels of what the camera draws in,
/// which depend on the display's scale and on the render scale.
fn fit_screen_line(
    camera: Option<Single<&Camera, With<OrbitCamera>>>,
    inks: Res<Inks>,
    mut hulls: ResMut<Assets<Hull>>,
) {
    let Some(scale) = camera.and_then(|camera| camera.target_scaling_factor()) else {
        return;
    };
    let width = LINE_WIDTH * scale;
    // Only touched when it changes: a modified material is sent to the GPU again.
    if hulls
        .get(&inks.screen)
        .is_some_and(|hull| hull.width != width)
        && let Some(mut hull) = hulls.get_mut(&inks.screen)
    {
        hull.width = width;
    }
}

/// `mesh` with one normal per position, the mean of the faces meeting there. A hull pushed along
/// the normals of a hard edge would split open at that edge.
pub(super) fn smoothed(mesh: &Mesh) -> Mesh {
    let mut smooth = mesh.clone();
    let (
        Some(VertexAttributeValues::Float32x3(positions)),
        Some(VertexAttributeValues::Float32x3(normals)),
    ) = (
        mesh.attribute(Mesh::ATTRIBUTE_POSITION),
        mesh.attribute(Mesh::ATTRIBUTE_NORMAL),
    )
    else {
        return smooth;
    };
    // Vertices at the same place, within a tenth of a millimeter.
    let place = |p: &[f32; 3]| p.map(|c| (c * 1e4).round() as i32);
    let mut faces: HashMap<[i32; 3], Vec<Vec3>> = HashMap::default();
    for (position, normal) in positions.iter().zip(normals) {
        let normal = Vec3::from(*normal);
        let known = faces.entry(place(position)).or_default();
        // Each direction counts once, however many triangles share it.
        if !known.iter().any(|n| n.distance_squared(normal) < 1e-4) {
            known.push(normal);
        }
    }
    let averaged: Vec<[f32; 3]> = positions
        .iter()
        .zip(normals)
        .map(|(position, normal)| {
            let sum: Vec3 = faces[&place(position)].iter().sum();
            sum.try_normalize().map_or(*normal, |mean| mean.to_array())
        })
        .collect();
    smooth.insert_attribute(Mesh::ATTRIBUTE_NORMAL, averaged);
    smooth
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_of_a_smoothed_box_point_outwards_diagonally() {
        let mesh = smoothed(&Cuboid::from_length(2.0).into());
        let (
            Some(VertexAttributeValues::Float32x3(positions)),
            Some(VertexAttributeValues::Float32x3(normals)),
        ) = (
            mesh.attribute(Mesh::ATTRIBUTE_POSITION),
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL),
        )
        else {
            panic!("a box has positions and normals");
        };
        for (position, normal) in positions.iter().zip(normals) {
            let outwards = Vec3::from(*position).normalize();
            assert!(Vec3::from(*normal).distance(outwards) < 1e-3, "{normal:?}");
        }
    }
}
