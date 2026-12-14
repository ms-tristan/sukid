//! Which handles a selection has in each mode, where they are, and which one the mouse is on.

use bevy::math::Vec3Swizzles;
use bevy::prelude::*;
use sukid_shared::city::{Element, PartShape, Rooftops, Row};

use super::Mode;
use super::drag::{self, Grab};
use crate::document::{Document, Edge, RowEnd, Selection, Turns};

/// One handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    /// Move: anywhere on the ground.
    Free,
    /// Move: along `x`.
    AxisX,
    /// Move: along `z`.
    AxisZ,
    /// Move: up and down (props).
    Height,
    /// Rotate: round the thing, about the vertical axis.
    Ring,
    /// Rotate a prop: tip it forward, about its own `x` axis.
    Pitch,
    /// Rotate a prop: roll it sideways, about its own `z` axis.
    Roll,
    /// Scale: a model, all of it at once, from its far corner.
    Uniform,
    /// Scale: an end of a row of houses.
    RowEnd(RowEnd),
    /// Scale: a side of a block of rooftops.
    Edge(Edge),
    /// Scale: a corner of a block of rooftops, as its side along `x` and its side along `z`.
    Corner(Edge, Edge),
    /// Scale: a face of a part, on the positive or negative side of one of its own axes (0 for
    /// `x`, 1 for `y`, 2 for `z`): the opposite face stays where it is.
    Face { axis: u8, positive: bool },
}

impl Handle {
    /// The color it is drawn in, the same for the same axis.
    pub(super) fn color(self) -> Color {
        match self {
            Self::Free => Color::srgb(1.0, 0.85, 0.2),
            Self::AxisX => Color::srgb(0.95, 0.3, 0.25),
            Self::AxisZ => Color::srgb(0.3, 0.5, 1.0),
            Self::Height | Self::Ring => Color::srgb(0.4, 0.9, 0.35),
            Self::Pitch => Color::srgb(0.95, 0.3, 0.25),
            Self::Roll => Color::srgb(0.3, 0.5, 1.0),
            Self::Uniform | Self::RowEnd(_) | Self::Edge(_) | Self::Corner(..) => Color::WHITE,
            Self::Face { axis: 0, .. } => Color::srgb(0.95, 0.3, 0.25),
            Self::Face { axis: 1, .. } => Color::srgb(0.4, 0.9, 0.35),
            Self::Face { .. } => Color::srgb(0.3, 0.5, 1.0),
        }
    }
}

/// A handle in the world.
#[derive(Clone, Copy, Debug)]
pub(super) struct Spec {
    pub handle: Handle,
    pub at: Vec3,
}

/// How high the handles of a row or a block stand above the ground, in meters.
const LIFT: f32 = 0.6;

/// The handles of a selection in a mode. `arm` is the length of the arrows, in meters. A group has
/// its handles at its middle, and no scale handles.
pub(super) fn specs(document: &Document, items: &[Selection], mode: Mode, arm: f32) -> Vec<Spec> {
    match items {
        [] => Vec::new(),
        [single] => single_specs(document, *single, mode, arm),
        group => group_specs(document, group, mode, arm),
    }
}

/// Whether a thing turns when its group does: it has a free yaw, or it is only a place.
fn orbits(document: &Document, item: Selection) -> bool {
    matches!(item, Selection::Spawn(_)) || document.turns(item) == Some(Turns::Free)
}

fn group_specs(document: &Document, items: &[Selection], mode: Mode, arm: f32) -> Vec<Spec> {
    let Some(at) = document.centroid(items) else {
        return Vec::new();
    };
    let mut specs = Vec::new();
    let mut add = |handle, at| specs.push(Spec { handle, at });
    match mode {
        Mode::Move => {
            add(Handle::Free, at);
            add(Handle::AxisX, at + Vec3::X * arm);
            add(Handle::AxisZ, at + Vec3::Z * arm);
            if items.iter().all(|&item| document.freedom(item).height) {
                add(Handle::Height, at + Vec3::Y * arm);
            }
        }
        Mode::Rotate => {
            if items.iter().any(|&item| orbits(document, item)) {
                add(Handle::Ring, at + Vec3::NEG_Z * arm * RING);
            }
        }
        Mode::Select | Mode::Scale => {}
    }
    specs
}

