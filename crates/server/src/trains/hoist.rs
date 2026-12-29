//! The introduction's hoist: its lever pulled, the hooks come down for what is under them, a prop or a handcar,
//! take it and lift it; pulled back, they set it down and wind up. With nothing there, the lever springs back.
//!
//! What it holds goes with its hooks, and nothing else is asked of it: a prop a player pulls off them, or which
//! a car's mount takes, is off the hoist.

use super::{Block, Line};
use avian3d::prelude::{
    AngularVelocity, LinearVelocity, Position as BodyPosition, RigidBody, Rotation as BodyRotation,
};
use bevy::prelude::*;
use sukid_shared::arena::Arena;
use sukid_shared::introduction::{HOIST, HOIST_LEVER, Hooks, Levers, Site};
use sukid_shared::life::Life;
use sukid_shared::player;
use sukid_shared::props::{Grabbed, PropKind, PropScale};
use sukid_shared::protocol::{PlayerId, Position};
use sukid_shared::train::{self, Bolted, Car, CarKind, CarPlace, Crash, rail};

/// How fast the hooks go with a load, and without, in meters per second.
const LOADED: f32 = 0.6;
const EMPTY: f32 = 1.2;
/// How high they lift it, and how low they look for one, over the floor, in meters: a player on top of the
/// tallest thing has room under the beams.
const LIFTED: f32 = 3.3;
const LOWEST: f32 = 0.4;
/// How far from right under the beams' middle a load may lie, in meters.
const REACH: f32 = 1.3;
/// How high over its foot a load is held, in meters.
const SILL: f32 = 0.1;
/// How tall what lies on the track may be for a handcar to be set down over it, in meters.
const BELLY: f32 = 0.3;
/// How near its place a hook is there, in meters.
const THERE: f32 = 0.01;
/// How loud a load lands, as a train that hits something this fast, in meters per second.
const THUD: f32 = 1.2;

/// What the hooks hold: a prop, or a train.
#[derive(Component, Default)]
pub(crate) struct Load(Option<Entity>);

/// What the hooks can take, in the introduction's frame: where they hold it, its foot and its top.
#[derive(Clone, Copy, Debug)]
struct Hold {
    entity: Entity,
    hooks: Hooks,
    foot: f32,
    top: f32,
    is_car: bool,
}

impl Hold {
    /// A box of `size` turned by `turn`, its middle at `at`.
    fn of(entity: Entity, at: Vec3, turn: Quat, size: Vec3) -> Self {
        let mut sides = [Vec3::X, Vec3::Y, Vec3::Z].map(|axis| turn * (axis * size / 2.0));
        // Its upright side first, then the one along the track.
        sides.sort_by(|a, b| b.y.abs().total_cmp(&a.y.abs()));
        let half = sides.iter().map(|side| side.y.abs()).sum::<f32>();
        let [_, mut along, mut across] = sides.map(|side| side.xz());
        if along.x.abs() < across.x.abs() {
            (along, across) = (across, along);
        }
        let foot = at.y - half;
        Self {
            entity,
            hooks: Hooks {
                at: at.with_y(foot + SILL.min(half)),
                arms: [along * along.x.signum(), across * across.y.signum()],
            },
            foot,
            top: at.y + half,
            is_car: false,
        }
    }

    fn is_under_the_beams(&self) -> bool {
        (self.hooks.at.x - HOIST).abs() < REACH && self.hooks.at.z.abs() < REACH
    }

    /// Whether `at` is over or under it, `aside` meters around it included.
    fn covers(&self, at: Vec3, aside: f32) -> bool {
        let [along, across] = self.hooks.arms.map(Vec2::abs);
        let off = (at - self.hooks.at).xz().abs();
        off.cmplt(along + across + aside).all()
    }
}

/// A point of the world, and a turn, in the introduction's frame.
fn local(site: Site, at: Vec3, turn: Quat) -> (Vec3, Quat) {
    let back = Quat::from_rotation_y(site.yaw(0.0)).inverse();
    (back * (at - site.at(Vec3::ZERO)), back * turn)
}

