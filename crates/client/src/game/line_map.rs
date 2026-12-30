//! The map of the metro's lines players find and take aboard (see
//! [`sukid_shared::decorations::DecorationKind::LineMap`]), drawn from the game's map on the sheet pinned on
//! its stand: the tracks, the stations in the colours of their halls (a white dot where stairs lead up), the
//! towns over them, a red cross where a rockfall stands, until it is cleared, and a pin where the map itself is.

use super::models::{self, Look, ModelStyle, Part, SHEET, SHEET_AT};
use crate::AppState;
use bevy::prelude::*;
use core::f32::consts::FRAC_PI_4;
use sukid_shared::arena::Arena;
use sukid_shared::city::Element;
use sukid_shared::city::tunnel::dressing::Line;
use sukid_shared::city::tunnel::{Course, Stretch};
use sukid_shared::decorations::DecorationKind;
use sukid_shared::map::Map;
use sukid_shared::props::PropKind;
use sukid_shared::protocol::Position;
use sukid_shared::relief::Patch;

const INK: Look = Look::flat(Color::srgb(0.12, 0.13, 0.16));
const TOWN: Look = Look::flat(Color::srgb(0.68, 0.74, 0.62));
const STAIRS: Look = Look::flat(Color::srgb(0.95, 0.94, 0.9));
const RED: Look = Look::flat(Color::srgb(0.85, 0.1, 0.08));

/// How wide a track is drawn, how long a piece of a bend is at most (in the world), and how big a
/// station, in meters.
const TRACK: f32 = 0.009;
const PIECE: f32 = 12.0;
const STATION: f32 = 0.036;

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (draw, mark_rockfalls, move_pins)
            .chain()
            .run_if(in_state(AppState::InGame).and_then(resource_exists::<Arena>)),
    );
}

/// On a map whose lines are drawn: how they lie on its sheet.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
struct Sheet {
    /// What is at its middle, and how much of a meter of it a meter of the world is.
    middle: Vec2,
    scale: f32,
    /// Whether the lines run further along `z` than along `x`: they are turned to fill it then.
    turned: bool,
}

/// The cross of a rockfall on a map, a child of it.
#[derive(Component)]
struct Cross(Entity);

/// The pin of a map, a child of it.
#[derive(Component)]
struct Pin;

impl Sheet {
    /// All of the tracks and the towns of `map` on it, and a margin.
    fn of(map: &Map, rails: &[Stretch]) -> Self {
        let ends = rails
            .iter()
            .flat_map(|rail| [rail.start, rail.end().0].map(Vec3::xz));
        let (low, high) = ends
            .chain(map.patches.iter().flat_map(corners))
            .fold((Vec2::MAX, Vec2::MIN), |(low, high), p| {
                (low.min(p), high.max(p))
            });
        let size = (high - low).max(Vec2::ONE);
        let turned = size.y > size.x;
        let size = if turned { size.yx() } else { size };
        Self {
            middle: (low + high) / 2.0,
            scale: ((SHEET - Vec2::splat(0.08)) / size).min_element(),
            turned,
        }
    }

    /// Where `p` of the world is on it, `out` meters off the paper, in the prop's frame.
    fn at(&self, p: Vec3, out: f32) -> Vec3 {
        let flat = (p.xz() - self.middle) * self.scale;
        let flat = if self.turned {
            Vec2::new(flat.y, flat.x)
        } else {
            Vec2::new(flat.x, -flat.y)
        };
        // Moved about by hand, it may be anywhere: the pin stays on the sheet.
        let half = SHEET / 2.0;
        SHEET_AT + flat.clamp(-half, half).extend(out)
    }
}

/// The corners of a town, in the world.
fn corners(town: &Patch) -> [Vec2; 4] {
    let half = town.terrain.half_size();
    [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)]
        .map(|(x, y)| town.world(half * Vec2::new(x, y)))
}

