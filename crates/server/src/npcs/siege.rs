//! What a zombie does to a train its prey is shut in: it comes up to the car's side, beats on the
//! windows, and after a while goes and beats a little further. The glass holds: only who stands right
//! behind it is within its reach (see [`super::zombie`]). Through a window that is broken already, it
//! climbs in.

use super::senses::Crowd;
use super::{Goal, Intent, Me};
use bevy::math::ops;
use bevy::prelude::*;
use sukid_shared::city::rng::Rng;
use sukid_shared::city::tunnel::car;
use sukid_shared::npc::Activity;
use sukid_shared::player;
use sukid_shared::train::Block;

/// How far from the car's side it stands to beat on it, in meters, from its middle.
const STANDS: f32 = player::RADIUS + 0.06;
/// How near the car it must be, on about the same level as its floor: its windows are out of reach from
/// the track.
const NEAR: f32 = 5.0;
const LEVEL: f32 = 0.5;
/// How far from its prey, along the car, it goes and beats: several of them spread out.
const SPREAD: f32 = 2.6;
const ELBOW_ROOM: f32 = 0.8;
/// How far it is from there once it is there, in meters, and still is.
const ARRIVED: f32 = 0.25;
const LEFT: f32 = 1.5;
/// How long it beats at the same place, in seconds.
const BOUT: (f32, f32) = (3.0, 6.0);

/// How far aside of its way through a window it may be to go in, in meters.
const ASIDE: f32 = 0.1;

/// Where it goes to get in the car `prey` is shut in: before the nearest broken window on its side, one with
/// nothing mounted behind it if it can, then through it. `None` if there's none, or once it's in.
pub(super) fn way_in(me: &Me, crowd: &Crowd, prey: Vec3) -> Option<Vec3> {
    let (car, doors) = crowd.shelter(me.feet, prey)?;
    let feet = car.to_local(me.feet);
    let side = feet.z.signum();
    let layout = car.kind.layout();
    let panes = layout.panes.iter().enumerate();
    // A charger or an engine fills the window it stands behind.
    let is_filled = |pane: &Block| {
        (layout.mounts.iter()).any(|mount| {
            let apart = ops::abs(mount.center.x - pane.center.x);
            mount.center.z * side > 0.0 && apart < (mount.size.x + pane.size.x) / 2.0
        })
    };
    let window = panes
        .filter(|(index, pane)| doors.broken & (1 << index) != 0 && pane.center.z * side > 0.0)
        .map(|(_, pane)| pane)
        .min_by(|a, b| {
            let away = |x: f32| ops::abs(x - feet.x);
            (is_filled(a).cmp(&is_filled(b))).then(away(a.center.x).total_cmp(&away(b.center.x)))
        })?;
    let over_floor = feet.y - car::FLOOR;
    let sill = window.center.y - window.size.y / 2.0 - car::FLOOR;
    let inside = over_floor < LEVEL && ops::abs(feet.z) < layout.inside.1.z;
    if inside || !(-LEVEL..sill + LEVEL).contains(&over_floor) {
        return None;
    }
    let room = window.size.x / 2.0 - player::RADIUS - ASIDE;
    let x = (feet.x).clamp(window.center.x - room, window.center.x + room);
    let z = if ops::abs(feet.x - x) < ASIDE {
        0.0
    } else {
        side * (car::WIDTH / 2.0 + STANDS)
    };
    Some(car.to_world(Vec3::new(x, feet.y, z)))
}

/// Where it beats, if it does.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Siege(Option<Place>);

#[derive(Clone, Debug, PartialEq)]
struct Place {
    /// How far from its prey, along the car, in meters.
    along: f32,
    /// How long it still beats there, in seconds.
    left: f32,
    there: bool,
}

impl Siege {
    /// Beats on the car `prey` is shut in, or walks up to it at `speed`. `None` if it isn't in one, if
    /// the zombie isn't beside it yet, or is in it too, or if it can strike it from there, `reach`
    /// meters away.
    pub fn go_on(
        &mut self,
        me: &Me,
        crowd: &Crowd,
        prey: Vec3,
        (speed, reach): (f32, f32),
        rng: &mut Rng,
    ) -> Option<Intent> {
        let place = self.0.take();
        let (shelter, _) = crowd.shelter(me.feet, prey)?;
        let (feet, prey) = (shelter.to_local(me.feet), shelter.to_local(prey));
        let side = feet.z.signum();
        let wall = car::WIDTH / 2.0;
        let beside = side * (wall + STANDS);
        if !(shelter.kind.layout().inside.1.z..wall + NEAR).contains(&ops::abs(feet.z))
            || ops::abs(feet.y - car::FLOOR) > LEVEL
            || ops::abs(beside - prey.z) < reach
        {
            return None;
        }
        let half = shelter.kind.length() / 2.0 - 1.0;
        let goes = |along: f32| Vec3::new((prey.x + along).clamp(-half, half), feet.y, beside);
        let mut place = place.unwrap_or_else(|| {
            let mut along = rng.range(-SPREAD, SPREAD);
            // Where nobody is, if it finds one soon.
            for _ in 0..4 {
                let at = shelter.to_world(goes(along));
                if crowd.around(me.entity, at, ELBOW_ROOM).next().is_none() {
                    break;
                }
                along = rng.range(-SPREAD, SPREAD);
            }
            Place {
                along,
                left: rng.range(BOUT.0, BOUT.1),
                there: false,
            }
        });
        let goes = goes(place.along);
        let away = goes.distance(feet);
        place.there = away < if place.there { LEFT } else { ARRIVED };
        if !place.there {
            // Something in the way: it tries another place.
            if !me.blocked {
                self.0 = Some(place);
            }
            let to = shelter.to_world(goes);
            return Some(Intent::new(Activity::Walk, Goal::Walk { to, speed }));
        }
        place.left -= me.dt;
        if place.left > 0.0 {
            self.0 = Some(place);
        }
        let window = Vec3::new(feet.x, feet.y + player::HEIGHT * 0.85, side * wall);
        let faced = Goal::Face(shelter.to_world(window));
        Some(Intent::new(Activity::Pound, faced))
    }
}

