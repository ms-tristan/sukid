//! Mirrors: what is made of [`Material::Mirror`](sukid_shared::city::Material::Mirror) shows the
//! world, players included, as they'd see themselves.
//!
//! A mirror is a window on the same world seen from the other side of its glass: a camera stands
//! where the eye is mirrored, looks out through the glass, and draws exactly what fits in it. Its
//! picture is the glass's texture, and says how far each pixel is as the world's own does (see
//! `retro.wesl`), so that the print inks what is in the mirror as it inks the rest.
//!
//! One mirror shows the world at a time, the nearest seen: the others keep what they showed last.

use super::camera::Viewer;
use super::city::{CityBuilding, CityPart};
use super::players::{GestureBones, LocalPlayer};
use super::render::{Lighting, RetroMaterial, RetroWorld};
use super::{PresentationSystems, first_person};
use crate::AppState;
use bevy::camera::primitives::{Frustum, Sphere};
use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::camera::{CameraProjection, CameraUpdateSystems, Hdr, RenderTarget, SubCameraView};
use bevy::image::ImageSampler;
use bevy::light::NotShadowCaster;
use bevy::math::Vec3A;
use bevy::mesh::VertexAttributeValues;
use bevy::mesh::skinning::SkinnedMesh;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::{DebandDither, NoIndirectDrawing, Tonemapping};
use bevy::transform::TransformSystems;
use std::collections::HashMap;
use sukid_shared::arena::Arena;

/// Narrower than this, a face is a mirror's edge, in meters.
const NARROWEST: f32 = 0.2;
/// Further than this, a mirror keeps what it showed last, in meters.
const SEEN_FROM: f32 = 14.0;
/// How fine what it shows is: about a line of the picture for a line of it from a meter and a half away.
const TEXELS_PER_METER: f32 = 192.0;
/// How far from the eye what it shows is drawn, in meters.
const MIRRORED: f32 = 40.0;
/// What only mirrors show: the local player's head (see [`copy_own_body`]).
const LAYER: usize = 3;

pub(super) fn plugin(app: &mut App) {
    // Once the last city is gone: a mirror of its own, just built, would leave its camera behind.
    app.add_systems(Update, (hang.after(CityBuilding), copy_own_body));
    app.add_systems(
        PostUpdate,
        look_through
            .after(PresentationSystems::Camera)
            .before(TransformSystems::Propagate)
            .before(CameraUpdateSystems),
    );
}

/// The face of a mirror, in the world.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(super) struct Mirror {
    pub center: Vec3,
    /// Out of the glass, towards who looks in it.
    pub normal: Vec3,
    pub up: Vec3,
    /// How wide and how high it is.
    pub size: Vec2,
}

impl Mirror {
    /// The mirror whose flat face, looking along `normal`, goes around `points`, upright; none for a
    /// face as narrow as its edges.
    fn around(normal: Vec3, points: &[Vec3]) -> Option<Self> {
        let up = (Vec3::Y - normal * normal.y).normalize_or(Vec3::Z);
        let right = up.cross(normal);
        let flat = |p: &Vec3| Vec2::new(p.dot(right), p.dot(up));
        let least = points.iter().map(flat).reduce(Vec2::min)?;
        let most = points.iter().map(flat).reduce(Vec2::max)?;
        let (size, middle) = (most - least, (least + most) / 2.0);
        // A hair in front of what it is the face of.
        let depth = points.first()?.dot(normal) + 0.002;
        (size.min_element() > NARROWEST).then_some(Self {
            center: right * middle.x + up * middle.y + normal * depth,
            normal,
            up,
            size,
        })
    }

    /// The one between four corners, counter-clockwise seen from its front.
    pub fn between(corners: [Vec3; 4]) -> Option<Self> {
        let [a, b, c, _] = corners;
        Self::around((b - a).cross(c - a).try_normalize()?, &corners)
    }

    /// Those of a mesh placed by `at`: its wide faces.
    pub fn of_mesh(mesh: &Mesh, at: &Transform) -> Vec<Self> {
        let mut faces: Vec<(Vec3, Vec<Vec3>)> = Vec::new();
        for triangle in mesh.triangles().into_iter().flatten() {
            let corners = triangle.vertices.map(|p| at.transform_point(p));
            let [a, b, c] = corners;
            let Some(normal) = (b - a).cross(c - a).try_normalize() else {
                continue;
            };
            let same = |(n, points): &&mut (Vec3, Vec<Vec3>)| {
                n.dot(normal) > 0.999 && (points[0] - a).dot(normal).abs() < 1e-3
            };
            match faces.iter_mut().find(same) {
                Some((_, points)) => points.extend(corners),
                None => faces.push((normal, corners.to_vec())),
            }
        }
        (faces.iter())
            .filter_map(|(normal, points)| Self::around(*normal, points))
            .collect()
    }

