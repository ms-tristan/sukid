//! Kedrovy, the winter map, as players meet it: nobody appears in a wall, nothing lies in one, no
//! door swings through one, and the ways that matter can be walked with the movement rules: up the
//! stairwell of the block, and down into the shelter from garage 3's pit.

use bevy::math::{Mat3, Quat, Vec2, Vec3, Vec3Swizzles};
use std::path::Path;
use sukid_shared::arena::Arena;
use sukid_shared::city::tunnel::{self, ModuleKind};
use sukid_shared::city::{Element, FIXTURE_SCALE, PartShape, turn_by};
use sukid_shared::doors::{self, DoorStyle, Doorway};
use sukid_shared::map::Map;
use sukid_shared::pack::MapPack;
use sukid_shared::player::{self, PlayerState, step};
use sukid_shared::protocol::{Actions, PlayerInput, Position, Stance};
use sukid_shared::sky::Weather;

/// The settlement's ground, and where the block and the garages stand (see the example that
/// generated the map), in the meters it was designed in: [`built`] says where they are.
const D: f32 = 3.5;
const BLOCK: Vec3 = Vec3::new(-2.5, D, -20.0);
const GARAGES: Vec3 = Vec3::new(-47.5, D, -45.0);
const DT: f32 = 1.0 / 64.0;
/// How much bigger than designed the map is built: walks across it last this much longer.
const S: f32 = FIXTURE_SCALE;

/// Where a point of the design is in the map.
fn built(design: Vec3) -> Vec3 {
    design * S
}

/// How high a height of the design is in the map.
fn high(design: f32) -> f32 {
    design * S
}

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
    // At night, snowing, and kept so: a map that would load as a clear afternoon lost its sky.
    assert!(!(0.3..0.8).contains(&map.sky.time), "{}", map.sky.time);
    assert_eq!(map.sky.weather, Weather::Snow);
    assert!(map.sky.frozen && map.sky.permanent_snow);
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
        // Its middle is as high above the ground as half of it, as it lies: a lorry's higher
        // than a crate's.
        let size = placement.kind.definition().shape.size() * placement.pose.scale;
        let half = (Mat3::from_quat(placement.orientation()).abs() * size).y / 2.0;
        assert!(
            at.y > ground && at.y < ground + half + 0.3,
            "{placement:?} floats or sinks: {ground}"
        );
    }
}

/// Points along the leaf of a door open by `swing`, at mid height and as low as a table, from near
/// its hinge to its free edge.
fn leaf_points(doorway: &Doorway, swing: f32) -> impl Iterator<Item = Vec3> + '_ {
    let size = doorway.style.size();
    (1..=5)
        .flat_map(move |k| [(k, 0.0), (k, 0.4 - size.y / 2.0)])
        .map(move |(k, up)| {
            let along = 0.15 + (size.x - 0.2) * k as f32 / 5.0;
            let (middle, rotation) = doorway.leaf(swing);
            middle + rotation * Vec3::new(along - size.x / 2.0, up, 0.0)
        })
}

