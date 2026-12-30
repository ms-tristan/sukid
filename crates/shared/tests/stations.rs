//! Every station with stairs up to the surface, under every map that has one, as players and
//! creatures meet it: nothing of it pokes through the ground but its entrance, the ground is whole
//! around the opening its stairs come up through, and a body that walks straight at whoever it
//! follows (a creature) goes down to the platform and back up; and so are those of a network grown
//! from a seed, Kedrovy laid over one of them. A new station is checked by placing it under a map
//! listed here (see "Stations" in the README).

use bevy::math::{Vec2, Vec3, Vec3Swizzles};
use std::path::Path;
use sukid_shared::arena::Arena;
use sukid_shared::city::tunnel::network::{NetworkParams, generate, generate_under};
use sukid_shared::city::tunnel::{self, ModuleKind};
use sukid_shared::city::{self, Element, Module};
use sukid_shared::map::Map;
use sukid_shared::pack::MapPack;
use sukid_shared::player::{PlayerState, step};
use sukid_shared::protocol::{Actions, PlayerInput, Position};
use sukid_shared::relief::FOG;
use sukid_shared::terrain::Hole;
use sukid_shared::train::rail;

const DT: f32 = 1.0 / 64.0;
/// The maps with stations under them.
const MAPS: &[&str] = &[TOWN, STORE, "maps/outpost.ron"];
/// A network grown from this seed, under the snowfield networks have, Kedrovy over a station...
const NETWORK: u64 = 3;
/// ...and one Kedrovy fits over none of the stations of, left out.
const NO_ROOM: u64 = 42;
const TOWN: &str = "maps/kedrovy.sukmap";
const STORE: &str = "maps/mall.sukmap";

fn load(name: &str) -> Map {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(name);
    if name.ends_with(".ron") {
        Map::load(&path).expect("the map opens")
    } else {
        MapPack::load(&path).expect("the map opens").map
    }
}

