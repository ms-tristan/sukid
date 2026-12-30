//! The ways on foot inside a hall (see [`sukid_shared::hall`]): round its counters, up its escalators, over its
//! bridges. In the open, creatures walk straight to what they go for; on three floors, that is under it, or into a wall.
//!
//! Nothing of it is authored: [`Paths`] is worked out from the arena when a map loads, as the points a body stands at,
//! [`CELL`] apart, on every floor, and which of their neighbours it steps to. A creature keeps its [`Route`].

use super::Me;
use bevy::math::ops;

use bevy::prelude::*;
use core::cmp::Reverse;
use std::collections::BinaryHeap;
use sukid_shared::arena::Arena;
use sukid_shared::city::rng::Rng;
use sukid_shared::map::Map;
use sukid_shared::player;
use sukid_shared::terrain::Hole;

/// How far apart the points of a floor are, in meters: too near for a body to have a railing between two of them.
const CELL: f32 = 0.5;
/// How much lower than a floor the next one under it is looked for, in meters.
const UNDER: f32 = 0.3;
/// The steepest step from a point to the next one, in meters, and the highest on the way: a tread, not a table.
const RISE: f32 = 0.5;
const TREAD: f32 = 0.2;
/// How far around who isn't at a point (on a counter, against a wall) the nearest is looked for, in cells, and how much
/// lower or higher, in meters.
const AROUND: i32 = 3;
const LEVEL: f32 = 1.4;
/// How often a route is looked for again, in seconds, and at once if who it leads to went this far from its end, in
/// meters, though never more often than that.
const AGAIN: f32 = 1.0;
const MOVED: f32 = 1.5;
const AT_MOST: f32 = 0.25;
/// How near a point of its route a creature goes on to the next one, in meters.
const REACHED: f32 = 0.4;

/// The points of every hall of the arena, in its order.
#[derive(Resource, Debug, Default)]
pub(crate) struct Paths(Vec<Floors>);

#[derive(Debug)]
struct Floors {
    room: Hole,
    /// How many cells it has, along its `x` and its `z`.
    size: IVec2,
    /// Where a body stands in each cell, the highest first, by its first point: one more than there are cells.
    first: Vec<u32>,
    points: Vec<Vec3>,
    /// The points a step away from each: none from what isn't walked to, the top of a cupboard, a ledge of the roof.
    steps: Vec<Vec<u32>>,
}

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Paths>();
    // With the map alone: the arena changes with every pane that breaks.
    app.add_systems(
        FixedPreUpdate,
        (|arena: Res<Arena>, mut paths: ResMut<Paths>| *paths = Paths::of(&arena))
            .run_if(resource_exists_and_changed::<Map>),
    );
}

impl Paths {
    pub fn of(arena: &Arena) -> Self {
        Self(
            (arena.halls().iter())
                .map(|hall| Floors::of(arena, hall.room))
                .collect(),
        )
    }

    fn floors(&self, p: Vec3) -> Option<&Floors> {
        self.0.iter().find(|floors| floors.room.contains(p))
    }

    /// The way from `from` to `to` in the hall both are in, or as near as anyone gets on foot, the last point first.
    /// `None` out of a hall.
    fn find(&self, from: Vec3, to: Vec3) -> Option<Vec<Vec3>> {
        let floors = self
            .floors(from)
            .filter(|floors| floors.room.contains(to))?;
        floors.find(from, to)
    }

    /// Somewhere anyone could walk to, in the hall `from` is in.
    pub fn somewhere(&self, from: Vec3, rng: &mut Rng) -> Option<Vec3> {
        let floors = self.floors(from)?;
        let count = floors.points.len();
        let first = if count > 0 { rng.pick(count) } else { 0 };
        let place = (first..count)
            .chain(0..first)
            .find(|&point| !floors.steps[point].is_empty())?;
        Some(floors.points[place])
    }
}

impl Floors {
    fn of(arena: &Arena, room: Hole) -> Self {
        let size = (room.half.xz() * 2.0 / CELL).as_ivec2();
        let mut floors = Self {
            room,
            size,
            first: vec![0],
            points: Vec::new(),
            steps: Vec::new(),
        };
        for cell in 0..size.x * size.y {
            let at = floors.at(IVec2::new(cell % size.x, cell / size.x));
            let (mut y, bottom) = (room.center.y + room.half.y, room.bottom());
            while y > bottom {
                let feet = at.with_y(arena.ground(at.with_y(y)));
                let stands = feet.y >= bottom
                    && arena.has_room(feet, player::HEIGHT)
                    && arena.clamp(feet).distance_squared(feet) < 1e-6;
                if stands {
                    floors.points.push(feet);
                }
                // Inside something, the ground is its top, over where it was looked for.
                y = feet.y.min(y) - UNDER;
            }
            floors.first.push(floors.points.len() as u32);
        }
        floors.steps = (0..floors.points.len())
            .map(|from| floors.steps_from(arena, from))
            .collect();
        floors.keep_the_largest();
        floors
    }

