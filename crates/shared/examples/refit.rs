//! Brings what changed in a fixture to a map where it was broken apart, and nothing else.
//!
//! ```sh
//! cargo run -p sukid_shared --example refit -- <map.sukmap> <Kind> <x> <z> old.ron        # before rebuilding it
//! cargo run -p sukid_shared --example refit -- <map.sukmap> <Kind> <x> <z> old.ron --write # after
//! ```
//!
//! The first run keeps the fixture's parts as they are, where it stands, unturned; the second takes out of
//! the map those the new one has no more and adds its new ones. What was moved by hand stays as it is, and is told.

use bevy::math::Vec2;
use std::path::Path;
use sukid_shared::city::{Element, Fixture, FixtureKind, Part};
use sukid_shared::pack::MapPack;

fn is_same(a: &Part, b: &Part) -> bool {
    a.at.distance(b.at) < 2e-3
        && (a.yaw - b.yaw).sin().abs() < 1e-3
        && format!("{:?}", a.shape) == format!("{:?}", b.shape)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [path, kind, x, z, old, rest @ ..] = args.as_slice() else {
        return Err("usage: refit <map.sukmap> <Kind> <x> <z> <old.ron> [--write]".into());
    };
    let mut pack = MapPack::load(Path::new(path))?;
    let kind = *(FixtureKind::ALL.iter())
        .find(|known| format!("{known:?}") == *kind)
        .ok_or("no such fixture")?;
    let at = Vec2::new(x.parse()?, z.parse()?);
    let map = &mut pack.map;
    let ground = map.terrain.as_ref().map_or(0.0, |t| t.height_at(at));
    let fixture = Fixture {
        kind,
        at,
        yaw: 0.0,
        height: 0.0,
    };
    let mut groups = map.groups.clone();
    let new = fixture.broken_apart(ground, kind.label(), &mut groups);
    if rest.is_empty() {
        std::fs::write(old, ron::to_string(&new)?)?;
        println!("{} parts kept in {old}", new.len());
        return Ok(());
    }
    let mut gone: Vec<Part> = ron::from_str(&std::fs::read_to_string(old)?)?;
    let mut added = Vec::new();
    for part in new {
        match gone.iter().position(|was| is_same(was, &part)) {
            Some(index) => {
                gone.swap_remove(index);
            }
            None => added.push(part),
        }
    }
    let mut last = map.elements.len();
    for part in &gone {
        let here = |element: &Element| matches!(element, Element::Part(p) if is_same(p, part));
        match map.elements.iter().position(here) {
            Some(index) => {
                map.elements.remove(index);
                last = index;
            }
            None => println!("not in the map any more: {part:?}"),
        }
    }
    println!("{} parts out, {} in", gone.len(), added.len());
    // Only the groups the new parts are in.
    for mut part in added {
        let name = &groups[usize::from(part.group) - 1];
        let index = map.groups.iter().position(|group| group == name);
        let index = index.unwrap_or_else(|| {
            map.groups.push(name.clone());
            map.groups.len() - 1
        });
        part.group = u16::try_from(index + 1)?;
        map.elements.insert(last, Element::Part(part));
        last += 1;
    }
    pack.save(Path::new(path))?;
    Ok(())
}
