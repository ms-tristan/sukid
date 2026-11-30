//! What is wrong with a map: the problems a player would run into.
//!
//! `Map::check` only refuses what the rules can't simulate. A map can pass it and still put a
//! place to appear inside a wall, a prop under the ground, or have no floor to look at.

use bevy::math::{Vec2, Vec3};
use sukid_shared::arena::Arena;
use sukid_shared::city::Element;
use sukid_shared::map::Map;

use crate::document::Selection;

/// How bad a problem is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    /// The map can't be saved or played.
    Error,
    /// The map works, but probably not as intended.
    Warning,
}

/// One thing wrong, and where.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub severity: Severity,
    pub message: String,
    /// What to select to see it.
    pub at: Option<Selection>,
}

impl Problem {
    fn warning(message: impl Into<String>, at: Selection) -> Self {
        Self {
            severity: Severity::Warning,
            message: message.into(),
            at: Some(at),
        }
    }
}

/// How far below the ground a prop can be before it counts as under it, in meters.
const SINK_TOLERANCE: f32 = 0.05;

/// Everything wrong with the map. Builds the map's arena, so it takes a moment: ask when the
/// map is saved or when the user asks, not on every frame.
pub fn check(map: &Map) -> Vec<Problem> {
    if let Err(error) = map.check() {
        return vec![Problem {
            severity: Severity::Error,
            message: error.to_string(),
            at: None,
        }];
    }
    let mut problems = Vec::new();
    if !map.elements.contains(&Element::Ground) {
        problems.push(Problem {
            severity: Severity::Warning,
            message: "There is no Ground element: the map has no floor to see".into(),
            at: None,
        });
    }
    if let Some(terrain) = &map.terrain
        && !terrain.half_size().cmpge(map.half_extent).all()
    {
        problems.push(Problem {
            severity: Severity::Warning,
            message: "The terrain doesn't reach the limits of the map: it stays flat beyond it"
                .into(),
            at: None,
        });
    }
    let arena = Arena::new(map);
    for (i, spawn) in map.spawns.iter().enumerate() {
        if arena.clamp(*spawn) != arena.spawn_points().nth(i).unwrap_or(*spawn) {
            problems.push(Problem::warning(
                format!("Spawn {} is inside something, or outside the limits", i + 1),
                Selection::Spawn(i),
            ));
        }
    }
    for (i, creature) in map.creatures.iter().enumerate() {
        let feet = Vec3::new(creature.at.x, arena.floor(creature.at), creature.at.y);
        let free = arena.clamp(feet);
        if Vec2::new(free.x, free.z).distance(creature.at) > 1e-3 {
            problems.push(Problem::warning(
                format!(
                    "The {} at ({:.0}, {:.0}) is inside something: the server won't place it",
                    creature.kind.definition().label,
                    creature.at.x,
                    creature.at.y
                ),
                Selection::Creature(i),
            ));
        }
    }
    for (i, prop) in map.props.iter().enumerate() {
        let ground = arena.floor(Vec2::new(prop.position.x, prop.position.z));
        if prop.position.y < ground - SINK_TOLERANCE {
            problems.push(Problem::warning(
                format!(
                    "The {} is under the ground: use \"Drop on the ground\"",
                    prop.kind.definition().label
                ),
                Selection::Prop(i),
            ));
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;
    use sukid_shared::city::Tree;
    use sukid_shared::npc::NpcKind;
    use sukid_shared::props::PropKind;
    use sukid_shared::terrain::Terrain;

    fn blank() -> Map {
        let mut map = Map::empty(Vec2::splat(60.0));
        map.elements = vec![Element::Ground];
        map.spawns = vec![Vec3::new(20.0, 0.0, 20.0)];
        map
    }

    #[test]
    fn a_sound_map_has_no_problems() {
        assert_eq!(check(&blank()), Vec::new());
        assert_eq!(check(&Map::town_square()), Vec::new());
    }

    #[test]
    fn a_map_the_rules_refuse_is_an_error() {
        let mut map = blank();
        map.spawns.clear();
        let problems = check(&map);
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].severity, Severity::Error);
    }

    #[test]
    fn a_map_without_ground_is_flagged() {
        let mut map = blank();
        map.elements.clear();
        assert!(check(&map).iter().any(|p| p.message.contains("Ground")));
    }

    #[test]
    fn things_inside_walls_are_found() {
        let mut map = blank();
        map.elements.push(Element::Tree(Tree {
            at: Vec2::new(20.0, 20.0),
            yaw: 0.0,
            scale: 1.0,
        }));
        map.creatures.push(sukid_shared::map::Creature {
            kind: NpcKind::Cat,
            at: Vec2::new(20.0, 20.0),
            yaw: 0.0,
        });
        let problems = check(&map);
        let at: Vec<_> = problems.iter().filter_map(|p| p.at).collect();
        assert!(at.contains(&Selection::Spawn(0)), "{problems:?}");
        assert!(at.contains(&Selection::Creature(0)), "{problems:?}");
    }

    #[test]
    fn props_under_a_raised_ground_are_found() {
        let mut map = blank();
        let mut terrain = Terrain::covering(map.half_extent, 4.0).unwrap();
        for row in 0..terrain.rows() {
            for column in 0..terrain.columns() {
                terrain.set_node(column, row, 5.0);
            }
        }
        map.terrain = Some(terrain);
        map.spawns = vec![Vec3::new(0.0, 5.0, 0.0)];
        map.props.push(sukid_shared::map::Placement {
            kind: PropKind::Crate,
            position: Vec3::new(10.0, 0.4, 10.0),
            yaw: 0.0,
        });
        let problems = check(&map);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(problems[0].at, Some(Selection::Prop(0)));
    }

    #[test]
    fn a_terrain_that_stops_short_is_flagged() {
        let mut map = blank();
        map.terrain = Some(Terrain::covering(Vec2::splat(20.0), 4.0).unwrap());
        assert!(check(&map).iter().any(|p| p.message.contains("terrain")));
    }
}