    /// Forgets the steps of all that isn't joined to most of the hall.
    fn keep_the_largest(&mut self) {
        let mut of = vec![usize::MAX; self.points.len()];
        let mut sizes = Vec::new();
        for first in 0..self.points.len() {
            if of[first] != usize::MAX {
                continue;
            }
            let island = sizes.len();
            of[first] = island;
            let mut joined = vec![first];
            let mut seen = 0;
            while let Some(&point) = joined.get(seen) {
                seen += 1;
                for &next in &self.steps[point] {
                    let next = next as usize;
                    if of[next] == usize::MAX {
                        of[next] = island;
                        joined.push(next);
                    }
                }
            }
            sizes.push(seen);
        }
        let largest = (0..sizes.len()).max_by_key(|&island| sizes[island]);
        for (steps, island) in self.steps.iter_mut().zip(of) {
            if Some(island) != largest {
                steps.clear();
            }
        }
    }

    /// The middle of a cell.
    fn at(&self, cell: IVec2) -> Vec3 {
        let flat = (cell.as_vec2() + 0.5) * CELL - self.room.half.xz();
        self.room.world(Vec3::new(flat.x, 0.0, flat.y))
    }

    fn cell(&self, p: Vec3) -> IVec2 {
        let flat = (self.room.local(p).xz() + self.room.half.xz()) / CELL;
        flat.floor().as_ivec2()
    }

    fn in_cell(&self, cell: IVec2) -> core::ops::Range<usize> {
        if cell.cmplt(IVec2::ZERO).any() || cell.cmpge(self.size).any() {
            return 0..0;
        }
        let cell = (cell.y * self.size.x + cell.x) as usize;
        self.first[cell] as usize..self.first[cell + 1] as usize
    }

    fn steps_from(&self, arena: &Arena, from: usize) -> Vec<u32> {
        let a = self.points[from];
        let cell = self.cell(a);
        let around = (-1..=1).flat_map(|x| (-1..=1).map(move |y| IVec2::new(x, y)));
        around
            .filter(|&step| step != IVec2::ZERO)
            .flat_map(|step| self.in_cell(cell + step))
            .filter(|&to| {
                let b = self.points[to];
                let level = |t: f32| arena.ground(a.lerp(b, t) + Vec3::Y * 0.1);
                let mut last = a.y;
                ops::abs(b.y - a.y) < 0.02
                    || ops::abs(b.y - a.y) < RISE
                        && [0.25, 0.5, 0.75, 1.0].into_iter().all(|t| {
                            let next = level(t);
                            let steps = ops::abs(next - last) < TREAD;
                            last = next;
                            steps
                        })
            })
            .map(|to| to as u32)
            .collect()
    }

    /// The point nearest `p`, on its floor.
    fn nearest(&self, p: Vec3) -> Option<usize> {
        let cell = self.cell(p);
        let around = (-AROUND..=AROUND)
            .flat_map(|x| (-AROUND..=AROUND).map(move |y| cell + IVec2::new(x, y)));
        let away = |&point: &usize| {
            let offset = self.points[point] - p;
            offset.xz().length() + ops::abs(offset.y)
        };
        around
            .flat_map(|cell| self.in_cell(cell))
            .filter(|&point| ops::abs(self.points[point].y - p.y) < LEVEL)
            .filter(|&point| !self.steps[point].is_empty())
            .min_by(|a, b| away(a).total_cmp(&away(b)))
    }

    fn find(&self, from: Vec3, to: Vec3) -> Option<Vec<Vec3>> {
        let (start, end) = (self.nearest(from)?, self.nearest(to)?);
        let goal = self.points[end];
        // In millimeters, for what the heap orders.
        let length = |a: Vec3, b: Vec3| (a.distance(b) * 1000.0) as u32;
        let mut best = vec![(u32::MAX, u32::MAX); self.points.len()];
        let mut open = BinaryHeap::new();
        best[start] = (0, start as u32);
        open.push(Reverse((length(self.points[start], goal), start)));
        let mut reached = start;
        while let Some(Reverse((through, point))) = open.pop() {
            let at = self.points[point];
            let so_far = best[point].0;
            if through > so_far + length(at, goal) {
                continue; // A shorter way there was found since.
            }
            if at.distance_squared(goal) < self.points[reached].distance_squared(goal) {
                reached = point;
            }
            if point == end {
                break;
            }
            for &next in &self.steps[point] {
                let next = next as usize;
                let there = so_far + length(at, self.points[next]);
                if there < best[next].0 {
                    best[next] = (there, point as u32);
                    open.push(Reverse((there + length(self.points[next], goal), next)));
                }
            }
        }
        // Back from there, by the corners alone.
        let mut trail = vec![reached];
        while let Some(&last) = trail.last()
            && last != start
        {
            trail.push(best[last].1 as usize);
        }
        let mut corners = vec![if reached == end {
            to
        } else {
            self.points[reached]
        }];
        let mut from = 0;
        while from + 1 < trail.len() {
            let sees = |&next: &usize| self.is_straight(trail[from], trail[next]);
            let next = (from + 2..trail.len()).take_while(sees).last();
            from = next.unwrap_or(from + 1);
            corners.push(self.points[trail[from]]);
        }
        // Where it stands already.
        corners.pop();
        if corners.is_empty() {
            corners.push(to);
        }
        Some(corners)
    }

