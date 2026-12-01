//! What is drawn over the scene to work with it: outlines, the brush, spawn points, the grid.

use bevy::color::palettes::css;
use bevy::prelude::*;

use crate::catalog::{Entry, Gesture};
use crate::document::{Document, Selection};
use crate::footprint::{self, Footprint};
use crate::interaction::{Interaction, row_between};
use crate::state::{BrushSettings, Cursor, Grid, Selected, Tool, Turn};

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Update, draw);
}

const SELECTED: Color = Color::srgb(1.0, 0.85, 0.2);
const HOVER: Color = Color::srgb(1.0, 1.0, 1.0);
const GHOST: Color = Color::srgb(0.4, 1.0, 0.5);
const SPAWN: Color = Color::srgb(0.3, 0.95, 0.95);
const BOUNDS: Color = Color::srgb(0.95, 0.5, 0.2);
const BRUSH: Color = Color::srgb(0.5, 0.8, 1.0);

/// A line along the ground: its points on the ground plane, lifted onto the terrain.
fn along_ground(
    document: &Document,
    points: impl IntoIterator<Item = Vec2>,
    lift: f32,
) -> Vec<Vec3> {
    points
        .into_iter()
        .map(|p| Vec3::new(p.x, document.ground(p) + lift, p.y))
        .collect()
}

/// A line on the ground between two points, cut every few meters so that it follows the relief.
fn follow(document: &Document, from: Vec2, to: Vec2, lift: f32) -> Vec<Vec3> {
    let steps = (from.distance(to) / 3.0).ceil().max(1.0) as usize;
    along_ground(
        document,
        (0..=steps).map(|i| from.lerp(to, i as f32 / steps as f32)),
        lift,
    )
}

fn outline(document: &Document, footprint: &Footprint, lift: f32) -> Vec<Vec3> {
    let points = footprint.outline();
    points
        .windows(2)
        .flat_map(|pair| follow(document, pair[0], pair[1], lift))
        .collect()
}

fn draw(
    mut gizmos: Gizmos,
    document: Res<Document>,
    selected: Res<Selected>,
    cursor: Res<Cursor>,
    tool: Res<Tool>,
    grid: Res<Grid>,
    brush: Res<BrushSettings>,
    turn: Res<Turn>,
    state: Res<Interaction>,
) {
    let document = &*document;
    if grid.show_bounds {
        bounds(&mut gizmos, document);
    }
    if grid.show
        && grid.snap > 0.0
        && let Some(at) = cursor.snapped
        && matches!(*tool, Tool::Place(_) | Tool::Select)
    {
        snap_grid(&mut gizmos, document, at.xz(), grid.snap);
    }
    markers(&mut gizmos, document);
    if let Some(hover) = cursor.hover
        && !selected.contains(hover)
    {
        mark(&mut gizmos, document, hover, HOVER);
    }
    for &selection in selected.items() {
        mark(&mut gizmos, document, selection, SELECTED);
    }
    match (*tool, cursor.snapped) {
        (Tool::Place(entry), Some(at)) => preview(&mut gizmos, document, entry, at, &turn, &state),
        (Tool::Terrain, _) => {
            if let Some(ground) = cursor.ground {
                for factor in [1.0, 0.5] {
                    let ring = circle_points(ground.xz(), brush.0.radius * factor, 48);
                    gizmos.linestrip(along_ground(document, ring, 0.3), BRUSH);
                }
            }
        }
        _ => {}
    }
}

/// Points on a circle on the ground plane, the first one repeated at the end.
fn circle_points(center: Vec2, radius: f32, steps: usize) -> impl Iterator<Item = Vec2> {
    (0..=steps).map(move |i| {
        let angle = core::f32::consts::TAU * i as f32 / steps as f32;
        center + Vec2::new(angle.cos(), angle.sin()) * radius
    })
}

/// The limits of the map.
fn bounds(gizmos: &mut Gizmos, document: &Document) {
    let half = document.map.half_extent;
    let corners = [
        Vec2::new(-half.x, -half.y),
        Vec2::new(half.x, -half.y),
        Vec2::new(half.x, half.y),
        Vec2::new(-half.x, half.y),
        Vec2::new(-half.x, -half.y),
    ];
    for pair in corners.windows(2) {
        gizmos.linestrip(follow(document, pair[0], pair[1], 0.5), BOUNDS);
    }
}

/// A grid around the mouse, a few steps wide: where things will land.
fn snap_grid(gizmos: &mut Gizmos, document: &Document, center: Vec2, step: f32) {
    const REACH: i32 = 6;
    let span = REACH as f32 * step;
    for i in -REACH..=REACH {
        let offset = i as f32 * step;
        let fade = 1.0 - (i.abs() as f32 / (REACH as f32 + 1.0));
        let color = Color::srgba(1.0, 1.0, 1.0, 0.18 * fade);
        let line = |from: Vec2, to: Vec2| follow(document, center + from, center + to, 0.08);
        gizmos.linestrip(
            line(Vec2::new(offset, -span), Vec2::new(offset, span)),
            color,
        );
        gizmos.linestrip(
            line(Vec2::new(-span, offset), Vec2::new(span, offset)),
            color,
        );
    }
}

