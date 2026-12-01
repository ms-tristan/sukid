//! Little pictures for the drawer's cards: drawn with shapes, so they need no files and stay
//! sharp at any size. (Props and creatures show renders of their models instead.)

use bevy_egui::egui::Painter;
use bevy_egui::egui::{Color32, Pos2, Rect, Shape, Stroke, vec2};
use sukid_shared::city::Awning;

use crate::catalog::{Category, Entry};

const ROOF: Color32 = Color32::from_rgb(176, 84, 64);
const WALL: Color32 = Color32::from_rgb(214, 190, 150);
const STONE: Color32 = Color32::from_rgb(170, 170, 176);
const DARK: Color32 = Color32::from_rgb(60, 56, 56);
const LEAF: Color32 = Color32::from_rgb(86, 160, 84);
const WOOD: Color32 = Color32::from_rgb(130, 92, 60);
const WATER: Color32 = Color32::from_rgb(110, 170, 210);
const GLOW: Color32 = Color32::from_rgb(255, 214, 110);

/// Draws what `entry` is in `area`, a square.
pub fn paint(painter: &Painter, area: Rect, entry: Entry) {
    let pen = Pen { painter, area };
    match entry.category() {
        Category::Buildings => buildings(&pen, entry),
        Category::Scenery => scenery(&pen, entry),
        Category::Landmarks => landmarks(&pen, entry),
        Category::Spawns => spawn(&pen),
        Category::Imported => imported(&pen, entry),
        // Drawn from their models.
        Category::Props | Category::Items | Category::Supplies | Category::Creatures => {}
    }
}

fn buildings(pen: &Pen<'_>, entry: Entry) {
    match entry {
        Entry::HouseRow => {
            for i in 0..3 {
                pen.house(0.04 + 0.31 * i as f32, 0.28, 0.46 + 0.04 * (i % 2) as f32);
            }
        }
        Entry::Rooftops => {
            pen.triangle([(0.05, 0.55), (0.3, 0.2), (0.55, 0.55)], ROOF);
            pen.triangle(
                [(0.4, 0.8), (0.65, 0.4), (0.92, 0.8)],
                ROOF.gamma_multiply(0.8),
            );
            pen.rect(0.12, 0.55, 0.43, 0.7, WALL.gamma_multiply(0.7));
        }
        Entry::TownHall => {
            pen.rect(0.1, 0.4, 0.9, 0.86, STONE);
            pen.rect(0.08, 0.25, 0.28, 0.86, STONE.gamma_multiply(0.85));
            pen.rect(0.72, 0.25, 0.92, 0.86, STONE.gamma_multiply(0.85));
            pen.triangle([(0.06, 0.25), (0.18, 0.08), (0.3, 0.25)], ROOF);
            pen.triangle([(0.7, 0.25), (0.82, 0.08), (0.94, 0.25)], ROOF);
            pen.rect(0.42, 0.55, 0.58, 0.86, DARK);
            pen.circle(0.5, 0.55, 0.08, DARK);
        }
        Entry::CouncilPalace => {
            pen.rect(0.1, 0.55, 0.9, 0.88, STONE);
            pen.triangle([(0.42, 0.55), (0.5, 0.05), (0.58, 0.55)], ROOF);
            pen.rect(0.15, 0.35, 0.3, 0.55, STONE.gamma_multiply(0.85));
            pen.triangle([(0.13, 0.35), (0.225, 0.12), (0.32, 0.35)], ROOF);
            pen.rect(0.7, 0.35, 0.85, 0.55, STONE.gamma_multiply(0.85));
            pen.triangle([(0.68, 0.35), (0.775, 0.12), (0.87, 0.35)], ROOF);
        }
        _ => {}
    }
}

