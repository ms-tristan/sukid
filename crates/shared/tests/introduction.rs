//! The introduction (see `sukid_shared::introduction`), as a player goes through it: out of the
//! shelter, up the well, to the lever, up to the depot, up its stairs to the hoist, down the tunnel to the
//! pump.

use avian3d::prelude::Collider;
use bevy::math::{Quat, Vec2, Vec3, Vec3Swizzles};
use core::f32::consts::PI;
use sukid_shared::arena::Arena;
use sukid_shared::city::tunnel::ModuleKind;
use sukid_shared::city::{Element, Module};
use sukid_shared::glass::BrokenPanes;
use sukid_shared::introduction::{
    CAMPS, CRADLES, GALLERY, HOIST_LEVER, LAIR, LEVERS, Levers, MACHINES, PLATFORM, PUMP, SHELTER,
    used_lever,
};
use sukid_shared::map::Map;
use sukid_shared::obstacles::Obstacle;
use sukid_shared::player::{self, PlayerState, step};
use sukid_shared::props::PropKind;
use sukid_shared::protocol::{Actions, PlayerInput, Position};
use sukid_shared::train::{CarDoors, CarPlace};

const DT: f32 = 1.0 / 64.0;
const RUN: Actions = Actions::RUN;

/// The introduction in the module's own coordinates, a station before it.
fn arena() -> Arena {
    let module = |kind, yaw| {
        Element::Module(Module {
            kind,
            at: Vec2::ZERO,
            height: 0.0,
            yaw,
        })
    };
    let map = Map {
        elements: vec![
            module(ModuleKind::StationSide, PI),
            module(ModuleKind::Introduction, 0.0),
        ],
        ..Map::empty(Vec2::new(160.0, 40.0))
    };
    Arena::new(&map)
}

struct Walker {
    arena: Arena,
    state: PlayerState,
    props: Vec<(Collider, Vec3)>,
}

impl Walker {
    fn at(feet: Vec3) -> Self {
        Self {
            arena: arena(),
            state: PlayerState {
                position: Position(feet),
                ..Default::default()
            },
            props: Vec::new(),
        }
    }

    fn feet(&self) -> Vec3 {
        self.state.position.0
    }

    fn tick(&mut self, direction: Vec2, actions: Actions) {
        let props = self.props.iter().map(|(collider, at)| Obstacle {
            collider,
            position: *at,
            orientation: Quat::IDENTITY,
        });
        let input = PlayerInput::new(direction, actions);
        self.state = step(input, self.state, &self.arena, props, DT);
    }

    /// Walks straight to `to` (on the ground plane), doing `actions`; panics if it can't.
    fn go(&mut self, to: Vec2, actions: Actions) -> &mut Self {
        for _ in 0..(12.0 / DT) as usize {
            let left = to - self.feet().xz();
            if left.length() < 0.15 {
                return self;
            }
            // The last steps walking, not to run past it.
            let direction = left.normalize() * (left.length() * 3.0).min(1.0);
            self.tick(direction, actions);
        }
        panic!("stopped at {} on the way to {to}", self.feet());
    }

    /// Runs to `to`, jumping within `from` meters of it, onto `height`.
    fn leap(&mut self, to: Vec2, from: f32, height: f32) -> &mut Self {
        for _ in 0..(6.0 / DT) as usize {
            let left = to - self.feet().xz();
            let up = (self.feet().y - height).abs() < 0.05 && self.state.is_grounded();
            if left.length() < 0.3 && up {
                return self;
            }
            let jumps = left.length() < from && !up;
            let actions = if jumps { RUN | Actions::JUMP } else { RUN };
            let direction = left.normalize_or_zero() * (left.length() * 3.0).min(1.0);
            self.tick(direction, actions);
        }
        panic!("stopped at {}, not at {to} {height} m up", self.feet());
    }

    /// The lever it pulls from there, aiming at the middle of the stand of the `lever`th.
    fn pulls(&self, lever: usize) -> Option<usize> {
        pulled(&self.arena, self.feet(), lever)
    }
}