/// Draws the lines on a map just seen.
fn draw(
    maps: Query<(Entity, &PropKind), (With<Transform>, Without<Sheet>)>,
    arena: Res<Arena>,
    map: Res<Map>,
    mut commands: Commands,
) {
    let is_a_map = |kind: &PropKind| *kind == PropKind::Decoration(DecorationKind::LineMap);
    for (entity, _) in maps.iter().filter(|(_, kind)| is_a_map(kind)) {
        let sheet = Sheet::of(&map, arena.rails());
        let parts = lines(&map, arena.rails(), &sheet);
        let pin = vec![
            Part::ball(0.013, Vec3::Z * 0.022, RED),
            Part::cuboid(Vec3::new(0.004, 0.004, 0.022), Vec3::Z * 0.011, INK),
        ];
        commands.entity(entity).insert(sheet);
        commands.queue(move |world: &mut World| {
            let lines = models::merged(parts, world);
            let pin = models::prepare(pin, world);
            let mut commands = world.commands();
            models::attach(&mut commands, entity, &lines, &ModelStyle::default());
            let head = commands
                .spawn((
                    Pin,
                    ChildOf(entity),
                    Transform::from_translation(sheet.at(Vec3::ZERO, 0.0)),
                    Visibility::default(),
                ))
                .id();
            models::attach(&mut commands, head, &pin, &ModelStyle::default());
        });
    }
}

/// The towns, the tracks and the stations of `map` on `sheet`, one over the other.
fn lines(map: &Map, rails: &[Stretch], sheet: &Sheet) -> Vec<Part> {
    // How a direction of the world turns on the sheet: a bar along `x` there, by the angle it returns.
    let bar = |from: Vec3, to: Vec3, wide: f32, out: f32, look: Look| {
        let (a, b) = (sheet.at(from, out), sheet.at(to, out));
        let along = b - a;
        let size = Vec3::new(along.length() + wide * 0.6, wide, 0.002);
        let turn = Quat::from_rotation_z(along.y.atan2(along.x));
        Part::cuboid(size, (a + b) / 2.0, look).rotated(turn)
    };
    let mut parts = Vec::new();
    for town in &map.patches {
        let half = town.terrain.half_size();
        let side = |x: f32| {
            let flat = town.world(Vec2::new(x, 0.0));
            Vec3::new(flat.x, 0.0, flat.y)
        };
        let wide = 2.0 * half.y * sheet.scale;
        let (a, b) = (side(-half.x), side(half.x));
        parts.push(bar(a, b, wide, 0.001, TOWN));
    }
    for rail in rails {
        let pieces = if rail.is_straight() {
            1
        } else {
            (rail.length / PIECE).ceil().max(1.0) as usize
        };
        let at = |i: usize| rail.point(rail.length * i as f32 / pieces as f32);
        parts.extend((0..pieces).map(|i| bar(at(i), at(i + 1), TRACK, 0.003, INK)));
    }
    let stations = map.elements.iter().filter_map(|element| match element {
        Element::Module(module) if module.kind.course() == Course::Station => Some(module),
        _ => None,
    });
    for station in stations {
        let [entry, exit] = station.portals()[..] else {
            continue;
        };
        let middle = (entry.at + exit.at) / 2.0;
        let square = |size: f32, out: f32, look: Look| {
            Part::cuboid(Vec3::new(size, size, 0.002), sheet.at(middle, out), look)
        };
        parts.push(square(STATION + 0.01, 0.005, INK));
        parts.push(square(STATION, 0.007, color(Line::of(map, station))));
        if station.kind.reaches_the_surface() {
            parts.push(square(STATION * 0.4, 0.009, STAIRS));
        }
    }
    parts
}

/// The colour of a line's halls.
fn color(line: Line) -> Look {
    Look::flat(match line {
        Line::Malachite => Color::srgb(0.2, 0.55, 0.36),
        Line::Ruby => Color::srgb(0.68, 0.16, 0.2),
        Line::Cobalt => Color::srgb(0.18, 0.34, 0.7),
        Line::Amber => Color::srgb(0.9, 0.66, 0.16),
    })
}

