//! What windows show of what is before them. All glass reflects the light around it, cheaply (see
//! retro.wesl's `before_glass`); the panes nearest to the camera show the world itself, whoever stands
//! before them included.
//!
//! Every pane in a same plane, a side of a train, the front of a shop, shows its part of one picture: the
//! world seen from where the eye is mirrored in that plane, cut at the glass. The planes of the two nearest
//! panes in sight have one each, drawn in turn, one every other frame: a view of the world costs about as
//! much whatever its size. None is when a mirror already has its own (see [`super::mirrors`]). A picture a
//! few frames old still says what is seen through each point of the glass, which it is looked up by,
//! wherever the glass has gone since.

use super::PresentationSystems;
use super::camera::Viewer;
use super::effects::Shard;
use super::glass::Glass;
use super::mirrors::{Behind, Mirror, behind_glass, in_sight, look_through};
use super::render::{RetroMaterial, RetroWorld};
use crate::AppState;
use bevy::camera::primitives::{Frustum, Sphere};
use bevy::camera::{CameraUpdateSystems, RenderTarget};
use bevy::image::ImageSampler;
use bevy::math::ops;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::transform::TransformSystems;
use sukid_shared::arena::Arena;

/// How big a picture is: what is mirrored in a window is soft, and half as fine as the world.
const PICTURE: UVec2 = UVec2::new(360, 225);
/// Further than this, glass only shows the light around it, in meters.
const SEEN_FROM: f32 = 12.0;
/// How far what it shows is drawn, in meters.
const FAR: f32 = 40.0;
/// Panes this near to being in the same plane are in it, in meters: the windows of a train and of its doors.
const SAME_PLANE: f32 = 0.1;
/// How much nearer other panes have to be to take the place of those shown.
const KEPT: f32 = 0.7;
/// How fast a picture comes and goes, per second.
const FADE: f32 = 5.0;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Reflections>()
        .add_systems(Update, find_faces)
        .add_systems(
            PostUpdate,
            reflect
                .after(PresentationSystems::Camera)
                .after(look_through)
                .before(TransformSystems::Propagate)
                .before(CameraUpdateSystems),
        );
}

/// An empty picture of what is before some panes.
pub(super) fn picture() -> Image {
    let mut image =
        Image::new_target_texture(PICTURE.x, PICTURE.y, TextureFormat::Rgba16Float, None);
    image.sampler = ImageSampler::linear();
    image
}

/// The wide faces of a pane, in its own space.
#[derive(Component)]
struct Faces(Vec<Mirror>);

/// Finds the faces of the glass just drawn.
fn find_faces(
    new: Query<
        (Entity, &Mesh3d, &MeshMaterial3d<RetroMaterial>),
        (Added<MeshMaterial3d<RetroMaterial>>, Without<Shard>),
    >,
    meshes: Res<Assets<Mesh>>,
    materials: Res<Assets<RetroMaterial>>,
    mut commands: Commands,
) {
    for (entity, mesh, material) in &new {
        if !(materials.get(&material.0)).is_some_and(RetroMaterial::is_glass) {
            continue;
        }
        if let Some(mesh) = meshes.get(&mesh.0) {
            let faces = Mirror::of_mesh(mesh, &Transform::IDENTITY);
            commands.entity(entity).try_insert(Faces(faces));
        }
    }
}

/// A face of a pane, in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Face {
    pane: Entity,
    index: usize,
    face: Mirror,
}

impl Face {
    fn new(pane: Entity, index: usize, face: &Mirror, place: &GlobalTransform) -> Self {
        let face = Mirror {
            center: place.transform_point(face.center),
            normal: place.rotation() * face.normal,
            up: place.rotation() * face.up,
            size: face.size,
        };
        Self { pane, index, face }
    }

    /// Its plane: facing out of the glass, and how far along that way.
    fn plane(&self) -> Vec4 {
        self.face
            .normal
            .extend(self.face.normal.dot(self.face.center))
    }

    fn is_in_plane_of(&self, other: &Self) -> bool {
        let (a, b) = (self.plane(), other.plane());
        a.truncate().dot(b.truncate()) > 0.999
            && (b.truncate().dot(self.face.center) - b.w).abs() < SAME_PLANE
    }

