//! Breaks the fixtures of a map apart into their parts (see `sukid_shared::city::Part`), so that
//! a map editor moves, turns and sizes each wall, door or lamp on its own. Trees, rocks and the
//! scenery beyond the limits stay whole, unless their kinds are named.
//!
//! ```sh
//! cargo run -p sukid_shared --example break_apart -- crates/shared/maps/kedrovy.sukmap
//! cargo run -p sukid_shared --example break_apart -- map.sukmap Pine Fir  # only these kinds
//! ```
//!
//! The map is written over, in place. The editor breaks a single fixture apart the same way.

use std::collections::HashMap;
use std::path::Path;
use sukid_shared::city::{Element, FixtureGroup, FixtureKind};
use sukid_shared::pack::MapPack;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((path, kinds)) = args.split_first() else {
        eprintln!("usage: break_apart <map.sukmap> [fixture kinds]");
        std::process::exit(2);
    };
    let chosen: Vec<FixtureKind> = kinds
        .iter()
        .map(|name| {
            FixtureKind::ALL
                .iter()
                .copied()
                .find(|kind| format!("{kind:?}") == *name)
                .unwrap_or_else(|| {
                    eprintln!("no fixture is called {name}");
                    std::process::exit(2);
                })
        })
        .collect();
    let broken = |kind: FixtureKind| {
        if chosen.is_empty() {
            !matches!(kind.group(), FixtureGroup::Nature | FixtureGroup::Backdrop)
        } else {
            chosen.contains(&kind)
        }
    };
    let path = Path::new(path);
    let mut pack = MapPack::load(path).unwrap_or_else(|error| {
        eprintln!("{}: {error}", path.display());
        std::process::exit(1);
    });
    let map = &mut pack.map;
    // How many of each kind there are: alone, a fixture's group is called after its kind;
    // otherwise numbered.
    let mut counts: HashMap<FixtureKind, usize> = HashMap::new();
    for element in &map.elements {
        if let Element::Fixture(fixture) = element {
            *counts.entry(fixture.kind).or_default() += 1;
        }
    }
    let mut numbers: HashMap<FixtureKind, usize> = HashMap::new();
    let mut elements = Vec::with_capacity(map.elements.len());
    let mut groups = std::mem::take(&mut map.groups);
    let mut fixtures = 0;
    for element in std::mem::take(&mut map.elements) {
        let Element::Fixture(fixture) = element else {
            elements.push(element);
            continue;
        };
        if !broken(fixture.kind) {
            elements.push(element);
            continue;
        }
        let number = numbers.entry(fixture.kind).or_default();
        *number += 1;
        let label = fixture.kind.label();
        let name = if counts[&fixture.kind] > 1 {
            format!("{label} {number}")
        } else {
            label.to_owned()
        };
        let ground = map
            .terrain
            .as_ref()
            .map_or(0.0, |terrain| terrain.height_at(fixture.at));
        let parts = fixture.broken_apart(ground, &name, &mut groups);
        elements.extend(parts.into_iter().map(Element::Part));
        fixtures += 1;
    }
    map.elements = elements;
    map.groups = groups;
    let parts = map
        .elements
        .iter()
        .filter(|element| matches!(element, Element::Part(_)))
        .count();
    pack.save(path).unwrap_or_else(|error| {
        eprintln!("{}: {error}", path.display());
        std::process::exit(1);
    });
    println!(
        "{}: {fixtures} fixtures broken into {parts} parts, {} groups",
        path.display(),
        pack.map.groups.len()
    );
}
