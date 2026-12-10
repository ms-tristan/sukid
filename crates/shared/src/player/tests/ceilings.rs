//! Ceilings: heads bump into what is over them, and crouching bodies go under low things.

use super::*;
use crate::city::{Clip, Element};
use crate::map::Map;

/// Open ground with a slab 4 m square whose underside is `underside` meters up, over the origin.
fn under_a_slab(underside: f32) -> Arena {
    let mut map = Map::empty(Vec2::splat(30.0));
    map.elements = vec![Element::Clip(Clip {
        at: Vec2::ZERO,
        yaw: 0.0,
        scale: 1.0,
        height: underside,
        size: Vec3::new(4.0, 0.3, 4.0),
    })];
    Arena::new(&map)
}

fn ticked(arena: &Arena, input: PlayerInput, mut state: PlayerState, ticks: usize) -> PlayerState {
    for _ in 0..ticks {
        state = step(input, state, arena, core::iter::empty(), DT);
    }
    state
}

#[test]
fn a_jump_stops_under_a_ceiling_without_being_pushed_aside() {
    let arena = under_a_slab(2.4);
    let start = PlayerState::default();
    let jump = PlayerInput::new(Vec2::ZERO, Actions::JUMP);
    let mut state = start;
    let mut highest = 0.0_f32;
    for tick in 0..64 {
        // Held, the button would jump again on landing.
        let input = if tick < 8 {
            jump
        } else {
            PlayerInput::default()
        };
        state = ticked(&arena, input, state, 1);
        highest = highest.max(state.position.y);
        assert!(state.position.y + HEIGHT <= 2.4 + 1e-4, "{state:?}");
        assert!(
            state.position.xz().length() < 1e-4,
            "pushed aside: {state:?}"
        );
    }
    assert!(highest > 0.5, "{highest}");
    // And it lands where it took off.
    assert!(state.is_grounded() && state.position.y.abs() < 1e-4);
}

#[test]
fn crouching_players_go_under_low_things_and_stay_down_there() {
    let arena = under_a_slab(1.3);
    let outside = PlayerState {
        position: Position(Vec3::new(-4.0, 0.0, 0.0)),
        ..default()
    };
    // Standing, the slab is a wall.
    let walk = PlayerInput::new(Vec2::X, Actions::NONE);
    let blocked = ticked(&arena, walk, outside, 64);
    assert!(blocked.position.x < -2.0 - RADIUS + 1e-3, "{blocked:?}");
    // Crouching, the player gets under it.
    let crawl = PlayerInput::new(Vec2::X, Actions::CROUCH);
    let under = ticked(&arena, crawl, outside, 96);
    assert!(under.position.x > -1.0, "{under:?}");
    assert_eq!(under.stance, Stance::Crouching);
    // Letting crouch go there doesn't stand it up into the slab.
    let stand = ticked(&arena, PlayerInput::default(), under, 10);
    assert_eq!(stand.stance, Stance::Crouching);
    assert!((stand.position.xz() - under.position.xz()).length() < 1e-4);
    // Out from under it, it stands up.
    let out = ticked(&arena, walk, stand, 64);
    assert!(out.position.x > 2.0);
    assert_eq!(out.stance, Stance::Standing);
}

#[test]
fn clips_stop_bodies_but_not_lines() {
    let arena = under_a_slab(0.0);
    let p = arena.clamp(Vec3::new(1.5, 0.0, 0.0));
    assert!(p.x > 2.0, "{p}");
    // A shot or a prop goes through.
    assert_eq!(
        arena.raycast(Vec3::new(-5.0, 0.2, 0.0), Vec3::X, 10.0),
        None
    );
}

#[test]
fn clips_wall_off_what_is_behind_them() {
    let mut map = Map::empty(Vec2::splat(30.0));
    // A wall 5 cm thin across the x axis, from z = -10 to 10.
    map.elements = vec![Element::Clip(Clip {
        at: Vec2::ZERO,
        yaw: 0.0,
        scale: 1.0,
        height: 0.0,
        size: Vec3::new(0.05, 10.0, 20.0),
    })];
    let arena = Arena::new(&map);
    let here = Vec2::new(-5.0, 0.0);
    assert!(arena.crosses_a_clip(here, Vec2::new(5.0, 3.0)));
    assert!(!arena.crosses_a_clip(here, Vec2::new(-5.0, 8.0)));
    // Around its end.
    assert!(!arena.crosses_a_clip(Vec2::new(-5.0, 12.0), Vec2::new(5.0, 12.0)));
    // Under one, seen from above, too.
    assert!(under_a_slab(2.4).crosses_a_clip(Vec2::new(-5.0, 0.0), Vec2::new(5.0, 0.0)));
}