fn pulled(arena: &Arena, feet: Vec3, lever: usize) -> Option<usize> {
    let eye = player::eye_position(feet, Default::default());
    let aim = (LEVERS[lever].0 + Vec3::Y * 0.6 - eye).normalize();
    let cars: [(&CarPlace, &CarDoors); 0] = [];
    used_lever(arena, Levers::default(), cars, eye, aim, None)
}

fn crate_at(kind: PropKind, at: Vec3) -> (Collider, Vec3) {
    (kind.definition().shape.collider(), at)
}

#[test]
fn a_player_climbs_out_of_the_shelter() {
    let mut walker = Walker::at(CRADLES[0]);
    walker.go(Vec2::new(123.0, -1.0), RUN);
    // The window holds until it's broken.
    let shut = std::panic::catch_unwind(|| {
        let mut other = Walker::at(Vec3::new(123.0, SHELTER, 0.0));
        other.leap(Vec2::new(120.75, 0.0), 1.4, SHELTER + 0.95);
    });
    assert!(shut.is_err(), "through the glass");
    walker.arena.set_broken(BrokenPanes(vec![u64::MAX; 4]));
    // The mirror beside it hangs on the wall: broken, it opens nothing.
    let mirror = std::panic::catch_unwind(|| {
        let mut other = Walker::at(Vec3::new(123.0, SHELTER, 1.87));
        other.arena.set_broken(BrokenPanes(vec![u64::MAX; 4]));
        other.leap(Vec2::new(120.75, 1.87), 1.4, SHELTER + 0.95);
    });
    assert!(mirror.is_err(), "through the mirror");
    walker.go(Vec2::new(122.2, 0.0), Actions::NONE);
    walker.leap(Vec2::new(120.75, 0.0), 1.4, SHELTER + 0.95);
    walker.go(Vec2::new(119.4, 0.0), Actions::NONE);
    // Under the pipe, crouching, and not standing.
    let standing = std::panic::catch_unwind(|| {
        Walker::at(Vec3::new(119.0, SHELTER, 0.0)).go(Vec2::new(114.5, 0.0), RUN);
    });
    assert!(standing.is_err(), "under the pipe without crouching");
    walker.go(Vec2::new(114.5, 0.0), Actions::CROUCH);
    walker.go(CAMPS[0].xz(), RUN);
    assert!((walker.feet().y - SHELTER).abs() < 0.05);
}

#[test]
fn a_player_climbs_the_well_from_the_crate() {
    let mut walker = Walker::at(CAMPS[0]);
    // The first ledge is too high from the floor; dragged under it, the crate makes a step.
    let bare = std::panic::catch_unwind(|| {
        Walker::at(CAMPS[0]).leap(Vec2::new(103.3, 0.0), 3.5, -9.0);
    });
    assert!(bare.is_err(), "onto the ledge without the crate");
    walker.props = vec![crate_at(
        PropKind::HeavyCrate,
        Vec3::new(105.4, SHELTER + 0.55, 0.0),
    )];
    walker.leap(Vec2::new(105.5, 0.0), 2.0, SHELTER + 1.1);
    walker.leap(Vec2::new(103.0, 0.0), 2.4, -9.0);
    walker.go(Vec2::new(102.8, -2.4), Actions::NONE);
    walker.leap(Vec2::new(109.0, -2.4), 5.0, -8.6);
    walker.go(Vec2::new(109.6, -3.6), Actions::NONE);
    walker.leap(Vec2::new(109.6, 3.2), 3.8, -7.4);
    walker.leap(Vec2::new(106.8, 3.2), 1.9, MACHINES);
    assert!(walker.feet().distance(CAMPS[1]) < 5.0);
}

