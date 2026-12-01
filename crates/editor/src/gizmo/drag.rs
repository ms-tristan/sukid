//! What dragging a handle does: from where the mouse points to a change of the document.
//!
//! [`plan`] only looks: it says what to change, or nothing. That keeps empty drags out of the
//! undo history, and makes every handle testable without a window.

use bevy::prelude::*;
use core::f32::consts::{FRAC_PI_2, TAU};

use super::layout::{Handle, part_axis, tilt_frames};
use crate::document::{Document, Edge, RowEnd, Selection, Turns};
use crate::picking::ground_hit;
use crate::state::Grid;
use sukid_shared::city::SCALES;

/// The step a free rotation snaps to, in radians (5 degrees), unless Alt is held.
const YAW_STEP: f32 = TAU / 72.0;
/// The step of a prop's height, in meters, when snapping is on.
const HEIGHT_STEP: f32 = 0.25;
/// Closer than this to the middle of what turns, the angle isn't defined, in meters.
const MIN_TURN_RADIUS: f32 = 0.2;

/// A handle taken by the mouse.
#[derive(Clone, Debug)]
pub(super) struct Grab {
    pub handle: Handle,
    /// What is dragged: one thing, or a group moving together.
    pub items: Vec<Selection>,
    /// From where the mouse met what the handle is dragged along, to the handle.
    pub offset: Vec3,
    /// The length of the arrows when it was taken: it stays that for the whole drag.
    pub arm: f32,
    /// Numbers the press, for the undo history.
    pub press: u64,
    /// Where the thing, or the middle of the group, was when the handle was taken.
    pub anchor: Vec3,
    /// For a group being turned: the angle the mouse was at on the last step, so that each step
    /// turns it by what the mouse turned since.
    pub turned_to: f32,
    /// For a model being scaled: where its handle was on the ground when it was taken, and its
    /// scale then; the model is scaled as far as the mouse is from its origin, compared to that.
    pub scaling: Option<(Vec2, f32)>,
    /// For a prop being tipped or rolled: the angle the mouse was at round the ring when the
    /// handle was taken, and the prop's angle then.
    pub tilting: Option<(f32, f32)>,
}

impl Grab {
    /// Where the mouse's `ray` meets what the handle is dragged along: the ground where the
    /// thing stands, for a handle that is on it; a plane facing the camera for the height
    /// handle; the terrain for the handles on a row's or a block's outline.
    pub fn point_under(&self, document: &Document, ray: Ray3d, eye: Vec3) -> Option<Vec3> {
        let plane = |normal: Vec3| {
            let along = ray.direction.dot(normal);
            if along.abs() < 1e-5 {
                return None;
            }
            let t = (self.anchor - ray.origin).dot(normal) / along;
            (t > 0.0).then(|| ray.origin + *ray.direction * t)
        };
        match self.handle {
            Handle::Height => {
                let towards_eye = Vec3::new(eye.x - self.anchor.x, 0.0, eye.z - self.anchor.z);
                plane(towards_eye.normalize_or_zero())
            }
            Handle::Uniform if matches!(self.items[..], [Selection::Prop(_)]) => plane(Vec3::Y),
            Handle::Pitch | Handle::Roll => {
                let item = *self.items.first()?;
                let (pitch, _) = document.tilt(item)?;
                let (yawed, pitched) = tilt_frames(document.yaw(item)?, pitch);
                plane(if self.handle == Handle::Pitch {
                    yawed * Vec3::X
                } else {
                    pitched * Vec3::Z
                })
            }
            Handle::Uniform | Handle::RowEnd(_) | Handle::Edge(_) | Handle::Corner(..) => {
                ground_hit(document.map.terrain.as_ref(), ray)
            }
            Handle::Free | Handle::AxisX | Handle::AxisZ | Handle::Ring => plane(Vec3::Y),
            Handle::Face { axis, .. } => {
                // The point of the face's axis, through the part's middle, nearest the ray.
                let item = *self.items.first()?;
                let along = part_axis(document.part(item)?.yaw, axis);
                Some(nearest_on_line(ray, self.anchor, along))
            }
        }
    }
}