fn scenery(pen: &Pen<'_>, entry: Entry) {
    match entry {
        Entry::Tree => {
            pen.rect(0.45, 0.58, 0.55, 0.9, WOOD);
            pen.circle(0.5, 0.36, 0.24, LEAF);
            pen.circle(0.34, 0.5, 0.15, LEAF.gamma_multiply(0.85));
            pen.circle(0.66, 0.5, 0.15, LEAF.gamma_multiply(0.85));
        }
        Entry::Lantern { lit } => {
            pen.rect(0.47, 0.3, 0.53, 0.92, DARK);
            pen.rect(0.35, 0.88, 0.65, 0.93, DARK);
            if lit {
                pen.circle(0.5, 0.24, 0.2, GLOW.gamma_multiply(0.25));
                pen.circle(0.5, 0.24, 0.1, GLOW);
            } else {
                pen.ring(0.5, 0.24, 0.1, STONE);
            }
        }
        Entry::Bench => {
            pen.rect(0.12, 0.34, 0.88, 0.44, STONE);
            pen.rect(0.12, 0.52, 0.88, 0.62, STONE);
            pen.rect(0.18, 0.62, 0.26, 0.85, STONE.gamma_multiply(0.8));
            pen.rect(0.74, 0.62, 0.82, 0.85, STONE.gamma_multiply(0.8));
        }
        Entry::Stall(awning) => {
            let stripe = match awning {
                Awning::Red => Color32::from_rgb(200, 60, 52),
                Awning::Ochre => Color32::from_rgb(214, 160, 70),
            };
            for i in 0..4 {
                let x = 0.1 + 0.2 * i as f32;
                let color = if i % 2 == 0 {
                    stripe
                } else {
                    Color32::WHITE.gamma_multiply(0.9)
                };
                pen.quad(
                    [(x, 0.2), (x + 0.2, 0.2), (x + 0.22, 0.4), (x - 0.02, 0.4)],
                    color,
                );
            }
            pen.rect(0.14, 0.4, 0.2, 0.88, WOOD);
            pen.rect(0.8, 0.4, 0.86, 0.88, WOOD);
            pen.rect(0.14, 0.62, 0.86, 0.74, WOOD.gamma_multiply(0.85));
        }
        Entry::Fountain => {
            pen.ellipse(0.5, 0.74, 0.4, 0.14, STONE);
            pen.ellipse(0.5, 0.72, 0.32, 0.1, WATER);
            pen.rect(0.46, 0.4, 0.54, 0.72, STONE);
            pen.ellipse(0.5, 0.4, 0.16, 0.05, STONE);
            pen.line([(0.5, 0.38), (0.5, 0.14)], WATER, 2.0);
            pen.line([(0.5, 0.2), (0.38, 0.3)], WATER, 1.5);
            pen.line([(0.5, 0.2), (0.62, 0.3)], WATER, 1.5);
        }
        _ => {}
    }
}

fn landmarks(pen: &Pen<'_>, entry: Entry) {
    match entry {
        Entry::Ground => {
            pen.rect(0.06, 0.55, 0.94, 0.88, WOOD.gamma_multiply(0.9));
            pen.line([(0.06, 0.55), (0.94, 0.55)], STONE, 2.0);
            for i in 0..4 {
                let x = 0.2 + 0.2 * i as f32;
                pen.line([(x, 0.62), (x - 0.06, 0.82)], DARK, 1.5);
            }
        }
        Entry::Plaza => {
            for row in 0..3 {
                for column in 0..3 {
                    let shade = if (row + column) % 2 == 0 { 1.0 } else { 0.7 };
                    let (x, y) = (0.12 + 0.26 * column as f32, 0.2 + 0.22 * row as f32);
                    pen.rect(x, y, x + 0.24, y + 0.2, STONE.gamma_multiply(shade));
                }
            }
        }
        Entry::Boundaries => {
            pen.rect(0.08, 0.2, 0.18, 0.85, STONE);
            pen.rect(0.82, 0.2, 0.92, 0.85, STONE);
            pen.line([(0.28, 0.5), (0.72, 0.5)], STONE, 2.0);
            pen.triangle([(0.66, 0.4), (0.74, 0.5), (0.66, 0.6)], STONE);
            pen.triangle([(0.34, 0.4), (0.26, 0.5), (0.34, 0.6)], STONE);
        }
        Entry::Horizon => {
            pen.triangle(
                [(0.02, 0.8), (0.3, 0.3), (0.58, 0.8)],
                STONE.gamma_multiply(0.8),
            );
            pen.triangle([(0.38, 0.8), (0.65, 0.2), (0.98, 0.8)], STONE);
            pen.rect(0.02, 0.8, 0.98, 0.86, WOOD.gamma_multiply(0.8));
        }
        Entry::DropTower => {
            pen.rect(0.44, 0.2, 0.56, 0.9, STONE);
            pen.rect(0.28, 0.14, 0.72, 0.22, STONE.gamma_multiply(0.85));
            pen.triangle([(0.78, 0.4), (0.9, 0.4), (0.84, 0.62)], ERROR_RED);
        }
        Entry::TrainingYard => {
            pen.polygon(
                [
                    (0.08, 0.86),
                    (0.08, 0.66),
                    (0.28, 0.66),
                    (0.28, 0.46),
                    (0.48, 0.46),
                    (0.48, 0.26),
                    (0.68, 0.26),
                    (0.68, 0.86),
                ],
                STONE,
            );
            pen.polygon(
                [(0.72, 0.86), (0.72, 0.8), (0.94, 0.5), (0.94, 0.86)],
                STONE.gamma_multiply(0.8),
            );
        }
        _ => {}
    }
}