    /// How far `eye` is from it; none from behind it.
    fn away(&self, eye: Vec3) -> Option<f32> {
        let Mirror {
            center,
            normal,
            up,
            size,
        } = self.face;
        let from = eye - center;
        let over = from.dot(normal);
        let beside = Vec2::new(from.dot(up.cross(normal)), from.dot(up)).abs() - size / 2.0;
        (over > 0.02).then(|| beside.max(Vec2::ZERO).extend(over).length())
    }
}

/// The picture the panes of a plane show.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shown {
    face: Face,
    /// Where in the picture what is seen at a point of the pane is, in the pane's space; none when another
    /// pane of the plane has just become the nearest.
    clip_from_pane: Option<Mat4>,
    /// The same in the world, as of the last frame; none before it is first drawn.
    clip_from_world: Option<Mat4>,
    /// How much of it is shown, from 0 to 1.
    share: f32,
}

/// What the panes of glass show of the world.
#[derive(Resource, Default)]
pub(super) struct Reflections {
    shown: [Option<Shown>; 2],
    /// Which was drawn last.
    last: usize,
    /// Whether one was drawn the last frame.
    rests: bool,
}

impl Reflections {
    /// Of retro.wesl's `World`, `reflections` and `eye`, for a camera there.
    pub fn data(&self, eye: Vec3) -> Vec<Vec4> {
        let mut data = Vec::new();
        for shown in &self.shown {
            let one = shown.as_ref();
            let clip = (one.and_then(|one| one.clip_from_world)).unwrap_or(Mat4::IDENTITY);
            data.extend([clip.x_axis, clip.y_axis, clip.z_axis, clip.w_axis]);
            data.push(one.map_or(Vec4::ZERO, |one| one.face.plane()));
            data.push(Vec4::X * one.map_or(0.0, |one| one.share));
        }
        data.push(eye.extend(0.0));
        data
    }

    /// Gives the planes `wanted` their pictures, in place of those which aren't, once these are gone.
    fn give(&mut self, wanted: &[Face], dt: f32) {
        let mut new: Vec<Face> = wanted.to_vec();
        for shown in &mut self.shown {
            let Some(one) = shown else {
                continue;
            };
            let same = new.iter().position(|face| face.is_in_plane_of(&one.face));
            if let Some(same) = same {
                let face = new.swap_remove(same);
                if face.pane != one.face.pane {
                    // Whose space is another: `reflect` says where the picture is in it.
                    one.clip_from_pane = None;
                }
                one.face = face;
                if one.clip_from_world.is_some() {
                    one.share = (one.share + FADE * dt).min(1.0);
                }
            } else {
                one.share -= FADE * dt;
                if one.share <= 0.0 {
                    *shown = None;
                }
            }
        }
        for (shown, face) in (self.shown.iter_mut().filter(|shown| shown.is_none())).zip(new) {
            *shown = Some(Shown {
                face,
                clip_from_pane: None,
                clip_from_world: None,
                share: 0.0,
            });
        }
    }
}

/// Where a camera at `eye` is mirrored by the plane of `face`, and its view, which holds all of that of a
/// camera `lens`, and starts at the glass.
fn mirrored(eye: &Transform, lens: &PerspectiveProjection, face: &Face) -> (Transform, Projection) {
    let plane = face.plane();
    let normal = plane.truncate();
    // What is mirrored is turned around as well: the picture's right is the view's left, which leaves
    // the camera a camera, and which looking it up by the same matrix undoes.
    let mirror = Mat3::from_cols(
        Vec3::X - 2.0 * normal * normal.x,
        Vec3::Y - 2.0 * normal * normal.y,
        Vec3::Z - 2.0 * normal * normal.z,
    );
    let turned =
        mirror * Mat3::from_quat(eye.rotation) * Mat3::from_diagonal(Vec3::new(-1.0, 1.0, 1.0));
    let away = eye.translation.dot(normal) - plane.w;
    let place = Transform::from_translation(eye.translation - normal * (2.0 * away))
        .with_rotation(Quat::from_mat3(&turned));
    let shape = PICTURE.x as f32 / PICTURE.y as f32;
    let tall = ops::tan(lens.fov / 2.0) * (lens.aspect_ratio / shape).max(1.0);
    let view = PerspectiveProjection {
        fov: 2.0 * ops::atan(tall),
        aspect_ratio: shape,
        near: away,
        far: FAR,
        near_clip_plane: (place.rotation.inverse() * normal).extend(-away),
    };
    (place, Projection::Perspective(view))
}