/// What is always shown: where players appear, and which way creatures face.
fn markers(gizmos: &mut Gizmos, document: &Document) {
    for spawn in &document.map.spawns {
        let base = spawn.position;
        let ring = circle_points(spawn.ground_position(), 0.7, 24);
        gizmos.linestrip(along_ground(document, ring, 0.1), SPAWN);
        let top = base + Vec3::Y * 2.2;
        gizmos.line(base, top, SPAWN);
        gizmos.line(top, base + Vec3::new(0.4, 1.7, 0.0), SPAWN);
        gizmos.line(top, base + Vec3::new(-0.4, 1.7, 0.0), SPAWN);
    }
    for creature in &document.map.creatures {
        let feet = document.on_ground(creature.at());
        let forward = creature.pose.rotation() * Vec3::NEG_Z;
        let from = feet + Vec3::Y * 0.1;
        gizmos.arrow(from, from + forward * 1.4, css::VIOLET);
    }
}

/// Outlines something: its footprint, the box of its shape, or a ring at its feet.
fn mark(gizmos: &mut Gizmos, document: &Document, selection: Selection, color: Color) {
    match selection {
        Selection::Element(_) if document.part(selection).is_some() => {
            // A part is where it is in space: its box, not its footprint on the ground.
            if let Some(part) = document.part(selection) {
                let (center, half, yaw) = part.bounds();
                gizmos.cube(
                    Transform::from_translation(center)
                        .with_rotation(Quat::from_rotation_y(yaw))
                        .with_scale(half * 2.0 + Vec3::splat(0.04)),
                    color,
                );
            }
        }
        Selection::Element(_) => {
            if let Some(footprint) = document.element(selection).and_then(footprint::of) {
                gizmos.linestrip(outline(document, &footprint, 0.4), color);
            }
        }
        Selection::Prop(_) => {
            if let Some((_, prop)) = document.props().find(|(id, _)| *id == selection) {
                // The box of its real shape, as it lies.
                let size = prop.kind.definition().shape.size() + Vec3::splat(0.12);
                gizmos.cube(
                    Transform::from_translation(prop.pose.position)
                        .with_rotation(prop.orientation())
                        .with_scale(size * prop.pose.scale),
                    color,
                );
            }
        }
        Selection::Creature(_) => {
            if let Some((_, creature)) = document.creatures().find(|(id, _)| *id == selection) {
                let body = creature.kind.definition().body;
                let feet = document.on_ground(creature.at());
                let flat = Quat::from_rotation_x(core::f32::consts::FRAC_PI_2);
                let ring = Isometry3d::new(feet + Vec3::Y * 0.05, flat);
                gizmos.circle(ring, body.radius + 0.25, color);
                gizmos.line(feet, feet + Vec3::Y * body.height, color);
            }
        }
        Selection::Spawn(_) => {
            if let Some((_, spawn)) = document.spawns().find(|(id, _)| *id == selection) {
                gizmos.sphere(
                    Isometry3d::from_translation(spawn.position + Vec3::Y),
                    1.1,
                    color,
                );
            }
        }
    }
}

/// What a click would put on the map.
fn preview(
    gizmos: &mut Gizmos,
    document: &Document,
    entry: Entry,
    at: Vec3,
    turn: &Turn,
    state: &Interaction,
) {
    let here = at.xz();
    let dot = |gizmos: &mut Gizmos| {
        gizmos.sphere(Isometry3d::from_translation(at + Vec3::Y * 0.3), 0.5, GHOST);
    };
    match entry.gesture() {
        Gesture::Point => {
            let element = match entry {
                Entry::Model(n) => document.imported_element(usize::from(n), here, turn.yaw),
                _ => entry.element(here, turn.yaw),
            };
            let footprint = element.and_then(|element| footprint::of(&element));
            if let Some(footprint) = footprint {
                gizmos.linestrip(outline(document, &footprint, 0.3), GHOST);
            } else {
                let forward = Quat::from_rotation_y(turn.yaw) * Vec3::NEG_Z;
                let from = at + Vec3::Y * 0.1;
                gizmos.arrow(from, from + forward * 1.5, GHOST);
            }
        }
        Gesture::Line => match state.corner {
            Some(start) => {
                let (start, end, facing) = row_between(start, here, turn.street);
                let footprint = footprint::row(start, end, facing);
                gizmos.linestrip(outline(document, &footprint, 0.3), GHOST);
                gizmos.linestrip(follow(document, start, end, 0.6), SELECTED);
                let middle = (start + end) / 2.0;
                let from = Vec3::new(middle.x, document.ground(middle) + 0.6, middle.y);
                gizmos.arrow(
                    from,
                    from + Vec3::new(facing.x, 0.0, facing.y) * 5.0,
                    SELECTED,
                );
            }
            None => dot(gizmos),
        },
        Gesture::Rectangle => match state.corner {
            Some(corner) => {
                let rectangle = Footprint::Rect {
                    min: corner.min(here),
                    max: corner.max(here),
                };
                gizmos.linestrip(outline(document, &rectangle, 0.3), GHOST);
            }
            None => dot(gizmos),
        },
        Gesture::Landmark => {}
    }
}
