//! Fires that burn in the scenery: a barrel's, a memorial's, a boiler's. The fixtures say where with
//! boxes of the flames' material, which aren't drawn: each heap of them is a [`Fire`] instead, a
//! looping sprite standing up towards the camera, embers flying off it.

use super::PresentationSystems;
use super::camera::Viewer;
use super::city::CityPart;
use super::effects::Effects;
use super::render::{Lighting, RetroMaterial, RetroWorld};
use super::textures::{Texture, TextureLibrary};
use crate::AppState;
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use bevy::transform::TransformSystems;

/// The frames of the texture: so many a row, over two rows.
const COLUMNS: usize = 4;
const FRAMES: usize = 2 * COLUMNS;
const FRAMES_PER_SECOND: f32 = 13.0;
/// Boxes this near each other are one fire, in meters.
const HEAP: f32 = 0.4;
/// How much wider and higher a fire burns than its boxes, whose tips it doesn't fill.
const SPREAD: Vec2 = Vec2::new(2.0, 2.1);
/// Thinner than this, in meters, its boxes are a fire seen in a hole: it stays in it, a little out of
/// what is around it.
const HOLE: f32 = 0.1;
const OUT_OF_THE_HOLE: f32 = 0.02;
const HOLE_SPREAD: Vec2 = Vec2::new(1.5, 1.35);
/// Embers fly off the fires this near the camera, in meters, so many a second.
const EMBERS_SEEN: f32 = 25.0;
const EMBERS_PER_SECOND: f32 = 5.0;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<FireAssets>();
    app.add_observer(draw);
    app.add_systems(
        PostUpdate,
        burn.after(PresentationSystems::Camera)
            .before(TransformSystems::Propagate)
            .run_if(in_state(AppState::InGame)),
    );
}

/// A fire standing on its place, `size` wide and high. One is two sprites, out of step.
#[derive(Component, Clone, Copy, Debug)]
#[require(Transform, Visibility)]
struct Fire {
    size: Vec2,
    /// How many frames ahead of the clock it is.
    ahead: usize,
    /// Until its next ember, in seconds: `None` for one that throws none.
    ember: Option<f32>,
    /// Where its hole looks, or the opposite: `None` for one that stands in the open, and turns to
    /// the camera.
    hole: Option<Vec3>,
}

/// The boxes of flames met while the scenery is built, each heap within its corners.
#[derive(Default)]
pub(super) struct Fires(Vec<(Vec3, Vec3)>);

impl Fires {
    pub fn add(&mut self, corners: &[Vec3]) {
        let low = corners.iter().copied().fold(Vec3::MAX, Vec3::min);
        let high = corners.iter().copied().fold(Vec3::MIN, Vec3::max);
        let near = |(a, b): &&mut (Vec3, Vec3)| {
            (low - HEAP).cmple(*b).all() && (high + HEAP).cmpge(*a).all()
        };
        match self.0.iter_mut().find(near) {
            Some((a, b)) => (*a, *b) = (a.min(low), b.max(high)),
            None => self.0.push((low, high)),
        }
    }

    pub fn add_mesh(&mut self, mesh: &Mesh, transform: &Transform) {
        let Some(VertexAttributeValues::Float32x3(points)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            return;
        };
        let points: Vec<Vec3> = (points.iter())
            .map(|&point| transform.transform_point(point.into()))
            .collect();
        // Face by face: a mesh may hold several heaps, far apart.
        for face in points.chunks(4) {
            self.add(face);
        }
    }

    pub fn light(&mut self, commands: &mut Commands) {
        for (index, (low, high)) in self.0.drain(..).enumerate() {
            let size = high - low;
            let axis = if size.x < size.z { Vec3::X } else { Vec3::Z };
            let hole = Some(axis).filter(|axis| size.dot(*axis) < HOLE);
            let in_a_hole = hole.is_some();
            let spread = if in_a_hole { HOLE_SPREAD } else { SPREAD };
            let size = Vec2::new(size.x.max(size.z), size.y) * spread;
            let foot = ((low + high) / 2.0).with_y(low.y);
            for (behind, scale) in [(0, 1.0), (3, 0.7)] {
                commands.spawn((
                    Name::new("Fire"),
                    CityPart,
                    DespawnOnExit(AppState::InGame),
                    Transform::from_translation(foot),
                    Fire {
                        size: size * scale,
                        ahead: index * 5 + behind,
                        ember: (behind == 0 && !in_a_hole).then_some(0.0),
                        hole,
                    },
                ));
            }
        }
    }
}

