//! Draws the handles over the scene.

use bevy::prelude::*;
use core::f32::consts::TAU;

use super::layout::{self, Handle, RING};
use super::{Gizmo, HandleGizmos, arm};
use crate::camera::EditorCamera;
use crate::document::{Document, Turns};
use crate::state::{Selected, Tool};

/// How many notches a free rotation's ring has, and a quarter-turn one.
const FREE_NOTCHES: usize = 12;
const QUARTER_NOTCHES: usize = 4;

pub(super) fn draw(
    gizmo: Res<Gizmo>,
    document: Res<Document>,
    selected: Res<Selected>,
    tool: Res<Tool>,
    camera: Single<(&Camera, &GlobalTransform, &Projection), With<EditorCamera>>,
    mut gizmos: Gizmos<HandleGizmos>,
) {
    let (camera, transform, projection) = *camera;
    let items = selected.items();
    let Some(at) = document.centroid(items).filter(|_| *tool == Tool::Select) else {
        return;
    };
    let arm = arm(camera, transform, projection, at);
    let knob = arm * 0.09;
    let lit = |handle: Handle| {
        if gizmo.handle() == Some(handle) {
            Color::WHITE
        } else {
            handle.color()
        }
    };
    for spec in layout::specs(&document, items, gizmo.mode, arm) {
        let color = lit(spec.handle);
        match spec.handle {
            Handle::Free => {
                let size = Vec3::new(knob * 1.8, 0.1, knob * 1.8);
                gizmos.cube(
                    Transform::from_translation(at + Vec3::Y * 0.05).with_scale(size),
                    color,
                );
            }
            Handle::AxisX | Handle::AxisZ | Handle::Height => {
                gizmos.arrow(at, spec.at, color);
                gizmos.sphere(Isometry3d::from_translation(spec.at), knob, color);
            }
            Handle::Pitch | Handle::Roll => {
                let Some(item) = items.first().copied() else {
                    continue;
                };
                let (Some((pitch, _)), Some(yaw)) = (document.tilt(item), document.yaw(item))
                else {
                    continue;
                };
                let (yawed, pitched) = layout::tilt_frames(yaw, pitch);
                // A ring in the plane the handle turns in.
                let (u, v) = if spec.handle == Handle::Pitch {
                    (yawed * Vec3::Y, yawed * Vec3::Z)
                } else {
                    (pitched * Vec3::X, pitched * Vec3::Y)
                };
                let radius = arm * RING;
                let tone = color.with_alpha(0.75);
                gizmos.linestrip(
                    (0..=64).map(|i| {
                        let a = TAU * i as f32 / 64.0;
                        at + (u * a.cos() + v * a.sin()) * radius
                    }),
                    tone,
                );
                gizmos.line(at, spec.at, color);
                gizmos.sphere(Isometry3d::from_translation(spec.at), knob * 1.3, color);
            }
            Handle::Ring => {
                let quarters =
                    matches!(items, [single] if document.turns(*single) == Some(Turns::Quarters));
                ring(&mut gizmos, at, arm * RING, quarters, color);
                gizmos.line(at, spec.at, color);
                gizmos.sphere(Isometry3d::from_translation(spec.at), knob * 1.3, color);
            }
            Handle::Uniform | Handle::RowEnd(_) | Handle::Edge(_) | Handle::Corner(..) => {
                let size = Vec3::splat(knob * 1.6);
                gizmos.cube(Transform::from_translation(spec.at).with_scale(size), color);
            }
            Handle::Face { .. } => {
                gizmos.line(at, spec.at, color.with_alpha(0.5));
                gizmos.sphere(Isometry3d::from_translation(spec.at), knob * 0.9, color);
            }
        }
    }
}

/// The ring of the rotation handle, with a notch every 30 degrees (every 90 for what only turns
/// by quarters, so that the steps show).
fn ring(gizmos: &mut Gizmos<HandleGizmos>, at: Vec3, radius: f32, quarters: bool, color: Color) {
    let point = |angle: f32, scale: f32| {
        at + Vec3::new(angle.cos(), 0.15, angle.sin())
            * Vec3::new(radius * scale, 1.0, radius * scale)
    };
    let tone = color.with_alpha(0.75);
    gizmos.linestrip((0..=64).map(|i| point(TAU * i as f32 / 64.0, 1.0)), tone);
    let notches = if quarters {
        QUARTER_NOTCHES
    } else {
        FREE_NOTCHES
    };
    for i in 0..notches {
        let angle = TAU * i as f32 / notches as f32;
        gizmos.line(point(angle, 0.92), point(angle, 1.08), tone);
    }
}
