//! Props: they settle and cost no bandwidth at rest, empty hands drag them within a player's
//! strength, and heavy ones block players while light ones give way.

use bevy::prelude::*;
use core::time::Duration;
use std::time::Instant;
use sukid_client::connection::LeaveServer;
use sukid_shared::aim::Aim;
use sukid_shared::decorations::DecorationKind;
use sukid_shared::player::{RADIUS, eye_position};
use sukid_shared::props::{Grabbed, PropKind};
use sukid_shared::protocol::{Actions, Orientation, PlayerInput, Position, Stance};
use sukid_shared::uses::SwitchedOff;

use crate::harness::{Harness, HoldingButtons};

#[test]
fn props_settle_and_are_replicated() {
    let mut harness = Harness::new();
    let (a, _) = harness.join();
    harness.run_for(Duration::from_secs(2));
    for kind in PropKind::all() {
        let on_server = harness.props(None, kind);
        assert!(!on_server.is_empty(), "{kind:?}");
        for (_, position) in &on_server {
            assert!(position.y > 0.0, "{kind:?} at {position}");
        }
        // Once at rest, clients see props exactly where they are.
        harness.run_until("the client to see props where they are", |h| {
            on_server.iter().all(|(_, expected)| {
                h.prop_near(Some(a), kind, *expected)
                    .is_some_and(|(_, position)| position.distance(*expected) < 1e-3)
            })
        });
        assert_eq!(harness.props(Some(a), kind).len(), on_server.len());
    }
    // And they cost no bandwidth: only changes are sent.
    let changes = |h: &mut Harness| -> Vec<_> {
        let world = h.server.world_mut();
        let mut props = world.query_filtered::<(Ref<Position>, Ref<Orientation>), With<PropKind>>();
        props
            .iter(world)
            .map(|(position, orientation)| (position.last_changed(), orientation.last_changed()))
            .collect()
    };
    let before = changes(&mut harness);
    harness.run_for(Duration::from_millis(500));
    assert_eq!(changes(&mut harness), before, "props still move");
}

#[test]
fn a_lamp_is_switched_off_and_on_again_for_everyone() {
    let kind = PropKind::Decoration(DecorationKind::StandingLamp);
    let mut harness = Harness::new();
    let (a, peer) = harness.join();
    let (b, _) = harness.join();
    let (lamp, at) = harness.props(None, kind)[0];
    harness.teleport(a, peer, at.with_y(0.2) + Vec3::X * 1.3);
    let is_off = |h: &mut Harness, client: Option<usize>| {
        let world = h.world_mut(client);
        let mut lamps = world.query::<(&PropKind, Has<SwitchedOff>)>();
        let mut lamps = lamps.iter(world).filter(|(other, _)| **other == kind);
        lamps.next().is_some_and(|(_, is_off)| is_off)
    };
    for off in [true, false, true] {
        let at = harness.server_prop(lamp);
        let aim = harness.aiming_at(a, peer, at);
        harness.press(a, aim, Actions::PICK_UP);
        harness.run_until("both to see it switched", |h| {
            is_off(h, None) == off && is_off(h, Some(a)) == off && is_off(h, Some(b)) == off
        });
    }
    assert_eq!(harness.props(None, kind).len(), 1, "it isn't taken");
    // What has no switch isn't switched, but a headlamp, out on no train, and a breaker, which nobody threw.
    let world = harness.server.world_mut();
    let mut switched = world.query_filtered::<&PropKind, With<SwitchedOff>>();
    let mut switched = switched.iter(world);
    let waits = [kind, PropKind::Headlamp, PropKind::Breaker];
    assert!(switched.all(|other| waits.contains(other)));
}

