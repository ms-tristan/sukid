use super::*;
use crate::arena::Arena;
use crate::city::tunnel::{HALF_WIDTH, PLATFORM_EDGE, RAIL_TOP, car};
use crate::obstacles::Obstacle;
use crate::player::{self, REACH};
use crate::protocol::Stance;
use crate::terrain::{DEFAULT_CELL, Terrain};

fn stations() -> impl Iterator<Item = ModuleKind> {
    ModuleKind::ALL
        .iter()
        .copied()
        .filter(|kind| kind.course() == Course::Station)
}

/// A map of one station, under the ground if it has a way up, dressed from `seed`.
fn station(kind: ModuleKind, seed: u64) -> Map {
    let half = Vec2::new(120.0, 60.0);
    let mut map = Map::empty(half);
    map.seed = seed;
    map.terrain = Terrain::covering(half, DEFAULT_CELL).ok();
    if let Some(terrain) = &mut map.terrain {
        for column in 0..terrain.columns() {
            for row in 0..terrain.rows() {
                terrain.set_node(column, row, 8.0);
            }
        }
    }
    map.elements.push(Element::Module(Module {
        kind,
        at: Vec2::ZERO,
        height: 0.0,
        yaw: 0.0,
    }));
    map
}

#[test]
fn stations_are_dressed_on_their_platform_clear_of_the_track_and_of_the_module() {
    for kind in stations() {
        for seed in 0..60 {
            let parts = parts(&station(kind, seed));
            assert!(!parts.is_empty());
            for part in &parts {
                assert!(part.is_sound(), "{kind:?} {seed}: {part:?}");
                let (low, high) = around(core::slice::from_ref(part));
                let solid = matches!(part.shape, PartShape::Box { solid: true, .. });
                // What stops bodies stands on the platform. What is only drawn may be all over the
                // hall, but where a train goes by.
                let clear = if solid {
                    low.z > PLATFORM_EDGE + 3.0
                        && high.z < BACK + 0.05
                        && low.x > 10.5
                        && high.x < 69.5
                        && low.y > PLATFORM_HEIGHT - 0.05
                        && high.y < 6.4
                } else {
                    let by = low.z.max(-high.z) > car::WIDTH / 2.0 + 0.05;
                    let over = low.y > RAIL_TOP + car::HEIGHT + 0.05;
                    (by || over) && low.x > 5.9 && high.x < 74.1 && high.y < 6.6
                };
                assert!(clear, "{kind:?} {seed}: {part:?} from {low} to {high}");
                // The benches stay free to sit on, the rubble in sight.
                for other in kind.parts().filter(|_| solid) {
                    let (a, b) = around(core::slice::from_ref(other));
                    let inside = low.max(a) + 0.02;
                    assert!(
                        !matches!(other.shape, PartShape::Box { solid: true, .. })
                            || !inside.cmplt(high.min(b)).all(),
                        "{kind:?} {seed}: {part:?} in {other:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn no_two_stations_look_alike_but_a_station_is_always_the_same() {
    let looks = |seed| parts(&station(ModuleKind::StationSide, seed));
    for seed in 0..20 {
        assert_eq!(looks(seed), looks(seed));
        assert_ne!(looks(seed), looks(seed + 1));
    }
}

#[test]
fn every_room_opens_and_has_room_for_who_walks_in() {
    let mut doors = 0;
    for kind in stations() {
        for seed in 0..20 {
            let arena = Arena::new(&station(kind, seed));
            for doorway in arena.doors() {
                doors += 1;
                let wide = doorway.style.size().x;
                let middle = doorway.hinge + Vec3::X * wide / 2.0;
                let open = doorway.obstacle(doorway.opening_from(middle - Vec3::Z));
                for ahead in [-1.2, -0.6, 0.0, 0.6, 0.9] {
                    let feet = middle + Vec3::Z * ahead;
                    let leaf = core::iter::once(open);
                    let fits = player::has_room(&arena, feet, Stance::Standing, leaf);
                    assert!(fits, "{kind:?} {seed}: {:?} at {ahead}", doorway.style);
                    assert!((arena.ground(feet) - PLATFORM_HEIGHT).abs() < 0.02);
                }
            }
        }
    }
    assert!(doors > 80, "only {doors} doors");
}

/// Checks that a prop stands on what is under it, and in nothing of the city.
fn lies_free(arena: &Arena, find: &Placement) {
    let at = find.pose.position;
    let shape = find.kind.definition().shape;
    let below = arena.surface_below(at).expect("in the open");
    assert!(at.y - shape.size().y / 2.0 - below < 0.1, "{find:?}");
    let prop = shape.collider();
    let solid = Obstacle {
        collider: &prop,
        position: at + Vec3::Y * 0.02,
        orientation: find.pose.rotation(),
    };
    let hit = avian3d::collision::collider::contact_query::intersection_test(
        solid.collider,
        solid.position,
        solid.orientation,
        arena.collider(),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    assert_eq!(hit, Ok(false), "{find:?} in a wall");
}

#[test]
fn a_camp_at_the_end_of_a_track_leaves_trains_and_players_by() {
    let dead_ends = || (ModuleKind::ALL.iter()).filter(|kind| kind.course() == Course::DeadEnd);
    assert!(dead_ends().count() > 0);
    for (&kind, seed) in dead_ends().flat_map(|kind| (0..40).map(move |seed| (kind, seed))) {
        let map = station(kind, seed);
        let (least, most) = kind.extent();
        for part in parts(&map) {
            assert!(part.is_sound(), "{kind:?} {seed}: {part:?}");
            let (low, high) = around(core::slice::from_ref(&part));
            let clear = high.z < -car::WIDTH / 2.0 - 0.05
                && low.z > -HALF_WIDTH - 0.05
                && low.x > least.x
                && high.x < most.x;
            assert!(clear, "{kind:?} {seed}: {part:?} from {low} to {high}");
        }
        let (arena, finds) = (Arena::new(&map), finds(&map));
        assert_eq!(finds.len(), 2, "{kind:?} {seed}");
        for find in &finds {
            lies_free(&arena, find);
            let radius = find.kind.definition().shape.size().z / 2.0;
            let out = find.pose.position.z + radius;
            assert!(out < -car::WIDTH / 2.0, "{kind:?} {seed}: {find:?}");
        }
    }
}

#[test]
fn what_is_found_lies_free_within_reach_and_every_station_has_what_a_train_needs() {
    let mut in_bins = 0;
    for kind in stations() {
        for seed in 0..60 {
            let map = station(kind, seed);
            let arena = Arena::new(&map);
            let finds = finds(&map);
            // The barrel is for the rockfalls down the line.
            for part in [
                PropKind::Engine,
                PropKind::Battery,
                PropKind::Horn,
                PropKind::Barrel,
            ] {
                assert!(finds.iter().any(|find| find.kind == part), "{part:?}");
            }
            // Not where the map places its own.
            let mut mission = map.clone();
            let engine = Placement::new(PropKind::Engine, Vec3::Y * 9.0, 0.0);
            mission.props.push(engine);
            let left = super::finds(&mission);
            assert!(left.iter().all(|find| find.kind != PropKind::Engine));
            // A telephone isn't found: it stays there.
            let finds: Vec<_> = (finds.into_iter())
                .filter(|find| !find.kind.is_fixed())
                .collect();
            assert!(finds.len() <= 8, "{kind:?} {seed}: {} finds", finds.len());
            for find in finds {
                lies_free(&arena, &find);
                let at = find.pose.position;
                if !matches!(find.kind, PropKind::Engine) && at.z > BACK - 0.7 {
                    in_bins += 1;
                    // Seen from over the bin, by who stands before it.
                    let eye = player::eye_position(
                        Vec3::new(at.x, PLATFORM_HEIGHT, at.z - 0.65),
                        Stance::Standing,
                    );
                    let line = at - eye;
                    assert!(line.length() < REACH);
                    let wall = arena.raycast(eye, line.normalize(), line.length() - 0.12);
                    assert_eq!(wall, None, "{kind:?} {seed}: {find:?} out of sight");
                }
            }
        }
    }
    assert!(in_bins > 40, "only {in_bins} things in bins");
}

#[test]
fn every_other_station_has_a_battery_the_first_to_begin_with() {
    let mut map = station(ModuleKind::StationSide, 1);
    for along in [100.0, 200.0, 300.0] {
        map.elements.push(Element::Module(Module {
            kind: ModuleKind::StationSide,
            at: Vec2::Y * along,
            height: 0.0,
            yaw: 0.0,
        }));
    }
    let batteries = (finds(&map).into_iter()).filter(|find| find.kind == PropKind::Battery);
    let stations: Vec<_> = batteries
        .map(|find| (find.pose.position.z / 100.0) as i32)
        .collect();
    assert_eq!(stations, [0, 2]);
}

#[test]
fn a_line_shows_its_zombies_one_kind_at_a_time_and_the_first_station_has_none_but_the_usual() {
    let mut map = station(ModuleKind::StationSide, 1);
    for along in 1..8 {
        map.elements.push(Element::Module(Module {
            kind: ModuleKind::StationSide,
            at: Vec2::Y * along as f32 * 100.0,
            height: 0.0,
            yaw: 0.0,
        }));
    }
    map.terrain = None;
    let mut strange = [const { Vec::new() }; 8];
    for left in left(&map) {
        let position = left.at.position;
        if left.kind == NpcKind::Zombie {
            continue;
        }
        strange[(position.z / 100.0).round() as usize].push(left.kind);
        // One without legs waits under where trains stop, the others among the usual ones.
        let is_down = position.y < PLATFORM_HEIGHT / 2.0;
        assert_eq!(is_down, left.kind == NpcKind::Crawler, "{left:?}");
    }
    use NpcKind::{Crawler, Leech, Porter};
    assert_eq!(
        strange[..4],
        [vec![], vec![Crawler], vec![Leech], vec![Porter]]
    );
    for pair in &strange[4..] {
        assert!(pair.len() == 2 && pair[0] != pair[1], "{pair:?}");
    }
}

#[test]
fn a_journey_lists_its_first_stations_as_a_crew_meets_them() {
    use crate::city::tunnel::network::{NetworkParams, generate};
    for seed in 0..6 {
        let network = generate(seed, &NetworkParams::JOURNEY);
        let far: Vec<_> = (network.stations.iter())
            .map(|station| station.distance)
            .collect();
        let is_next = |next: &f32| far[0] < far[1] && far[1] < *next;
        assert!(far[2..].iter().all(is_next), "{seed}: {far:?}");
    }
}

#[test]
fn a_few_zombies_are_left_in_a_station_with_a_wall_behind_them_and_room_to_get_up() {
    for (kind, seed) in stations().flat_map(|kind| (0..60).map(move |seed| (kind, seed))) {
        let mut map = station(kind, seed);
        assert_eq!(left(&map), [], "a town has its own");
        map.terrain = None;
        let (arena, left) = (Arena::new(&map), left(&map));
        assert!((3..=6).contains(&left.len()), "{kind:?} {seed}: {left:?}");
        let slumped = left.iter().filter(|zombie| zombie.slumped).count();
        assert!((2..left.len()).contains(&slumped), "{kind:?} {seed}");
        for zombie in left {
            let feet = zombie.at.position + Vec3::Y * 0.02;
            let standing = player::body_height(Stance::Standing);
            assert!(
                arena.has_room(feet, standing),
                "{kind:?} {seed}: {zombie:?}"
            );
            let wall = arena.raycast(feet + Vec3::Y * 0.5, Vec3::Z, SLUMPED + 0.1);
            assert!(wall.is_some(), "{kind:?} {seed}: nothing behind {zombie:?}");
        }
    }
}
