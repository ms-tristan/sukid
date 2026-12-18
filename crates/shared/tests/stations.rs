//! Every station with stairs up to the surface, under every map that has one, as players and
//! creatures meet it: nothing of it pokes through the ground but its entrance, the ground is whole
//! around the opening its stairs come up through, and a body that walks straight at whoever it
//! follows (a creature) goes down to the platform and back up; and so are those of a network grown
//! from a seed. A new station is checked by placing it under a map listed here (see "Stations" in the README).

use bevy::math::{Vec2, Vec3, Vec3Swizzles};
use std::path::Path;
use sukid_shared::arena::Arena;
use sukid_shared::city::tunnel::network::{NetworkParams, generate};
use sukid_shared::city::tunnel::{self, ModuleKind};
use sukid_shared::city::{self, Element, Module};
use sukid_shared::map::Map;
use sukid_shared::pack::MapPack;
use sukid_shared::player::{PlayerState, step};
use sukid_shared::protocol::{Actions, PlayerInput, Position};
use sukid_shared::terrain::Hole;
use sukid_shared::train::rail;

const DT: f32 = 1.0 / 64.0;
/// The maps with stations under them.
const MAPS: &[&str] = &["maps/kedrovy.sukmap", "maps/outpost.ron"];
/// A network grown from this seed, under the snowfield networks have.
const NETWORK: u64 = 42;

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
    let network = generate(NETWORK, &NetworkParams::default()).map();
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
