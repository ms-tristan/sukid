//! Kedrovy, the winter map, as players meet it: nobody appears in a wall, nothing lies in one, no
//! door swings through one, and the ways that matter can be walked with the movement rules: up the
//! stairwell of the block, and down into the shelter from garage 3's pit.

use bevy::math::{Vec2, Vec3, Vec3Swizzles};
use std::path::Path;
use sukid_shared::arena::Arena;
use sukid_shared::doors::Doorway;
use sukid_shared::map::{Climate, Map};
use sukid_shared::pack::MapPack;
use sukid_shared::player::{PlayerState, step};
use sukid_shared::protocol::{Actions, PlayerInput, Position};

/// The settlement's ground, and where the block and the garages stand (see the example that
/// generated the map).
const D: f32 = 3.5;
const BLOCK: Vec3 = Vec3::new(-2.5, D, -20.0);
const GARAGES: Vec3 = Vec3::new(-47.5, D, -45.0);
const DT: f32 = 1.0 / 64.0;

fn kedrovy() -> Map {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("maps/kedrovy.sukmap");
    MapPack::load(&path).expect("the map opens").map
}

/// Walks a player from `feet` towards `direction` for `seconds`, crouching or not.
fn walk(arena: &Arena, feet: Vec3, direction: Vec2, seconds: f32, crouch: bool) -> PlayerState {
    let actions = if crouch {
        Actions::CROUCH
    } else {
        Actions::NONE
    };
    go(arena, feet, direction, seconds, actions)
}

/// Moves a player from `feet` towards `direction` for `seconds`, its buttons held.
fn go(arena: &Arena, feet: Vec3, direction: Vec2, seconds: f32, actions: Actions) -> PlayerState {
    let input = PlayerInput::new(direction, actions);
    let mut state = PlayerState {
        position: Position(feet),
        ..Default::default()
    };
    for _ in 0..(seconds / DT) as usize {
        state = step(input, state, arena, core::iter::empty(), DT);
    }
    state
}

/// Moves on from where `state` is.
fn then(
    arena: &Arena,
    state: &PlayerState,
    direction: Vec2,
    seconds: f32,
    actions: Actions,
) -> PlayerState {
    go(arena, state.position.0, direction, seconds, actions)
}

fn near(state: &PlayerState, height: f32) -> bool {
    (state.position.y - height).abs() < 0.08
}

#[test]
fn the_map_opens_as_a_winter_night() {
    let map = kedrovy();
    assert_eq!(map.climate, Climate::WinterNight);
    assert!(map.elements.len() > 100);
    assert!(Arena::new(&map).doors().len() > 40);
}

#[test]
fn players_appear_in_the_open_with_room_around() {
    let arena = Arena::new(&kedrovy());
    for spawn in arena.spawn_points() {
        assert_eq!(arena.clamp(spawn), spawn, "spawn {spawn} is in something");
        assert!(arena.is_open_sky(spawn), "spawn {spawn} is under a roof");
        for direction in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
            let moved = walk(&arena, spawn, direction, 0.3, false).position.0;
            assert!(
                moved.distance(spawn) > 1.5,
                "spawn {spawn} is boxed in towards {direction}"
            );
        }
    }
}

#[test]
fn props_rest_on_something_and_in_nothing() {
    let map = kedrovy();
    let arena = Arena::new(&map);
    for placement in &map.props {
        let at = placement.pose.position;
        assert!(
            arena.surface_below(at).is_some(),
            "{placement:?} is inside something"
        );
        let ground = arena.ground(at);
        assert!(
            at.y > ground && at.y < ground + 1.0,
            "{placement:?} floats or sinks: {ground}"
        );
    }
}

/// Points along the leaf of a door open by `swing`, at mid height, from near its hinge to its
/// free edge.
fn leaf_points(doorway: &Doorway, swing: f32) -> impl Iterator<Item = Vec3> + '_ {
    let size = doorway.style.size();
    (1..=5).map(move |k| {
        let along = 0.15 + (size.x - 0.2) * k as f32 / 5.0;
        let (middle, rotation) = doorway.leaf(swing);
        middle + rotation * Vec3::new(along - size.x / 2.0, 0.0, 0.0)
    })
}

