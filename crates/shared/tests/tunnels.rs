//! The map chaining every tunnel module (`maps/tunnels.ron`, made by the `tunnel_modules`
//! example), as a train and a player meet it: one track runs through it all, and a player walks
//! it from end to end beside the track without getting stuck.

use bevy::math::{Vec2, Vec3};
use core::f32::consts::TAU;
use std::path::Path;
use sukid_shared::arena::Arena;
use sukid_shared::city::tunnel::{ModuleKind, Stretch};
use sukid_shared::city::{Element, Module};
use sukid_shared::map::Map;
use sukid_shared::player::{PlayerState, step};
use sukid_shared::protocol::{Actions, PlayerInput, Position};

const DT: f32 = 1.0 / 64.0;
/// How far to the left of the track the player walks: clear of a train, off the rails.
const BESIDE: f32 = -2.0;

fn tunnels() -> Map {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("maps/tunnels.ron");
    Map::load(&path).expect("the map opens")
}

fn same_angle(a: f32, b: f32) -> bool {
    let d = (a - b).rem_euclid(TAU);
    d.min(TAU - d) < 1e-3
}

/// The track from the start of the first module on, always taking the first rail that goes on
/// (straight on at a junction), until none does.
fn main_line(arena: &Arena) -> Vec<Stretch> {
    let rails = arena.rails();
    let mut line = Vec::new();
    let first = rails.first().copied().expect("the map has rails");
    let mut at = (first.start, first.yaw);
    while let Some(rail) = rails.iter().find(|rail| {
        rail.start.distance(at.0) < 0.01 && same_angle(rail.yaw, at.1) && !line.contains(*rail)
    }) {
        line.push(*rail);
        at = rail.end();
    }
    line
}

#[test]
fn every_module_is_in_the_map() {
    let map = tunnels();
    // But the introduction: a map with one wakes its players there, and `tests/introduction.rs`
    // walks it.
    let modules = ModuleKind::ALL
        .iter()
        .filter(|kind| **kind != ModuleKind::Introduction);
    for &kind in modules {
        let placed = map
            .elements
            .iter()
            .any(|e| matches!(e, Element::Module(Module { kind: k, .. }) if *k == kind));
        assert!(
            placed,
            "{kind:?} is missing from the map: run the example again"
        );
    }
}

#[test]
fn one_track_runs_through_the_whole_map() {
    let map = tunnels();
    let arena = Arena::new(&map);
    let line = main_line(&arena);
    let modules: Vec<&Module> = map
        .elements
        .iter()
        .filter_map(|e| match e {
            Element::Module(module) => Some(module),
            _ => None,
        })
        .collect();
    // It runs from the first module's entry to the last module's end.
    let first = modules[0].portals()[0];
    assert!(line[0].start.distance(first.at) < 0.01);
    let (end, _) = line.last().expect("a track").end();
    let last = modules.last().expect("modules");
    let ends_in_last = last
        .rails()
        .iter()
        .any(|rail| rail.end().0.distance(end) < 0.01);
    assert!(
        ends_in_last,
        "the track stops at {end}, before the last module"
    );
    // And it goes through every module that isn't on a branch.
    for module in &modules {
        let on_line = module
            .rails()
            .iter()
            .any(|rail| line.iter().any(|l| l.start.distance(rail.start) < 0.01));
        let on_branch = map.elements.iter().any(|e| {
            matches!(e, Element::Module(other) if other != *module && other.portals().iter().skip(2).any(|p| p.at.distance(module.portals()[0].at) < 0.01))
        });
        assert!(on_line || on_branch, "{:?} is off the track", module.kind);
    }
}

/// Where the player should be `s` meters along `line`, beside the track.
fn beside(line: &[Stretch], mut s: f32) -> Vec3 {
    for rail in line {
        if s <= rail.length {
            return rail.beside(s, BESIDE, 0.0);
        }
        s -= rail.length;
    }
    let last = line.last().expect("a track");
    last.beside(last.length, BESIDE, 0.0)
}

#[test]
fn a_player_walks_the_whole_track_without_getting_stuck() {
    let map = tunnels();
    let arena = Arena::new(&map);
    let line = main_line(&arena);
    let length: f32 = line.iter().map(|rail| rail.length).sum();
    let mut state = PlayerState {
        position: Position(beside(&line, 0.5)),
        ..Default::default()
    };
    // The player aims a few meters ahead along the track, as someone walking it would.
    let mut progress = 0.5_f32;
    let mut stalled = 0.0;
    let mut time = 0.0;
    while progress < length - 1.0 {
        let feet = state.position.0;
        // How far along it is: the nearest point of the way ahead.
        let (nearest, _) = (0..40)
            .map(|i| progress + i as f32 * 0.25)
            .map(|s| (s, beside(&line, s).distance(feet)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .expect("points ahead");
        if nearest > progress + 0.05 {
            progress = nearest;
            stalled = 0.0;
        } else {
            stalled += DT;
        }
        assert!(
            stalled < 2.0,
            "stuck at {feet}, {progress:.1} m along the {length:.0} m track"
        );
        assert!(
            beside(&line, progress).distance(feet) < 1.5,
            "off the way at {feet}, {progress:.1} m along"
        );
        let target = beside(&line, progress + 3.0);
        let direction = Vec2::new(target.x - feet.x, target.z - feet.z).normalize_or_zero();
        let input = PlayerInput::new(direction, Actions::RUN);
        state = step(input, state, &arena, core::iter::empty(), DT);
        time += DT;
        assert!(time < length, "too slow: {progress:.1} m in {time:.0} s");
    }
}