/// A closed door shows nothing of what is behind it: something is drawn within two centimeters of
/// its leaf, all around it (the other leaf, for a gate's).
#[test]
fn no_door_leaves_a_gap_to_see_through() {
    const GAP: f32 = 0.02;
    let map = kedrovy();
    // What is drawn, as a box: its place, its yaw and its size.
    let mut drawn = Vec::new();
    for element in &map.elements {
        let Element::Part(part) = element else {
            continue;
        };
        match part.shape {
            PartShape::Box { size, tilt, .. } if tilt == Vec2::ZERO => {
                drawn.push((part.at, part.yaw, size));
            }
            PartShape::Door { style, .. } => {
                let size = style.size();
                let middle = Vec3::new(size.x, size.y, 0.0) / 2.0;
                let middle = part.at + Quat::from_rotation_y(part.yaw) * middle;
                drawn.push((middle, part.yaw, size));
            }
            _ => {}
        }
    }
    let arena = Arena::new(&map);
    let mut gaps = Vec::new();
    // The town's: its station's rooms are built around their doors (see `tunnel::dressing`).
    let doors = (arena.doors().iter()).filter(|doorway| doorway.hinge.y > 0.0);
    assert_eq!(doors.clone().count(), 47);
    for doorway in doors {
        let (middle, rotation) = doorway.leaf(0.0);
        let half = doorway.style.size() / 2.0;
        // Just past each edge, at several places along it, and anywhere in the wall's thickness.
        let along = (0..12).map(|k| -0.95 + 1.9 * k as f32 / 11.0);
        let around = along.flat_map(|u| {
            [
                Vec3::new(-half.x - GAP, u * half.y, 0.0),
                Vec3::new(half.x + GAP, u * half.y, 0.0),
                Vec3::new(u * half.x, half.y + GAP, 0.0),
                Vec3::new(u * half.x, -half.y - GAP, 0.0),
            ]
        });
        for point in around {
            let hidden = drawn.iter().any(|&(at, yaw, size)| {
                (0..=6).any(|k| {
                    let depth = Vec3::Z * (k as f32 - 3.0) * 0.05;
                    let point = middle + rotation * (point + depth);
                    let inside = Quat::from_rotation_y(-yaw) * (point - at);
                    inside.abs().cmple(size / 2.0 + 1e-3).all()
                })
            });
            if !hidden {
                gaps.push((doorway.style, middle, point));
            }
        }
    }
    assert!(gaps.is_empty(), "{} gaps: {gaps:#?}", gaps.len());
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

/// Where a player can stand in front of a closed door, on `side` of it (along its normal), from
/// about a meter away: none if no body fits there.
fn before(arena: &Arena, doorway: &Doorway, side: f32) -> Option<Vec3> {
    let (middle, _) = doorway.leaf(0.0);
    [1.0, 0.8, 1.3].into_iter().find_map(|distance| {
        let at = middle + doorway.normal() * side * distance;
        let feet = at.with_y(arena.ground(at.with_y(doorway.hinge.y + 0.5)));
        let near_the_door = (feet.y - doorway.hinge.y).abs() < 0.6;
        (near_the_door && arena.clamp(feet).distance(feet) < 1e-3).then_some(feet)
    })
}

#[test]
fn every_door_can_be_used_from_both_sides() {
    let arena = Arena::new(&kedrovy());
    let all = || {
        arena
            .doors()
            .iter()
            .enumerate()
            .map(|(index, doorway)| (index, doorway, 0.0))
    };
    let mut failures = Vec::new();
    let mut untried = Vec::new();
    for (index, doorway) in arena.doors().iter().enumerate() {
        let size = doorway.style.size();
        let stance = if doorway.style == DoorStyle::Hatch {
            Stance::Crouching
        } else {
            Stance::Standing
        };
        let places: Vec<Vec3> = [1.0, -1.0]
            .into_iter()
            .filter_map(|side| before(&arena, doorway, side))
            .collect();
        if places.is_empty() {
            untried.push(index);
        }
        for feet in places {
            let eye = player::eye_position(feet, stance);
            let (middle, rotation) = doorway.leaf(0.0);
            // A grid over the leaf, where players aim at a door: not its very edges.
            let mut missed = 0;
            for u in [0.2, 0.5, 0.8] {
                for v in [0.3, 0.5, 0.7] {
                    let local = Vec3::new((u - 0.5) * size.x, (v - 0.5) * size.y, 0.0);
                    let point = middle + rotation * local;
                    let direction = (point - eye).normalize();
                    if doors::used(&arena, all(), eye, direction, None) != Some(index) {
                        missed += 1;
                    }
                }
            }
            if missed > 0 {
                failures.push(format!(
                    "door {index} ({:?} at {}): {missed} of 9 missed from {feet}",
                    doorway.style, doorway.hinge
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(
        untried.is_empty(),
        "nowhere to stand before doors {untried:?}"
    );
}

#[test]
fn the_stairwell_of_the_block_climbs() {
    let arena = Arena::new(&kedrovy());
    // From the vestibule up the first steps to the first floor's landing.
    let vestibule = built(BLOCK + Vec3::new(-8.3, 0.15, -4.6));
    let up = walk(&arena, vestibule, Vec2::Y, 1.5 * S, false);
    let first = high(BLOCK.y + 1.2);
    assert!((up.position.y - first).abs() < 0.05, "{up:?}");
    // Across the landing, then up the flight to the half landing, and on to the second floor.
    let across = walk(&arena, up.position.0, Vec2::NEG_X, 0.4 * S, false);
    let half = walk(&arena, across.position.0, Vec2::NEG_Y, 1.5 * S, false);
    assert!(
        (half.position.y - high(BLOCK.y + 2.7)).abs() < 0.05,
        "{half:?}"
    );
    let back = walk(&arena, half.position.0, Vec2::X, 0.4 * S, false);
    let mut landing = walk(&arena, back.position.0, Vec2::Y, 1.5 * S, false);
    assert!(near(&landing, high(BLOCK.y + 4.2)), "{landing:?}");
    // And so on, floor after floor, to the roof exit, and out of it onto the roof.
    for top in [7.2, 10.2, 13.2] {
        let across = then(&arena, &landing, Vec2::NEG_X, 0.4 * S, Actions::NONE);
        let half = then(&arena, &across, Vec2::NEG_Y, 1.5 * S, Actions::NONE);
        let back = then(&arena, &half, Vec2::X, 0.4 * S, Actions::NONE);
        landing = then(&arena, &back, Vec2::Y, 1.5 * S, Actions::NONE);
        assert!(near(&landing, high(BLOCK.y + top)), "{top}: {landing:?}");
    }
    // Lined up with the roof door (as narrow as doors are), then out of it.
    let door = landing.position.0.with_z(high(BLOCK.z - 0.57));
    let roof = go(&arena, door, Vec2::X, 1.5 * S, Actions::NONE);
    assert!(
        near(&roof, high(BLOCK.y + 13.2)) && roof.position.x > high(BLOCK.x - 6.5),
        "{roof:?}"
    );
}

#[test]
fn the_steel_stairs_lead_somewhere() {
    let arena = Arena::new(&kedrovy());
    // The militia's post: from its door to the foot of the stairs, up, and into the lookout.
    let post = Vec3::new(-75.0, D, -10.5);
    let foot = go(
        &arena,
        built(post + Vec3::new(1.3, 0.15, 1.6)),
        Vec2::NEG_X,
        1.0 * S,
        Actions::NONE,
    );
    let top = then(&arena, &foot, Vec2::NEG_Y, 1.6 * S, Actions::NONE);
    assert!(near(&top, high(D + 3.03)), "the post's stairs: {top:?}");
    let out = then(&arena, &top, Vec2::X, 0.6 * S, Actions::NONE);
    let desk = then(&arena, &out, Vec2::Y, 1.5 * S, Actions::NONE);
    assert!(
        near(&desk, high(D + 3.03)) && desk.position.z > high(post.z + 1.0),
        "into the lookout: {desk:?}"
    );
    // The boiler house: from the hall to the stairs, up, and along the catwalk to its far end.
    let boiler = Vec3::new(37.5, D, -32.5);
    let hall = built(boiler + Vec3::new(-0.4, 0.15, -4.5));
    let foot = go(&arena, hall, Vec2::X, 1.2 * S, Actions::NONE);
    let top = then(&arena, &foot, Vec2::NEG_Y, 3.0 * S, Actions::NONE);
    assert!(near(&top, high(D + 3.8)), "the boilers' stairs: {top:?}");
    let end = then(&arena, &top, Vec2::NEG_X, 4.5 * S, Actions::NONE);
    assert!(
        near(&end, high(D + 3.8)) && end.position.x < high(boiler.x - 9.0),
        "along the catwalk: {end:?}"
    );
}

#[test]
fn the_parkour_routes_of_the_readme_go_through() {
    let arena = Arena::new(&kedrovy());
    let climb = Actions::JUMP;
    // The boiler house's fire escape, three flights, onto its roof.
    let boiler = Vec3::new(37.5, D, -32.5);
    let foot = built(boiler + Vec3::new(-11.55, 0.0, -0.1));
    let first = go(&arena, foot, Vec2::NEG_Y, 1.6 * S, Actions::NONE);
    assert!(near(&first, high(D + 2.85)), "first flight: {first:?}");
    let lane = then(&arena, &first, Vec2::NEG_X, 0.35 * S, Actions::NONE);
    let second = then(&arena, &lane, Vec2::Y, 1.6 * S, Actions::NONE);
    assert!(near(&second, high(D + 5.55)), "second flight: {second:?}");
    let lane = then(&arena, &second, Vec2::X, 0.35 * S, Actions::NONE);
    let third = then(&arena, &lane, Vec2::NEG_Y, 1.6 * S, Actions::NONE);
    assert!(near(&third, high(D + 8.6)), "third flight: {third:?}");
    let roof = then(&arena, &third, Vec2::X, 1.0 * S, Actions::NONE);
    assert!(near(&roof, high(D + 8.0)), "onto the roof: {roof:?}");
    // The dumpster behind the shop, then the shop's roof.
    let yard = built(Vec3::new(24.5, D, 23.0));
    let up = go(&arena, yard, Vec2::NEG_Y, 2.2 * S, climb);
    let shop_roof = then(&arena, &up, Vec2::ZERO, 0.6, Actions::NONE);
    assert!(
        near(&shop_roof, high(D + 3.3)),
        "shop's roof: {shop_roof:?}"
    );
    // Up the coal heap against the store, onto its roof.
    let heap = built(boiler + Vec3::new(14.5, 0.0, -4.5));
    let top = go(&arena, heap, Vec2::NEG_X, 2.0 * S, Actions::NONE);
    let up = then(&arena, &top, Vec2::NEG_X, 1.0, climb);
    let store_roof = then(&arena, &up, Vec2::ZERO, 0.6, Actions::NONE);
    assert!(
        near(&store_roof, high(D + 4.0)),
        "coal store's roof: {store_roof:?}"
    );
    // A run and a jump that catches the edge of the garages' roofs.
    let lane = built(Vec3::new(-40.0, D, -41.5));
    let up = go(&arena, lane, Vec2::NEG_Y, 1.0 * S, Actions::RUN | climb);
    let garage_roof = then(&arena, &up, Vec2::ZERO, 0.6, Actions::NONE);
    assert!(
        near(&garage_roof, high(D + 2.8)),
        "garages' roof: {garage_roof:?}"
    );
    // The shelter's emergency stair, up to its hatch on the slope.
    let bottom = built(GARAGES + Vec3::new(-9.6, -3.2, -14.3));
    let hatch = walk(&arena, bottom, Vec2::X, 3.0 * S, false);
    assert!(near(&hatch, high(D + 2.85)), "emergency stair: {hatch:?}");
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
        .map(|z| built(Vec3::new(50.0, 0.0, z)))
        .collect();
    // In the road's cut, by the portal's wing walls.
    for z in [-5.5, -4.0, 4.0, 5.5] {
        starts.push(built(Vec3::new(58.0, 0.0, z)));
        starts.push(built(Vec3::new(61.5, 0.0, z)));
    }
    let run = Actions::RUN | Actions::JUMP;
    for start in starts {
        let start = arena.clamp(start.with_y(arena.floor(start.xz())));
        for heading in headings {
            let mut state = go(&arena, start, heading.normalize(), 3.0, run);
            // And again from wherever that left it, every way.
            for again in headings {
                state = then(&arena, &state, again.normalize(), 1.0, run);
                let p = state.position.0 / S;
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
    let pit = built(GARAGES + Vec3::new(-5.1, -1.4, -4.6));
    let standing = walk(&arena, pit, Vec2::NEG_Y, 2.0 * S, false);
    assert!(standing.position.z > high(GARAGES.z - 5.9), "{standing:?}");
    let crawling = walk(&arena, pit, Vec2::NEG_Y, 4.0 * S, true);
    assert!(
        (crawling.position.y - high(GARAGES.y - 3.2)).abs() < 0.05,
        "{crawling:?}"
    );
    assert!(crawling.position.z < high(GARAGES.z - 9.9), "{crawling:?}");
}

#[test]
fn the_river_takes_whoever_wades_in_before_the_edge_of_the_map() {
    let map = kedrovy();
    let arena = Arena::new(&map);
    let edge = map.half_extent.y;
    for x in [-90.0, -60.0, -30.0, 0.0, 30.0, 55.0] {
        let start = Vec3::new(x, 0.0, 45.0);
        let mut state = PlayerState {
            position: Position(start.with_y(arena.floor(start.xz()))),
            ..Default::default()
        };
        let input = PlayerInput::new(Vec2::Y, Actions::RUN);
        let mut drowned = None;
        for _ in 0..(8.0 / DT) as usize {
            state = step(input, state, &arena, core::iter::empty(), DT);
            if arena.drowns(state.position.0) {
                drowned = Some(state.position.0);
                break;
            }
        }
        let at = drowned.unwrap_or_else(|| panic!("from x = {x}, walked to {state:?}"));
        assert!(at.z < edge - 2.0, "from x = {x}: only drowned at {at}");
    }
}

/// The station under the town, and where a point of it (in its own frame) is in the map.
fn station(map: &Map) -> impl Fn(Vec3) -> Vec3 {
    let station = map
        .elements
        .iter()
        .find_map(|element| match element {
            Element::Module(module) if module.kind == ModuleKind::StationExit => Some(*module),
            _ => None,
        })
        .expect("a station under the town");
    move |local: Vec3| {
        let flat = turn_by(local.xz(), station.yaw);
        Vec3::new(flat.x, local.y, flat.y) + station.pivot()
    }
}

#[test]
fn from_the_platform_up_the_stairs_to_the_street_and_back() {
    let map = kedrovy();
    let arena = Arena::new(&map);
    let at = station(&map);
    // On the platform, in front of the stairs: underground, held up by its floor.
    let platform = at(Vec3::new(40.0, tunnel::PLATFORM_HEIGHT, 5.0));
    assert!(arena.is_underground(platform));
    assert_eq!(arena.clamp(platform), platform);
    // Under the passage's ceiling, no snow falls.
    let passage = at(Vec3::new(40.0, 4.0, 14.0));
    assert!(arena.is_underground(passage) && !arena.is_open_sky(passage));
    let out = (at(Vec3::new(40.0, 0.0, 30.0)) - platform).xz().normalize();
    // Up the passage and the flight, out of the cut, onto the street.
    let street = walk(&arena, platform, out, 9.0, false);
    let ground = arena.floor(street.position.xz());
    assert!(
        street.position.y > ground - 0.01 && street.position.y < ground + 0.2,
        "{street:?}"
    );
    assert!(!arena.is_underground(street.position.0));
    assert!(arena.is_open_sky(street.position.0));
    // And back down to the platform.
    let back = walk(&arena, street.position.0, -out, 9.0, false);
    assert!(near(&back, platform.y), "{back:?}");
    assert!(arena.is_underground(back.position.0));
}