#[cfg(test)]
mod tests {
    use super::super::senses::{Creature, What};
    use super::*;
    use sukid_shared::arena::Arena;
    use sukid_shared::map::Map;
    use sukid_shared::train::{CarDoors, CarPlace};

    const DT: f32 = 1.0 / 64.0;
    const SPEED: f32 = 3.0;
    const REACH: f32 = 1.1;

    fn standing(arena: &Arena, feet: Vec3) -> Me<'_> {
        Me {
            dt: DT,
            ..Me::at(arena, feet)
        }
    }

    /// What a zombie starting at `from`, in the car's frame, does for ten seconds: how long it beat, and
    /// where, in the same frame.
    fn besieged(place: CarPlace, doors: CarDoors, from: Vec3, prey: Vec3) -> (f32, Vec<Vec3>) {
        let arena = Arena::new(&Map::empty(Vec2::splat(200.0)));
        let prey = Creature {
            entity: Entity::from_raw_u32(2).unwrap(),
            feet: place.to_world(prey),
            velocity: Vec3::ZERO,
            what: What::Player,
            low: false,
            spared: false,
            flat: false,
            quiet: false,
        };
        let crowd = Crowd::of([prey]).with_car(place, doors);
        let mut me = standing(&arena, place.to_world(from));
        let (mut siege, mut rng) = (Siege::default(), Rng::new(4));
        let (mut beaten, mut places) = (0.0, Vec::new());
        for _ in 0..640 {
            let intent = siege.go_on(&me, &crowd, prey.feet, (SPEED, REACH), &mut rng);
            match intent {
                Some(intent) if intent.activity == Activity::Pound => {
                    beaten += DT;
                    places.push(place.to_local(me.feet));
                }
                Some(Intent {
                    goal: Goal::Walk { to, speed },
                    ..
                }) => me.feet = me.feet.move_towards(to, speed * DT),
                _ => {}
            }
        }
        (beaten, places)
    }

    #[test]
    fn a_zombie_beats_on_the_side_of_the_car_its_prey_is_shut_in_here_and_there() {
        let place = CarPlace {
            position: Vec3::new(20.0, 0.2, -7.0),
            yaw: 0.6,
            speed: 0.0,
            ..default()
        };
        let inside = Vec3::new(2.0, car::FLOOR, 0.0);
        let platform = Vec3::new(-1.0, car::FLOOR, 4.0);
        let (beaten, places) = besieged(place, CarDoors::default(), platform, inside);
        assert!(beaten > 5.0, "{beaten} s");
        let close = car::WIDTH / 2.0..car::WIDTH / 2.0 + 0.8;
        assert!(places.iter().all(|at| close.contains(&at.z)), "{places:?}");
        let moved = places[0].distance(*places.last().unwrap());
        assert!(moved > 0.5, "always at the same place");

        // Not a car that runs, nor one it can walk into, nor who it can strike, nor from the track.
        let none = |place, doors, from, prey| besieged(place, doors, from, prey).0 == 0.0;
        let shut = CarDoors::default();
        let running = CarPlace {
            speed: 3.0,
            ..place
        };
        assert!(none(running, shut, platform, inside));
        assert!(none(place, CarDoors::sides([0.0, 1.0]), platform, inside));
        assert!(none(place, shut, platform, inside + Vec3::Z * 1.1));
        assert!(none(place, shut, platform.with_y(0.0), inside));
        // The doors open on the other side, across the track, are no way in.
        assert!(!none(place, CarDoors::sides([1.0, 0.0]), platform, inside));
        // Shut in with it, a zombie doesn't go and beat on the wall.
        assert!(none(place, shut, inside - Vec3::X * 6.0, inside));
    }

    #[test]
    fn a_zombie_goes_in_by_a_window_the_charger_does_not_stand_behind() {
        let arena = Arena::new(&Map::empty(Vec2::splat(200.0)));
        let place = CarPlace::default();
        let prey = Creature {
            entity: Entity::from_raw_u32(2).unwrap(),
            feet: place.to_world(Vec3::Y * car::FLOOR),
            velocity: Vec3::ZERO,
            what: What::Player,
            low: false,
            spared: false,
            flat: false,
            quiet: false,
        };
        // On the platform, before the window at the charger's end.
        let me = standing(&arena, place.to_world(Vec3::new(8.3, car::FLOOR, 2.5)));
        let goes_to = |broken| {
            let doors = CarDoors {
                broken,
                ..default()
            };
            let crowd = Crowd::of([prey]).with_car(place, doors);
            way_in(&me, &crowd, prey.feet).map(|to| place.to_local(to).x)
        };
        let panes = &place.kind.layout().panes;
        let at = |x: f32| {
            let is_there = |pane: &Block| pane.center.z > 0.0 && ops::abs(pane.center.x - x) < 0.1;
            1 << panes.iter().position(is_there).unwrap()
        };
        assert_eq!(goes_to(0), None);
        let clear = goes_to(at(8.085) | at(4.08)).unwrap();
        assert!(ops::abs(clear - 4.08) < 1.0, "{clear}");
        // With no other, it tries that one: nothing may stand there.
        assert!(goes_to(at(8.085)).unwrap() > 7.0);
    }
}