/// Every station with stairs of every map, with its map's arena and the opening of the ground its
/// stairs come up through.
fn stations() -> Vec<(String, Arena, Module, Hole)> {
    let network = under(NETWORK, &[TOWN, STORE]);
    MAPS.iter()
        .map(|&name| (name.to_string(), load(name)))
        .chain([(format!("network {NETWORK}"), network)])
        .flat_map(|(name, map)| {
            let holes = city::openings(&map);
            let modules: Vec<Module> = map
                .elements
                .iter()
                .filter_map(|element| match element {
                    Element::Module(module) if module.kind.reaches_the_surface() => Some(*module),
                    _ => None,
                })
                .collect();
            modules
                .into_iter()
                .map(|module| {
                    let hole = *holes
                        .iter()
                        .find(|hole| module.contains(hole.center))
                        .expect("an opening over its stairs");
                    (
                        format!("{name}: {:?}", module.kind),
                        Arena::new(&map),
                        module,
                        hole,
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

#[test]
fn every_station_with_stairs_is_under_a_map() {
    let placed: Vec<ModuleKind> = stations().iter().map(|(_, _, m, _)| m.kind).collect();
    for kind in ModuleKind::ALL
        .iter()
        .filter(|kind| kind.reaches_the_surface())
    {
        assert!(placed.contains(kind), "{kind:?} is under none of {MAPS:?}");
    }
}

#[test]
fn nothing_underground_pokes_through_the_ground_but_at_the_opening() {
    for (name, arena, module, hole) in stations() {
        for part in module.kind.parts() {
            let part = part.placed(module.pivot(), module.yaw);
            let (center, half, _) = part.bounds();
            let ground = arena.floor(center.xz());
            // Built in the cut; the paving around it lies on the ground.
            let local = city::turn_by(center.xz() - hole.center.xz(), -hole.yaw);
            let by_the_opening = local.abs().cmple(hole.half.xz() + Vec2::splat(1.0)).all();
            if center.y < ground - 0.5 && !by_the_opening {
                let top = center.y + half.y;
                assert!(
                    top < ground,
                    "{name}: {part:?} pokes {} m out",
                    top - ground
                );
            }
        }
    }
}

#[test]
fn the_ground_is_whole_around_the_opening_and_open_over_it() {
    for (name, arena, _, hole) in stations() {
        // Over a cell of the terrain around it, where the hole's ragged edge is.
        let reach = hole.half.xz() + Vec2::splat(4.5);
        for i in -10..=10 {
            for j in -10..=10 {
                let local = Vec2::new(i as f32, j as f32) / 10.0 * reach;
                let p = hole.center.xz() + city::turn_by(local, hole.yaw);
                // From just over the ground: a canopy over the cut doesn't close it.
                let ground = arena.floor(p);
                let from = Vec3::new(p.x, ground + 0.5, p.y);
                let top = from.y - arena.raycast(from, Vec3::NEG_Y, 60.0).unwrap_or(0.0);
                // Short of its top end, where the stairs come up to the ground.
                let inside = local
                    .abs()
                    .cmplt(hole.half.xz() - Vec2::new(0.5, 0.2))
                    .all();
                if inside {
                    assert!(top < ground - 0.05, "{name}: closed at {p}: {top}");
                } else if local.abs().cmpgt(hole.half.xz() + Vec2::splat(0.4)).any() {
                    assert!(
                        top > ground - 0.01,
                        "{name}: a gap at {p}: {top} under {ground}"
                    );
                }
            }
        }
    }
}

/// Walks a body after `target` the way creatures go after their prey (see [`Arena::way`]):
/// where it is after `seconds`.
fn follow(arena: &Arena, from: Vec3, target: Vec3, seconds: f32) -> Vec3 {
    let mut state = PlayerState {
        position: Position(from),
        ..Default::default()
    };
    for _ in 0..(seconds / DT) as usize {
        let way = arena.way(state.position.0, target) - state.position.0;
        let input = PlayerInput::new(way.xz().normalize_or_zero(), Actions::NONE);
        state = step(input, state, arena, core::iter::empty(), DT);
    }
    state.position.0
}

#[test]
fn creatures_follow_their_prey_down_to_the_platform_and_back_up() {
    for (name, arena, module, hole) in stations() {
        // In front of the entrance, on the street.
        let front = hole.along(hole.half.x + 6.0).xz();
        let street = Vec3::new(front.x, arena.floor(front), front.y);
        // On the platform, across from the stairs (creatures go round benches with detours of
        // their own).
        let stop = arena
            .stops()
            .iter()
            .map(|&place| rail::point(arena.rails(), place))
            .find(|&at| module.contains(at))
            .expect("a stop in the station");
        let (along, right) = (tunnel::heading(module.yaw), tunnel::right_of(module.yaw));
        let across = stop + along * (hole.center - stop).dot(along);
        let side = right * (hole.center - stop).dot(right).signum();
        let platform = across.with_y(module.height + tunnel::PLATFORM_HEIGHT)
            + side * (tunnel::PLATFORM_EDGE + 1.0);
        assert!(arena.is_underground(platform), "{name}: {platform}");
        let down = follow(&arena, street, platform, 25.0);
        assert!(
            down.distance(platform) < 1.5,
            "{name}: down stopped at {down}"
        );
        let up = follow(&arena, platform, street, 25.0);
        assert!(up.distance(street) < 1.5, "{name}: up stopped at {up}");
    }
}

/// The network grown from `seed`, with Kedrovy over one of its stations.
fn with_town(seed: u64) -> Map {
    let town =
        MapPack::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join(TOWN)).expect("the map opens");
    generate(seed, &NetworkParams::default())
        .map_with(&[town])
        .map
}

#[test]
fn a_town_that_fits_nowhere_is_left_out() {
    let map = with_town(NO_ROOM);
    assert!(map.patches.is_empty());
    assert_eq!(map, generate(NO_ROOM, &NetworkParams::default()).map());
}

/// The first network from `seed` on all of `towns` fit over.
fn under(seed: u64, towns: &[&str]) -> Map {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    let load = |town: &&str| MapPack::load(&folder.join(town)).expect("the map opens");
    let towns: Vec<_> = towns.iter().map(load).collect();
    let (_, pack) = generate_under(seed, &NetworkParams::default(), &towns);
    pack.map
}

#[test]
fn a_network_is_grown_again_until_the_towns_fit() {
    for seed in [1, 2, NO_ROOM] {
        let map = under(seed, &[TOWN, STORE]);
        assert_eq!(map.patches.len(), 2, "seed {seed}");
        // Its own station's stairs alone come up on the ground of each, inside the fog round it.
        let exits = city::openings(&map);
        for town in &map.patches {
            let on_it = (exits.iter()).filter(|exit| town.covers(exit.center.xz()));
            assert_eq!(on_it.count(), 1, "seed {seed}");
        }
    }
    assert_eq!(under(NO_ROOM, &[TOWN]), under(NO_ROOM, &[TOWN]));
    // One that has room is left as it is.
    assert_eq!(under(NETWORK, &[TOWN]), with_town(NETWORK));
}

#[test]
fn the_town_lies_over_a_station_and_the_snowfield_meets_its_edges() {
    let map = with_town(NETWORK);
    let [patch] = &map.patches[..] else {
        panic!("{} towns", map.patches.len());
    };
    let arena = Arena::new(&map);
    let half = patch.terrain.half_size();
    // Round its edge, just inside and just outside: the ground has no step a body would notice.
    // The two grids, of other cells, meet along it within centimetres where it is flat, a little
    // more over an embankment (the town's edge hangs down to hide the crack).
    for i in 0..=200 {
        let t = i as f32 / 200.0 * 4.0;
        let (side, along) = (t.floor() as usize % 4, t.fract() * 2.0 - 1.0);
        let edge = match side {
            0 => Vec2::new(along * half.x, -half.y),
            1 => Vec2::new(half.x, along * half.y),
            2 => Vec2::new(-along * half.x, half.y),
            _ => Vec2::new(-half.x, -along * half.y),
        };
        let out = edge + edge.signum() * Vec2::splat(0.05);
        let inside = arena.floor(patch.world(edge * 0.9999));
        let outside = arena.floor(patch.world(out));
        assert!(
            (inside - outside).abs() < 0.25,
            "{inside} inside, {outside} outside at {edge}"
        );
    }
}

#[test]
fn nobody_walks_through_the_fog_round_the_town() {
    let map = with_town(NETWORK);
    let [patch] = &map.patches[..] else {
        panic!("{} towns", map.patches.len());
    };
    let arena = Arena::new(&map);
    let half = patch.terrain.half_size();
    let middle = half - Vec2::splat(FOG / 2.0);
    let is_in = |p: Vec2| patch.local(p).abs().cmplt(middle).all();
    // Running, jumping and climbing all the way, over the trees' trunks and the banks.
    let run = |from: Vec2, way: Vec2| {
        let mut state = PlayerState {
            position: Position(Vec3::new(from.x, arena.floor(from), from.y)),
            ..Default::default()
        };
        for tick in 0..(20.0 / DT) as usize {
            let jump = if tick % 64 < 32 {
                Actions::JUMP
            } else {
                Actions::NONE
            };
            let input = PlayerInput::new(way, Actions::RUN | jump);
            state = step(input, state, &arena, core::iter::empty(), DT);
        }
        state.position.0.xz()
    };
    for i in 0..32 {
        let round = Vec2::from_angle(i as f32 / 32.0 * core::f32::consts::TAU);
        // On the town's side of the fog and on the snowfield's, on the way from its middle.
        let to_the_edge = (half / round.abs()).min_element();
        let edge = round * to_the_edge;
        let inside = patch.world(edge.clamp(-patch.clear(), patch.clear()));
        let outside = patch.world(edge + round * 5.0);
        let out = (outside - inside).normalize();
        let clear = Vec3::new(outside.x, arena.floor(outside), outside.y);
        assert_eq!(arena.fog(clear), 0.0, "{clear}");
        let left = run(inside, out);
        assert!(is_in(left), "out of the town at {left}, from {inside}");
        let came = run(outside, -out);
        assert!(!is_in(came), "into the town at {came}, from {outside}");
        // Back the way it came, as fast as ever.
        let back = run(left, -out);
        assert!(back.distance(left) > 30.0, "stuck at {back}, from {left}");
    }
}

#[test]
fn nothing_of_the_network_comes_through_the_town_or_the_snowfield() {
    for seed in [NETWORK, 5, NO_ROOM] {
        nothing_comes_through(&with_town(seed));
    }
}

fn nothing_comes_through(map: &Map) {
    let arena = Arena::new(map);
    let holes = city::openings(map);
    for element in &map.elements {
        let Element::Module(module) = element else {
            continue;
        };
        for part in module.kind.parts() {
            let part = part.placed(module.pivot(), module.yaw);
            let (center, half, yaw) = part.bounds();
            let top = center.y + half.y;
            // What is built in the cut of an opening, and its paving, lie on the ground.
            let by_an_opening = holes.iter().any(|hole| {
                let local = city::turn_by(center.xz() - hole.center.xz(), -hole.yaw);
                local.abs().cmple(hole.half.xz() + Vec2::splat(1.0)).all()
            });
            if by_an_opening || center.y > arena.floor(center.xz()) - 0.5 {
                continue;
            }
            // Its footprint, a metre apart.
            let steps = (half.xz() * 2.0)
                .ceil()
                .as_uvec2()
                .max(bevy::math::UVec2::ONE);
            for i in 0..=steps.x {
                for j in 0..=steps.y {
                    let t = Vec2::new(i as f32 / steps.x as f32, j as f32 / steps.y as f32);
                    let local = (t * 2.0 - Vec2::ONE) * half.xz();
                    let p = center.xz() + city::turn_by(local, yaw);
                    let ground = arena.floor(p);
                    assert!(
                        top < ground - 0.05,
                        "seed {}, {:?}: {part:?} comes {} m out at {p}",
                        map.seed,
                        module.kind,
                        top - ground
                    );
                }
            }
        }
    }
}
