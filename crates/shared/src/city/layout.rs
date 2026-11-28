//! The city plan (Orchestrator): it decides what goes where, as an ordered list of elements, then runs them
//! through the builder. It holds the layout of the town square; no building logic lives here.

use bevy::prelude::*;

use super::builder::CityBuilder;
use super::elements::*;
use super::{AVENUE, AVENUE_END, BOULEVARD, HOUSE_DEPTH, SQUARE};

/// The free space kept around the town hall.
const HALL_CLEARANCE: f32 = 20.0;

pub struct CityPlan {
    steps: Vec<Box<dyn Element>>,
}

impl CityPlan {
    /// The town square: the square (120 × 86 m), a 20 m boulevard around it, four 24 m avenues lined with houses,
    /// the town hall to the north and the Council palace at the end of the north avenue.
    pub fn town_square() -> Self {
        let mut steps: Vec<Box<dyn Element>> = vec![Box::new(Ground)];
        let edge = SQUARE / 2.0 + Vec2::splat(BOULEVARD);
        let (ax, az) = (AVENUE / 2.0, AVENUE / 2.0);

        // The houses around the square, the boulevard and the avenues, and the rooftops behind them
        for (sx, sz) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            // To the north, the rows keep their distance from the town hall: no house leans against it
            let start = if sz < 0.0 {
                TownHall::WIDTH / 2.0 + HALL_CLEARANCE
            } else {
                ax
            };
            let avenue_start = if sz < 0.0 {
                edge.y + TownHall::DEPTH + HALL_CLEARANCE
            } else {
                edge.y + HOUSE_DEPTH
            };
            steps.push(Box::new(Row {
                start: Vec2::new(sx * start, sz * edge.y),
                end: Vec2::new(sx * (edge.x + HOUSE_DEPTH), sz * edge.y),
                facing: Vec2::new(0.0, -sz),
            }));
            steps.push(Box::new(Row {
                start: Vec2::new(sx * edge.x, sz * az),
                end: Vec2::new(sx * edge.x, sz * edge.y),
                facing: Vec2::new(-sx, 0.0),
            }));
            steps.push(Box::new(Row {
                start: Vec2::new(sx * ax, sz * avenue_start),
                end: Vec2::new(sx * ax, sz * AVENUE_END),
                facing: Vec2::new(-sx, 0.0),
            }));
            steps.push(Box::new(Row {
                start: Vec2::new(sx * (edge.x + HOUSE_DEPTH), sz * az),
                end: Vec2::new(sx * AVENUE_END, sz * az),
                facing: Vec2::new(0.0, -sz),
            }));
            let (x0, x1) = (edge.x + HOUSE_DEPTH + 2.0, AVENUE_END);
            let (z0, z1) = (edge.y + HOUSE_DEPTH + 2.0, AVENUE_END);
            let (xa, xb) = if sx < 0.0 { (-x1, -x0) } else { (x0, x1) };
            let (za, zb) = if sz < 0.0 { (-z1, -z0) } else { (z0, z1) };
            steps.push(Box::new(Rooftops {
                x0: xa,
                x1: xb,
                z0: za,
                z1: zb,
            }));
        }

        steps.push(Box::new(TownHall { z: -edge.y }));
        steps.push(Box::new(CouncilPalace {
            z: -(AVENUE_END + 20.0),
        }));

        // On the square: two fountains and a line of stalls
        for x in [-30.0, 30.0] {
            steps.push(Box::new(Fountain {
                center: Vec2::new(x, 0.0),
            }));
        }
        for i in 0..8 {
            let x = -21.0 + i as f32 * 6.0;
            if x.abs() >= 4.0 {
                let canvas = if i % 2 == 0 {
                    Canvas::Red
                } else {
                    Canvas::Ochre
                };
                steps.push(Box::new(Stall {
                    at: Vec2::new(x, 24.0),
                    canvas,
                }));
            }
        }

        // West of the square, where falls are tried out
        steps.push(Box::new(DropTower));
        // East of the square, where slides and climbs are tried out
        steps.push(Box::new(TrainingYard));

        // Benches along the square, facing inwards
        for x in [-45.0, -15.0, 15.0, 45.0] {
            steps.push(Box::new(Bench {
                at: Vec2::new(x, SQUARE.y / 2.0 - 5.0),
                facing: Vec2::new(0.0, -1.0),
            }));
            steps.push(Box::new(Bench {
                at: Vec2::new(x, -SQUARE.y / 2.0 + 5.0),
                facing: Vec2::new(0.0, 1.0),
            }));
        }

        // Trees around the square, lamps everywhere; only the lamps near the square really light (lights cost)
        let mut lit = 0;
        let mut line = |steps: &mut Vec<Box<dyn Element>>, from: Vec2, to: Vec2| {
            let n = ((to - from).length() / 14.0) as i32;
            for i in 0..=n {
                let p = from.lerp(to, i as f32 / n.max(1) as f32);
                let near_square =
                    p.x.abs() < SQUARE.x / 2.0 + 5.0 && p.y.abs() < SQUARE.y / 2.0 + 5.0;
                if i % 2 == 0 && near_square {
                    steps.push(Box::new(Tree { at: p }));
                } else if i % 2 == 1 {
                    let is_lit = p.length() < 100.0 && lit < 24;
                    lit += is_lit as i32;
                    steps.push(Box::new(Lantern { at: p, lit: is_lit }));
                }
            }
        };
        let (px, pz) = (SQUARE.x / 2.0 + 2.0, SQUARE.y / 2.0 + 2.0);
        line(&mut steps, Vec2::new(-px, pz), Vec2::new(px, pz));
        line(&mut steps, Vec2::new(-px, -pz), Vec2::new(-ax - 4.0, -pz));
        line(&mut steps, Vec2::new(ax + 4.0, -pz), Vec2::new(px, -pz));
        line(&mut steps, Vec2::new(-px, -pz), Vec2::new(-px, pz));
        line(&mut steps, Vec2::new(px, -pz), Vec2::new(px, pz));
        for s in [-1.0f32, 1.0] {
            // North of the square, the avenue only starts behind the town hall
            let from = if s < 0.0 {
                edge.y + TownHall::DEPTH + HALL_CLEARANCE
            } else {
                edge.y + 4.0
            };
            line(
                &mut steps,
                Vec2::new(-(ax - 1.5), s * from),
                Vec2::new(-(ax - 1.5), s * AVENUE_END),
            );
            line(
                &mut steps,
                Vec2::new(ax - 1.5, s * from),
                Vec2::new(ax - 1.5, s * AVENUE_END),
            );
            line(
                &mut steps,
                Vec2::new(s * (edge.x + 4.0), -(az - 1.5)),
                Vec2::new(s * AVENUE_END, -(az - 1.5)),
            );
            line(
                &mut steps,
                Vec2::new(s * (edge.x + 4.0), az - 1.5),
                Vec2::new(s * AVENUE_END, az - 1.5),
            );
        }

        steps.push(Box::new(Horizon));
        steps.push(Box::new(Boundaries));
        Self { steps }
    }

    pub fn run(self, b: &mut CityBuilder) {
        for step in self.steps {
            step.build(b);
        }
    }
}
