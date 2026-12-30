//! Little pictures for the drawer's cards: drawn with shapes, so they need no files and stay
//! sharp at any size. (Props and creatures show renders of their models instead.)

use bevy_egui::egui::Painter;
use bevy_egui::egui::{Color32, Pos2, Rect, Shape, Stroke, vec2};
use sukid_shared::city::tunnel::Course;
use sukid_shared::city::{Awning, FixtureGroup};

use crate::catalog::{Category, Entry, PartCard};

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
    match entry {
        Entry::Fixture(kind) => return fixture(&pen, kind.group()),
        Entry::Clip => return clip(&pen),
        Entry::Ambient(_) => return sound(&pen),
        Entry::Part(card) => return part(&pen, card),
        Entry::Module(kind) => return module(&pen, kind.course()),
        Entry::Train => return train(&pen),
        _ => {}
    }
    match entry.category() {
        Category::Buildings => buildings(&pen, entry),
        Category::Scenery => scenery(&pen, entry),
        Category::Landmarks => landmarks(&pen, entry),
        Category::Spawns => spawn(&pen),
        Category::Parts | Category::Tunnels => {}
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

/// A fixture shows its group: there are too many of them for a picture each, and the label says
/// which one it is.
fn fixture(pen: &Pen<'_>, group: FixtureGroup) {
    match group {
        // A panel block: rows of windows, a few lit.
        FixtureGroup::Building => {
            pen.rect(0.18, 0.12, 0.82, 0.9, STONE);
            for row in 0..5 {
                for column in 0..4 {
                    let lit = (row * 3 + column) % 5 == 1;
                    let (x, y) = (0.25 + 0.14 * column as f32, 0.18 + 0.14 * row as f32);
                    pen.rect(x, y, x + 0.08, y + 0.08, if lit { GLOW } else { DARK });
                }
            }
        }
        // A street lamp and its pool of light.
        FixtureGroup::Street => {
            pen.ellipse(0.5, 0.86, 0.3, 0.07, GLOW.gamma_multiply(0.35));
            pen.rect(0.28, 0.2, 0.33, 0.88, DARK);
            pen.line([(0.3, 0.2), (0.62, 0.2)], DARK, 3.0);
            pen.rect(0.56, 0.2, 0.7, 0.26, DARK);
            pen.circle(0.63, 0.3, 0.05, GLOW);
        }
        // A swing.
        FixtureGroup::Yard => {
            pen.line([(0.12, 0.88), (0.3, 0.16)], WOOD, 3.0);
            pen.line([(0.88, 0.88), (0.7, 0.16)], WOOD, 3.0);
            pen.line([(0.26, 0.16), (0.74, 0.16)], DARK, 3.0);
            pen.line([(0.42, 0.17), (0.42, 0.66)], STONE, 1.5);
            pen.line([(0.58, 0.17), (0.58, 0.66)], STONE, 1.5);
            pen.rect(0.38, 0.66, 0.62, 0.71, ROOF);
        }
        // A fir under snow.
        FixtureGroup::Nature => {
            pen.rect(0.46, 0.76, 0.54, 0.9, WOOD);
            for (top, bottom, half) in [(0.1, 0.42, 0.18), (0.26, 0.6, 0.26), (0.42, 0.8, 0.34)] {
                pen.triangle(
                    [(0.5 - half, bottom), (0.5, top), (0.5 + half, bottom)],
                    LEAF.gamma_multiply(0.7),
                );
                pen.triangle(
                    [
                        (0.5 - half * 0.35, top + 0.1),
                        (0.5, top),
                        (0.5 + half * 0.35, top + 0.1),
                    ],
                    Color32::WHITE,
                );
            }
        }
        // A caged lamp on a tunnel's wall.
        FixtureGroup::Metro => {
            pen.rect(0.2, 0.1, 0.4, 0.9, STONE.gamma_multiply(0.6));
            pen.rect(0.4, 0.38, 0.5, 0.62, DARK);
            pen.circle(0.58, 0.5, 0.11, GLOW);
            for y in [0.42, 0.5, 0.58] {
                pen.line([(0.5, y), (0.7, y)], DARK, 1.5);
            }
        }
        // Blocks far away at night: silhouettes and lit windows.
        FixtureGroup::Backdrop => {
            pen.rect(0.06, 0.35, 0.4, 0.86, DARK);
            pen.rect(0.46, 0.2, 0.94, 0.86, DARK.gamma_multiply(0.8));
            for (x, y) in [
                (0.14, 0.45),
                (0.28, 0.6),
                (0.54, 0.3),
                (0.8, 0.42),
                (0.66, 0.66),
            ] {
                pen.rect(x, y, x + 0.06, y + 0.05, GLOW);
            }
        }
    }
}

/// An invisible wall: dashed, and a body bouncing off it.
fn clip(pen: &Pen<'_>) {
    for i in 0..6 {
        let y = 0.12 + 0.13 * i as f32;
        pen.line([(0.62, y), (0.62, y + 0.08)], WATER, 2.0);
        pen.line([(0.82, y), (0.82, y + 0.08)], WATER, 2.0);
    }
    pen.circle(0.3, 0.3, 0.07, STONE);
    pen.rect(0.25, 0.4, 0.35, 0.66, STONE);
    pen.line([(0.4, 0.52), (0.56, 0.52)], STONE, 2.0);
    pen.triangle([(0.42, 0.46), (0.36, 0.52), (0.42, 0.58)], STONE);
}

/// A piece to build with.
fn part(pen: &Pen<'_>, card: PartCard) {
    match card {
        PartCard::Block => {
            pen.quad([(0.2, 0.4), (0.5, 0.25), (0.85, 0.4), (0.55, 0.55)], STONE);
            pen.quad(
                [(0.2, 0.4), (0.55, 0.55), (0.55, 0.8), (0.2, 0.65)],
                STONE.gamma_multiply(0.8),
            );
            pen.quad(
                [(0.55, 0.55), (0.85, 0.4), (0.85, 0.65), (0.55, 0.8)],
                STONE.gamma_multiply(0.6),
            );
        }
        PartCard::Collider => {
            for (a, b) in [
                ((0.2, 0.3), (0.8, 0.3)),
                ((0.8, 0.3), (0.8, 0.75)),
                ((0.8, 0.75), (0.2, 0.75)),
                ((0.2, 0.75), (0.2, 0.3)),
            ] {
                pen.line([a, b], WATER, 2.0);
            }
        }
        PartCard::Stairs => {
            for step in 0..4 {
                let x = 0.15 + 0.17 * step as f32;
                let y = 0.8 - 0.15 * step as f32;
                pen.rect(x, y - 0.15, x + 0.17, 0.8, STONE.gamma_multiply(0.9));
            }
            pen.line([(0.15, 0.8), (0.83, 0.2)], LEAF, 2.0);
        }
        PartCard::Door => {
            pen.rect(0.3, 0.15, 0.7, 0.85, WOOD);
            pen.circle(0.62, 0.52, 0.04, GLOW);
        }
        PartCard::Lamp => {
            pen.line([(0.5, 0.15), (0.5, 0.45)], DARK, 2.0);
            pen.circle(0.5, 0.55, 0.12, GLOW);
        }
        PartCard::Water => {
            pen.rect(0.1, 0.45, 0.9, 0.8, WATER);
            for y in [0.55, 0.68] {
                pen.line([(0.2, y), (0.45, y)], STONE, 2.0);
                pen.line([(0.55, y + 0.04), (0.8, y + 0.04)], STONE, 2.0);
            }
        }
        PartCard::Perch => {
            pen.line([(0.15, 0.7), (0.85, 0.7)], DARK, 3.0);
            pen.circle(0.5, 0.55, 0.1, STONE);
            pen.triangle([(0.58, 0.52), (0.7, 0.55), (0.58, 0.58)], GLOW);
        }
        PartCard::Shell => opening(pen, STONE),
        PartCard::Rail => {
            for i in 0..5 {
                let y = 0.18 + 0.16 * i as f32;
                pen.rect(0.25, y, 0.75, y + 0.06, WOOD);
            }
            pen.line([(0.38, 0.12), (0.38, 0.9)], STONE, 3.0);
            pen.line([(0.62, 0.12), (0.62, 0.9)], STONE, 3.0);
        }
        PartCard::Portal => {
            opening(pen, STONE.gamma_multiply(0.5));
            pen.line([(0.5, 0.55), (0.5, 0.9)], ROOF, 2.0);
            pen.triangle([(0.42, 0.62), (0.5, 0.5), (0.58, 0.62)], ROOF);
        }
        PartCard::Opening => {
            pen.rect(0.1, 0.3, 0.9, 0.9, STONE);
            pen.rect(0.3, 0.3, 0.7, 0.9, DARK);
            for i in 0..4 {
                let y = 0.42 + 0.12 * i as f32;
                pen.line([(0.32, y), (0.68, y)], STONE.gamma_multiply(0.6), 2.0);
            }
        }
        PartCard::Interior => {
            opening(pen, STONE.gamma_multiply(0.7));
            pen.line([(0.5, 0.2), (0.5, 0.4)], DARK, 2.0);
            pen.circle(0.5, 0.45, 0.08, GLOW);
        }
    }
}

/// The mouth of a tunnel: its profile, chamfered, dark inside.
fn opening(pen: &Pen<'_>, wall: Color32) {
    pen.rect(0.1, 0.12, 0.9, 0.9, wall);
    pen.polygon(
        [
            (0.22, 0.9),
            (0.22, 0.4),
            (0.36, 0.24),
            (0.64, 0.24),
            (0.78, 0.4),
            (0.78, 0.9),
        ],
        DARK,
    );
}

/// A tunnel module seen from above: where its track leads.
fn module(pen: &Pen<'_>, course: Course) {
    let track = |points: &[(f32, f32)]| {
        for pair in points.windows(2) {
            pen.line([pair[0], pair[1]], STONE, 7.0);
        }
        for pair in points.windows(2) {
            pen.line([pair[0], pair[1]], DARK, 2.0);
        }
    };
    let straight = [(0.5, 0.92), (0.5, 0.08)];
    let gentle = |side: f32| {
        [
            (0.5, 0.92),
            (0.5, 0.6),
            (0.5 + side * 0.12, 0.32),
            (0.5 + side * 0.32, 0.1),
        ]
    };
    let bend = |side: f32| {
        [
            (0.5, 0.92),
            (0.5, 0.62),
            (0.5 + side * 0.08, 0.42),
            (0.5 + side * 0.22, 0.28),
            (0.5 + side * 0.42, 0.24),
        ]
    };
    match course {
        Course::Straight => track(&straight),
        Course::GentleLeft => track(&gentle(-1.0)),
        Course::GentleRight => track(&gentle(1.0)),
        Course::BendLeft => track(&bend(-1.0)),
        Course::BendRight => track(&bend(1.0)),
        Course::JunctionLeft | Course::JunctionRight => {
            let side = if course == Course::JunctionLeft {
                -1.0
            } else {
                1.0
            };
            track(&straight);
            track(&gentle(side));
        }
        Course::DeadEnd => {
            track(&[(0.5, 0.92), (0.5, 0.3)]);
            pen.rect(0.3, 0.2, 0.7, 0.28, ROOF);
        }
        Course::Introduction => {
            track(&[(0.5, 0.92), (0.5, 0.42)]);
            pen.rect(0.24, 0.12, 0.76, 0.42, WALL);
            pen.rect(0.42, 0.24, 0.58, 0.42, GLOW);
        }
        Course::Gate => {
            track(&straight);
            pen.rect(0.2, 0.44, 0.8, 0.54, WALL);
        }
        Course::Station => {
            track(&straight);
            pen.rect(0.62, 0.22, 0.84, 0.78, WALL);
            pen.line([(0.62, 0.22), (0.62, 0.78)], GLOW, 2.0);
        }
    }
}

/// A loudspeaker and its waves.
/// A car of the metro from its side: its windows, its doors, its wheels.
fn train(pen: &Pen<'_>) {
    const BLUE: Color32 = Color32::from_rgb(76, 110, 168);
    pen.rect(0.06, 0.3, 0.94, 0.72, BLUE);
    pen.rect(0.06, 0.3, 0.94, 0.4, BLUE.gamma_multiply(1.3));
    for x in [0.12, 0.42, 0.72] {
        pen.rect(x, 0.42, x + 0.16, 0.54, WATER);
    }
    for x in [0.3, 0.6] {
        pen.rect(x, 0.42, x + 0.08, 0.72, BLUE.gamma_multiply(0.7));
    }
    pen.rect(0.06, 0.72, 0.94, 0.76, DARK);
    for x in [0.18, 0.3, 0.7, 0.82] {
        pen.circle(x, 0.8, 0.05, DARK);
    }
}

fn sound(pen: &Pen<'_>) {
    pen.rect(0.16, 0.4, 0.3, 0.6, DARK);
    pen.quad([(0.3, 0.4), (0.46, 0.24), (0.46, 0.76), (0.3, 0.6)], DARK);
    for radius in [0.16_f32, 0.28, 0.4] {
        let points: Vec<(f32, f32)> = (0..=6)
            .map(|i| {
                let angle = -0.7 + 1.4 * i as f32 / 6.0;
                (0.46 + radius * angle.cos(), 0.5 + radius * angle.sin())
            })
            .collect();
        for pair in points.windows(2) {
            pen.line([pair[0], pair[1]], STONE, 2.0);
        }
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