/// The point of the line through `point` along `along` (a unit vector) nearest to the ray.
fn nearest_on_line(ray: Ray3d, point: Vec3, along: Vec3) -> Vec3 {
    let direction = *ray.direction;
    let between = ray.origin - point;
    let (a, b) = (along.dot(direction), along.dot(between));
    let c = direction.dot(between);
    let denominator = 1.0 - a * a;
    if denominator.abs() < 1e-6 {
        // Looking along the line: it doesn't move.
        return point + along * b;
    }
    point + along * ((b - a * c) / denominator)
}

/// A change to the document that a drag asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Edit {
    Translate(Vec2),
    /// Up or down, in meters.
    Lift(f32),
    /// A single thing faces this angle.
    Yaw(f32),
    /// A group turns by this angle round its middle, to the mouse's angle `to`.
    Turn {
        by: f32,
        to: f32,
    },
    RowEnd(RowEnd, Vec2),
    /// A model's new scale.
    Scale(f32),
    /// A prop's new pitch and roll, in radians.
    Tilt {
        pitch: f32,
        roll: f32,
    },
    Edges([Option<(Edge, f32)>; 2]),
    /// A part's new size along one of its axes, and where its middle goes: its other face stays.
    Face {
        axis: u8,
        length: f32,
        at: Vec3,
    },
}

