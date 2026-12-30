//! The "Zarya" (`maps/mall.sukmap`), as players meet it: what lies in it lies on something, whoever is placed in it
//! stands there, and its strongroom has one way in, as wide as its shutter. The server's `npcs/paths.rs` walks it from
//! the metro's stairs to its booth, and `stations.rs` its station.

use bevy::math::{Mat3, Vec3};
use std::path::Path;
use sukid_shared::arena::Arena;
use sukid_shared::city::FIXTURE_SCALE;
use sukid_shared::map::Map;
use sukid_shared::npc::NpcKind;
use sukid_shared::pack::MapPack;
use sukid_shared::player;
use sukid_shared::props::PropKind;

fn mall() -> Map {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("maps/mall.sukmap");
    MapPack::load(&path).expect("the map opens").map
}

#[test]
fn props_rest_on_something_in_the_store() {
    let map = mall();
    let arena = Arena::new(&map);
    for placement in map.props.iter().filter(|prop| !prop.kind.is_fixed()) {
        let at = placement.pose.position;
        assert!(
            arena.surface_below(at).is_some(),
            "{placement:?} is inside something"
        );
        let size = placement.kind.definition().shape.size();
        let half = (Mat3::from_quat(placement.orientation()).abs() * size).y / 2.0;
        let ground = arena.ground(at);
        assert!(
            at.y > ground && at.y < ground + half + 0.1,
            "{placement:?} floats or sinks: {ground}"
        );
        assert!(
            arena.hall(at).is_some(),
            "{placement:?} is out of the store"
        );
    }
}

#[test]
fn creatures_stand_where_they_are_placed() {
    let map = mall();
    let arena = Arena::new(&map);
    let frosts = (map.creatures.iter()).filter(|creature| creature.kind == NpcKind::Frost);
    assert_eq!(frosts.count(), 1);
    for creature in &map.creatures {
        let feet = creature.pose.position;
        let ground = arena.ground(feet + Vec3::Y * 0.1);
        assert!((feet.y - ground).abs() < 0.1, "{creature:?}: {ground}");
        assert!(arena.has_room(feet, player::HEIGHT), "{creature:?}");
    }
}

#[test]
fn the_shutter_is_the_only_way_into_the_strongroom() {
    let map = mall();
    let arena = Arena::new(&map);
    let shutter = (map.props.iter())
        .find(|prop| prop.kind == PropKind::Shutter)
        .expect("a shutter")
        .pose
        .position;
    let half = PropKind::Shutter.definition().shape.size() / 2.0;
    // As far as the walls of the shop, whose front is along `x`; its inside is towards `-z`.
    let across = 7.4 * FIXTURE_SCALE;
    let mut ways = 0;
    for i in -60..=60 {
        for j in 0..12 {
            let aside = across * i as f32 / 60.0;
            let up = 0.2 + 0.33 * j as f32;
            let from = shutter + Vec3::new(aside, up - half.y, 1.0);
            if arena.raycast(from, Vec3::NEG_Z, 2.5).is_none() {
                ways += 1;
                assert!(
                    aside.abs() <= half.x && up <= 2.0 * half.y,
                    "a way in {aside} m aside, {up} m up"
                );
            }
        }
    }
    assert!(ways > 100, "the shutter shuts a way in: {ways}");
}
