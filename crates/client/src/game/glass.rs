//! Glass that breaks (see [`sukid_shared::glass`]): each pane is drawn on its own (see `city`, and
//! `trains` for a car's). Once the server says it is broken, only the teeth its frame holds are left of
//! it, for whoever comes later too; those there as it breaks see the rest of it fall (see
//! [`Effects::shatter`]), and hear the crash of it.

use super::effects::{Effects, crack, with_edges};
use super::mirrors::Mirror;
use crate::AppState;
use crate::audio::{PlaySound, SoundEffect, distance_volume};
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::city::rng::Rng;
use sukid_shared::glass::BrokenPanes;

/// A pane of glass of the city, by its place among the arena's.
#[derive(Component, Clone, Copy, Debug)]
#[require(Glass)]
pub(super) struct PaneVisual(pub usize);

/// A pane that breaks.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Glass {
    pub broken: bool,
}

/// What a broken pane was drawn as when it was whole.
#[derive(Component)]
struct Whole(Handle<Mesh>);

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        show_breaks
            .run_if(in_state(AppState::InGame))
            .run_if(resource_exists::<Arena>),
    );
    app.add_systems(PostUpdate, leave_teeth);
}

/// Breaks the panes of the city; those that break now shatter. What was broken before the player came
/// is only shown so.
fn show_breaks(
    glazing: Query<&BrokenPanes>,
    mut panes: Query<(&PaneVisual, &mut Glass)>,
    listener: Option<Single<&GlobalTransform, With<SpatialListener>>>,
    arena: Res<Arena>,
    mut seen: Local<Option<BrokenPanes>>,
    mut effects: Effects,
    mut commands: Commands,
) {
    let broken = glazing.iter().next().cloned().unwrap_or_default();
    // Not only when that changes: the panes may be drawn after it came.
    for (pane, mut glass) in &mut panes {
        glass.set_if_neq(Glass {
            broken: broken.is_broken(pane.0),
        });
    }
    if seen.as_ref() == Some(&broken) {
        return;
    }
    if let Some(before) = seen.take() {
        for index in broken.broken().filter(|&index| !before.is_broken(index)) {
            let Some(pane) = arena.panes().get(index) else {
                continue;
            };
            effects.shatter(pane.center, pane.half, pane.yaw, None);
            let volume = listener
                .as_ref()
                .map_or(1.0, |at| distance_volume(at.translation(), pane.center));
            if volume > 0.0 {
                commands.trigger(
                    PlaySound::new(SoundEffect::GlassBreak)
                        .at(pane.center)
                        .with_volume(volume),
                );
            }
        }
    }
    *seen = Some(broken);
}

/// Draws a broken pane as what is left of it in its frame, without what was on it (paint, holes).
fn leave_teeth(
    mut panes: Query<
        (
            Entity,
            &Glass,
            &mut Mesh3d,
            Option<&Whole>,
            Option<&Children>,
        ),
        Or<(Changed<Glass>, Added<Mesh3d>)>,
    >,
    mut on_it: Query<&mut Visibility>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
) {
    for (entity, glass, mut mesh, whole, children) in &mut panes {
        match (glass.broken, whole) {
            (true, None) => {
                let Some(left) = meshes.get(&mesh.0).map(|m| teeth(m, entity.to_bits())) else {
                    continue;
                };
                let whole = core::mem::replace(&mut mesh.0, meshes.add(left));
                commands.entity(entity).insert(Whole(whole));
            }
            (false, Some(whole)) => {
                mesh.0 = whole.0.clone();
                commands.entity(entity).remove::<Whole>();
            }
            _ => continue,
        }
        for &child in children.into_iter().flatten() {
            if let Ok(mut visibility) = on_it.get_mut(child) {
                *visibility = match glass.broken {
                    true => Visibility::Hidden,
                    false => Visibility::Inherited,
                };
            }
        }
    }
}

/// What a frame still holds of a pane drawn as `whole`, on both its faces.
fn teeth(whole: &Mesh, seed: u64) -> Mesh {
    // The light where it stands (see `render`): the same all over it.
    let shelter = match whole.attribute(Mesh::ATTRIBUTE_COLOR) {
        Some(VertexAttributeValues::Float32x4(colors)) => colors.first().map_or(0.0, |c| c[3]),
        _ => 0.0,
    };
    let (mut positions, mut normals, mut uvs, mut colors) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for face in Mirror::of_mesh(whole, &Transform::IDENTITY) {
        // Seen from behind, it broke the same: what is on the right is on the left.
        let behind = face.normal.dot(Vec3::new(1.0, 0.1, 0.7)) < 0.0;
        let right = face.up.cross(face.normal);
        let teeth = crack(face.size, &mut Rng::new(seed)).teeth;
        for (mut tooth, bright) in teeth.into_iter().flat_map(|tooth| with_edges(tooth, true)) {
            if behind {
                tooth = tooth.map(|p| p * Vec2::new(-1.0, 1.0));
                tooth.reverse();
            }
            for p in tooth {
                positions.push(face.center + right * p.x + face.up * p.y);
                normals.push(face.normal);
                // As a mirror's, which is seen from behind (see `mirrors`).
                uvs.push(Vec2::splat(0.5) - p / face.size);
                colors.push([bright, bright, bright, shelter]);
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_pane_keeps_its_teeth_on_both_faces_and_is_open_in_the_middle() {
        let pane = Cuboid::new(1.4, 1.2, 0.02).into();
        let left = teeth(&pane, 5);
        let (mut front, mut back) = (0.0, 0.0);
        let Some(VertexAttributeValues::Float32x3(corners)) =
            left.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("no corners");
        };
        for triangle in corners.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(triangle[i]));
            let area = (b - a).cross(c - a).z / 2.0;
            // Each faces out of the pane.
            assert!(area * a.z >= 0.0);
            *(if a.z > 0.0 { &mut front } else { &mut back }) += area.abs();
            for p in [a, b, c] {
                assert!(p.x.abs() > 0.4 || p.y.abs() > 0.3, "{p}");
            }
        }
        assert!(front > 0.05 && front < 0.6, "{front}");
        assert!((front - back).abs() < 1e-3, "{front} {back}");
    }

    #[test]
    fn a_pane_broken_before_it_is_drawn_is_only_its_teeth_until_it_is_mended() {
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .add_systems(Update, leave_teeth);
        let mut meshes = app.world_mut().resource_mut::<Assets<Mesh>>();
        let whole = meshes.add(Cuboid::new(1.4, 1.2, 0.02));
        let paint = app.world_mut().spawn(Visibility::Inherited).id();
        let pane = (app.world_mut())
            .spawn((Glass { broken: true }, Mesh3d(whole.clone())))
            .add_child(paint)
            .id();
        app.update();
        assert!(app.world().get::<Mesh3d>(pane).unwrap().0 != whole);
        assert_eq!(
            app.world().get::<Visibility>(paint),
            Some(&Visibility::Hidden)
        );
        app.world_mut().get_mut::<Glass>(pane).unwrap().broken = false;
        app.update();
        assert_eq!(app.world().get::<Mesh3d>(pane).unwrap().0, whole);
        assert_eq!(
            app.world().get::<Visibility>(paint),
            Some(&Visibility::Inherited)
        );
    }
}