/// What dragging the handle of `grab` to where the mouse is (`hit`) changes, if anything.
pub(super) fn plan(
    grab: &Grab,
    document: &Document,
    hit: Vec3,
    grid: &Grid,
    free_angle: bool,
) -> Option<Edit> {
    let at = document.centroid(&grab.items)?;
    // Where the handle should be now.
    let target = hit + grab.offset;
    let target_xz = Vec2::new(target.x, target.z);
    let at_xz = Vec2::new(at.x, at.z);
    let moved = |by: Vec2| (by != Vec2::ZERO).then_some(Edit::Translate(by));
    match grab.handle {
        Handle::Free => moved(grid.snapped(target_xz) - at_xz),
        Handle::AxisX => {
            let x = grid.snapped(Vec2::new(target.x - grab.arm, at.z)).x;
            moved(Vec2::new(x - at.x, 0.0))
        }
        Handle::AxisZ => {
            let z = grid.snapped(Vec2::new(at.x, target.z - grab.arm)).y;
            moved(Vec2::new(0.0, z - at.z))
        }
        Handle::Height => {
            let mut y = target.y - grab.arm;
            if grid.snap > 0.0 {
                y = (y / HEIGHT_STEP).round() * HEIGHT_STEP;
            }
            let floor = grab
                .items
                .iter()
                .map(|&item| document.lowest(item, at_xz))
                .fold(f32::INFINITY, f32::min);
            let lift = y.max(floor) - at.y;
            (lift.abs() > 1e-4).then_some(Edit::Lift(lift))
        }
        Handle::Ring => turn(grab, document, hit, at, free_angle),
        Handle::Pitch | Handle::Roll => {
            let item = *grab.items.first()?;
            let (start, value) = grab.tilting?;
            let (pitch, roll) = document.tilt(item)?;
            let snap = |radians: f32| {
                if free_angle {
                    radians
                } else {
                    (radians / YAW_STEP).round() * YAW_STEP
                }
            };
            let angle = wrap(tilt_angle(document, item, grab.handle, hit, at)? - start + value);
            let angle = snap(angle);
            let (new_pitch, new_roll) = if grab.handle == Handle::Pitch {
                (angle, roll)
            } else {
                (pitch, angle)
            };
            ((new_pitch - pitch).abs() > 1e-4 || (new_roll - roll).abs() > 1e-4).then_some(
                Edit::Tilt {
                    pitch: new_pitch,
                    roll: new_roll,
                },
            )
        }
        Handle::Uniform => {
            let (from, scale) = grab.scaling?;
            let item = *grab.items.first()?;
            let origin = document.position(item)?.xz();
            let reach = from.distance(origin);
            if reach < 0.1 {
                return None;
            }
            let new =
                (scale * target_xz.distance(origin) / reach).clamp(*SCALES.start(), *SCALES.end());
            // Round to a hundredth: a scale is read and typed by people.
            let new = (new * 100.0).round() / 100.0;
            ((new - document.scale(item)?).abs() > 1e-4).then_some(Edit::Scale(new))
        }
        Handle::RowEnd(end) => {
            let index = element_of(grab)?;
            document
                .row_end_target(index, end, grid.snapped(target_xz))
                .map(|to| Edit::RowEnd(end, to))
        }
        Handle::Edge(edge) => {
            let to = coordinate(edge, grid.snapped(target_xz));
            let value = document.edge_target(element_of(grab)?, edge, to)?;
            Some(Edit::Edges([Some((edge, value)), None]))
        }
        Handle::Face { axis, positive } => {
            let item = *grab.items.first()?;
            let part = document.part(item)?;
            let size = part.shape.size()?;
            let along = part_axis(part.yaw, axis);
            let sign = if positive { 1.0 } else { -1.0 };
            let length = size[usize::from(axis)];
            // The face that stays, and how far the dragged one is from it.
            let opposite = part.at - along * sign * length / 2.0;
            let reach = (target - opposite).dot(along) * sign;
            // To the centimeter, or the grid's step when it is finer than a meter.
            let step = if grid.snap > 0.0 && grid.snap < 1.0 {
                grid.snap
            } else {
                0.01
            };
            let new = ((reach / step).round() * step).max(0.01);
            ((new - length).abs() > 1e-4).then_some(Edit::Face {
                axis,
                length: new,
                at: opposite + along * sign * new / 2.0,
            })
        }
        Handle::Corner(across, down) => {
            let snapped = grid.snapped(target_xz);
            let index = element_of(grab)?;
            let x = document
                .edge_target(index, across, coordinate(across, snapped))
                .map(|value| (across, value));
            let z = document
                .edge_target(index, down, coordinate(down, snapped))
                .map(|value| (down, value));
            (x.is_some() || z.is_some()).then_some(Edit::Edges([x, z]))
        }
    }
}

/// What the rotation handle asks for: a single thing facing where the mouse is, or a group
/// turning by what the mouse turned since the last step.
fn turn(grab: &Grab, document: &Document, hit: Vec3, at: Vec3, free_angle: bool) -> Option<Edit> {
    let from = Vec2::new(hit.x - at.x, hit.z - at.z);
    if from.length() < MIN_TURN_RADIUS {
        return None;
    }
    let angle = (-from.x).atan2(-from.y);
    let snap = |radians: f32| {
        if free_angle {
            radians
        } else {
            (radians / YAW_STEP).round() * YAW_STEP
        }
    };
    let [single] = grab.items[..] else {
        // A group: by the step of the mouse since the last one, which is kept if it's too small
        // to count.
        let by = snap(wrap(angle - grab.turned_to));
        return (by.abs() > 1e-4).then_some(Edit::Turn {
            by,
            to: grab.turned_to + by,
        });
    };
    let yaw = snap(angle);
    let before = document.yaw(single)?;
    let turned = (yaw - before).rem_euclid(TAU);
    let turned = turned.min(TAU - turned);
    // What is laid out along the axes only turns when it's closer to the next quarter.
    let needed = match document.turns(single)? {
        Turns::Free => 1e-3,
        Turns::Quarters => FRAC_PI_2 / 2.0,
    };
    (turned >= needed).then_some(Edit::Yaw(yaw))
}