#[test]
fn no_door_swings_through_a_wall() {
    let arena = Arena::new(&kedrovy());
    // A locked door never opens.
    for doorway in arena.doors().iter().filter(|doorway| !doorway.locked) {
        let reach = doorway.style.reach();
        // Both ways for those that open away from whoever opens them.
        let sides: &[f32] = if doorway.style.one_way() {
            &[if doorway.reverse { -1.0 } else { 1.0 }]
        } else {
            &[1.0, -1.0]
        };
        for &side in sides {
            for step in 1..=6 {
                let swing = side * reach * step as f32 / 6.0;
                for point in leaf_points(doorway, swing) {
                    assert!(
                        arena.surface_below(point).is_some(),
                        "{doorway:?} hits something at {point} when open by {swing}"
                    );
                }
            }
        }
    }
}

#[test]
fn the_stairwell_of_the_block_climbs() {
    let arena = Arena::new(&kedrovy());
    // From the vestibule up the first steps to the first floor's landing.
    let vestibule = BLOCK + Vec3::new(-8.3, 0.15, -4.6);
    let up = walk(&arena, vestibule, Vec2::Y, 1.5, false);
    let first = BLOCK.y + 1.2;
    assert!((up.position.y - first).abs() < 0.05, "{up:?}");
    // Across the landing, then up the flight to the half landing, and on to the second floor.
    let across = walk(&arena, up.position.0, Vec2::NEG_X, 0.4, false);
    let half = walk(&arena, across.position.0, Vec2::NEG_Y, 1.5, false);
    assert!((half.position.y - (BLOCK.y + 2.7)).abs() < 0.05, "{half:?}");
    let back = walk(&arena, half.position.0, Vec2::X, 0.4, false);
    let mut landing = walk(&arena, back.position.0, Vec2::Y, 1.5, false);
    assert!(near(&landing, BLOCK.y + 4.2), "{landing:?}");
    // And so on, floor after floor, to the roof exit, and out of it onto the roof.
    for top in [7.2, 10.2, 13.2] {
        let across = then(&arena, &landing, Vec2::NEG_X, 0.4, Actions::NONE);
        let half = then(&arena, &across, Vec2::NEG_Y, 1.5, Actions::NONE);
        let back = then(&arena, &half, Vec2::X, 0.4, Actions::NONE);
        landing = then(&arena, &back, Vec2::Y, 1.5, Actions::NONE);
        assert!(near(&landing, BLOCK.y + top), "{top}: {landing:?}");
    }
    // Lined up with the roof door (as narrow as doors are), then out of it.
    let door = landing.position.0.with_z(BLOCK.z - 0.57);
    let roof = go(&arena, door, Vec2::X, 1.5, Actions::NONE);
    assert!(
        near(&roof, BLOCK.y + 13.2) && roof.position.x > BLOCK.x - 6.5,
        "{roof:?}"
    );
}