/// Crosses out every rockfall that stands on every map, and rubs out those cleared.
fn mark_rockfalls(
    maps: Query<(Entity, &Sheet)>,
    props: Query<(Entity, &PropKind, &Position)>,
    crosses: Query<(Entity, &Cross, &ChildOf)>,
    mut commands: Commands,
) {
    if maps.is_empty() {
        return;
    }
    for (cross, _, _) in crosses
        .iter()
        .filter(|(_, cross, _)| !props.contains(cross.0))
    {
        commands.entity(cross).despawn();
    }
    let rocks = props
        .iter()
        .filter(|(_, kind, _)| **kind == PropKind::Rockfall);
    for (rock, _, at) in rocks {
        for (map, sheet) in &maps {
            let is_there = (crosses.iter()).any(|(_, cross, of)| cross.0 == rock && of.0 == map);
            if is_there {
                continue;
            }
            let at = sheet.at(at.0, 0.011);
            let strokes = [-1.0, 1.0].map(|side| {
                Part::cuboid(Vec3::new(0.055, 0.009, 0.002), Vec3::ZERO, RED)
                    .rotated(Quat::from_rotation_z(side * FRAC_PI_4))
            });
            let cross = commands
                .spawn((
                    Cross(rock),
                    ChildOf(map),
                    Transform::from_translation(at),
                    Visibility::default(),
                ))
                .id();
            commands.queue(move |world: &mut World| {
                let strokes = models::prepare(strokes.into(), world);
                models::attach(
                    &mut world.commands(),
                    cross,
                    &strokes,
                    &ModelStyle::default(),
                );
            });
        }
    }
}

/// Keeps the pin of every map where the map is: in its train, the train is there too.
fn move_pins(
    maps: Query<(&Sheet, &Position)>,
    mut pins: Query<(&ChildOf, &mut Transform), With<Pin>>,
) {
    for (of, mut transform) in &mut pins {
        if let Ok((sheet, position)) = maps.get(of.0) {
            let at = sheet.at(position.0, 0.0);
            transform.set_if_neq(Transform::from_translation(at));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sukid_shared::city::tunnel::network::{NetworkParams, generate, generate_under};
    use sukid_shared::pack::MapPack;

    #[test]
    fn a_whole_journey_is_on_the_sheet_the_right_way_round() {
        let towns: [&[u8]; 2] = [
            include_bytes!("../../../shared/maps/kedrovy.sukmap"),
            include_bytes!("../../../shared/maps/mall.sukmap"),
        ];
        let towns = towns.map(|town| MapPack::from_bytes(town).unwrap());
        let (_, under_towns) = generate_under(1, &NetworkParams::JOURNEY, &towns);
        assert_eq!(under_towns.map.patches.len(), 2, "no towns");
        let journeys = (0..12).map(|seed| generate(seed, &NetworkParams::JOURNEY).map());
        for (seed, map) in core::iter::once(under_towns.map)
            .chain(journeys)
            .enumerate()
        {
            let arena = Arena::new(&map);
            let sheet = Sheet::of(&map, arena.rails());
            for corner in map.patches.iter().flat_map(corners) {
                let at = sheet.at(Vec3::new(corner.x, 0.0, corner.y), 0.0) - SHEET_AT;
                assert!(at.xy().abs().cmplt(SHEET / 2.0).all(), "a town: {at}");
            }
            for rail in arena.rails().iter() {
                for i in 0..=8 {
                    let at = sheet.at(rail.point(rail.length * i as f32 / 8.0), 0.0) - SHEET_AT;
                    let half = SHEET / 2.0;
                    assert!(at.xy().abs().cmplt(half).all(), "seed {seed}: {at}");
                }
            }
            // As seen from above, never mirrored: a left turn stays one.
            let o = sheet.at(Vec3::ZERO, 0.0);
            let (east, north) = (sheet.at(Vec3::X, 0.0) - o, sheet.at(Vec3::NEG_Z, 0.0) - o);
            assert!(east.xy().perp_dot(north.xy()) > 0.0, "seed {seed}");
        }
    }
}