/// A quad for each frame, a meter wide and high, its foot in the middle; and their material.
#[derive(Resource)]
struct FireAssets {
    frames: [Handle<Mesh>; FRAMES],
    material: Handle<RetroMaterial>,
}

impl FromWorld for FireAssets {
    fn from_world(world: &mut World) -> Self {
        let texture = world.resource::<TextureLibrary>().get(Texture::Fire);
        let material = world
            .resource::<RetroWorld>()
            .material(Color::WHITE, Lighting::Glow)
            .with_texture(Some(texture))
            .with_alpha_mode(AlphaMode::Add);
        let material = world.resource_mut::<Assets<RetroMaterial>>().add(material);
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        Self {
            frames: core::array::from_fn(|frame| meshes.add(frame_quad(frame))),
            material,
        }
    }
}

fn frame_quad(frame: usize) -> Mesh {
    let cell = Vec2::new(1.0 / COLUMNS as f32, 0.5);
    let corner = Vec2::new((frame % COLUMNS) as f32, (frame / COLUMNS) as f32) * cell;
    let mut mesh =
        Mesh::from(Rectangle::new(1.0, 1.0)).translated_by(Vec3::new(0.0, 0.5, OUT_OF_THE_HOLE));
    if let Some(VertexAttributeValues::Float32x2(uvs)) = mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0) {
        for uv in uvs {
            // A little inside its frame: the next one's edge would show.
            let within = Vec2::from(*uv).clamp(Vec2::splat(0.02), Vec2::splat(0.98));
            *uv = (corner + within * cell).into();
        }
    }
    mesh
}

fn draw(
    trigger: On<Add<Fire>>,
    fires: Query<&Fire>,
    assets: Res<FireAssets>,
    mut commands: Commands,
) {
    if let Ok(fire) = fires.get(trigger.entity) {
        commands.entity(trigger.entity).insert((
            Mesh3d(assets.frames[fire.ahead % FRAMES].clone()),
            MeshMaterial3d(assets.material.clone()),
        ));
    }
}

/// Shows each fire's frame, upright, turned towards the camera, and throws its embers.
fn burn(
    time: Res<Time>,
    viewer: Query<&Transform, (With<Viewer>, Without<Fire>)>,
    assets: Res<FireAssets>,
    mut fires: Query<(&mut Fire, &mut Transform, &mut Mesh3d)>,
    mut effects: Effects,
) {
    let Ok(viewer) = viewer.single() else {
        return;
    };
    let now = (time.elapsed_secs() * FRAMES_PER_SECOND) as usize;
    for (mut fire, mut transform, mut mesh) in &mut fires {
        let frame = &assets.frames[(now + fire.ahead) % FRAMES];
        if mesh.0 != *frame {
            mesh.0 = frame.clone();
        }
        let foot = transform.translation;
        let towards = (viewer.translation - foot).with_y(0.0);
        let facing = fire
            .hole
            .map_or(towards, |axis| axis * towards.dot(axis).signum());
        transform.rotation = Quat::from_rotation_y(facing.x.atan2(facing.z));
        transform.scale = fire.size.extend(1.0);
        if let Some(left) = &mut fire.ember
            && towards.length() < EMBERS_SEEN
        {
            *left -= time.delta_secs();
            if *left <= 0.0 {
                *left = 1.0 / EMBERS_PER_SECOND;
                effects.ember(foot + Vec3::Y * fire.size.y * 0.35);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_heaped_up_are_one_fire() {
        let mut fires = Fires::default();
        let cube = |at: Vec3| [at - 0.1, at + 0.1];
        fires.add(&cube(Vec3::ZERO));
        fires.add(&cube(Vec3::Y * 0.2));
        fires.add(&cube(Vec3::X * 6.0));
        assert_eq!(fires.0.len(), 2);
        assert_eq!(fires.0[0], (Vec3::splat(-0.1), Vec3::new(0.1, 0.3, 0.1)));
    }

    #[test]
    fn frames_are_the_texture_cut_in_eight() {
        let mesh = frame_quad(5);
        let Some(VertexAttributeValues::Float32x2(uvs)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            panic!("no UVs");
        };
        for uv in uvs {
            assert!(
                (0.25..0.5).contains(&uv[0]) && (0.5..1.0).contains(&uv[1]),
                "{uv:?}"
            );
        }
    }
}
