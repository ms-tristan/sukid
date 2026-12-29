//! What is wrong with a map: the problems a player would run into.
//!
//! `Map::check` only refuses what the rules can't simulate. A map can pass it and still put a
//! place to appear inside a wall, a prop under the ground, or have no floor to look at.

use bevy::math::{Vec2, Vec3};
use sukid_shared::arena::Arena;
use sukid_shared::city::{Element, PartShape};
use sukid_shared::train::rail;

use crate::document::{Document, Selection};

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
pub fn check(document: &Document) -> Vec<Problem> {
    let map = &document.map;
    if let Err(error) = map.check() {
        return vec![Problem {
            severity: Severity::Error,
            message: error.to_string(),
            at: None,
        }];
    }
    let mut problems = Vec::new();
    // A tunnel module, or a map of tunnels alone, is underground: it needs no ground.
    let tunnels = map.elements.iter().any(|element| match element {
        Element::Module(_) => true,
        Element::Part(part) => matches!(part.shape, PartShape::Bore { .. }),
        _ => false,
    });
    if !map.elements.contains(&Element::Ground) && !tunnels {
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
    for (i, (id, spawn)) in document.spawns().enumerate() {
        // Where the arena puts it, on the ground: from under it, a station's floors would hold it.
        let at = arena.spawn_points().nth(i).unwrap_or(spawn.position);
        if arena.clamp(at) != at {
            problems.push(Problem::warning(
                format!("Spawn {} is inside something, or outside the limits", i + 1),
                id,
            ));
        }
    }
    // A train stands on the track nearest where it is put, if there is one near enough.
    for (id, element) in document.elements() {
        if let Element::Train(train) = element
            && rail::snap(arena.rails(), train.point(), rail::REACH).is_none()
        {
            problems.push(Problem::warning(
                format!(
                    "The train at ({:.0}, {:.0}) is far from any rail: the server won't place it",
                    train.at.x, train.at.y
                ),
                id,
            ));
        }
    }
    for (id, creature) in document.creatures() {
        let at = creature.at();
        let feet = Vec3::new(at.x, arena.floor(at), at.y);
        let free = arena.clamp(feet);
        if Vec2::new(free.x, free.z).distance(at) > 1e-3 {
            problems.push(Problem::warning(
                format!(
                    "The {} at ({:.0}, {:.0}) is inside something: the server won't place it",
                    creature.kind.definition().label,
                    at.x,
                    at.y
                ),
                id,
            ));
        }
    }
    for (id, prop) in document.props() {
        let ground = arena.floor(prop.pose.ground_position());
        if prop.pose.position.y < ground - SINK_TOLERANCE {
            problems.push(Problem::warning(
                format!(
                    "The {} is under the ground: use \"Drop on the ground\"",
                    prop.kind.definition().label
                ),
                id,
            ));
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;
    use sukid_shared::city::Tree;
    use sukid_shared::map::Map;
    use sukid_shared::npc::NpcKind;
    use sukid_shared::pose::Pose;
    use sukid_shared::props::PropKind;
    use sukid_shared::terrain::Terrain;

    fn blank() -> Map {
        let mut map = Map::empty(Vec2::splat(60.0));
        map.elements = vec![Element::Ground];
        map.spawns = vec![Pose::at(Vec3::new(20.0, 0.0, 20.0))];
        map
    }

    #[test]
    fn a_train_far_from_any_rail_is_reported() {
        let mut map = blank();
        map.elements
            .push(Element::Train(sukid_shared::city::ParkedTrain {
                at: Vec2::new(10.0, 10.0),
                height: 0.0,
                cars: 1,
                kind: sukid_shared::train::CarKind::Metro,
                dead: false,
            }));
        let problems = check(&Document::new(map, None));
        assert!(
            problems
                .iter()
                .any(|problem| problem.message.contains("far from any rail")),
            "{problems:?}"
        );
    }

    #[test]
    fn a_sound_map_has_no_problems() {
        assert_eq!(check(&Document::new(blank(), None)), Vec::new());
        assert_eq!(check(&Document::new(Map::town_square(), None)), Vec::new());
    }

    #[test]
    fn kedrovy_has_no_problems() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../shared/maps/kedrovy.sukmap");
        let document = Document::open(&path).unwrap();
        assert_eq!(check(&document), Vec::new());
    }

    #[test]
    fn every_tunnel_module_and_the_map_of_them_have_no_problems() {
        let shared = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../shared");
        for &kind in sukid_shared::city::tunnel::ModuleKind::ALL {
            let path = shared.join("tunnels").join(format!("{}.ron", kind.name()));
            let document = Document::open(&path).unwrap();
            assert_eq!(check(&document), Vec::new(), "{kind:?}");
        }
        let document = Document::open(&shared.join("maps/tunnels.ron")).unwrap();
        assert_eq!(check(&document), Vec::new());
    }

    #[test]
    fn a_map_the_rules_refuse_is_an_error() {
        let mut map = blank();
        map.spawns.clear();
        let problems = check(&Document::new(map.clone(), None));
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].severity, Severity::Error);
    }

    #[test]
    fn a_map_without_ground_is_flagged() {
        let mut map = blank();
        map.elements.clear();
        assert!(
            check(&Document::new(map.clone(), None))
                .iter()
                .any(|p| p.message.contains("Ground"))
        );
    }

    #[test]
    fn things_inside_walls_are_found() {
        let mut map = blank();
        map.elements.push(Element::Tree(Tree {
            at: Vec2::new(20.0, 20.0),
            yaw: 0.0,
            scale: 1.0,
            height: 0.0,
        }));
        map.creatures.push(sukid_shared::map::Creature::new(
            NpcKind::Cat,
            Vec2::new(20.0, 20.0),
            0.0,
        ));
        let document = Document::new(map.clone(), None);
        let problems = check(&document);
        let at: Vec<_> = problems.iter().filter_map(|p| p.at).collect();
        let spawn = document.spawns().next().unwrap().0;
        let creature = document.creatures().next().unwrap().0;
        assert!(at.contains(&spawn), "{problems:?}");
        assert!(at.contains(&creature), "{problems:?}");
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
        map.spawns = vec![Pose::at(Vec3::new(0.0, 5.0, 0.0))];
        map.props.push(sukid_shared::map::Placement::new(
            PropKind::Crate,
            Vec3::new(10.0, 0.4, 10.0),
            0.0,
        ));
        let document = Document::new(map.clone(), None);
        let problems = check(&document);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(problems[0].at, Some(document.props().next().unwrap().0));
    }

    #[test]
    fn a_terrain_that_stops_short_is_flagged() {
        let mut map = blank();
        map.terrain = Some(Terrain::covering(Vec2::splat(20.0), 4.0).unwrap());
        assert!(
            check(&Document::new(map.clone(), None))
                .iter()
                .any(|p| p.message.contains("terrain"))
        );
    }
}