#[test]
fn a_player_crawls_to_the_lever_which_no_one_reaches_from_outside() {
    let mut walker = Walker::at(CAMPS[1]);
    walker.go(Vec2::new(106.3, -3.4), RUN);
    walker.go(Vec2::new(103.9, -3.4), Actions::CROUCH);
    assert_eq!(walker.pulls(0), Some(0));
    for x in 0..=30 {
        for z in 0..=20 {
            let feet = Vec3::new(102.4 + 0.1 * x as f32, MACHINES, -0.35 + 0.1 * z as f32);
            assert_eq!(pulled(&walker.arena, feet, 0), None, "from {feet}");
        }
    }
    walker.go(Vec2::new(106.3, -3.4), Actions::CROUCH);
    // The way it opens, up to the depot.
    walker.go(Vec2::new(110.1, -4.2), RUN);
    walker.go(Vec2::new(110.1, -7.0), Actions::NONE);
    walker.go(Vec2::new(98.9, -7.0), RUN);
    walker.go(CAMPS[2].xz(), RUN);
    assert!(walker.feet().y.abs() < 0.05, "{}", walker.feet());
}

#[test]
fn a_player_climbs_the_stairs_to_the_hoist_and_back() {
    let mut walker = Walker::at(CAMPS[2]);
    walker.go(Vec2::new(73.6, -2.4), RUN);
    walker.go(Vec2::new(73.6, 4.3), RUN);
    walker.go(Vec2::new(81.0, 4.3), RUN);
    assert!((walker.feet().y - GALLERY).abs() < 0.05);
    walker.go(Vec2::new(85.6, 5.2), RUN);
    walker.go(Vec2::new(88.0, 5.0), Actions::NONE);
    assert_eq!(walker.pulls(HOIST_LEVER), Some(HOIST_LEVER));
    // Pulled, that one goes back; the other stays.
    let mut levers = Levers::default();
    for (lever, stays) in [(0, true), (HOIST_LEVER, false)] {
        levers.pull(lever);
        assert!(levers.is_pulled(lever));
        levers.pull(lever);
        assert_eq!(levers.is_pulled(lever), stays);
    }
    walker.go(Vec2::new(85.6, 5.2), Actions::NONE);
    walker.go(Vec2::new(81.0, 4.3), Actions::NONE);
    walker.go(Vec2::new(73.6, 4.3), Actions::NONE);
    assert!(walker.feet().y < 0.05, "{}", walker.feet());
}

#[test]
fn nothing_opens_on_the_sky_along_the_track() {
    let arena = arena();
    // Out of the tunnel, a look goes on past the walls of its widest room.
    for step in 0..180 {
        let x = 2.0 + 0.5 * step as f32;
        for turn in 0..720 {
            let turn = turn as f32 * PI / 360.0;
            let (eye, way) = (
                Vec3::new(x, 1.5, 0.0),
                Vec3::new(turn.cos(), 0.0, turn.sin()),
            );
            let far = arena.raycast(eye, way, 200.0).unwrap_or(200.0);
            let end = eye + way * far;
            assert!((-9.2..8.6).contains(&end.z), "from {eye}, out at {end}");
        }
    }
}

#[test]
fn a_player_follows_the_tunnel_to_the_pump() {
    let mut walker = Walker::at(Vec3::new(66.0, 0.0, -2.4));
    // Up the ramp at the platform's end, and back down.
    walker.go(Vec2::new(45.0, -2.6), RUN);
    assert!((walker.feet().y - PLATFORM).abs() < 0.05);
    walker.go(PUMP.xz() + Vec2::new(1.4, 0.0), Actions::NONE);
    walker.go(Vec2::new(56.0, -2.6), RUN);
    assert!(walker.feet().y < 0.05, "{}", walker.feet());
}

#[test]
fn whoever_is_shut_in_the_lair_walks_out_of_it() {
    for at in LAIR {
        let mut walker = Walker::at(at);
        walker.go(Vec2::new(98.9, 4.0), Actions::NONE);
        walker.go(Vec2::new(96.0, 4.0), Actions::NONE);
        walker.go(Vec2::new(92.5, 1.0), Actions::NONE);
    }
}

#[test]
fn everyone_wakes_and_comes_back_where_there_is_room() {
    let arena = arena();
    for at in CRADLES.into_iter().chain(CAMPS).chain(LAIR) {
        assert!(arena.has_room(at, player::HEIGHT), "{at}");
        assert!(
            (arena.ground(at + Vec3::Y * 0.1) - at.y).abs() < 0.05,
            "{at}"
        );
        assert!(arena.clamp(at).distance(at) < 0.01, "{at}");
    }
}