    /// Where its glass stands: facing along its `z`.
    fn place(&self) -> Transform {
        let axes = Mat3::from_cols(self.up.cross(self.normal), self.up, self.normal);
        Transform::from_translation(self.center).with_rotation(Quat::from_mat3(&axes))
    }

    /// The camera that sees what it shows an eye at `eye`; none from behind it.
    fn camera(&self, eye: Vec3) -> Option<(Transform, Through)> {
        let away = (eye - self.center).dot(self.normal);
        if away < 0.01 {
            return None;
        }
        let from = eye - self.normal * (2.0 * away);
        // Looking out of the glass, right is where left is for who looks in it.
        let right = self.normal.cross(self.up);
        let axes = Mat3::from_cols(right, self.up, -self.normal);
        let to = self.center - from;
        let (middle, half) = (Vec2::new(to.dot(right), to.dot(self.up)), self.size / 2.0);
        Some((
            Transform::from_translation(from).with_rotation(Quat::from_mat3(&axes)),
            Through {
                glass: Rect::from_center_half_size(middle, half),
                away,
            },
        ))
    }
}

/// What is seen through a glass across the view, `away` meters ahead, and past it alone: nothing
/// before it is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Through {
    /// Where the glass is around the axis of the view, in meters.
    glass: Rect,
    away: f32,
}

impl CameraProjection for Through {
    /// Bevy's: the near plane at 1, the far one at infinity.
    fn get_clip_from_view(&self) -> Mat4 {
        let (size, middle) = (self.glass.size(), self.glass.center());
        let near = self.away;
        Mat4::from_cols(
            Vec4::new(2.0 * near / size.x, 0.0, 0.0, 0.0),
            Vec4::new(0.0, 2.0 * near / size.y, 0.0, 0.0),
            Vec4::new(2.0 * middle.x / size.x, 2.0 * middle.y / size.y, 0.0, -1.0),
            Vec4::new(0.0, 0.0, near, 0.0),
        )
    }

    fn get_clip_from_view_for_sub(&self, _: &SubCameraView) -> Mat4 {
        self.get_clip_from_view()
    }

    /// The glass is what it is, whatever it is drawn in.
    fn update(&mut self, _: f32, _: f32) {}

    /// What is further isn't drawn: a mirror hangs in a room.
    fn far(&self) -> f32 {
        MIRRORED
    }

    fn get_frustum_corners(&self, z_near: f32, z_far: f32) -> [Vec3A; 8] {
        let Rect { min, max } = self.glass;
        let corners = |z: f32| {
            [
                (max.x, min.y),
                (max.x, max.y),
                (min.x, max.y),
                (min.x, min.y),
            ]
            .map(|(x, y)| Vec3A::new(x, y, 0.0) * (z.abs() / self.away) + Vec3A::Z * z)
        };
        let ([a, b, c, d], [e, f, g, h]) = (corners(z_near), corners(z_far));
        [a, b, c, d, e, f, g, h]
    }
}

/// The camera that draws what a mirror shows.
#[derive(Component)]
pub(super) struct Behind(Entity);

/// A camera behind some glass, which draws what is seen in it on `picture`: before the world is, and only
/// once it is switched on.
pub(super) fn behind_glass(picture: Handle<Image>) -> impl Bundle {
    (
        Camera3d::default(),
        Camera {
            // Before what the glass is seen in.
            order: -1,
            is_active: false,
            ..default()
        },
        RenderTarget::Image(picture.into()),
        // As the world's own camera (see `camera`), but for the print: it's inked once.
        Hdr,
        Tonemapping::None,
        DebandDither::Disabled,
        Msaa::Off,
        NoIndirectDrawing,
        RenderLayers::from_layers(&[0, LAYER]),
    )
}