type Pane = (
    Entity,
    &'static GlobalTransform,
    &'static Faces,
    Option<&'static Glass>,
    &'static InheritedVisibility,
);

/// Finds the panes that show the world, and puts the camera of one of their pictures where the eye is
/// mirrored in them, once the eye is where it will be this frame.
#[allow(clippy::too_many_arguments)]
fn reflect(
    viewer: Option<Single<(&Transform, &Frustum, &Projection), With<Viewer>>>,
    panes: Query<Pane>,
    arena: Option<Res<Arena>>,
    places: TransformHelper,
    mut cameras: Query<(Entity, &mut Camera), With<Before>>,
    mirrors: Query<&Camera, (With<Behind>, Without<Before>)>,
    time: Res<Time>,
    world: Res<RetroWorld>,
    mut reflections: ResMut<Reflections>,
    mut commands: Commands,
) {
    let Ok((camera, mut switch)) = cameras.single_mut() else {
        commands.spawn((
            Name::new("Reflections camera"),
            DespawnOnExit(AppState::InGame),
            Before,
            behind_glass(world.reflections[0].clone()),
        ));
        return;
    };
    let is_free = !mirrors.iter().any(|mirror| mirror.is_active);
    let mut drawn = false;
    if let Some(viewer) = viewer
        && let (eye, frustum, Projection::Perspective(lens)) = *viewer
    {
        let wanted = if is_free {
            nearest(
                eye.translation,
                frustum,
                &panes,
                arena.as_deref(),
                &reflections,
            )
        } else {
            Vec::new()
        };
        reflections.give(&wanted, time.delta_secs());
        // The one that wasn't drawn last, if both are to be.
        let last = reflections.last;
        let is_wanted = |shown: &Option<Shown>| {
            shown.is_some_and(|one| wanted.iter().any(|face| face.pane == one.face.pane))
        };
        let next = [1 - last, last]
            .into_iter()
            .find(|&next| is_wanted(&reflections.shown[next]))
            .filter(|_| !reflections.rests);
        for index in 0..2 {
            let Some(one) = &mut reflections.shown[index] else {
                continue;
            };
            // Where it is this frame: a train's have moved.
            let Ok(place) = places.compute_global_transform(one.face.pane) else {
                continue;
            };
            let Ok((_, was, faces, ..)) = panes.get(one.face.pane) else {
                continue;
            };
            let Some(face) = faces.0.get(one.face.index) else {
                continue;
            };
            one.face = Face::new(one.face.pane, one.face.index, face, &place);
            // The last frame's places, the glass's and the picture's: what it shows stays where it is on the glass
            // of a car that moves, whichever pane is the nearest.
            one.clip_from_pane =
                (one.clip_from_pane).or_else(|| Some(one.clip_from_world? * was.to_matrix()));
            if next == Some(index) && one.face.away(eye.translation).is_some() {
                let (from, view) = mirrored(eye, lens, &one.face);
                let clip = view.get_clip_from_view() * from.to_matrix().inverse();
                one.clip_from_world = Some(clip);
                one.clip_from_pane = Some(clip * place.to_matrix());
                let target = RenderTarget::Image(world.reflections[index].clone().into());
                commands.entity(camera).insert((from, view, target));
                drawn = true;
            } else if let Some(clip) = one.clip_from_pane {
                one.clip_from_world = Some(clip * place.to_matrix().inverse());
            }
        }
        if let Some(next) = next.filter(|_| drawn) {
            reflections.last = next;
        }
    }
    reflections.rests = drawn;
    if switch.is_active != drawn {
        switch.is_active = drawn;
    }
}

/// The camera that draws what is before the glass.
#[derive(Component)]
struct Before;

