//! The track drawn along a rail (see [`super::Stretch`]): two rails on sleepers. Nothing of it
//! collides: bodies walk over it as over the floor, and trains follow the stretch itself.

use bevy::math::{Vec2, Vec3};

use super::bore::{MAX_TURN, facing};
use super::stretch::{Stretch, heading, right_of};
use super::{GAUGE, RAIL_TOP};
use crate::city::Material;

/// How far apart the sleepers are, in meters.
const SLEEPER_SPACING: f32 = 0.8;
/// A sleeper: its length across the track, its width along it, its height.
const SLEEPER: Vec3 = Vec3::new(2.4, 0.08, 0.24);
/// The width of a rail's head.
const RAIL_HEAD: f32 = 0.08;

/// How long the blades of a switch are, in meters: the first of the rail each of its two ways has
/// between those of the other, which moves (see [`crate::train::Switch`]).
pub const BLADE: f32 = 5.0;

/// Which side of `stretch` the other way of its switch leaves to (1 right, -1 left), if one of
/// `rails` starts where it does.
pub fn parting(stretch: &Stretch, rails: &[Stretch]) -> Option<f32> {
    rails
        .iter()
        .filter(|other| other.start.distance(stretch.start) < 0.05)
        .filter(|other| heading(other.yaw).dot(heading(stretch.yaw)) > 0.99)
        .map(|other| (other.point(BLADE) - stretch.point(BLADE)).dot(right_of(stretch.yaw)))
        .find(|aside| aside.abs() > 0.01)
        .map(f32::signum)
}

/// The faces of the track along `stretch`, each of a material, counter-clockwise from outside. At a
/// switch, without its blade, on the side `parting` says: what moves isn't drawn here.
pub fn track(stretch: &Stretch, parting: Option<f32>) -> Vec<(Material, [Vec3; 4])> {
    let mut faces = Vec::new();
    let count = (stretch.length / SLEEPER_SPACING).floor() as usize;
    let margin = (stretch.length - (count.max(1) - 1) as f32 * SLEEPER_SPACING) / 2.0;
    for i in 0..count {
        let s = margin + i as f32 * SLEEPER_SPACING;
        let (middle, yaw) = (stretch.point(s), stretch.yaw_at(s));
        let (along, across) = (
            heading(yaw) * SLEEPER.z / 2.0,
            right_of(yaw) * SLEEPER.x / 2.0,
        );
        let top = middle + Vec3::Y * SLEEPER.y;
        faces.push((
            Material::WoodDark,
            [
                top - along - across,
                top - along + across,
                top + along + across,
                top + along - across,
            ],
        ));
        for side in [-1.0, 1.0] {
            let edge = along * side;
            let quad = [
                middle + edge + across,
                middle + edge - across,
                top + edge - across,
                top + edge + across,
            ];
            faces.push((Material::WoodDark, facing(quad, edge)));
        }
    }
    for side in [-1.0, 1.0] {
        let rail = side * GAUGE / 2.0;
        let from = match parting == Some(side) {
            true => BLADE.min(stretch.length),
            false => 0.0,
        };
        let pieces = stretch.pieces(MAX_TURN);
        let step = (stretch.length - from) / pieces as f32;
        // The profile of a rail's head: inside foot, inside top, outside top, outside foot.
        let half = RAIL_HEAD / 2.0;
        let profile = [
            Vec2::new(rail - half, SLEEPER.y),
            Vec2::new(rail - half, RAIL_TOP),
            Vec2::new(rail + half, RAIL_TOP),
            Vec2::new(rail + half, SLEEPER.y),
        ];
        for i in 0..pieces {
            let (s0, s1) = (from + step * i as f32, from + step * (i + 1) as f32);
            let at = |s: f32, p: Vec2| stretch.beside(s, p.x, p.y);
            let inside = at((s0 + s1) / 2.0, Vec2::new(rail, SLEEPER.y));
            for pair in profile.windows(2) {
                let quad = [
                    at(s0, pair[1]),
                    at(s1, pair[1]),
                    at(s1, pair[0]),
                    at(s0, pair[0]),
                ];
                let mid = quad.iter().copied().sum::<Vec3>() / 4.0;
                faces.push((Material::Iron, facing(quad, mid - inside)));
            }
        }
    }
    faces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_face_of_the_track_looks_up_or_aside_never_down() {
        let stretch = Stretch {
            start: Vec3::ZERO,
            yaw: 0.3,
            length: 30.0,
            bend: 0.8,
        };
        let faces = track(&stretch, None);
        assert!(faces.len() > 100);
        for (_, [a, b, c, _]) in faces {
            let normal = (b - a).cross(c - a);
            assert!(normal.y >= -1e-4, "a face looks down: {normal}");
        }
    }

    #[test]
    fn the_rails_are_at_the_gauge_and_at_the_top_of_the_track() {
        let stretch = Stretch {
            start: Vec3::ZERO,
            yaw: 0.0,
            length: 10.0,
            bend: 0.0,
        };
        let tops: Vec<f32> = track(&stretch, None)
            .iter()
            .filter(|(material, _)| *material == Material::Iron)
            .flat_map(|(_, corners)| corners.map(|c| c.y))
            .collect();
        assert!(tops.iter().all(|y| *y <= RAIL_TOP + 1e-5));
        assert!(tops.iter().any(|y| (*y - RAIL_TOP).abs() < 1e-5));
    }

    #[test]
    fn at_a_switch_each_ways_rail_between_the_others_starts_after_its_blade() {
        let rails = crate::city::tunnel::ModuleKind::JunctionRight.rails();
        let [stem, straight, branch, ..] = rails[..] else {
            panic!("a junction's rails");
        };
        assert_eq!(parting(&stem, &rails), None);
        assert_eq!(parting(&straight, &rails), Some(1.0));
        assert_eq!(parting(&branch, &rails), Some(-1.0));
        // Straight on, along `x`: its right rail starts further than its left one.
        let starts = |side: f32| {
            track(&straight, Some(1.0))
                .iter()
                .filter(|(material, _)| *material == Material::Iron)
                .flat_map(|(_, corners)| *corners)
                .filter(|c| c.z * side > 0.0)
                .map(|c| c.x - straight.start.x)
                .fold(f32::MAX, f32::min)
        };
        assert!(starts(-1.0).abs() < 1e-4 && (starts(1.0) - BLADE).abs() < 1e-4);
    }
}