#[test]
fn players_with_empty_hands_drag_props_within_their_strength() {
    let mut harness = Harness::new();
    let (a, peer_a) = harness.join();
    let (b, peer_b) = harness.join();
    harness.run_for(Duration::from_secs(1));

    // A light crate is lifted, and follows where A aims, hanging from the point it grabbed.
    let top = Vec3::new(0.0, 2.0, -9.0);
    let (crate_entity, position) = harness.prop_near(None, PropKind::Crate, top).unwrap();
    harness.teleport(a, peer_a, Vec3::new(0.0, 0.0, -6.5));
    let input = harness.aiming_at(a, peer_a, position);
    harness.send(a, input.holding(Actions::USE));
    harness.run_until("A to hold the crate", |h| {
        h.holder(crate_entity) == Some(peer_a)
    });
    let up = Aim::from_direction(Vec3::new(1.0, 0.7, 0.0));
    harness.send(a, input.with_aim(up).holding(Actions::USE));
    harness.run_for(Duration::from_secs(1));
    let (_, feet, _) = harness.client_player(a, peer_a).unwrap();
    let eye = eye_position(feet, Stance::Standing);
    let lifted = harness.server_prop(crate_entity);
    let distance = harness
        .server
        .world()
        .get::<Grabbed>(crate_entity)
        .unwrap()
        .distance;
    let half_diagonal = PropKind::Crate.definition().shape.size().length() / 2.0;
    assert!(
        lifted.distance(eye + up.direction() * distance) < half_diagonal + 0.15,
        "{lifted} isn't where A aims"
    );

    // Someone else sees it there, and can't take it.
    harness.run_until("B to see the crate where A holds it", |h| {
        h.prop_near(Some(b), PropKind::Crate, lifted)
            .is_some_and(|(_, position)| position.distance(lifted) < 0.1)
    });
    harness.teleport(b, peer_b, Vec3::new(lifted.x + 1.5, 0.0, lifted.z));
    let steal = harness.aiming_at(b, peer_b, lifted);
    harness.send(b, steal.holding(Actions::USE));
    harness.run_for(Duration::from_millis(300));
    assert_eq!(harness.holder(crate_entity), Some(peer_a));
    harness.send(b, PlayerInput::default());

    // Letting the button go drops it.
    harness.send(a, input.with_aim(up));
    harness.run_until("A to let the crate go", |h| {
        h.holder(crate_entity).is_none()
    });
    harness.run_for(Duration::from_secs(1));
    let dropped = harness.server_prop(crate_entity);
    assert!(dropped.y < 1.0, "still at {dropped}");

    // A block that is too heavy doesn't move, however long A pulls it.
    // The one of the square: the drop tower's stands on it, out of reach.
    let (block, position) = harness
        .prop_near(None, PropKind::SteelBlock, Vec3::new(4.0, 0.45, 10.0))
        .unwrap();
    harness.teleport(a, peer_a, Vec3::new(position.x, 0.0, position.z - 2.5));
    let input = harness.aiming_at(a, peer_a, position);
    harness.send(a, input.holding(Actions::USE));
    harness.run_until("A to hold the block", |h| h.holder(block) == Some(peer_a));
    harness.send(a, input.with_aim(up).holding(Actions::USE));
    harness.run_for(Duration::from_secs(1));
    let pulled = harness.server_prop(block);
    assert!(pulled.distance(position) < 0.05, "{position} -> {pulled}");

    // A heavy crate is dragged, but stays on the floor; pulled sideways by the face A grabbed, it
    // turns, as everyone sees.
    harness.send(a, PlayerInput::default());
    harness.run_for(Duration::from_millis(200));
    let (heavy, position) = harness
        .prop_near(None, PropKind::HeavyCrate, Vec3::new(-3.0, 0.5, 10.0))
        .unwrap();
    harness.teleport(a, peer_a, Vec3::new(position.x, 0.0, position.z - 3.0));
    let input = harness.aiming_at(a, peer_a, position);
    harness.send(a, input.holding(Actions::USE));
    harness.run_until("A to hold the heavy crate", |h| {
        h.holder(heavy) == Some(peer_a)
    });
    let before = harness.server.world().get::<Orientation>(heavy).unwrap().0;
    let left = Aim::from_direction(Vec3::new(-1.0, 0.3, 0.2));
    harness.send(a, input.with_aim(left).holding(Actions::USE));
    harness.run_for(Duration::from_millis(1500));
    let dragged = harness.server_prop(heavy);
    assert!(dragged.x < position.x - 0.3, "{position} -> {dragged}");
    assert!(dragged.y < position.y + 0.3, "{position} -> {dragged}");
    let turn = |h: &mut Harness, client| {
        let world = h.world_mut(client);
        let mut props = world.query::<(&PropKind, &Position, &Orientation)>();
        props
            .iter(world)
            .filter(|(kind, ..)| **kind == PropKind::HeavyCrate)
            .min_by(|(_, a, _), (_, b, _)| a.0.distance(dragged).total_cmp(&b.0.distance(dragged)))
            .map(|(.., orientation)| orientation.0)
            .unwrap()
    };
    let turned = turn(&mut harness, None);
    assert!(turned.angle_between(before) > 0.2, "{turned}");
    harness.send(a, input.with_aim(left));
    harness.run_until("A and B to see the heavy crate turned", |h| {
        let now = turn(h, None);
        [Some(a), Some(b)]
            .into_iter()
            .all(|client| turn(h, client).angle_between(now) < 0.02)
    });

    // Leaving the game lets go too.
    let at = harness.server_prop(heavy);
    let input = harness.aiming_at(a, peer_a, at);
    harness.send(a, input.holding(Actions::USE));
    harness.run_until("A to hold the heavy crate", |h| {
        h.holder(heavy) == Some(peer_a)
    });
    harness.clients[a].world_mut().trigger(LeaveServer);
    harness.run_until("the crate to be let go", |h| h.holder(heavy).is_none());
}

