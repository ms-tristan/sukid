//! Where things stand on the ground plane, to draw their outline and to click on them.

use bevy::math::Vec2;
use sukid_shared::city::tunnel::car;
use sukid_shared::city::{
    BENCH_RADIUS, Bench, CouncilPalace, DropTower, Element, FOUNTAIN_RADIUS, Fountain, HOUSE_DEPTH,
    LANTERN_RADIUS, Lantern, Rooftops, Row, STALL_HALF, Stall, TREE_RADIUS, TownHall, TrainingYard,
    Tree, turn_by,
};

/// The ground an element covers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Footprint {
    Disc {
        center: Vec2,
        radius: f32,
    },
    /// Axis-aligned: the city is laid out along the axes.
    Rect {
        min: Vec2,
        max: Vec2,
    },
    /// A rectangle turned by `yaw` radians around its middle (see [`turn_by`]): a building that
    /// was turned.
    Turned {
        center: Vec2,
        half: Vec2,
        yaw: f32,
    },
}

impl Footprint {
    /// The middle of it.
    pub fn center(&self) -> Vec2 {
        match *self {
            Self::Disc { center, .. } | Self::Turned { center, .. } => center,
            Self::Rect { min, max } => (min + max) / 2.0,
        }
    }

    /// How far `p` is from it: 0 inside.
    pub fn distance(&self, p: Vec2) -> f32 {
        match *self {
            Self::Disc { center, radius } => (p.distance(center) - radius).max(0.0),
            Self::Rect { min, max } => {
                let outside = (min - p).max(p - max).max(Vec2::ZERO);
                outside.length()
            }
            Self::Turned { center, half, yaw } => {
                let local = turn_by(p - center, -yaw).abs();
                (local - half).max(Vec2::ZERO).length()
            }
        }
    }

    /// How big it is along each axis, in meters.
    pub fn size(&self) -> Vec2 {
        match *self {
            Self::Disc { radius, .. } => Vec2::splat(2.0 * radius),
            Self::Rect { min, max } => max - min,
            Self::Turned { half, .. } => 2.0 * half,
        }
    }

    /// The radius of the smallest circle around its middle that holds all of it.
    pub fn radius(&self) -> f32 {
        match *self {
            Self::Disc { radius, .. } => radius,
            Self::Rect { min, max } => (max - min).length() / 2.0,
            Self::Turned { half, .. } => half.length(),
        }
    }

    /// How much ground it covers, in square meters: the smallest thing under the mouse wins.
    pub fn area(&self) -> f32 {
        match *self {
            Self::Disc { radius, .. } => core::f32::consts::PI * radius * radius,
            Self::Rect { min, max } => {
                let size = max - min;
                size.x * size.y
            }
            Self::Turned { half, .. } => 4.0 * half.x * half.y,
        }
    }

    /// The same, `by` meters bigger on every side.
    pub fn grown(&self, by: f32) -> Self {
        match *self {
            Self::Disc { center, radius } => Self::Disc {
                center,
                radius: radius + by,
            },
            Self::Rect { min, max } => Self::Rect {
                min: min - Vec2::splat(by),
                max: max + Vec2::splat(by),
            },
            Self::Turned { center, half, yaw } => Self::Turned {
                center,
                half: half + Vec2::splat(by),
                yaw,
            },
        }
    }

    /// Points around it, a closed loop, to draw its outline.
    pub fn outline(&self) -> Vec<Vec2> {
        match *self {
            Self::Disc { center, radius } => (0..=32)
                .map(|i| {
                    let a = core::f32::consts::TAU * i as f32 / 32.0;
                    center + Vec2::new(a.cos(), a.sin()) * radius
                })
                .collect(),
            Self::Rect { min, max } => vec![
                min,
                Vec2::new(max.x, min.y),
                max,
                Vec2::new(min.x, max.y),
                min,
            ],
            Self::Turned { center, half, yaw } => {
                let corner = |x: f32, z: f32| center + turn_by(Vec2::new(x, z) * half, yaw);
                vec![
                    corner(-1.0, -1.0),
                    corner(1.0, -1.0),
                    corner(1.0, 1.0),
                    corner(-1.0, 1.0),
                    corner(-1.0, -1.0),
                ]
            }
        }
    }
}

/// The footprint of a row of houses from `start` to `end`, facing `facing`: its houses stand
/// behind the line, away from the street.
pub fn row(start: Vec2, end: Vec2, facing: Vec2) -> Footprint {
    let back = -facing * HOUSE_DEPTH;
    let corners = [start, end, start + back, end + back];
    let min = corners.into_iter().reduce(Vec2::min).unwrap_or(start);
    let max = corners.into_iter().reduce(Vec2::max).unwrap_or(end);
    Footprint::Rect { min, max }
}

/// The footprint of a monument whose front is at (`x`, `z`) and which extends back from it: it
/// turns around its middle.
fn monument(at: Vec2, (width, depth): (f32, f32), yaw: f32, scale: f32) -> Footprint {
    Footprint::Turned {
        center: Vec2::new(at.x, at.y - depth / 2.0),
        half: Vec2::new(width, depth) * scale / 2.0,
        yaw,
    }
}

/// The footprint of a laid-out piece of the city that stands at `at`, as far from it as `extent`
/// says: from one corner to the other.
fn around(at: Vec2, (min, max): (Vec2, Vec2)) -> Footprint {
    Footprint::Rect {
        min: at + min,
        max: at + max,
    }
}