/// Gives each new mirror its glass, and the camera behind it.
fn hang(
    new: Query<(Entity, &Mirror), Added<Mirror>>,
    world: Res<RetroWorld>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<RetroMaterial>>,
    mut commands: Commands,
) {
    for (entity, mirror) in &new {
        let texels = (mirror.size * TEXELS_PER_METER).round().as_uvec2();
        let texels = texels.clamp(UVec2::splat(32), UVec2::splat(1024));
        let mut image =
            Image::new_target_texture(texels.x, texels.y, TextureFormat::Rgba16Float, None);
        image.sampler = ImageSampler::linear();
        let image = images.add(image);
        let mut glass = Mesh::from(Rectangle::from_size(mirror.size));
        // Seen from behind, what is on the right is on the left.
        if let Some(VertexAttributeValues::Float32x2(uvs)) =
            glass.attribute_mut(Mesh::ATTRIBUTE_UV_0)
        {
            for uv in uvs {
                uv[0] = 1.0 - uv[0];
            }
        }
        // Silver, as it ages: a little dark, a little green.
        let material = world
            .material(Color::linear_rgb(0.8, 0.86, 0.82), Lighting::Mirror)
            .with_texture(Some(image.clone()));
        let camera = commands
            .spawn((
                Name::new("Mirror camera"),
                CityPart,
                DespawnOnExit(AppState::InGame),
                behind_glass(image),
                Projection::custom(Through {
                    glass: Rect::from_center_size(Vec2::ZERO, mirror.size),
                    away: 1.0,
                }),
            ))
            .id();
        commands.entity(entity).insert((
            Name::new("Mirror"),
            mirror.place(),
            Mesh3d(meshes.add(glass)),
            MeshMaterial3d(materials.add(material)),
            NotShadowCaster,
            Behind(camera),
        ));
    }
}

/// Puts the camera of the nearest mirror seen where the eye is mirrored in it, once the eye is where
/// it will be this frame.
pub(super) fn look_through(
    viewer: Option<Single<(&Transform, &Frustum), (With<Viewer>, Without<Mirror>)>>,
    mirrors: Query<(&Mirror, &Behind)>,
    arena: Option<Res<Arena>>,
    mut cameras: Query<(&mut Camera, &mut Transform, &mut Projection), Without<Viewer>>,
) {
    let seen = viewer.and_then(|viewer| {
        let (eye, frustum) = (viewer.0.translation, viewer.1);
        (mirrors.iter())
            .filter(|(mirror, _)| {
                // The frustum is the last frame's: a little wider, for an eye that turns.
                let around = Sphere {
                    center: mirror.center.into(),
                    radius: mirror.size.length() / 2.0 + 1.0,
                };
                mirror.center.distance(eye) < SEEN_FROM
                    && frustum.intersects_sphere(&around, false)
                    && arena
                        .as_ref()
                        .is_none_or(|arena| in_sight(arena, eye, mirror))
            })
            .filter_map(|(mirror, behind)| Some((mirror, behind.0, mirror.camera(eye)?)))
            .min_by(|a, b| {
                let far = |mirror: &Mirror| mirror.center.distance_squared(eye);
                far(a.0).total_cmp(&far(b.0))
            })
    });
    for (_, behind) in &mirrors {
        let Ok((mut camera, mut place, mut projection)) = cameras.get_mut(behind.0) else {
            continue;
        };
        let through = seen.as_ref().filter(|(_, camera, _)| *camera == behind.0);
        if camera.is_active != through.is_some() {
            camera.is_active = through.is_some();
        }
        if let Some((_, _, (at, through))) = through {
            *place = *at;
            *projection = Projection::custom(*through);
        }
    }
}

/// Whether no wall hides the whole of `mirror` from `eye`: its middle, or one of its corners.
pub(super) fn in_sight(arena: &Arena, eye: Vec3, mirror: &Mirror) -> bool {
    let place = mirror.place();
    [
        (0.0, 0.0),
        (-0.4, -0.4),
        (0.4, -0.4),
        (0.4, 0.4),
        (-0.4, 0.4),
    ]
    .into_iter()
    .any(|(x, y)| {
        let on = place * (Vec2::new(x, y) * mirror.size).extend(0.1);
        let (way, far) = (on - eye).normalize_and_length();
        far < 0.1 || arena.stops_shot(eye, way, far).is_none()
    })
}

/// What mirrors alone show of the local player's body.
#[derive(Component)]
pub(super) struct Reflected;

/// The head of the local player's body in mirrors.
#[derive(Component)]
pub(super) struct ReflectedHead(pub Entity);