/// The nearest panes in sight of `eye`, whole, of two planes at most.
fn nearest(
    eye: Vec3,
    frustum: &Frustum,
    panes: &Query<Pane>,
    arena: Option<&Arena>,
    reflections: &Reflections,
) -> Vec<Face> {
    let mut near: Vec<(f32, Face)> = Vec::new();
    for (pane, place, faces, glass, visible) in panes {
        // An open door's leaf may be hidden.
        if glass.is_some_and(|glass| glass.broken) || !visible.get() {
            continue;
        }
        for (index, face) in faces.0.iter().enumerate() {
            let face = Face::new(pane, index, face, place);
            let around = Sphere {
                center: face.face.center.into(),
                // The frustum is the last frame's: a little wider, for an eye that turns.
                radius: face.face.size.length() / 2.0 + 0.5,
            };
            if let Some(away) = face.away(eye).filter(|away| *away < SEEN_FROM)
                && frustum.intersects_sphere(&around, false)
            {
                let is_shown = |one: &Shown| one.face.is_in_plane_of(&face);
                let is_shown = reflections.shown.iter().flatten().any(is_shown);
                near.push((away * if is_shown { KEPT } else { 1.0 }, face));
            }
        }
    }
    near.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let mut chosen: Vec<Face> = Vec::new();
    for (_, face) in near {
        if chosen.len() == 2 {
            break;
        }
        if !chosen.iter().any(|other| face.is_in_plane_of(other))
            && arena.is_none_or(|arena| in_sight(arena, eye, &face.face))
        {
            chosen.push(face);
        }
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(pane: u32, center: Vec3, normal: Vec3) -> Face {
        Face {
            pane: Entity::from_raw_u32(pane).unwrap(),
            index: 0,
            face: Mirror {
                center,
                normal,
                up: Vec3::Y,
                size: Vec2::new(2.0, 1.0),
            },
        }
    }

    /// The point of a pane an eye sees something mirrored at is where the picture has that thing.
    #[test]
    fn a_pane_shows_things_where_they_are_mirrored() {
        let pane = face(1, Vec3::new(1.0, 1.6, -2.0), Vec3::Z);
        let eye = Transform::from_xyz(0.2, 1.7, 0.5).looking_at(Vec3::new(1.4, 1.2, -2.0), Vec3::Y);
        let lens = PerspectiveProjection {
            fov: 1.2,
            aspect_ratio: 1.6,
            ..default()
        };
        let (from, view) = mirrored(&eye, &lens, &pane);
        let clip_from_world = view.get_clip_from_view() * from.to_matrix().inverse();
        let in_picture = |p: Vec3| {
            let clip = clip_from_world * p.extend(1.0);
            clip.truncate() / clip.w
        };
        for seen in [Vec3::new(1.5, 1.0, 2.0), Vec3::new(3.0, 2.2, -1.0)] {
            let mirrored = seen.with_z(-4.0 - seen.z);
            let way = mirrored - eye.translation;
            let on_glass = eye.translation + way * ((-2.0 - eye.translation.z) / way.z);
            let (thing, glass) = (in_picture(seen), in_picture(on_glass));
            assert!(thing.xy().distance(glass.xy()) < 1e-4, "{thing} {glass}");
            assert!((0.0..1.0).contains(&thing.z), "{thing}");
        }
        // What is behind the glass isn't before it.
        assert!(in_picture(Vec3::new(1.2, 1.5, -2.3)).z > 1.0);
    }

    #[test]
    fn a_plane_has_one_picture_and_gives_it_up_slowly() {
        let window = face(1, Vec3::new(0.0, 2.0, 1.46), Vec3::NEG_Z);
        let leaf = face(2, Vec3::new(3.0, 2.0, 1.52), Vec3::NEG_Z);
        let across = face(3, Vec3::new(0.0, 2.0, -1.46), Vec3::Z);
        assert!(window.is_in_plane_of(&leaf) && !window.is_in_plane_of(&across));
        let mut reflections = Reflections::default();
        reflections.give(&[window, across], 0.1);
        assert!((reflections.shown.iter().flatten()).all(|new| new.share == 0.0));
        for drawn in reflections.shown.iter_mut().flatten() {
            drawn.clip_from_world = Some(Mat4::IDENTITY);
        }
        reflections.give(&[window, across], 0.1);
        reflections.give(&[leaf], 0.1);
        let [Some(kept), None] = reflections.shown else {
            panic!("{:?}", reflections.shown);
        };
        assert!(kept.face == leaf && kept.share > 0.4);
        reflections.give(&[across], 0.02);
        assert!(reflections.shown.iter().flatten().count() == 2);
    }
}