#[test]
fn heavy_props_block_players_as_predicted() {
    let mut harness = Harness::new();
    let (a, peer_a) = harness.join();
    harness.run_for(Duration::from_secs(1));
    // Straight in front of the player: it would slide around an obstacle at an angle.
    let (block, position) = harness
        .prop_near(None, PropKind::HeavyCrate, Vec3::new(0.0, 0.5, 10.0))
        .unwrap();
    // Run into it.
    harness.teleport(a, peer_a, Vec3::new(position.x, 0.0, position.z - 4.0));
    harness.set_input_with_actions(a, Vec2::Y, Actions::RUN);
    let mut furthest = f32::MIN;
    let deadline = Instant::now() + Duration::from_millis(1500);
    while Instant::now() < deadline {
        harness.update();
        let (_, predicted, _) = harness.client_player(a, peer_a).unwrap();
        furthest = furthest.max(predicted.z);
    }
    // Neither the server nor the prediction went through it.
    assert!(furthest < position.z, "predicted up to {furthest}");
    let (_, stopped) = harness.server_player(peer_a).unwrap();
    assert!(stopped.z < position.z - RADIUS, "{stopped}");
    assert_eq!(stopped.y, harness.arena().ground(stopped));
    harness.run_until("A's prediction to match the server", |h| {
        h.client_player(a, peer_a)
            .is_some_and(|(_, predicted, _)| predicted.distance(stopped) < 0.02)
    });
    // And the player doesn't move it.
    let pushed = harness.server_prop(block);
    assert!(pushed.distance(position) < 0.01, "{position} -> {pushed}");

    // Light props are pushed away instead.
    let (ball, start) = harness
        .prop_near(None, PropKind::Ball, Vec3::new(-8.0, 0.3, 0.0))
        .unwrap();
    harness.set_input(a, Vec2::ZERO);
    harness.run_for(Duration::from_millis(200));
    harness.teleport(a, peer_a, Vec3::new(start.x + 2.0, 0.0, start.z));
    harness.set_input(a, Vec2::NEG_X);
    harness.run_for(Duration::from_millis(800));
    let pushed = harness.server_prop(ball);
    assert!(pushed.x < start.x - 0.5, "{start} -> {pushed}");
}

#[test]
fn a_prop_the_map_scales_and_tips_is_so_for_everyone() {
    use avian3d::prelude::{Collider, ComputedMass};
    use sukid_shared::map::{Map, Placement};
    use sukid_shared::props::{PropScale, collider_radius};

    let mut big = Placement::new(PropKind::Crate, Vec3::new(20.0, 5.0, 0.0), 0.0);
    big.pose.scale = 3.0;
    big.pose.pitch = core::f32::consts::FRAC_PI_2;
    let normal = Placement::new(PropKind::Crate, Vec3::new(-20.0, 5.0, 0.0), 0.0);
    let mut map = Map::empty(Vec2::splat(60.0));
    map.props = vec![big, normal];
    let mut harness = Harness::with_map(map);
    let (a, _) = harness.join();
    harness.run_for(Duration::from_secs(2));

    // The server's bodies: three times the size is twenty-seven times the mass.
    let masses = {
        let world = harness.server.world_mut();
        let mut props = world.query::<(&Position, &ComputedMass, &Collider, &PropScale)>();
        let mut bodies: Vec<_> = props
            .iter(world)
            .map(|(position, mass, collider, scale)| {
                (position.x, mass.value(), collider_radius(collider), scale.0)
            })
            .collect();
        bodies.sort_by(|a, b| a.0.total_cmp(&b.0));
        bodies
    };
    let [
        (_, small, small_radius, small_scale),
        (_, large, large_radius, large_scale),
    ] = masses[..]
    else {
        panic!("two props: {masses:?}")
    };
    assert_eq!((small_scale, large_scale), (1.0, 3.0));
    assert!(
        (large / small - 27.0).abs() < 0.5,
        "{small} kg and {large} kg"
    );
    assert!((large_radius / small_radius - 3.0).abs() < 0.05);

    // The client agrees on the size, which came with the prop.
    harness.run_until("the client to know the scale", |h| {
        let world = h.world_mut(Some(a));
        let mut props = world.query::<(&PropKind, &PropScale, &Collider)>();
        let scales: Vec<f32> = props.iter(world).map(|(_, scale, _)| scale.0).collect();
        scales.contains(&3.0)
            && props.iter(world).any(|(_, scale, collider)| {
                scale.0 == 3.0 && collider_radius(collider) > 2.0 * small_radius
            })
    });
}