/// Where the mouse is round a tilt ring of a prop, in radians: 0 where the ring's handle rests at
/// no tilt. `hit` is where the mouse meets the ring's plane, `at` the prop's middle.
pub(super) fn tilt_angle(
    document: &Document,
    item: Selection,
    handle: Handle,
    hit: Vec3,
    at: Vec3,
) -> Option<f32> {
    let (pitch, _) = document.tilt(item)?;
    let (yawed, pitched) = tilt_frames(document.yaw(item)?, pitch);
    let d = hit - at;
    Some(if handle == Handle::Pitch {
        // Tipping carries up (`y`) towards `z`.
        (d.dot(yawed * Vec3::Z)).atan2(d.dot(yawed * Vec3::Y))
    } else {
        // Rolling carries the side (`x`) towards up (`y`).
        (d.dot(pitched * Vec3::Y)).atan2(d.dot(pitched * Vec3::X))
    })
}

/// An angle brought into -pi..pi.
fn wrap(angle: f32) -> f32 {
    (angle + core::f32::consts::PI).rem_euclid(TAU) - core::f32::consts::PI
}

/// The element a single thing is, for what only elements can do.
fn element_of(grab: &Grab) -> Option<Selection> {
    match grab.items[..] {
        [element @ Selection::Element(_)] => Some(element),
        _ => None,
    }
}

/// The coordinate of `p` an edge is set by: `x` for the west and east sides, `z` for the others.
fn coordinate(edge: Edge, p: Vec2) -> f32 {
    match edge {
        Edge::West | Edge::East => p.x,
        Edge::North | Edge::South => p.y,
    }
}