#[test]
fn the_parkour_routes_of_the_readme_go_through() {
    let arena = Arena::new(&kedrovy());
    let climb = Actions::JUMP;
    // The boiler house's fire escape, three flights, onto its roof.
    let boiler = Vec3::new(37.5, D, -32.5);
    let foot = boiler + Vec3::new(-11.55, 0.0, -0.1);
    let first = go(&arena, foot, Vec2::NEG_Y, 1.6, Actions::NONE);
    assert!(near(&first, D + 2.85), "first flight: {first:?}");
    let lane = then(&arena, &first, Vec2::NEG_X, 0.35, Actions::NONE);
    let second = then(&arena, &lane, Vec2::Y, 1.6, Actions::NONE);
    assert!(near(&second, D + 5.55), "second flight: {second:?}");
    let lane = then(&arena, &second, Vec2::X, 0.35, Actions::NONE);
    let third = then(&arena, &lane, Vec2::NEG_Y, 1.6, Actions::NONE);
    assert!(near(&third, D + 8.6), "third flight: {third:?}");
    let roof = then(&arena, &third, Vec2::X, 1.0, Actions::NONE);
    assert!(near(&roof, D + 8.0), "onto the roof: {roof:?}");
    // The dumpster behind the shop, then the shop's roof.
    let yard = Vec3::new(24.5, D, 23.0);
    let up = go(&arena, yard, Vec2::NEG_Y, 2.2, climb);
    let shop_roof = then(&arena, &up, Vec2::ZERO, 0.6, Actions::NONE);
    assert!(near(&shop_roof, D + 3.3), "shop's roof: {shop_roof:?}");
    // Up the coal heap against the store, onto its roof.
    let heap = boiler + Vec3::new(14.5, 0.0, -4.5);
    let up = go(&arena, heap, Vec2::NEG_X, 2.0, climb);
    let store_roof = then(&arena, &up, Vec2::ZERO, 0.6, Actions::NONE);
    assert!(
        near(&store_roof, D + 4.0),
        "coal store's roof: {store_roof:?}"
    );
    // A run and a jump that catches the edge of the garages' roofs.
    let lane = Vec3::new(-40.0, D, -41.5);
    let up = go(&arena, lane, Vec2::NEG_Y, 1.0, Actions::RUN | climb);
    let garage_roof = then(&arena, &up, Vec2::ZERO, 0.6, Actions::NONE);
    assert!(
        near(&garage_roof, D + 2.8),
        "garages' roof: {garage_roof:?}"
    );
    // The shelter's emergency stair, up to its hatch on the slope.
    let bottom = GARAGES + Vec3::new(-9.6, -3.2, -14.3);
    let hatch = walk(&arena, bottom, Vec2::X, 3.0, false);
    assert!(near(&hatch, D + 2.85), "emergency stair: {hatch:?}");
}

#[test]
fn nobody_gets_onto_the_mountain() {
    let arena = Arena::new(&kedrovy());
    let headings = [
        Vec2::X,
        Vec2::new(1.0, 1.0),
        Vec2::new(1.0, -1.0),
        Vec2::Y,
        Vec2::NEG_Y,
    ];
    let mut starts: Vec<Vec3> = [-55.0, -40.0, -25.0, -12.0, 12.0, 25.0, 40.0, 55.0]
        .into_iter()
        .map(|z| Vec3::new(50.0, 0.0, z))
        .collect();
    // In the road's cut, by the portal's wing walls.
    for z in [-5.5, -4.0, 4.0, 5.5] {
        starts.push(Vec3::new(58.0, 0.0, z));
        starts.push(Vec3::new(61.5, 0.0, z));
    }
    let run = Actions::RUN | Actions::JUMP;
    for start in starts {
        let start = arena.clamp(start.with_y(arena.floor(start.xz())));
        for heading in headings {
            let mut state = go(&arena, start, heading.normalize(), 3.0, run);
            // And again from wherever that left it, every way.
            for again in headings {
                state = then(&arena, &state, again.normalize(), 1.0, run);
                let p = state.position.0;
                // West of the foot of the mountain, in the tunnel, or on the banks of the road's
                // cut: never on the mountain.
                let in_the_cut = p.x < 62.5 && p.z.abs() < 12.0 && p.y < D + 6.0;
                assert!(
                    p.x < 53.5 || p.z.abs() < 5.5 || in_the_cut,
                    "from {start} towards {heading} then {again}: {p}"
                );
                assert!(p.y < D + 12.0, "from {start}: up the mountain at {p}");
            }
        }
    }
}

#[test]
fn the_shelter_is_reached_crawling_from_the_pit() {
    let arena = Arena::new(&kedrovy());
    // Standing in the pit, a body can't go through the low door: crouching, it does, and on down
    // the stair to the shelter's floor.
    let pit = GARAGES + Vec3::new(-5.1, -1.4, -4.6);
    let standing = walk(&arena, pit, Vec2::NEG_Y, 2.0, false);
    assert!(standing.position.z > GARAGES.z - 5.9, "{standing:?}");
    let crawling = walk(&arena, pit, Vec2::NEG_Y, 4.0, true);
    assert!(
        (crawling.position.y - (GARAGES.y - 3.2)).abs() < 0.05,
        "{crawling:?}"
    );
    assert!(crawling.position.z < GARAGES.z - 9.9, "{crawling:?}");
}