fn single_specs(document: &Document, selection: Selection, mode: Mode, arm: f32) -> Vec<Spec> {
    let Some(at) = document.position(selection) else {
        return Vec::new();
    };
    let on_ground = |p: Vec2| Vec3::new(p.x, document.ground(p) + LIFT, p.y);
    let mut specs = Vec::new();
    let mut add = |handle, at| specs.push(Spec { handle, at });
    match mode {
        Mode::Select => {}
        Mode::Move => {
            add(Handle::Free, at);
            add(Handle::AxisX, at + Vec3::X * arm);
            add(Handle::AxisZ, at + Vec3::Z * arm);
            if document.freedom(selection).height {
                add(Handle::Height, at + Vec3::Y * arm);
            }
        }
        Mode::Rotate => {
            if document.turns(selection).is_some()
                && let Some(yaw) = document.yaw(selection)
            {
                let forward = Quat::from_rotation_y(yaw) * Vec3::NEG_Z;
                add(Handle::Ring, at + forward * arm * RING);
            }
            // A prop is tipped and rolled about its own axes too.
            if let Some((pitch, roll)) = document.tilt(selection)
                && let Some(yaw) = document.yaw(selection)
            {
                let (yawed, pitched) = tilt_frames(yaw, pitch);
                add(
                    Handle::Pitch,
                    at + yawed * Quat::from_rotation_x(pitch) * Vec3::Y * arm * RING,
                );
                add(
                    Handle::Roll,
                    at + pitched * Quat::from_rotation_z(roll) * Vec3::X * arm * RING,
                );
            }
        }
        Mode::Scale => {
            // A part, by its faces.
            for (handle, at) in face_handles(document, selection) {
                add(handle, at);
            }
            // Everything placed in one spot scales as a whole, by a handle at its east edge.
            if document.scale(selection).is_some()
                && let Some(radius) = document.radius(selection)
            {
                add(Handle::Uniform, at + Vec3::X * radius);
            }
            if let Some(element) = document.element(selection) {
                match Some(element) {
                    Some(Element::Row(Row { start, end, .. })) => {
                        add(Handle::RowEnd(RowEnd::Start), on_ground(*start));
                        add(Handle::RowEnd(RowEnd::End), on_ground(*end));
                    }
                    Some(Element::Rooftops(Rooftops { x0, x1, z0, z1, .. })) => {
                        let (xm, zm) = ((x0 + x1) / 2.0, (z0 + z1) / 2.0);
                        for (edge, p) in [
                            (Edge::West, Vec2::new(*x0, zm)),
                            (Edge::East, Vec2::new(*x1, zm)),
                            (Edge::North, Vec2::new(xm, *z0)),
                            (Edge::South, Vec2::new(xm, *z1)),
                        ] {
                            add(Handle::Edge(edge), on_ground(p));
                        }
                        for (ew, ns) in [
                            (Edge::West, Edge::North),
                            (Edge::East, Edge::North),
                            (Edge::East, Edge::South),
                            (Edge::West, Edge::South),
                        ] {
                            let x = if ew == Edge::West { *x0 } else { *x1 };
                            let z = if ns == Edge::North { *z0 } else { *z1 };
                            add(Handle::Corner(ew, ns), on_ground(Vec2::new(x, z)));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    specs
}

/// The direction of a part's own axis in the world (0 for `x`, 1 for `y`, 2 for `z`), turned by
/// its yaw.
pub(super) fn part_axis(yaw: f32, axis: u8) -> Vec3 {
    let local = match axis {
        0 => Vec3::X,
        1 => Vec3::Y,
        _ => Vec3::Z,
    };
    Quat::from_rotation_y(yaw) * local
}

/// The handles on the faces of a part that has a size, where its faces are.
fn face_handles(document: &Document, selection: Selection) -> Vec<(Handle, Vec3)> {
    let Some(part) = document.part(selection) else {
        return Vec::new();
    };
    let Some(size) = part.shape.size() else {
        return Vec::new();
    };
    let mut handles = Vec::new();
    for axis in 0..3_u8 {
        for positive in [true, false] {
            let sign = if positive { 1.0 } else { -1.0 };
            let at = part.at + part_axis(part.yaw, axis) * sign * size[usize::from(axis)] / 2.0;
            handles.push((Handle::Face { axis, positive }, at));
        }
    }
    handles
}

/// The frames the tilt rings are drawn in: turned by the yaw, and then by the pitch too.
pub(super) fn tilt_frames(yaw: f32, pitch: f32) -> (Quat, Quat) {
    let yawed = Quat::from_rotation_y(yaw);
    (yawed, yawed * Quat::from_rotation_x(pitch))
}

/// How far the rotation handle is from the middle, in arms.
pub(super) const RING: f32 = 0.9;

/// The handle nearest to the mouse, if one is within `radius` pixels. `project` says where a
/// point of the world is on screen.
pub(super) fn hovered(
    specs: &[Spec],
    project: &dyn Fn(Vec3) -> Option<Vec2>,
    mouse: Vec2,
    radius: f32,
) -> Option<Handle> {
    specs
        .iter()
        .filter_map(|spec| {
            let distance = project(spec.at)?.distance(mouse);
            (distance <= radius).then_some((distance, spec.handle))
        })
        .min_by(|(a, _), (b, _)| a.total_cmp(b))
        .map(|(_, handle)| handle)
}

/// Picks a handle up where the mouse's `ray` meets what it is dragged along.
pub(super) fn grab(
    document: &Document,
    handle: Handle,
    items: &[Selection],
    specs: &[Spec],
    ray: Ray3d,
    eye: Vec3,
    arm: f32,
    press: u64,
) -> Option<Grab> {
    let spec = specs.iter().find(|spec| spec.handle == handle)?;
    let anchor = document.centroid(items)?;
    let mut grab = Grab {
        handle,
        items: items.to_vec(),
        offset: Vec3::ZERO,
        arm,
        press,
        anchor,
        turned_to: 0.0,
        scaling: None,
        tilting: None,
    };
    let hit = grab.point_under(document, ray, eye)?;
    grab.offset = spec.at - hit;
    // A group turns from where the handle was taken, not from where it is drawn.
    grab.turned_to = (-(hit.x - anchor.x)).atan2(-(hit.z - anchor.z));
    if matches!(handle, Handle::Pitch | Handle::Roll)
        && let Some(&item) = items.first()
        && let (Some(angle), Some(value)) = (
            drag::tilt_angle(document, item, handle, hit, anchor),
            document.tilt(item).map(
                |(pitch, roll)| {
                    if handle == Handle::Pitch { pitch } else { roll }
                },
            ),
        )
    {
        grab.tilting = Some((angle, value));
    }
    if handle == Handle::Uniform
        && let Some(scale) = items.first().and_then(|&item| document.scale(item))
    {
        grab.scaling = Some((spec.at.xz(), scale));
    }
    Some(grab)
}

/// Why a mode does nothing to a selection, if it doesn't.
pub fn limitation(document: &Document, items: &[Selection], mode: Mode) -> Option<String> {
    match items {
        [] => None,
        [single] => single_limitation(document, *single, mode),
        group => match mode {
            Mode::Select | Mode::Move => None,
            Mode::Rotate => (!group.iter().any(|&item| orbits(document, item)))
                .then(|| "None of them can turn: rows of houses stay along the axes".to_owned()),
            Mode::Scale => Some(
                "A group can't be scaled: select a single row of houses or block of rooftops"
                    .to_owned(),
            ),
        },
    }
}

fn single_limitation(document: &Document, selection: Selection, mode: Mode) -> Option<String> {
    let name = document.describe(selection);
    match mode {
        Mode::Select => None,
        Mode::Move => document
            .position(selection)
            .is_none()
            .then(|| format!("{name} covers the whole map: it has no place to move to")),
        Mode::Rotate => match document.turns(selection) {
            Some(Turns::Free | Turns::Quarters) => None,
            None => Some(match selection {
                Selection::Spawn(_) => format!("{name} is a point: it has no direction"),
                _ if document.position(selection).is_some() => {
                    format!("{name} is an area along the axes: change its size instead")
                }
                _ => format!("{name} covers the whole map: it has no facing"),
            }),
        },
        Mode::Scale => {
            let resizable = document.scale(selection).is_some()
                || document
                    .part(selection)
                    .is_some_and(|part| part.shape.size().is_some())
                || matches!(
                    document.element(selection),
                    Some(Element::Row(_) | Element::Rooftops(_))
                );
            (!resizable).then(|| match (selection, document.element(selection)) {
                (Selection::Spawn(_), _) => format!("{name} is a point: it has no size"),
                (_, Some(Element::Fixture(_))) => {
                    format!("{name} is made for a player's size: break it apart to size its parts")
                }
                (_, Some(Element::Module(_))) => format!(
                    "{name} is made to meet other modules at their portals: it only moves and turns"
                ),
                (_, Some(Element::Part(part))) => match part.shape {
                    PartShape::Bore { .. } | PartShape::Rail { .. } => format!(
                        "{name} has the standard profile, which every portal meets: set its \
                         length and bend in the inspector"
                    ),
                    PartShape::Portal => {
                        format!("{name} is as big as every portal: the standard opening")
                    }
                    _ => format!("{name} has no size of its own: a door is as big as its style"),
                },
                (_, Some(Element::Ambient(_))) => format!("{name} is a sound: it has no size"),
                _ => format!("{name} can't be resized: its size is part of the game's physics"),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sukid_shared::city::{Bench, Tree};

    fn document_with(element: Element) -> (Document, Selection) {
        let mut document = Document::blank(Vec2::splat(100.0), false);
        let selection = document.add_element(element);
        (document, selection)
    }

    fn row() -> Element {
        Element::Row(Row {
            start: Vec2::new(0.0, 0.0),
            end: Vec2::new(20.0, 0.0),
            facing: Vec2::Y,
            height: 0.0,
        })
    }

    #[test]
    fn each_mode_has_its_own_handles() {
        let (document, row) = document_with(row());
        let handles = |mode| {
            specs(&document, &[row], mode, 5.0)
                .into_iter()
                .map(|spec| spec.handle)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            handles(Mode::Move),
            [Handle::Free, Handle::AxisX, Handle::AxisZ, Handle::Height]
        );
        assert_eq!(
            handles(Mode::Scale),
            [Handle::RowEnd(RowEnd::Start), Handle::RowEnd(RowEnd::End)]
        );
        assert_eq!(handles(Mode::Rotate), [Handle::Ring]);
    }

    #[test]
    fn the_select_mode_has_no_handles_and_nothing_to_refuse() {
        let (document, row) = document_with(row());
        assert!(specs(&document, &[row], Mode::Select, 5.0).is_empty());
        assert!(limitation(&document, &[row], Mode::Select).is_none());
        // It is the mode the editor starts in, so that nothing moves by accident.
        assert_eq!(Mode::default(), Mode::Select);
        assert_eq!(super::super::Gizmo::default().mode, Mode::Select);
    }

    #[test]
    fn only_props_can_be_lifted() {
        let mut document = Document::blank(Vec2::splat(100.0), false);
        let prop = document.add_prop(sukid_shared::props::PropKind::Crate, Vec2::ZERO, 0.0);
        let creature = document.add_creature(sukid_shared::npc::NpcKind::Cat, Vec2::ZERO, 0.0);
        let lifts = |selection| {
            specs(&document, &[selection], Mode::Move, 5.0)
                .iter()
                .any(|spec| spec.handle == Handle::Height)
        };
        assert!(lifts(prop));
        assert!(!lifts(creature));
    }

    #[test]
    fn a_block_of_rooftops_has_eight_scale_handles() {
        let (document, block) = document_with(Element::Rooftops(Rooftops {
            x0: 0.0,
            x1: 30.0,
            z0: 0.0,
            z1: 20.0,
            height: 0.0,
        }));
        assert_eq!(specs(&document, &[block], Mode::Scale, 5.0).len(), 8);
    }

    #[test]
    fn the_nearest_handle_within_reach_is_the_one_hovered() {
        let (document, tree) = document_with(row());
        let specs = specs(&document, &[tree], Mode::Move, 10.0);
        // A view from above: x and z are the screen's.
        let project = |p: Vec3| Some(Vec2::new(p.x, p.z) * 10.0);
        let middle = project(specs[0].at).unwrap();
        assert_eq!(
            hovered(&specs, &project, middle + Vec2::new(3.0, 0.0), 14.0),
            Some(Handle::Free)
        );
        let x_arrow = project(specs[1].at).unwrap();
        assert_eq!(
            hovered(&specs, &project, x_arrow, 14.0),
            Some(Handle::AxisX)
        );
        assert_eq!(
            hovered(&specs, &project, Vec2::new(-500.0, 500.0), 14.0),
            None
        );
    }

    #[test]
    fn a_group_has_one_set_of_handles_at_its_middle() {
        let mut document = Document::blank(Vec2::splat(100.0), false);
        let a = document.add_prop(
            sukid_shared::props::PropKind::Crate,
            Vec2::new(0.0, 0.0),
            0.0,
        );
        let b = document.add_prop(
            sukid_shared::props::PropKind::Crate,
            Vec2::new(20.0, 0.0),
            0.0,
        );
        let handles = |mode| {
            specs(&document, &[a, b], mode, 5.0)
                .into_iter()
                .map(|spec| (spec.handle, spec.at))
                .collect::<Vec<_>>()
        };
        let move_handles = handles(Mode::Move);
        // Props only: they can be lifted together.
        assert!(
            move_handles
                .iter()
                .any(|(handle, _)| *handle == Handle::Height)
        );
        assert!((move_handles[0].1.x - 10.0).abs() < 1e-4);
        assert_eq!(handles(Mode::Rotate).len(), 1);
        // No scale handles for a group, and the reason is given.
        assert!(handles(Mode::Scale).is_empty());
        assert!(
            limitation(&document, &[a, b], Mode::Scale)
                .unwrap()
                .contains("group")
        );
        assert!(limitation(&document, &[a, b], Mode::Rotate).is_none());
    }

    #[test]
    fn what_cannot_change_says_why() {
        let (document, tree) = document_with(Element::Tree(Tree {
            at: Vec2::ZERO,
            yaw: 0.0,
            scale: 1.0,
            height: 0.0,
        }));
        assert!(limitation(&document, &[tree], Mode::Move).is_none());
        // A tree turns like anything else placed.
        assert!(limitation(&document, &[tree], Mode::Rotate).is_none());
        // Nor does a tree have a size of its own: it scales like anything else placed.
        assert!(limitation(&document, &[tree], Mode::Scale).is_none());
        assert!(
            limitation(
                &document,
                &[document.spawns().next().unwrap().0],
                Mode::Scale
            )
            .unwrap()
            .contains("point")
        );
        let (document, bench) = document_with(Element::Bench(Bench {
            at: Vec2::ZERO,
            yaw: 0.0,
            scale: 1.0,
            height: 0.0,
        }));
        assert!(limitation(&document, &[bench], Mode::Rotate).is_none());
        let (document, row) = document_with(row());
        assert!(limitation(&document, &[row], Mode::Scale).is_none());
        // A block of rooftops is an area along the axes: it is resized, not turned.
        let (document, roofs) = document_with(Element::Rooftops(Rooftops {
            x0: 0.0,
            x1: 20.0,
            z0: 0.0,
            z1: 20.0,
            height: 0.0,
        }));
        assert!(
            limitation(&document, &[roofs], Mode::Rotate)
                .unwrap()
                .contains("size")
        );
        // A landmark has no place.
        let document = Document::blank(Vec2::splat(50.0), false);
        let ground = document.elements().next().unwrap().0;
        assert!(limitation(&document, &[ground], Mode::Move).is_some());
    }
}