/// The local player doesn't see its own head, whose bone is shrunk to nothing (see
/// [`first_person`]): for mirrors, its body is drawn once more, on a head that isn't.
fn copy_own_body(
    players: Query<(Entity, &GestureBones), (LocalPlayer, Without<ReflectedHead>)>,
    children: Query<&Children>,
    bones: Query<(&Transform, &ChildOf), Without<Mesh3d>>,
    skins: Query<(
        &Mesh3d,
        &MeshMaterial3d<RetroMaterial>,
        &SkinnedMesh,
        &ChildOf,
    )>,
    mut commands: Commands,
) {
    for (player, body) in &players {
        let Ok((place, neck)) = bones.get(body.head) else {
            continue;
        };
        let place = first_person::whole(*place);
        let head = (commands.spawn((Name::new("Reflected head"), place, neck.clone()))).id();
        let mut twins = HashMap::from([(body.head, head)]);
        for &bone in children.get(body.head).into_iter().flatten() {
            if let Ok((place, _)) = bones.get(bone) {
                twins.insert(bone, commands.spawn((*place, ChildOf(head))).id());
            }
        }
        for part in children.iter_descendants(player) {
            let Ok((mesh, material, skin, model)) = skins.get(part) else {
                continue;
            };
            let twin = |joint: &Entity| twins.get(joint).copied().unwrap_or(*joint);
            commands.spawn((
                Reflected,
                mesh.clone(),
                material.clone(),
                SkinnedMesh {
                    inverse_bindposes: skin.inverse_bindposes.clone(),
                    joints: skin.joints.iter().map(twin).collect(),
                },
                model.clone(),
                RenderLayers::layer(LAYER),
                NotShadowCaster,
                NoFrustumCulling,
            ));
        }
        commands.entity(player).insert(ReflectedHead(head));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mirror 0.8 m wide and 1.8 m high at the origin, facing `+x`.
    fn mirror() -> Mirror {
        let corner = |y: f32, z: f32| Vec3::new(0.0, y, z);
        let corners = [
            corner(-0.9, 0.4),
            corner(-0.9, -0.4),
            corner(0.9, -0.4),
            corner(0.9, 0.4),
        ];
        Mirror::between(corners).unwrap()
    }

    #[test]
    fn a_mirror_faces_who_looks_in_it() {
        let mirror = mirror();
        assert!(mirror.normal.distance(Vec3::X) < 1e-5);
        assert!(mirror.size.distance(Vec2::new(0.8, 1.8)) < 1e-5);
        assert!(mirror.camera(Vec3::new(-1.0, 0.0, 0.0)).is_none());
        let box_of_it = Mesh::from(Cuboid::new(0.02, 1.8, 0.8));
        let faces = Mirror::of_mesh(&box_of_it, &Transform::IDENTITY);
        assert_eq!(faces.len(), 2, "{faces:?}");
        for face in faces {
            assert!(face.size.distance(mirror.size) < 1e-4, "{face:?}");
        }
    }

    /// What a mirror shows of a point is where the line from the eye to that point's reflection goes
    /// through the glass.
    #[test]
    fn it_shows_things_where_they_are_reflected() {
        let mirror = mirror();
        for (eye, seen) in [
            (Vec3::new(2.0, 0.5, 0.3), Vec3::new(2.0, 0.5, 0.3)),
            (Vec3::new(3.0, 0.6, -1.0), Vec3::new(4.0, -0.2, 1.5)),
            (Vec3::new(0.4, 0.2, 0.9), Vec3::new(6.0, 1.0, -9.0)),
        ] {
            let (camera, through) = mirror.camera(eye).unwrap();
            let clip =
                through.get_clip_from_view() * camera.to_matrix().inverse() * seen.extend(1.0);
            let drawn = clip.truncate() / clip.w;
            assert!((0.0..1.0).contains(&drawn.z), "{drawn}");
            // On the glass, its texture turned around.
            let glass = Vec3::new(-drawn.x, drawn.y, 0.0) * mirror.size.extend(0.0) / 2.0;
            let on_glass = mirror.place() * glass;
            let reflection = seen.with_x(2.0 * mirror.center.x - seen.x);
            let way = (reflection - eye).normalize();
            let crossed = eye + way * ((mirror.center.x - eye.x) / way.x);
            assert!(on_glass.distance(crossed) < 1e-3, "{on_glass} {crossed}");
        }
    }
}
