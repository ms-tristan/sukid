//! The terrain brushes: what a stroke does to the grid of heights.

use crate::footprint::Footprint;
use bevy::math::Vec2;
use sukid_shared::terrain::{Surface, Terrain};

/// What a brush does to the ground under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Raise,
    Lower,
    /// Brings the ground closer to its surroundings' average.
    Smooth,
    /// Brings the ground to a given height.
    Flatten,
    /// Paints what the ground is made of, without changing its relief.
    Paint,
}

impl Mode {
    /// Every brush, in the order of the panel.
    pub const ALL: [Self; 5] = [
        Self::Raise,
        Self::Lower,
        Self::Smooth,
        Self::Flatten,
        Self::Paint,
    ];

    /// What the panel calls it.
    pub fn label(self) -> &'static str {
        match self {
            Self::Raise => "Raise",
            Self::Lower => "Lower",
            Self::Smooth => "Smooth",
            Self::Flatten => "Flatten",
            Self::Paint => "Paint",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
/// The brush of the terrain tool: what it does, how far it reaches and how hard.
pub struct Brush {
    pub mode: Mode,
    /// In meters.
    pub radius: f32,
    /// How fast the ground rises or falls, in meters per second, or how fast it follows its
    /// target (in tenths per second) for the other modes.
    pub strength: f32,
    /// The height flattened to, in meters.
    pub height: f32,
    /// What the paint brush paints.
    pub surface: Surface,
}

impl Default for Brush {
    fn default() -> Self {
        Self {
            mode: Mode::Raise,
            radius: 12.0,
            strength: 4.0,
            height: 0.0,
            surface: Surface::Dirt,
        }
    }
}

/// How much of its effect a brush has at `distance` from its center: full in the middle, none at
/// the edge, smooth in between.
fn falloff(distance: f32, radius: f32) -> f32 {
    let t = (distance / radius).clamp(0.0, 1.0);
    let s = 1.0 - t * t;
    s * s
}

/// Paints with `brush` at `center` for `dt` seconds. Returns whether the ground changed.
pub fn paint(terrain: &mut Terrain, brush: &Brush, center: Vec2, dt: f32) -> bool {
    if brush.mode == Mode::Paint {
        return paint_surface(terrain, brush.surface, center, brush.radius);
    }
    let reach = brush.radius;
    let cell = terrain.cell();
    let half = terrain.half_size();
    let low = ((center - Vec2::splat(reach) + half) / cell)
        .floor()
        .max(Vec2::ZERO);
    let high = ((center + Vec2::splat(reach) + half) / cell).ceil();
    let (columns, rows) = (terrain.columns(), terrain.rows());
    let last = |end: f32, count: usize| (end as usize).min(count - 1);
    // What the smoothing sees is the ground before the stroke touched it.
    let before = terrain.clone();
    let mut changed = false;
    for row in low.y as usize..=last(high.y, rows) {
        for column in low.x as usize..=last(high.x, columns) {
            let distance = terrain.node_position(column, row).distance(center);
            if distance >= reach {
                continue;
            }
            let weight = falloff(distance, reach);
            let height = before.node(column, row);
            let new = match brush.mode {
                Mode::Raise => height + brush.strength * dt * weight,
                Mode::Lower => height - brush.strength * dt * weight,
                Mode::Smooth => {
                    let average = neighbours(&before, column, row);
                    height + (average - height) * (brush.strength * 0.5 * dt * weight).min(1.0)
                }
                Mode::Flatten => {
                    height + (brush.height - height) * (brush.strength * 0.5 * dt * weight).min(1.0)
                }
                // Painted before, without a relief to change.
                Mode::Paint => height,
            };
            terrain.set_node(column, row, new);
            changed |= terrain.node(column, row) != before.node(column, row);
        }
    }
    changed
}

/// Paints the cells whose middle is within `radius` of `center`. Returns whether any changed.
fn paint_surface(terrain: &mut Terrain, surface: Surface, center: Vec2, radius: f32) -> bool {
    let mut changed = false;
    for row in 0..terrain.rows() - 1 {
        for column in 0..terrain.columns() - 1 {
            let middle = terrain.cell_position(column, row);
            if middle.distance(center) <= radius && terrain.surface(column, row) != surface {
                terrain.set_surface(column, row, surface);
                changed = true;
            }
        }
    }
    changed
}

/// Levels the ground under `area` and `margin` meters around it to `height`, with the samples just
/// beyond it eased towards the old ground (levelling again widens the ease a little): what a
/// building needs to stand on. Returns whether the ground changed.
pub fn level(terrain: &mut Terrain, area: &Footprint, margin: f32, height: f32) -> bool {
    let before = terrain.clone();
    let ease = terrain.cell() * 2.0;
    let reach = area.grown(margin + ease);
    let (columns, rows) = (terrain.columns(), terrain.rows());
    for row in 0..rows {
        for column in 0..columns {
            let at = terrain.node_position(column, row);
            let outside = area.grown(margin).distance(at);
            if reach.distance(at) > 0.0 {
                continue;
            }
            // Fully levelled inside, a linear ramp over the next `ease` meters.
            let weight = (1.0 - outside / ease).clamp(0.0, 1.0);
            let old = before.node(column, row);
            terrain.set_node(column, row, old + (height - old) * weight);
        }
    }
    *terrain != before
}

/// The average height of the samples around one.
fn neighbours(terrain: &Terrain, column: usize, row: usize) -> f32 {
    let mut sum = 0.0;
    let mut count = 0.0;
    for (dc, dr) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
        let (c, r) = (column as i64 + dc, row as i64 + dr);
        if (0..terrain.columns() as i64).contains(&c) && (0..terrain.rows() as i64).contains(&r) {
            sum += terrain.node(c as usize, r as usize);
            count += 1.0;
        }
    }
    sum / count
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat() -> Terrain {
        Terrain::flat(4.0, 21, 21).unwrap()
    }

    #[test]
    fn raising_builds_a_hill_under_the_brush_only() {
        let mut terrain = flat();
        let brush = Brush {
            radius: 10.0,
            ..Brush::default()
        };
        assert!(paint(&mut terrain, &brush, Vec2::ZERO, 0.5));
        assert!(terrain.height_at(Vec2::ZERO) > 1.0);
        // Beyond the brush, nothing moved.
        assert_eq!(terrain.height_at(Vec2::new(30.0, 0.0)), 0.0);
        // It's highest in the middle.
        assert!(terrain.height_at(Vec2::ZERO) > terrain.height_at(Vec2::new(6.0, 0.0)));
    }

    #[test]
    fn lowering_stops_at_the_floor() {
        let mut terrain = flat();
        let brush = Brush {
            mode: Mode::Lower,
            ..Brush::default()
        };
        assert!(!paint(&mut terrain, &brush, Vec2::ZERO, 1.0));
        assert_eq!(terrain.highest(), 0.0);
    }

    #[test]
    fn flattening_goes_to_the_height_asked() {
        let mut terrain = flat();
        let raise = Brush {
            radius: 20.0,
            strength: 20.0,
            ..Brush::default()
        };
        paint(&mut terrain, &raise, Vec2::ZERO, 1.0);
        let flatten = Brush {
            mode: Mode::Flatten,
            radius: 20.0,
            strength: 20.0,
            height: 2.0,
            ..Brush::default()
        };
        for _ in 0..200 {
            paint(&mut terrain, &flatten, Vec2::ZERO, 0.1);
        }
        assert!((terrain.height_at(Vec2::ZERO) - 2.0).abs() < 0.02);
    }

    #[test]
    fn painting_changes_the_surface_and_leaves_the_relief() {
        let mut terrain = flat();
        terrain.set_node(10, 10, 8.0);
        let before = terrain.clone();
        let brush = Brush {
            mode: Mode::Paint,
            radius: 12.0,
            surface: Surface::Sand,
            ..Brush::default()
        };
        assert!(paint(&mut terrain, &brush, Vec2::ZERO, 0.1));
        assert_eq!(terrain.surface_at(Vec2::ZERO), Surface::Sand);
        assert_eq!(terrain.surface_at(Vec2::new(60.0, 60.0)), Surface::Grass);
        assert_eq!(terrain.node(10, 10), before.node(10, 10));
        // Painting the same again changes nothing.
        assert!(!paint(&mut terrain, &brush, Vec2::ZERO, 0.1));
    }

    #[test]
    fn smoothing_levels_a_spike() {
        let mut terrain = flat();
        terrain.set_node(10, 10, 8.0);
        let brush = Brush {
            mode: Mode::Smooth,
            radius: 12.0,
            strength: 10.0,
            ..Brush::default()
        };
        for _ in 0..30 {
            paint(&mut terrain, &brush, Vec2::ZERO, 0.1);
        }
        assert!(terrain.node(10, 10) < 4.0);
        assert!(terrain.node(11, 10) > 0.0);
    }

    #[test]
    fn a_stroke_off_the_grid_does_nothing() {
        let mut terrain = flat();
        assert!(!paint(
            &mut terrain,
            &Brush::default(),
            Vec2::splat(500.0),
            1.0
        ));
    }

    #[test]
    fn leveling_makes_a_flat_pad_that_eases_into_the_ground() {
        let mut terrain = Terrain::flat(2.0, 41, 41).unwrap();
        for row in 0..41 {
            for column in 0..41 {
                terrain.set_node(column, row, 1.0 + 0.1 * column as f32);
            }
        }
        let area = Footprint::Rect {
            min: Vec2::new(-5.0, -5.0),
            max: Vec2::new(5.0, 5.0),
        };
        assert!(level(&mut terrain, &area, 1.0, 3.0));
        // Flat inside, and a little around it.
        for p in [Vec2::ZERO, Vec2::new(4.0, -4.0), Vec2::new(-5.5, 5.5)] {
            assert!(
                (terrain.height_at(p) - 3.0).abs() < 0.05,
                "{p}: {}",
                terrain.height_at(p)
            );
        }
        // Far from it, untouched.
        // 30 m east is the 36th sample from the west edge (2 m apart, 40 m of half size).
        let far = Vec2::new(30.0, 0.0);
        assert!((terrain.height_at(far) - (1.0 + 0.1 * 35.0)).abs() < 0.05);
    }

    #[test]
    fn the_effect_fades_to_nothing_at_the_edge() {
        assert_eq!(falloff(0.0, 10.0), 1.0);
        assert_eq!(falloff(10.0, 10.0), 0.0);
        assert!(falloff(5.0, 10.0) > falloff(8.0, 10.0));
    }
}