/// The place players appear.
/// A model is a box in perspective; a texture, a checkered square.
fn imported(pen: &Pen<'_>, entry: Entry) {
    match entry {
        Entry::Texture(_) => {
            for (x, y) in [(0, 0), (1, 1), (2, 0), (0, 2), (2, 2)] {
                let (x, y) = (0.12 + 0.26 * x as f32, 0.12 + 0.26 * y as f32);
                pen.rect(x, y, x + 0.26, y + 0.26, STONE);
            }
            for (x, y) in [(1, 0), (0, 1), (2, 1), (1, 2)] {
                let (x, y) = (0.12 + 0.26 * x as f32, 0.12 + 0.26 * y as f32);
                pen.rect(x, y, x + 0.26, y + 0.26, WOOD);
            }
        }
        _ => {
            pen.rect(0.2, 0.36, 0.62, 0.84, STONE);
            pen.triangle(
                [(0.2, 0.36), (0.38, 0.16), (0.8, 0.16)],
                STONE.gamma_multiply(1.1),
            );
            pen.triangle(
                [(0.62, 0.36), (0.8, 0.16), (0.8, 0.64)],
                STONE.gamma_multiply(0.7),
            );
            pen.triangle(
                [(0.62, 0.36), (0.8, 0.64), (0.62, 0.84)],
                STONE.gamma_multiply(0.7),
            );
        }
    }
}

fn spawn(pen: &Pen<'_>) {
    pen.ellipse(0.5, 0.82, 0.3, 0.1, GLOW.gamma_multiply(0.4));
    pen.ring(0.5, 0.82, 0.22, GLOW);
    pen.circle(0.5, 0.26, 0.1, STONE);
    pen.rect(0.4, 0.38, 0.6, 0.66, STONE);
    pen.line([(0.5, 0.7), (0.5, 0.82)], GLOW, 2.0);
}

const ERROR_RED: Color32 = Color32::from_rgb(214, 88, 80);

/// A pen that draws in the unit square of an area.
struct Pen<'a> {
    painter: &'a Painter,
    area: Rect,
}

impl Pen<'_> {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.area.min + vec2(x * self.area.width(), y * self.area.height())
    }

    fn scale(&self) -> f32 {
        self.area.width()
    }

    fn rect(&self, x0: f32, y0: f32, x1: f32, y1: f32, color: Color32) {
        self.painter.rect_filled(
            Rect::from_two_pos(self.at(x0, y0), self.at(x1, y1)),
            1.5,
            color,
        );
    }

    fn circle(&self, x: f32, y: f32, radius: f32, color: Color32) {
        self.painter
            .circle_filled(self.at(x, y), radius * self.scale(), color);
    }

    fn ring(&self, x: f32, y: f32, radius: f32, color: Color32) {
        self.painter.circle_stroke(
            self.at(x, y),
            radius * self.scale(),
            Stroke::new(2.0, color),
        );
    }

    fn ellipse(&self, x: f32, y: f32, rx: f32, ry: f32, color: Color32) {
        let points = (0..24)
            .map(|i| {
                let a = core::f32::consts::TAU * i as f32 / 24.0;
                self.at(x + rx * a.cos(), y + ry * a.sin())
            })
            .collect();
        self.painter
            .add(Shape::convex_polygon(points, color, Stroke::NONE));
    }

    fn line(&self, points: [(f32, f32); 2], color: Color32, width: f32) {
        self.painter.line_segment(
            [
                self.at(points[0].0, points[0].1),
                self.at(points[1].0, points[1].1),
            ],
            Stroke::new(width, color),
        );
    }

    fn polygon<const N: usize>(&self, points: [(f32, f32); N], color: Color32) {
        let points = points.iter().map(|&(x, y)| self.at(x, y)).collect();
        self.painter
            .add(Shape::convex_polygon(points, color, Stroke::NONE));
    }

    fn triangle(&self, points: [(f32, f32); 3], color: Color32) {
        self.polygon(points, color);
    }

    fn quad(&self, points: [(f32, f32); 4], color: Color32) {
        self.polygon(points, color);
    }

    /// A house: a body under a roof, `x` along, `width` wide, its roof at `top`.
    fn house(&self, x: f32, width: f32, top: f32) {
        self.rect(x, top + 0.14, x + width, 0.88, WALL);
        self.triangle(
            [
                (x - 0.02, top + 0.14),
                (x + width / 2.0, top - 0.1),
                (x + width + 0.02, top + 0.14),
            ],
            ROOF,
        );
        self.rect(x + width * 0.38, 0.66, x + width * 0.62, 0.88, DARK);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_unit_square_maps_onto_the_area() {
        let ctx = bevy_egui::egui::Context::default();
        let painter = Painter::new(
            ctx,
            bevy_egui::egui::LayerId::background(),
            Rect::EVERYTHING,
        );
        let area = Rect::from_min_size(bevy_egui::egui::pos2(10.0, 20.0), vec2(50.0, 50.0));
        let pen = Pen {
            painter: &painter,
            area,
        };
        let at = bevy_egui::egui::pos2;
        assert_eq!(pen.at(0.0, 0.0), at(10.0, 20.0));
        assert_eq!(pen.at(1.0, 1.0), at(60.0, 70.0));
        assert_eq!(pen.at(0.5, 0.5), at(35.0, 45.0));
    }
}