/// Works the hoist, before trains move: a handcar it holds hangs where it says.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(super) fn work(
    time: Res<Time<Fixed>>,
    arena: Res<Arena>,
    line: Res<Line>,
    mut hoist: Query<(&mut Levers, &mut Hooks, &mut Load)>,
    mut props: Query<
        (
            Entity,
            (&PropKind, &PropScale),
            (&BodyPosition, &BodyRotation),
            &mut LinearVelocity,
            &mut AngularVelocity,
        ),
        (Without<Grabbed>, Without<Bolted>, Without<Car>),
    >,
    mut blocks: Query<(Entity, &mut Block)>,
    cars: Query<&CarPlace>,
    players: Query<(&Position, &Life), With<PlayerId>>,
    mut crashes: MessageWriter<Crash>,
    mut commands: Commands,
) {
    let (Some(site), Ok((mut levers, mut hooks, mut load))) =
        (arena.introduction(), hoist.single_mut())
    else {
        return;
    };
    let is_pulled = levers.is_pulled(HOIST_LEVER);
    if !is_pulled && load.0.is_none() && *hooks == Hooks::default() {
        return;
    }
    let dt = time.delta_secs();
    let mut holds: Vec<Hold> = (props.iter())
        .filter(|(_, (kind, _), (at, _), ..)| {
            let is_seated =
                |place: &CarPlace| train::is_seated(place.kind, **kind, place.to_local(at.0));
            !kind.is_fixed() && !cars.iter().any(is_seated)
        })
        .map(|(entity, (kind, scale), (at, turn), ..)| {
            let (at, turn) = local(site, at.0, turn.0);
            Hold::of(entity, at, turn, kind.definition().shape.size() * scale.0)
        })
        .collect();
    // Of trains, a handcar alone: anything else is too heavy, and in the way.
    let (mut handcars, mut others) = (Vec::new(), Vec::new());
    for (entity, block) in &blocks {
        for (_, place) in block.places(&line) {
            let layout = place.kind.layout();
            let (low, high) = match place.kind {
                CarKind::Handcar => (layout.floor() - 0.2, layout.floor()),
                _ => (0.0, layout.max.y),
            };
            let size = Vec3::new(place.kind.length(), high - low, place.kind.width());
            let middle = place.to_world(Vec3::Y * (low + high) / 2.0);
            let (at, turn) = local(site, middle, place.rotation());
            let mut hold = Hold::of(entity, at, turn, size);
            hold.is_car = true;
            let list = match block.kinds()[..] {
                [CarKind::Handcar] => {
                    // By its deck, not its couplers.
                    hold.hooks.arms = Hooks::default().arms;
                    &mut handcars
                }
                _ => &mut others,
            };
            list.push(hold);
        }
    }
    holds.extend(handcars);

    let held = (load.0).map(|load| holds.iter().copied().find(|hold| hold.entity == load));
    match held {
        // Pulled off, taken by a mount, or gone.
        Some(None) => {
            if let Some(prop) = (load.0.take()).filter(|load| !blocks.contains(*load)) {
                commands.entity(prop).try_insert(RigidBody::Dynamic);
            }
            if is_pulled {
                levers.pull(HOIST_LEVER);
            }
        }
        Some(Some(hold)) => {
            let rest: Vec<Hold> = (holds.iter().chain(&others).copied())
                .filter(|other| other.entity != hold.entity && other.foot < hold.foot)
                .filter(|other| hold.covers(other.hooks.at, REACH / 2.0))
                .collect();
            let ground = arena.ground(site.at(hold.hooks.at)) - site.at(Vec3::ZERO).y;
            let stands_on = (rest.iter()).map(|other| other.top).fold(ground, f32::max);
            let is_on_rails = !hold.is_car || rest.iter().all(|other| other.top < BELLY);
            let is_over_someone = (players.iter()).any(|(feet, life)| {
                let (feet, _) = local(site, feet.0, default());
                life.is_alive() && feet.y < hold.foot && hold.covers(feet, player::RADIUS)
            });
            let up = match is_pulled {
                true => (LIFTED - hold.hooks.at.y).clamp(0.0, LOADED * dt),
                // Not on whoever is under it.
                false if is_over_someone || !is_on_rails => 0.0,
                false => -LOADED * dt,
            };
            // Drawn under the beams' middle as it goes up.
            let aside = match is_pulled {
                true => (Vec2::new(HOIST, 0.0) - hold.hooks.at.xz()).clamp_length_max(LOADED * dt),
                false => Vec2::ZERO,
            };
            let mut landed = false;
            if let Ok((_, mut block)) = blocks.get_mut(hold.entity) {
                block.hung = (block.hung + up).max(0.0);
                let place = rail::car_place(&line, block.run.middle, CarKind::Handcar);
                let way = (place.rotation() * Vec3::X)
                    .dot(site.along(Vec3::X))
                    .signum();
                block.run.middle = rail::moved(&line, block.run.middle, aside.x * way);
                landed = !is_pulled && block.hung == 0.0;
            } else if let Ok((prop, _, _, mut linear, mut angular)) = props.get_mut(hold.entity) {
                landed = !is_pulled && hold.foot + up <= stands_on;
                let velocity = match landed {
                    true => Vec3::ZERO,
                    false => site.along(Vec3::new(aside.x, up, aside.y)) / dt,
                };
                linear.set_if_neq(LinearVelocity(velocity));
                angular.set_if_neq(AngularVelocity::ZERO);
                if landed {
                    commands.entity(prop).insert(RigidBody::Dynamic);
                }
            }
            hooks.set_if_neq(hold.hooks);
            if landed {
                load.0 = None;
                crashes.write(Crash {
                    position: site.at(hold.hooks.at),
                    speed: THUD,
                });
            }
        }
        None => {
            let is_in_the_way = others.iter().any(|car| car.covers(hooks.at, REACH));
            let found = (holds.into_iter())
                .filter(|hold| hold.is_under_the_beams() && hold.hooks.at.y < hooks.at.y + THERE)
                // What lies on a handcar goes with it.
                .max_by(|a, b| (a.is_car.cmp(&b.is_car)).then(a.top.total_cmp(&b.top)))
                .filter(|_| is_pulled);
            let goal = match (is_pulled, found) {
                (false, _) => Hooks::default(),
                (true, Some(hold)) => hold.hooks,
                (true, None) => Hooks {
                    at: Vec3::new(HOIST, LOWEST, 0.0),
                    ..default()
                },
            };
            if is_pulled && is_in_the_way {
                levers.pull(HOIST_LEVER);
            } else if hooks.at.distance(goal.at) > THERE {
                hooks.at = hooks.at.move_towards(goal.at, EMPTY * dt);
                hooks.arms = goal.arms;
            } else if !is_pulled {
                hooks.set_if_neq(goal);
            } else if let Some(hold) = found {
                load.0 = Some(hold.entity);
                if !hold.is_car {
                    commands.entity(hold.entity).insert(RigidBody::Kinematic);
                }
            } else {
                // Nothing there: it springs back.
                levers.pull(HOIST_LEVER);
            }
        }
    }
}