impl Edit {
    /// Makes the change to `items`. Returns what it did, in a few words, for the status bar.
    pub fn apply(self, document: &mut Document, items: &[Selection]) -> String {
        let first = items.first().copied();
        match self {
            Self::Translate(by) => {
                document.translate_many(items, by);
                document
                    .centroid(items)
                    .map_or_else(String::new, |at| format!("x {:.1}   z {:.1}", at.x, at.z))
            }
            Self::Lift(dy) => {
                document.lift_many(items, dy);
                document
                    .centroid(items)
                    .map_or_else(String::new, |at| format!("Height {:.2} m", at.y))
            }
            Self::Yaw(yaw) => {
                let Some(item) = first else {
                    return String::new();
                };
                document.set_yaw(item, yaw);
                let degrees = document
                    .yaw(item)
                    .map_or(0.0, |yaw| yaw.to_degrees().rem_euclid(360.0));
                format!("Facing {degrees:.0} degrees")
            }
            Self::Turn { by, .. } => {
                let about = document
                    .centroid(items)
                    .map_or(Vec2::ZERO, |at| Vec2::new(at.x, at.z));
                let turned = document.rotate_many(items, about, by);
                format!("Turning {turned} things")
            }
            Self::Tilt { pitch, roll } => {
                if let Some(item) = first {
                    document.set_tilt(item, pitch, roll);
                }
                format!(
                    "Pitch {:.0}   roll {:.0}",
                    pitch.to_degrees(),
                    roll.to_degrees()
                )
            }
            Self::Scale(scale) => {
                if let Some(item) = first {
                    document.set_scale(item, scale);
                }
                format!("Scale {scale:.2}")
            }
            Self::RowEnd(end, to) => {
                if let Some(element @ Selection::Element(_)) = first {
                    document.set_row_end(element, end, to);
                }
                first.map_or_else(String::new, |item| document.describe(item))
            }
            Self::Face { axis, length, at } => {
                let Some(item) = first else {
                    return String::new();
                };
                if let Some(mut part) = document.part(item)
                    && let Some(mut size) = part.shape.size()
                {
                    size[usize::from(axis)] = length;
                    part.shape.set_size(size);
                    part.at = at;
                    document.set_part(item, part);
                }
                let size = document.part(item).and_then(|part| part.shape.size());
                size.map_or_else(String::new, |s| {
                    format!("{:.2} x {:.2} x {:.2} m", s.x, s.y, s.z)
                })
            }
            Self::Edges(edges) => {
                let Some(element @ Selection::Element(_)) = first else {
                    return String::new();
                };
                for (edge, to) in edges.into_iter().flatten() {
                    document.set_edge(element, edge, to);
                }
                document
                    .footprint(element)
                    .map_or_else(String::new, |footprint| {
                        let size = footprint.size();
                        format!("{:.0} x {:.0} m", size.x, size.y)
                    })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sukid_shared::city::{Element, Rooftops, Row};
    use sukid_shared::props::PropKind;

    fn grab(handle: Handle, selection: Selection, document: &Document, arm: f32) -> Grab {
        group_grab(handle, &[selection], document, arm)
    }

    fn group_grab(handle: Handle, items: &[Selection], document: &Document, arm: f32) -> Grab {
        Grab {
            handle,
            items: items.to_vec(),
            offset: Vec3::ZERO,
            arm,
            press: 1,
            anchor: document.centroid(items).unwrap(),
            turned_to: 0.0,
            scaling: None,
            tilting: None,
        }
    }

    fn off() -> Grid {
        Grid {
            snap: 0.0,
            ..Grid::default()
        }
    }

    fn whole_meters() -> Grid {
        Grid::default()
    }

    #[test]
    fn dragging_a_face_sizes_a_part_and_keeps_the_other_face() {
        use sukid_shared::city::{Material, Part, PartShape};
        let mut document = Document::blank(Vec2::splat(100.0), false);
        // A wall 4 m long along x, turned a quarter: its length runs along -z.
        let wall = document.add_element(Element::Part(Part {
            group: 0,
            at: Vec3::new(10.0, 1.5, 10.0),
            yaw: core::f32::consts::FRAC_PI_2,
            shape: PartShape::Box {
                size: Vec3::new(4.0, 3.0, 0.3),
                material: Material::Brick,
                faces: Default::default(),
                tilt: Vec2::ZERO,
                solid: true,
            },
        }));
        let handle = Handle::Face {
            axis: 0,
            positive: true,
        };
        let grab = grab(handle, wall, &document, 2.0);
        // The +x face is at z = 8: dragged a meter further, to z = 7.
        let edit = plan(&grab, &document, Vec3::new(10.0, 1.5, 7.0), &off(), false).unwrap();
        edit.apply(&mut document, &[wall]);
        let part = document.part(wall).unwrap();
        assert!((part.shape.size().unwrap().x - 5.0).abs() < 1e-3);
        // The other face, at z = 12, stayed.
        assert!(
            (part.at - Vec3::new(10.0, 1.5, 9.5)).length() < 1e-3,
            "{}",
            part.at
        );
        // The line the face slides on is met where the mouse's ray passes nearest.
        let ray = Ray3d::new(Vec3::new(30.0, 1.5, 6.0), Dir3::NEG_X);
        let point = grab.point_under(&document, ray, Vec3::ZERO).unwrap();
        assert!(
            (point - Vec3::new(10.0, 1.5, 6.0)).length() < 1e-3,
            "{point}"
        );
    }

    #[test]
    fn dragging_the_square_moves_freely_and_on_the_grid() {
        let mut document = Document::blank(Vec2::splat(100.0), false);
        let prop = document.add_prop(PropKind::Crate, Vec2::new(10.0, 10.0), 0.0);
        let grab = grab(Handle::Free, prop, &document, 5.0);
        let edit = plan(
            &grab,
            &document,
            Vec3::new(13.4, 0.0, 7.6),
            &whole_meters(),
            false,
        );
        assert_eq!(edit, Some(Edit::Translate(Vec2::new(3.0, -2.0))));
        // Where it already is, nothing changes.
        assert_eq!(
            plan(
                &grab,
                &document,
                Vec3::new(10.2, 0.0, 9.9),
                &whole_meters(),
                false
            ),
            None
        );
        let Some(Edit::Translate(by)) =
            plan(&grab, &document, Vec3::new(13.4, 0.0, 7.6), &off(), false)
        else {
            panic!("nothing")
        };
        assert!(by.distance(Vec2::new(3.4, -2.4)) < 1e-4, "{by}");
    }

    #[test]
    fn an_arrow_moves_along_its_axis_only() {
        let mut document = Document::blank(Vec2::splat(100.0), false);
        let prop = document.add_prop(PropKind::Crate, Vec2::new(10.0, 10.0), 0.0);
        let along_x = grab(Handle::AxisX, prop, &document, 5.0);
        // The handle is 5 m beyond the thing: the mouse at x = 25 puts the thing at x = 20.
        let edit = plan(
            &along_x,
            &document,
            Vec3::new(25.0, 0.0, 99.0),
            &whole_meters(),
            false,
        );
        let Some(Edit::Translate(by)) = edit else {
            panic!("{edit:?}")
        };
        assert_eq!(by, Vec2::new(10.0, 0.0));
        let along_z = grab(Handle::AxisZ, prop, &document, 5.0);
        let edit = plan(
            &along_z,
            &document,
            Vec3::new(99.0, 0.0, 5.0),
            &whole_meters(),
            false,
        );
        assert_eq!(edit, Some(Edit::Translate(Vec2::new(0.0, -10.0))));
    }

    #[test]
    fn props_are_lifted_but_never_under_the_ground() {
        let mut document = Document::blank(Vec2::splat(100.0), false);
        let prop = document.add_prop(PropKind::Crate, Vec2::ZERO, 0.0);
        let at = document.position(prop).unwrap();
        let grab = grab(Handle::Height, prop, &document, 5.0);
        let ask = |grid: &Grid| {
            plan(
                &grab,
                &document,
                Vec3::new(0.0, at.y + 5.0 + 2.0, 0.0),
                grid,
                false,
            )
        };
        let Some(Edit::Lift(lift)) = ask(&off()) else {
            panic!("nothing")
        };
        assert!((lift - 2.0).abs() < 1e-4, "{lift}");
        // With the grid on, the height lands on a quarter of a meter.
        let Some(Edit::Lift(snapped)) = ask(&whole_meters()) else {
            panic!("nothing")
        };
        let height = at.y + snapped;
        assert!((height / HEIGHT_STEP - (height / HEIGHT_STEP).round()).abs() < 1e-4);
        let Some(Edit::Lift(low)) = plan(
            &grab,
            &document,
            Vec3::new(0.0, -50.0, 0.0),
            &whole_meters(),
            false,
        ) else {
            panic!("nothing")
        };
        // Down to the ground, not through it.
        assert!((at.y + low).abs() < 1e-4, "{low}");
    }

    #[test]
    fn the_ring_turns_props_by_five_degrees_or_freely_with_alt() {
        let mut document = Document::blank(Vec2::splat(100.0), false);
        let prop = document.add_prop(PropKind::Crate, Vec2::ZERO, 0.0);
        let grab = grab(Handle::Ring, prop, &document, 5.0);
        // The mouse due west of the thing: it faces west, a quarter turn from -z.
        let Some(Edit::Yaw(yaw)) = plan(
            &grab,
            &document,
            Vec3::new(-4.0, 0.0, 0.0),
            &whole_meters(),
            false,
        ) else {
            panic!("nothing")
        };
        assert!((yaw - FRAC_PI_2).abs() < 1e-4, "{yaw}");
        // An odd angle snaps; with Alt it doesn't.
        let odd = Vec3::new(-4.0, 0.0, -1.0);
        let Some(Edit::Yaw(snapped)) = plan(&grab, &document, odd, &whole_meters(), false) else {
            panic!("nothing")
        };
        let Some(Edit::Yaw(free)) = plan(&grab, &document, odd, &whole_meters(), true) else {
            panic!("nothing")
        };
        assert!(((snapped / YAW_STEP) - (snapped / YAW_STEP).round()).abs() < 1e-3);
        assert!((free - snapped).abs() > 1e-4 || (free / YAW_STEP).fract().abs() < 1e-3);
        // On the middle itself, there's no angle.
        assert_eq!(
            plan(
                &grab,
                &document,
                Vec3::new(0.05, 0.0, 0.0),
                &whole_meters(),
                false
            ),
            None
        );
    }

    #[test]
    fn a_bench_turns_by_any_angle() {
        let mut document = Document::blank(Vec2::splat(100.0), false);
        let bench = document.add_element(Element::Bench(sukid_shared::city::Bench {
            at: Vec2::ZERO,
            yaw: 0.0,
            scale: 1.0,
            height: 0.0,
        }));
        let grab = grab(Handle::Ring, bench, &document, 5.0);
        // The mouse is off to one side, and the bench follows it.
        let aside = Vec3::new(-4.0, 0.0, 1.0);
        let Some(edit) = plan(&grab, &document, aside, &whole_meters(), false) else {
            panic!("nothing")
        };
        edit.apply(&mut document, &[bench]);
        let Element::Bench(turned) = document.map.elements[1] else {
            unreachable!()
        };
        assert!(turned.yaw.abs() > 0.5, "{}", turned.yaw);
    }

    #[test]
    fn the_end_of_a_row_follows_its_street() {
        let mut document = Document::blank(Vec2::splat(100.0), false);
        let row = document.add_element(Element::Row(Row {
            start: Vec2::ZERO,
            end: Vec2::new(20.0, 0.0),
            facing: Vec2::Y,
            height: 0.0,
        }));
        let grab = grab(Handle::RowEnd(RowEnd::End), row, &document, 5.0);
        // The mouse is off the street: only the distance along it counts.
        let edit = plan(
            &grab,
            &document,
            Vec3::new(32.0, 0.0, 17.0),
            &whole_meters(),
            false,
        );
        assert_eq!(edit, Some(Edit::RowEnd(RowEnd::End, Vec2::new(32.0, 0.0))));
        // Too short: nothing.
        assert_eq!(
            plan(
                &grab,
                &document,
                Vec3::new(2.0, 0.0, 0.0),
                &whole_meters(),
                false
            ),
            None
        );
        edit.unwrap().apply(&mut document, &[row]);
        let Element::Row(longer) = document.map.elements[1] else {
            unreachable!()
        };
        assert_eq!(longer.end, Vec2::new(32.0, 0.0));
    }

    #[test]
    fn a_block_resizes_by_its_edges_and_corners_and_never_inverts() {
        let mut document = Document::blank(Vec2::splat(100.0), false);
        let block = document.add_element(Element::Rooftops(Rooftops {
            x0: 0.0,
            x1: 30.0,
            z0: 0.0,
            z1: 20.0,
            height: 0.0,
        }));
        let east = grab(Handle::Edge(Edge::East), block, &document, 5.0);
        let edit = plan(
            &east,
            &document,
            Vec3::new(50.0, 0.0, 999.0),
            &whole_meters(),
            false,
        );
        assert_eq!(edit, Some(Edit::Edges([Some((Edge::East, 50.0)), None])));
        // Past the opposite side, or too close to it: refused.
        assert_eq!(
            plan(
                &east,
                &document,
                Vec3::new(-5.0, 0.0, 0.0),
                &whole_meters(),
                false
            ),
            None
        );
        assert_eq!(
            plan(
                &east,
                &document,
                Vec3::new(4.0, 0.0, 0.0),
                &whole_meters(),
                false
            ),
            None
        );
        let corner = grab(
            Handle::Corner(Edge::West, Edge::North),
            block,
            &document,
            5.0,
        );
        let edit = plan(
            &corner,
            &document,
            Vec3::new(-10.0, 0.0, -6.0),
            &whole_meters(),
            false,
        );
        assert_eq!(
            edit,
            Some(Edit::Edges([
                Some((Edge::West, -10.0)),
                Some((Edge::North, -6.0))
            ]))
        );
        let message = edit.unwrap().apply(&mut document, &[block]);
        assert_eq!(message, "40 x 26 m");
    }

    #[test]
    fn dragging_one_handle_moves_the_whole_group() {
        let mut document = Document::blank(Vec2::splat(100.0), false);
        let a = document.add_prop(PropKind::Crate, Vec2::new(0.0, 0.0), 0.0);
        let b = document.add_prop(PropKind::Crate, Vec2::new(20.0, 0.0), 0.0);
        let grab = group_grab(Handle::Free, &[a, b], &document, 5.0);
        // The middle is at x = 10: the mouse at x = 15 moves everything 5 m east.
        let edit = plan(
            &grab,
            &document,
            Vec3::new(15.0, 0.0, 0.0),
            &whole_meters(),
            false,
        );
        assert_eq!(edit, Some(Edit::Translate(Vec2::new(5.0, 0.0))));
        edit.unwrap().apply(&mut document, &[a, b]);
        assert_eq!(document.map.props[0].pose.position.x, 5.0);
        assert_eq!(document.map.props[1].pose.position.x, 25.0);
    }

    #[test]
    fn a_group_turns_by_what_the_mouse_turned_since_the_last_step() {
        let mut document = Document::blank(Vec2::splat(100.0), false);
        let a = document.add_prop(PropKind::Crate, Vec2::new(0.0, 0.0), 0.0);
        let b = document.add_prop(PropKind::Crate, Vec2::new(20.0, 0.0), 0.0);
        let mut grab = group_grab(Handle::Ring, &[a, b], &document, 5.0);
        // Taken at the handle's place, due north of the middle (-z): no angle yet.
        grab.turned_to = 0.0;
        // The mouse swings to due west of the middle: a quarter turn.
        let edit = plan(
            &grab,
            &document,
            Vec3::new(10.0 - 4.0, 0.0, 0.0),
            &whole_meters(),
            false,
        );
        let Some(Edit::Turn { by, to }) = edit else {
            panic!("{edit:?}")
        };
        assert!((by - FRAC_PI_2).abs() < 1e-4 && (to - FRAC_PI_2).abs() < 1e-4);
        edit.unwrap().apply(&mut document, &[a, b]);
        // Round the middle at x = 10: the two props swapped their sides, turned a quarter.
        let (first, second) = (document.map.props[0], document.map.props[1]);
        assert!((first.pose.yaw - FRAC_PI_2).abs() < 1e-4);
        assert!(
            (first.pose.position.x - 10.0).abs() < 1e-3,
            "{}",
            first.pose.position
        );
        assert!(
            (first.pose.position.z - 10.0).abs() < 1e-3
                || (first.pose.position.z + 10.0).abs() < 1e-3
        );
        assert!((second.pose.position.x - 10.0).abs() < 1e-3);
    }

    #[test]
    fn a_group_ignores_the_handles_made_for_one_thing() {
        let mut document = Document::blank(Vec2::splat(100.0), false);
        let row = document.add_element(Element::Row(Row {
            start: Vec2::ZERO,
            end: Vec2::new(20.0, 0.0),
            facing: Vec2::Y,
            height: 0.0,
        }));
        let tree = document.add_element(Element::Tree(sukid_shared::city::Tree {
            at: Vec2::new(5.0, 5.0),
            yaw: 0.0,
            scale: 1.0,
            height: 0.0,
        }));
        let grab = group_grab(Handle::RowEnd(RowEnd::End), &[row, tree], &document, 5.0);
        assert_eq!(
            plan(
                &grab,
                &document,
                Vec3::new(40.0, 0.0, 0.0),
                &whole_meters(),
                false
            ),
            None
        );
    }
}