/// The footprint of something round of `radius` meters, made `scale` times bigger.
fn disc(center: Vec2, radius: f32, scale: f32) -> Footprint {
    Footprint::Disc {
        center,
        radius: radius * scale,
    }
}

/// The footprint of an element, if it stands in one place.
pub fn of(element: &Element) -> Option<Footprint> {
    Some(match *element {
        Element::Row(Row {
            start, end, facing, ..
        }) => row(start, end, facing),
        Element::Rooftops(Rooftops { x0, x1, z0, z1, .. }) => Footprint::Rect {
            min: Vec2::new(x0.min(x1), z0.min(z1)),
            max: Vec2::new(x0.max(x1), z0.max(z1)),
        },
        Element::TownHall(TownHall { at, yaw, scale, .. }) => {
            monument(at, (TownHall::WIDTH, TownHall::DEPTH), yaw, scale)
        }
        Element::CouncilPalace(CouncilPalace { at, yaw, scale, .. }) => {
            monument(at, (CouncilPalace::WIDTH, CouncilPalace::DEPTH), yaw, scale)
        }
        Element::Imported(model) => {
            let middle = model.middle();
            let size = model.size();
            Footprint::Turned {
                center: model.at + turn_by(Vec2::new(middle.x, middle.z), model.yaw),
                half: Vec2::new(size.x, size.z).max(Vec2::splat(0.5)) / 2.0,
                yaw: model.yaw,
            }
        }
        Element::Fixture(fixture) => {
            let layout = fixture.kind.layout();
            let (min, max) = (layout.min, layout.max);
            let middle = Vec2::new(min.x + max.x, min.z + max.z) / 2.0;
            Footprint::Turned {
                center: fixture.at + turn_by(middle, fixture.yaw),
                half: (Vec2::new(max.x - min.x, max.z - min.z) / 2.0).max(Vec2::splat(0.3)),
                yaw: fixture.yaw,
            }
        }
        Element::Clip(clip) => Footprint::Turned {
            center: clip.at,
            half: (Vec2::new(clip.size.x, clip.size.z) * clip.scale / 2.0).max(Vec2::splat(0.2)),
            yaw: clip.yaw,
        },
        Element::Ambient(ambient) => disc(ambient.at, 1.0, 1.0),
        // Where it is asked to stand: it turns along the track it finds there.
        Element::Train(train) => disc(train.at, car::WIDTH, 1.0),
        Element::Module(module) => {
            let (min, max) = module.kind.extent();
            let middle = Vec2::new(min.x + max.x, min.z + max.z) / 2.0;
            Footprint::Turned {
                center: module.at + turn_by(middle, module.yaw),
                half: (Vec2::new(max.x - min.x, max.z - min.z) / 2.0).max(Vec2::splat(0.5)),
                yaw: module.yaw,
            }
        }
        Element::Part(part) => {
            let (center, half, yaw) = part.bounds();
            Footprint::Turned {
                center: Vec2::new(center.x, center.z),
                half: Vec2::new(half.x, half.z).max(Vec2::splat(0.05)),
                yaw,
            }
        }
        Element::Fountain(Fountain { at, scale, .. }) => disc(at, FOUNTAIN_RADIUS, scale),
        Element::Stall(Stall { at, scale, .. }) => disc(at, STALL_HALF.length(), scale),
        Element::Bench(Bench { at, scale, .. }) => disc(at, BENCH_RADIUS, scale),
        Element::Tree(Tree { at, scale, .. }) => disc(at, TREE_RADIUS, scale),
        Element::Lantern(Lantern { at, scale, .. }) => disc(at, LANTERN_RADIUS, scale),
        Element::DropTower(DropTower { at, .. }) => around(at, DropTower::EXTENT),
        Element::TrainingYard(TrainingYard { at, .. }) => around(at, TrainingYard::EXTENT),
        Element::Ground | Element::Plaza | Element::Boundaries | Element::Horizon => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances_are_zero_inside() {
        let disc = Footprint::Disc {
            center: Vec2::ZERO,
            radius: 2.0,
        };
        assert_eq!(disc.distance(Vec2::new(1.0, 1.0)), 0.0);
        assert!((disc.distance(Vec2::new(5.0, 0.0)) - 3.0).abs() < 1e-5);
        let rect = Footprint::Rect {
            min: Vec2::splat(-1.0),
            max: Vec2::splat(1.0),
        };
        assert_eq!(rect.distance(Vec2::new(0.5, -0.9)), 0.0);
        assert!((rect.distance(Vec2::new(4.0, 1.0)) - 3.0).abs() < 1e-5);
        assert!((rect.distance(Vec2::new(4.0, 5.0)) - 5.0).abs() < 1e-5);
    }

    #[test]
    fn a_row_stands_behind_its_street() {
        // Along x, facing +z: the houses are at lower z.
        let footprint = row(Vec2::new(0.0, 0.0), Vec2::new(30.0, 0.0), Vec2::Y);
        assert_eq!(
            footprint,
            Footprint::Rect {
                min: Vec2::new(0.0, -HOUSE_DEPTH),
                max: Vec2::new(30.0, 0.0)
            }
        );
    }

    #[test]
    fn landmarks_have_no_place() {
        assert_eq!(of(&Element::Ground), None);
        assert!(of(&Element::Horizon).is_none());
    }
}