    /// Whether a body walks straight from a point to another, stepping from one to the next all along.
    fn is_straight(&self, from: usize, to: usize) -> bool {
        let (a, b) = (self.points[from], self.points[to]);
        let pieces = (a.xz().distance(b.xz()) / (CELL * 0.5)).ceil().max(1.0);
        let mut y = a.y;
        (1..=pieces as u32).all(|piece| {
            let at = a.lerp(b, piece as f32 / pieces);
            let on = self
                .in_cell(self.cell(at))
                .map(|point| self.points[point].y)
                .find(|height| ops::abs(height - y) < RISE);
            if let Some(height) = on {
                y = height;
            }
            on.is_some() && ops::abs(y - at.y) < RISE
        })
    }
}

/// The way a creature follows, looked for again now and then.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Route {
    /// The last point first.
    points: Vec<Vec3>,
    to: Vec3,
    age: f32,
}

impl Route {
    /// Where to walk to now to get to `to`: there, out of a hall.
    pub fn towards(&mut self, me: &Me, to: Vec3) -> Vec3 {
        self.age += me.dt;
        let moved = self.to.distance_squared(to) > MOVED * MOVED && self.age > AT_MOST;
        if self.points.is_empty() || moved || self.age > AGAIN {
            self.points = me.paths.find(me.feet, to).unwrap_or_default();
            (self.to, self.age) = (to, 0.0);
        }
        let there = |point: &Vec3| {
            point.xz().distance(me.feet.xz()) < REACHED && ops::abs(point.y - me.feet.y) < LEVEL
        };
        if self.points.len() > 1 && self.points.last().is_some_and(there) {
            self.points.pop();
        }
        match self.points[..] {
            // Straight at who it is after, who moves.
            [] | [_] if self.to.distance_squared(to) < MOVED * MOVED => self
                .points
                .first()
                .copied()
                .filter(|end| *end != self.to)
                .unwrap_or(to),
            [] => to,
            [.., next] => next,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Goal;
    use super::super::locomotion::shamble;
    use super::*;
    use sukid_shared::pack::MapPack;
    use sukid_shared::player::PlayerState;
    use sukid_shared::protocol::Position;

    /// From the metro's stairs to the booth, over everything, and back down; and from anywhere to anywhere.
    #[test]
    fn a_store_is_walked_from_its_doors_to_its_top() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../shared/maps/mall.sukmap");
        let arena = Arena::new(&MapPack::load(path.as_ref()).unwrap().map);
        let started = std::time::Instant::now();
        let paths = Paths::of(&arena);
        let floors = &paths.0[0];
        let walked = |floor: f32| {
            let level = 4.0 + floor * sukid_shared::city::FIXTURE_SCALE;
            let on = |point: &usize| ops::abs(floors.points[*point].y - level) < 0.1;
            (0..floors.points.len())
                .filter(|&point| !floors.steps[point].is_empty())
                .filter(on)
                .count()
        };
        let walked = [0.15, 4.9, 9.65].map(walked);
        println!("{:?}, {walked:?} points", started.elapsed());
        assert!(walked.iter().all(|&points| points > 1500), "{walked:?}");
        let s = sukid_shared::city::FIXTURE_SCALE;
        let entry = Vec3::new(-19.0 * s, 4.2, 0.0);
        let booth = Vec3::new(27.5 * s, 4.0 + 9.65 * s, 1.0);
        let mut rng = Rng::new(3);
        let mut ways = vec![(entry, booth), (booth, entry)];
        let mut pick = || paths.somewhere(entry, &mut rng).unwrap();
        ways.extend((0..12).map(|_| (pick(), pick())));
        for (from, to) in ways {
            let mut route = Route::default();
            let mut me = Me {
                paths: &paths,
                ..Me::at(&arena, from)
            };
            let mut state = PlayerState {
                position: Position(from),
                ..default()
            };
            let seconds = (0..120 * 64).find(|_| {
                let goal = Goal::Walk {
                    to: route.towards(&me, to),
                    speed: 4.0,
                };
                (state, me.blocked) =
                    shamble(state, goal, false, &arena, core::iter::empty(), me.dt);
                me.feet = state.position.0;
                me.feet.distance(to) < 0.8
            });
            assert!(seconds.is_some(), "{from} to {to}: stuck at {}", me.feet);
        }
    }
}
