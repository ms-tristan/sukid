//! Spray paint: where a can's use lands, everyone sees a splat, on what it landed on, and a player
//! sprayed in the face gets the paint in its eyes.

use bevy::prelude::*;
use core::time::Duration;
use sukid_shared::city::{Element, Material, Part, PartShape};
use sukid_shared::inventory::Inventory;
use sukid_shared::items::ItemKind;
use sukid_shared::map::Map;
use sukid_shared::paint::{Canvas, Paint, PaintedEyes, Splat};
use sukid_shared::player::{self, eye_position};
use sukid_shared::pose::Pose;
use sukid_shared::protocol::{Actions, Stance};

use crate::harness::{Harness, slot};

/// The splats a client (or the server) sees: what they're on, whether that's the world's canvas,
/// and where.
fn splats(h: &mut Harness, client: Option<usize>) -> Vec<(Entity, bool, Vec3, Paint)> {
    let world = h.world_mut(client);
    let canvases: Vec<Entity> = world
        .query_filtered::<Entity, With<Canvas>>()
        .iter(world)
        .collect();
    world
        .query::<&Splat>()
        .iter(world)
        .map(|splat| {
            (
                splat.on,
                canvases.contains(&splat.on),
                splat.at,
                splat.paint,
            )
        })
        .collect()
}

#[test]
fn paint_stays_where_it_lands_for_everyone() {
    let mut map = Map::empty(Vec2::splat(40.0));
    let wall = Vec3::new(0.0, 1.5, -3.0);
    map.elements = vec![
        Element::Ground,
        Element::Part(Part {
            group: 0,
            at: wall,
            yaw: 0.0,
            shape: PartShape::Box {
                size: Vec3::new(6.0, 3.0, 0.3),
                material: Material::Concrete,
                faces: Default::default(),
                tilt: Vec2::ZERO,
                solid: true,
            },
        }),
    ];
    map.spawns = vec![Pose::at(Vec3::new(0.0, 0.0, 5.0))];
    let mut harness = Harness::with_map(map);
    let (a, peer_a) = harness.join();
    let (b, peer_b) = harness.join();
    harness.run_for(Duration::from_secs(1));
    let (entity, _) = harness.server_player(peer_a).unwrap();
    let mut inventory = Inventory::default();
    inventory.insert(ItemKind::Spray(Paint::Red), slot(0));
    harness
        .server
        .world_mut()
        .entity_mut(entity)
        .insert(inventory);
    harness.run_until("A to hold the can", |h| {
        h.held_item(Some(a), peer_a) == Some(ItemKind::Spray(Paint::Red))
    });

    // A sprays the wall in front of it: B sees the splat there, on the world.
    // Within the can's reach of the wall.
    harness.teleport(a, peer_a, Vec3::new(0.0, 0.0, -1.2));
    harness.teleport(b, peer_b, Vec3::new(3.0, 0.0, 0.0));
    let spot = Vec3::new(0.0, 1.5, wall.z + 0.15);
    let aim = harness.aiming_at(a, peer_a, spot);
    harness.press(a, aim, Actions::USE);
    harness.run_until("B to see the splat on the wall", |h| {
        splats(h, Some(b))
            .iter()
            .any(|(_, world, at, paint)| *world && *paint == Paint::Red && at.distance(spot) < 0.05)
    });
    // Spraying the same place again paints nothing more.
    harness.press(a, aim, Actions::USE);
    harness.run_for(Duration::from_millis(300));
    assert_eq!(splats(&mut harness, None).len(), 1);
    assert_eq!(splats(&mut harness, Some(b)).len(), 1);
    assert!(harness.painted_eyes(b).is_empty());

    // A sprays B in the face, B looking at A: B gets the paint in its eyes, and everyone sees it on
    // B, wherever B goes.
    let b_feet = Vec3::new(0.0, 0.0, -2.2);
    harness.teleport(a, peer_a, Vec3::ZERO);
    harness.teleport(b, peer_b, b_feet);
    let a_eye = eye_position(Vec3::ZERO, Stance::Standing);
    let looking = harness.aiming_at(b, peer_b, a_eye);
    harness.send(b, looking);
    harness.run_for(Duration::from_millis(300));
    let head = b_feet + Vec3::Y * (player::body_height(Stance::Standing) - 0.1);
    let aim = harness.aiming_at(a, peer_a, head);
    harness.press(a, aim, Actions::USE);
    harness.run_until("B to get the paint in its eyes", |h| {
        let eyes = h.painted_eyes(b);
        !eyes.is_empty()
            && eyes
                .iter()
                .all(|got| *got == PaintedEyes { paint: Paint::Red })
    });
    let (b_seen_by_a, ..) = harness.client_player(a, peer_b).unwrap();
    harness.run_until("A to see the splat on B", |h| {
        splats(h, Some(a))
            .iter()
            .any(|(on, world, ..)| *on == b_seen_by_a && !world)
    });
    assert!(harness.painted_eyes(a).is_empty());
}
