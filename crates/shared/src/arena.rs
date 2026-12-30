//! The play area of the [`Map`]: its city (see [`crate::city`]) and its limits.
//!
//! The [`Arena`] turns the city's colliders into movement rules: players are pushed out of
//! obstacles, and stand on the highest one under their feet (the raised square, a floor), or on
//! the ground, which follows the map's [`Terrain`] if it has one. It must stay deterministic, like
//! [`crate::player`].
//!
//! They're also turned into a single collision [`Arena::collider`], which stops props, aims and
//! shots.

use crate::city::{self, Solid, turn_by};
use crate::doors::Doorway;
use crate::gate;
use crate::glass::{self, BrokenPanes, Pane, Window};
use crate::hall::Hall;
use crate::introduction::Site;
use crate::map::Map;
use crate::obstacles::{CONTACT_MARGIN, PIERCED};
use crate::player;
use crate::pose::Pose;
use crate::relief::{Patch, Relief};
use crate::terrain::{Hole, Terrain};
use crate::train::Switch;
use crate::train::rail::{self, RailPlace, Track};
use avian3d::prelude::Collider;
use bevy::ecs::resource::Resource;
use bevy::math::{Quat, Vec2, Vec3, Vec3Swizzles};

/// Height of the obstacles standing on the ground: nobody jumps over them.
const OBSTACLE_HEIGHT: f32 = 6.0;

/// How far below an obstacle's top a player still gets onto it, in meters: enough to walk up a
/// curb or land after more than a tick of falling at full speed, too little to climb anything. And
/// onto the steepest stairs' slope (`arch.stairs`: Kedrovy's emergency stair starts 0.257 m up).
const STEP_UP: f32 = 0.25;
/// How far a running player goes in a tick, in meters: onto a slope, it also gets as high as the
/// slope rises over that, which the slope's foot stood in for a stair's first steps (the steepest
/// flights' start a step up, see `arch.stairs`).
const STRIDE: f32 = player::RUN_SPEED / crate::config::TICK_RATE_HZ as f32;

/// How high the obstacles standing on the ground stop props, in meters: higher than anyone throws
/// one, as it would be lost on top.
const BARRIER_HEIGHT: f32 = 40.0;

/// How thick the ground and the limits of the city are, in meters: enough to let nothing through.
const BARRIER_THICKNESS: f32 = 10.0;
/// How far below the terrain a point must be to be down in a tunnel module under it, rather than
/// on the ground over it: more than a body sinks into a slope in a tick, less than a station's
/// passage is under the ground until its opening.
const UNDER: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Footprint {
    /// `half` is the half size on the ground plane (x, z).
    Box {
        center: Vec2,
        half: Vec2,
        /// Turned around the vertical axis by this many radians (see [`turn_by`]).
        yaw: f32,
    },
    Cylinder {
        center: Vec2,
        radius: f32,
    },
}

/// A city collider, as a footprint between the ground and its top, flat or sloping.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Obstacle {
    footprint: Footprint,
    bottom: f32,
    /// The height of the top above the middle of the footprint.
    top: f32,
    /// How much the top rises per meter on the ground plane (zero when it's flat).
    gradient: Vec2,
    /// Whether the underside slopes with the top (a flight of stairs), or is flat.
    sloped_bottom: bool,
}

impl From<Solid> for Obstacle {
    fn from(solid: Solid) -> Self {
        let flat = |footprint, bottom, top| Self {
            footprint,
            bottom,
            top,
            gradient: Vec2::ZERO,
            sloped_bottom: false,
        };
        match solid {
            Solid::Box {
                center,
                half,
                base,
                yaw,
                float,
            } => flat(
                Footprint::Box { center, half, yaw },
                float,
                base + OBSTACLE_HEIGHT,
            ),
            Solid::Cylinder {
                center,
                radius,
                base,
                float,
            } => flat(
                Footprint::Cylinder { center, radius },
                float,
                base + OBSTACLE_HEIGHT,
            ),
            Solid::Block { center, size, yaw } => flat(
                Footprint::Box {
                    center: Vec2::new(center.x, center.z),
                    half: Vec2::new(size.x, size.z) / 2.0,
                    yaw,
                },
                center.y - size.y / 2.0,
                center.y + size.y / 2.0,
            ),
            Solid::Ramp {
                center,
                half,
                low,
                high,
                rises,
                base,
                float,
            } => Self {
                footprint: Footprint::Box {
                    center,
                    half,
                    yaw: 0.0,
                },
                bottom: float,
                top: base + (low + high) / 2.0,
                gradient: rises * (high - low) / (2.0 * half.dot(rises.abs())),
                sloped_bottom: false,
            },
            Solid::Slope {
                center,
                half,
                yaw,
                rise,
                thickness,
            } => Self {
                footprint: Footprint::Box {
                    center: Vec2::new(center.x, center.z),
                    half,
                    yaw,
                },
                bottom: center.y - thickness / 2.0,
                top: center.y + thickness / 2.0,
                gradient: turn_by(Vec2::new(rise / (2.0 * half.x), 0.0), yaw),
                sloped_bottom: true,
            },
        }
    }
}

impl Footprint {
    fn center(&self) -> Vec2 {
        match *self {
            Footprint::Box { center, .. } | Footprint::Cylinder { center, .. } => center,
        }
    }

    /// The point of the footprint closest to `p`.
    fn closest(&self, p: Vec2) -> Vec2 {
        match *self {
            Footprint::Box { center, half, yaw } => {
                center + turn_by(turn_by(p - center, -yaw).clamp(-half, half), yaw)
            }
            Footprint::Cylinder { center, radius } => {
                center + (p - center).clamp_length_max(radius)
            }
        }
    }
}

impl Obstacle {
    /// The height of its top over the point of its footprint closest to `p`.
    fn top_at(&self, p: Vec2) -> f32 {
        let footprint = &self.footprint;
        self.top + self.gradient.dot(footprint.closest(p) - footprint.center())
    }

    /// The height of its underside over the point of its footprint closest to `p`.
    fn bottom_at(&self, p: Vec2) -> f32 {
        if self.sloped_bottom {
            let footprint = &self.footprint;
            self.bottom + self.gradient.dot(footprint.closest(p) - footprint.center())
        } else {
            self.bottom
        }
    }

    /// Which way its top faces.
    fn normal(&self) -> Vec3 {
        Vec3::new(-self.gradient.x, 1.0, -self.gradient.y).normalize()
    }

    /// Whether feet at `y` over `p` are high enough to stand on it rather than bump into it.
    fn is_below(&self, p: Vec2, y: f32) -> bool {
        y > self.top_at(p) - STEP_UP - self.gradient.length() * STRIDE
    }

    /// Whether a body `height` tall with its feet at `y` over `p` bumps into it.
    fn blocks(&self, p: Vec2, y: f32, height: f32) -> bool {
        !self.is_below(p, y) && y + height > self.bottom_at(p)
    }

    /// How far `p` is from its footprint on the ground plane: 0 on it.
    fn distance(&self, p: Vec2) -> f32 {
        self.footprint.closest(p).distance(p)
    }

    /// The box around its footprint on the ground plane.
    fn bounds(&self) -> (Vec2, Vec2) {
        match self.footprint {
            Footprint::Box { center, half, yaw } => {
                let (sin, cos) = (yaw.sin().abs(), yaw.cos().abs());
                let extent = Vec2::new(half.x * cos + half.y * sin, half.x * sin + half.y * cos);
                (center - extent, center + extent)
            }
            Footprint::Cylinder { center, radius } => {
                (center - Vec2::splat(radius), center + Vec2::splat(radius))
            }
        }
    }

    /// Whether the point `p` is on its footprint.
    fn contains(&self, p: Vec2) -> bool {
        match self.footprint {
            Footprint::Box { center, half, yaw } => {
                turn_by(p - center, -yaw).abs().cmple(half).all()
            }
            Footprint::Cylinder { center, radius } => p.distance(center) <= radius,
        }
    }

    /// Pushes a circle of `radius` at `p` out of its footprint.
    fn push_out(&self, p: Vec2, radius: f32) -> Vec2 {
        match self.footprint {
            Footprint::Cylinder { center, radius: r } => {
                let offset = p - center;
                let min = r + radius;
                let distance = offset.length();
                if distance >= min {
                    p
                } else if distance > 1e-6 {
                    center + offset / distance * min
                } else {
                    center + Vec2::new(min, 0.0)
                }
            }
            Footprint::Box { center, half, yaw } => {
                // In the box's own axes, where it is aligned.
                let offset = turn_by(p - center, -yaw);
                let closest = offset.clamp(-half, half);
                let outside = offset - closest;
                let distance = outside.length();
                let pushed = if distance >= radius {
                    return p;
                } else if distance > 1e-6 {
                    closest + outside / distance * radius
                } else {
                    // The center is inside the box: leave by the nearest side.
                    let depth = half - offset.abs();
                    if depth.x < depth.y {
                        Vec2::new(offset.x.signum() * (half.x + radius), offset.y)
                    } else {
                        Vec2::new(offset.x, offset.y.signum() * (half.y + radius))
                    }
                };
                center + turn_by(pushed, yaw)
            }
        }
    }
}

/// The world of a [`Map`], as the rules see it: what stops and carries players, props and shots.
/// Built from the map (see [`crate::map::LoadMap`]), the same on every machine.
#[derive(Resource)]
pub struct Arena {
    /// What stops bodies: the city's colliders, its windows, and its clips.
    obstacles: Vec<Obstacle>,
    /// Where the windows start among the obstacles, then the clips.
    first_window: u32,
    first_clip: u32,
    /// The obstacles near each place, for queries to only look at those.
    grid: Grid,
    collider: Collider,
    /// The relief of the ground: a shape of its own, as a compound can't hold a mesh.
    relief: Option<Collider>,
    perches: Vec<Vec3>,
    spawns: Vec<Pose>,
    half_extent: Vec2,
    /// The relief of the ground, if the map has one: flat at height 0 otherwise.
    terrain: Option<Terrain>,
    /// The towns' terrains laid over it.
    patches: Vec<Patch>,
    doors: Vec<Doorway>,
    /// The waters that drown (see [`city::Water`]).
    waters: Vec<city::Water>,
    /// The panes of glass, which break (see [`crate::glass`]).
    panes: Vec<Pane>,
    /// The windows cut in the walls, and which panes are broken now (see [`Arena::set_broken`]).
    windows: Vec<Window>,
    broken: BrokenPanes,
    /// The paths trains follow.
    rails: Track,
    portals: Vec<city::tunnel::Portal>,
    /// The trains the map stands on its rails: each one's middle on the track, and its cars.
    trains: Vec<city::StandingTrain>,
    /// The middles of the stations' platforms on the track, where trains stop.
    stops: Vec<RailPlace>,
    /// The tunnel modules: under the terrain, the ground of the surface, what is down in one
    /// stands on its floors (see [`Arena::is_underground`]).
    modules: Vec<city::Module>,
    /// Where the ground is open, over the modules' stairs (see [`city::openings`]).
    holes: Vec<Hole>,
    halls: Vec<Hall>,
}

// A thousand obstacles say nothing: what tells arenas apart.
impl core::fmt::Debug for Arena {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Arena")
            .field("obstacles", &self.obstacles.len())
            .field("half_extent", &self.half_extent)
            .finish_non_exhaustive()
    }
}

impl Arena {
    pub fn new(map: &Map) -> Self {
        let city::Frame {
            mut solids,
            clips,
            perches,
            doors,
            waters,
            panes,
            rails,
            portals,
            trains,
            stops,
        } = city::frame(map);
        // Nobody appears under the ground.
        let spawns = map
            .spawns
            .iter()
            .map(|&spawn| {
                let floor = map
                    .relief()
                    .height_at(spawn.ground_position())
                    .unwrap_or(0.0);
                Pose {
                    position: spawn.position.with_y(spawn.position.y.max(floor)),
                    ..spawn
                }
            })
            .collect();
        let rails = Track::new(rails);
        solids.extend(rails.switches().iter().map(Switch::solid));
        let windows = glass::cut_windows(&mut solids, &panes);
        let glazing = windows.iter().map(|window| {
            Obstacle::from(Solid::Block {
                center: window.center,
                size: window.size,
                yaw: window.yaw,
            })
        });
        let obstacles: Vec<Obstacle> = (solids.iter().map(|&s| s.into()))
            .chain(glazing)
            .chain(clips.iter().map(|&s| s.into()))
            .collect();
        let modules: Vec<city::Module> = map
            .elements
            .iter()
            .filter_map(|element| match element {
                city::Element::Module(module) => Some(*module),
                _ => None,
            })
            .collect();
        // A train far from any rail stands nowhere (the editor says so).
        let handcar = Site::among(modules.iter().copied()).map(|site| site.handcar());
        let trains = (trains.iter().chain(&handcar))
            .filter_map(|train| {
                Some(city::StandingTrain {
                    middle: rail::snap(&rails, train.point(), rail::REACH)?,
                    cars: train.cars,
                    kind: train.kind,
                    dead: train.dead,
                })
            })
            .collect();
        let stops = stops
            .iter()
            .filter_map(|&at| rail::snap(&rails, at, rail::REACH))
            .collect();
        let holes = city::openings(map);
        // The flat ground props fall on at worst is under all of it.
        let lowest = modules
            .iter()
            .map(city::Module::bottom)
            .chain(holes.iter().map(Hole::bottom))
            .fold(0.0, f32::min);
        Self {
            grid: Grid::new(&obstacles, map.half_extent),
            first_window: solids.len() as u32,
            first_clip: (solids.len() + windows.len()) as u32,
            obstacles,
            collider: collider(&solids, map.half_extent, lowest),
            relief: (!map.relief().is_flat()).then(|| {
                let (vertices, triangles) = map.relief().mesh(&holes);
                Collider::trimesh(vertices, triangles)
            }),
            perches,
            spawns,
            half_extent: map.half_extent,
            terrain: map.terrain.clone(),
            patches: map.patches.clone(),
            doors,
            waters,
            panes,
            windows,
            broken: BrokenPanes::default(),
            rails,
            portals,
            trains,
            stops,
            modules,
            holes,
            halls: city::halls(map),
        }
    }

    /// The great room above the ground `p` is in, if it is in one.
    pub fn hall(&self, p: Vec3) -> Option<&Hall> {
        self.halls.iter().find(|hall| hall.contains(p))
    }

    /// The map's great rooms above the ground.
    pub fn halls(&self) -> &[Hall] {
        &self.halls
    }

    /// The paths trains follow, in the order of the map (see [`city::tunnel`]), every switch
    /// straight on.
    pub fn rails(&self) -> &Track {
        &self.rails
    }

    /// The trains the map stands on its rails, in its order, the introduction's handcar last (see [`rail::train_places`]).
    pub fn trains(&self) -> &[city::StandingTrain] {
        &self.trains
    }

    /// Where trains stop: the middles of the stations' platforms, on the track.
    pub fn stops(&self) -> &[RailPlace] {
        &self.stops
    }

    /// The introduction, if the map has one.
    pub fn introduction(&self) -> Option<Site> {
        Site::among(self.modules.iter().copied())
    }

    /// The sealed gate, if the map has one.
    pub fn gate(&self) -> Option<gate::Site> {
        gate::Site::among(&self.modules)
    }

    /// Where the map's tunnel modules meet.
    pub fn portals(&self) -> &[city::tunnel::Portal] {
        &self.portals
    }

    /// The panes of glass of the map, in the order their bits are kept (see
    /// [`crate::glass::BrokenPanes`]).
    pub fn panes(&self) -> &[Pane] {
        &self.panes
    }

    /// The windows of the map: what stops bodies there while their glass is whole.
    pub fn windows(&self) -> &[Window] {
        &self.windows
    }

    /// Which panes are broken, as last told.
    pub fn broken(&self) -> &BrokenPanes {
        &self.broken
    }

    /// Opens the windows of the `broken` panes, and those alone: bodies go through them from now on.
    pub fn set_broken(&mut self, broken: BrokenPanes) {
        self.broken = broken;
    }

    /// Whether `feet` are on the sill of a window broken wide enough to go through.
    pub fn is_in_an_open_window(&self, feet: Vec3) -> bool {
        self.windows.iter().any(|window| {
            let from = Quat::from_rotation_y(-window.yaw) * (feet - window.center);
            let half = window.size / 2.0 + Vec3::splat(0.05);
            window.passable && self.broken.is_broken(window.pane) && from.abs().cmple(half).all()
        })
    }

    /// The water `point` is in, and how deep, if it is in one.
    pub fn water(&self, point: Vec3) -> Option<(&city::Water, f32)> {
        self.waters
            .iter()
            .find_map(|water| Some((water, water.depth(point)?)))
    }

    /// The waters of the map.
    pub fn waters(&self) -> &[city::Water] {
        &self.waters
    }

    /// Whether a body with its feet at `feet` is taken by a current: deeper than a wade (see
    /// [`city::DROWNING_DEPTH`]).
    pub fn drowns(&self, feet: Vec3) -> bool {
        self.water(feet + Vec3::Y * city::DROWNING_DEPTH).is_some()
    }

    /// The obstacles that may matter at `p`, in the order of the city: each query reads the
    /// same ones in the same order as it would going through all of them.
    fn near(&self, p: Vec2) -> impl Iterator<Item = &Obstacle> + Clone {
        self.grid
            .near(p)
            .iter()
            .filter(|&&index| !self.is_open(index))
            .map(|&index| &self.obstacles[index as usize])
    }

    /// Whether the obstacle at `index` is a window broken wide enough to go through.
    fn is_open(&self, index: u32) -> bool {
        (self.first_window..self.first_clip).contains(&index) && {
            let window = &self.windows[(index - self.first_window) as usize];
            window.passable && self.broken.is_broken(window.pane)
        }
    }

    /// Whether the straight way from `from` to `to` on the ground plane crosses an invisible wall
    /// (a clip), at any height. Clips mark where a map's play stops: what is behind them is
    /// scenery, which nobody should reach or come from. Seen from above, one over a way (a
    /// portal's top, nobody to climb) counts too: wrongly walling off a place is the safe mistake.
    pub fn crosses_a_clip(&self, from: Vec2, to: Vec2) -> bool {
        // Every point of a wall crossed is within half a sample of one: looked for that far.
        const SAMPLE: f32 = 0.25;
        let steps = (from.distance(to) / SAMPLE).ceil().max(1.0) as usize;
        (0..=steps).any(|i| {
            let p = from.lerp(to, i as f32 / steps as f32);
            self.grid
                .near(p)
                .iter()
                .filter(|&&index| index >= self.first_clip)
                .any(|&index| self.obstacles[index as usize].distance(p) <= SAMPLE / 2.0)
        })
    }

    /// The doors of the city, closed, in the order its elements list them: a door's entity is
    /// known by its place here (see [`crate::doors::Door`]).
    pub fn doors(&self) -> &[Doorway] {
        &self.doors
    }

    /// The height of the bare ground at `p` on the ground plane, under the buildings: the terrain,
    /// or 0 when the map has none.
    pub fn floor(&self, p: Vec2) -> f32 {
        self.land().height_at(p).unwrap_or(0.0)
    }

    /// The ground's relief: the terrain and the patches over it.
    fn land(&self) -> Relief<'_> {
        Relief {
            terrain: self.terrain.as_ref(),
            patches: &self.patches,
        }
    }

    /// Half the size of the playable area on the ground plane, in meters.
    pub fn half_extent(&self) -> Vec2 {
        self.half_extent
    }

    /// Where players appear, and which way they face.
    pub fn spawn_poses(&self) -> &[Pose] {
        &self.spawns
    }

    /// Where players appear.
    pub fn spawn_points(&self) -> impl Iterator<Item = Vec3> + '_ {
        self.spawns.iter().map(|spawn| spawn.position)
    }

    /// Where birds can land: high edges and rims of the city.
    pub fn perches(&self) -> &[Vec3] {
        &self.perches
    }

    /// Whether `p` is in a town laid over the map (see [`Patch`]), over it or under it.
    pub fn is_in_a_town(&self, p: Vec3) -> bool {
        self.patches.iter().any(|patch| patch.covers(p.xz()))
    }

    /// How thick the fog round the towns is at `p`, from 0 to 1: on the surface alone.
    pub fn fog(&self, p: Vec3) -> f32 {
        if self.patches.is_empty() || self.is_underground(p) {
            return 0.0;
        }
        let thick = self.patches.iter().map(|patch| patch.fog(p.xz()));
        thick.fold(0.0, f32::max)
    }

    /// The `velocity` a body at `feet` keeps in the fog round the towns (see [`Patch::slowed`]).
    pub fn slowed_by_fog(&self, feet: Vec3, velocity: Vec2) -> Vec2 {
        if self.fog(feet) == 0.0 {
            return velocity;
        }
        let towns = self.patches.iter();
        towns.fold(velocity, |velocity, town| town.slowed(feet.xz(), velocity))
    }

    /// Whether `p` is down in a tunnel module, under the terrain: there the terrain is the ground
    /// of the surface above, not a floor, and the module's floors are. A station's stairs come
    /// up through a hole of the ground (see [`Hole`]).
    pub fn is_underground(&self, p: Vec3) -> bool {
        // Without a terrain, tunnels stand in the void: all of them is underground.
        let under = self.land().is_flat() || p.y < self.floor(p.xz()) - UNDER;
        under && self.modules.iter().any(|module| module.contains(p))
    }

    /// The floor under `position`: the terrain, but in a hole of the ground or down in a tunnel
    /// module, where only the city holds bodies up, the bottom of that.
    fn floor_at(&self, position: Vec3) -> f32 {
        self.beneath(position)
            .unwrap_or_else(|| self.floor(position.xz()))
    }

    /// The bottom of the hole of the ground or of the tunnel module `position` is in, if it is in
    /// one under the terrain.
    fn beneath(&self, position: Vec3) -> Option<f32> {
        if let Some(hole) = self.holes.iter().find(|hole| hole.contains(position)) {
            return Some(hole.bottom());
        }
        if position.y >= self.floor(position.xz()) - UNDER {
            return None;
        }
        self.modules
            .iter()
            .find(|module| module.contains(position))
            .map(city::Module::bottom)
    }

    /// Where a body at `from` heads for to reach `to`: straight there, unless one of them is
    /// underground and the other isn't, then through the hole of the ground nearest the one
    /// underground, up or down its stairs. Creatures, which walk straight to what they follow,
    /// find their way down to a station and back up so.
    pub fn way(&self, from: Vec3, to: Vec3) -> Vec3 {
        let down = self.is_underground(from);
        if down == self.is_underground(to) {
            return to;
        }
        let below = if down { from } else { to };
        let nearest = self.holes.iter().min_by(|a, b| {
            let distance = |hole: &&Hole| hole.center.distance_squared(below);
            distance(a).total_cmp(&distance(b))
        });
        nearest.map_or(to, |hole| hole.way(from, down))
    }

    /// The middle of the way out to the surface nearest `to`, if one is within `reach` meters: a
    /// station's stairs.
    pub fn exit_near(&self, to: Vec3, reach: f32) -> Option<Vec3> {
        let exits = self.holes.iter().map(|hole| hole.center);
        exits
            .filter(|exit| exit.distance(to) < reach)
            .min_by(|a, b| a.distance(to).total_cmp(&b.distance(to)))
    }

    /// The towns laid over the map.
    pub fn towns(&self) -> &[Patch] {
        &self.patches
    }

    /// The height of the ground under a player: the top of what it stands on, or the floor.
    pub fn ground(&self, position: Vec3) -> f32 {
        let floor = self.floor_at(position);
        self.support(position).map_or(floor, |(top, _)| top)
    }

    /// What the bare ground under a player is painted with, if it stands on it (not on something
    /// built) and the map has a terrain: what its steps sound on.
    pub fn surface_under(&self, position: Vec3) -> Option<crate::terrain::Surface> {
        (self.support(position).is_none() && self.beneath(position).is_none())
            .then(|| self.land().surface_at(position.xz()))
            .flatten()
    }

    /// Which way the ground under a player faces: up, unless it stands on a ramp or a slope.
    pub fn ground_normal(&self, position: Vec3) -> Vec3 {
        self.support(position).map_or_else(
            || match (self.land().normal_at(position.xz()), self.beneath(position)) {
                (Some(normal), None) => normal,
                _ => Vec3::Y,
            },
            |(_, obstacle)| obstacle.normal(),
        )
    }

    /// What a player stands on, and how high its top is under it: `None` on the floor.
    fn support(&self, position: Vec3) -> Option<(f32, &Obstacle)> {
        let p = Vec2::new(position.x, position.z);
        let floor = self.floor_at(position);
        self.near(p)
            .filter(|o| o.contains(p) && o.is_below(p, position.y))
            .map(|o| (o.top_at(p), o))
            .filter(|&(top, _)| top > floor)
            // The first of the highest, whatever the floating-point ties.
            .fold(None, |highest, (top, o)| match highest {
                Some((best, _)) if best >= top => highest,
                _ => Some((top, o)),
            })
    }

    /// The height of the first surface met going straight down from `point`, as a player's hand
    /// reaching for a ledge would: the top of an obstacle, or the floor. `None` if `point` is
    /// inside an obstacle.
    pub fn surface_below(&self, point: Vec3) -> Option<f32> {
        let p = Vec2::new(point.x, point.z);
        let mut surface = self.floor_at(point);
        for obstacle in self.near(p).filter(|o| o.contains(p)) {
            let top = obstacle.top_at(p);
            if top <= point.y {
                surface = surface.max(top);
            } else if obstacle.bottom_at(p) < point.y {
                return None;
            }
        }
        Some(surface)
    }

    /// Keeps a standing player inside the city, out of every obstacle, and on or above the
    /// ground.
    pub fn clamp(&self, position: Vec3) -> Vec3 {
        self.clamp_body(position, player::HEIGHT)
    }

    /// Keeps a body `height` tall (a crouching player, a cat) inside the city, out of every
    /// obstacle, and on or above the ground.
    pub fn clamp_body(&self, position: Vec3, height: f32) -> Vec3 {
        let mut p = Vec2::new(position.x, position.z);
        let near = self.near(p);
        // Twice, so a push out of one obstacle into a neighbour is corrected.
        for _ in 0..2 {
            for obstacle in near.clone() {
                if obstacle.blocks(p, position.y, height) {
                    p = obstacle.push_out(p, player::RADIUS);
                }
            }
        }
        let limit = self.half_extent - Vec2::splat(player::RADIUS);
        p = p.clamp(-limit, limit);
        let p = Vec3::new(p.x, position.y, p.y);
        Vec3::new(p.x, p.y.max(self.ground(p)), p.z)
    }

    /// The lowest underside of the city over a body `height` tall at `p` (on the ground plane)
    /// whose head was below it with its feet at `from`: what its head bumps into going up.
    pub fn ceiling(&self, p: Vec2, from: f32, height: f32) -> Option<f32> {
        self.near(p)
            .map(|o| (o, o.bottom_at(p)))
            .filter(|&(o, bottom)| {
                o.distance(p) < player::RADIUS && bottom >= from + height - CONTACT_MARGIN
            })
            .map(|(_, bottom)| bottom)
            .reduce(f32::min)
    }

    /// Whether nothing of the city is over `feet`: out in the open, not under a roof nor
    /// underground.
    pub fn is_open_sky(&self, feet: Vec3) -> bool {
        let p = Vec2::new(feet.x, feet.z);
        !self.is_underground(feet)
            && !self
                .near(p)
                .any(|o| o.contains(p) && o.bottom_at(p) > feet.y)
    }

    /// Whether a body `height` tall fits with its feet at `feet`: nothing of the city is in it.
    pub fn has_room(&self, feet: Vec3, height: f32) -> bool {
        let p = Vec2::new(feet.x, feet.z);
        !self
            .near(p)
            .any(|o| o.distance(p) < player::RADIUS - 1e-4 && o.blocks(p, feet.y, height))
    }

    /// The collision shape of the city, with its ground and its limits, in world space: its windows
    /// open, their glass being apart (see [`Arena::windows`]).
    pub fn collider(&self) -> &Collider {
        &self.collider
    }

    /// How far the line from `origin` along `direction` (a unit vector) goes before it meets the
    /// ground, an obstacle, whole glass or the limits of the city. `None` if it's further than `range`.
    pub fn raycast(&self, origin: Vec3, direction: Vec3, range: f32) -> Option<f32> {
        let shell = self.cast_walls(origin, direction, range);
        let range = shell.unwrap_or(range);
        self.windows
            .iter()
            .filter(|window| !self.broken.is_broken(window.pane))
            .filter_map(|w| glass::crossed(w.center, w.size / 2.0, w.yaw, origin, direction, range))
            .map(|(enter, _)| enter)
            .min_by(f32::total_cmp)
            .or(shell)
    }

    /// How far light from `origin` along `direction` (a unit vector) goes before the city stops it, if
    /// it does within `range`: through any glass, and out of the post it stands on.
    pub fn light_stops(&self, origin: Vec3, direction: Vec3, range: f32) -> Option<f32> {
        let mut from = 0.0;
        if self.is_solid(origin) {
            from = self.cast_walls(origin, direction, range)? + 0.01;
        }
        self.cast_walls(origin + direction * from, direction, range - from)
            .map(|distance| from + distance)
    }

    /// How far a shot from `origin` along `direction` (a unit vector) goes before the city stops it,
    /// if it does within `range`: through glass, and through walls thinner than [`PIERCED`].
    pub fn stops_shot(&self, origin: Vec3, direction: Vec3, range: f32) -> Option<f32> {
        let mut from = 0.0;
        while from < range {
            let hit = from + self.cast_walls(origin + direction * from, direction, range - from)?;
            from = hit + PIERCED;
            if self.is_solid(origin + direction * from) {
                return Some(hit);
            }
        }
        None
    }

    /// Whether `point` is in the ground or in a wall, glass and clips apart.
    fn is_solid(&self, point: Vec3) -> bool {
        let p = point.xz();
        point.y < self.floor_at(point)
            || (self.grid.near(p).iter())
                .filter(|&&index| index < self.first_window)
                .map(|&index| &self.obstacles[index as usize])
                .any(|o| o.contains(p) && (o.bottom_at(p)..=o.top_at(p)).contains(&point.y))
    }

    /// [`Arena::raycast`], through any glass.
    fn cast_walls(&self, origin: Vec3, direction: Vec3, range: f32) -> Option<f32> {
        // Not solid: a line starting inside an obstacle (as a camera against a wall) leaves it.
        let cast = |collider: &Collider| {
            collider
                .cast_ray(Vec3::ZERO, Quat::IDENTITY, origin, direction, range, false)
                .map(|(distance, _)| distance)
        };
        let relief = self.relief.as_ref().and_then(cast);
        match (cast(&self.collider), relief) {
            (Some(city), Some(relief)) => Some(city.min(relief)),
            (city, relief) => city.or(relief),
        }
    }

    /// The collision shape of the relief of the ground, in world space, if the map has one. It
    /// comes with [`Arena::collider`], which still has the flat ground below it.
    pub fn relief(&self) -> Option<&Collider> {
        self.relief.as_ref()
    }
}

/// The obstacles near each place of the arena: a grid of square cells over the limits (and a
/// margin), each listing the obstacles within reach of a body standing in it, in the order of the
/// city.
struct Grid {
    origin: Vec2,
    columns: usize,
    rows: usize,
    cells: Vec<Vec<u32>>,
}

impl Grid {
    /// The side of a cell, in meters.
    const CELL: f32 = 8.0;
    /// How far around a cell an obstacle still counts, in meters: a body's radius, a tick of
    /// movement and the pushes out of its neighbours.
    const REACH: f32 = 2.0;

    fn new(obstacles: &[Obstacle], half_extent: Vec2) -> Self {
        let origin = -half_extent - Vec2::splat(Self::CELL);
        let size = 2.0 * (half_extent + Vec2::splat(Self::CELL));
        let columns = (size.x / Self::CELL).ceil().max(1.0) as usize;
        let rows = (size.y / Self::CELL).ceil().max(1.0) as usize;
        let mut grid = Self {
            origin,
            columns,
            rows,
            cells: vec![Vec::new(); columns * rows],
        };
        for (index, obstacle) in obstacles.iter().enumerate() {
            let (low, high) = obstacle.bounds();
            let (c0, r0) = grid.cell(low - Vec2::splat(Self::REACH));
            let (c1, r1) = grid.cell(high + Vec2::splat(Self::REACH));
            for row in r0..=r1 {
                for column in c0..=c1 {
                    grid.cells[row * columns + column].push(index as u32);
                }
            }
        }
        grid
    }

    /// The cell `p` is in, or the nearest one at the edge.
    fn cell(&self, p: Vec2) -> (usize, usize) {
        let at = ((p - self.origin) / Self::CELL).floor();
        let column = at.x.clamp(0.0, (self.columns - 1) as f32) as usize;
        let row = at.y.clamp(0.0, (self.rows - 1) as f32) as usize;
        (column, row)
    }

    fn near(&self, p: Vec2) -> &[u32] {
        let (column, row) = self.cell(p);
        &self.cells[row * self.columns + column]
    }
}

/// The town square's arena, built once for all the tests.
#[cfg(test)]
pub(crate) fn town_square() -> &'static Arena {
    static ARENA: std::sync::OnceLock<Arena> = std::sync::OnceLock::new();
    ARENA.get_or_init(|| Arena::new(&Map::town_square()))
}

/// Free ground around every spawn point, in meters: nobody spawns against a wall.
#[cfg(test)]
const SPAWN_ROOM: f32 = 9.0;

/// The collision shape of `solids`, with the flat ground at `lowest` and the limits at
/// `half_extent`.
fn collider(solids: &[Solid], half_extent: Vec2, lowest: f32) -> Collider {
    let extent = 2.0 * (half_extent + Vec2::splat(BARRIER_THICKNESS));
    let ground = (
        Vec3::Y * (lowest - BARRIER_THICKNESS / 2.0),
        Vec3::new(extent.x, BARRIER_THICKNESS, extent.y),
    );
    let limits = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z].map(|outwards| {
        let edge = Vec3::new(half_extent.x, 0.0, half_extent.y) * outwards;
        let center = edge + outwards * BARRIER_THICKNESS / 2.0;
        let size = if outwards.x == 0.0 {
            Vec3::new(extent.x, BARRIER_HEIGHT, BARRIER_THICKNESS)
        } else {
            Vec3::new(BARRIER_THICKNESS, BARRIER_HEIGHT, extent.y)
        };
        (center + Vec3::Y * BARRIER_HEIGHT / 2.0, size)
    });
    let boundaries = core::iter::once(ground)
        .chain(limits)
        .map(|(center, size)| (center, 0.0, Collider::cuboid(size.x, size.y, size.z)));
    let shapes = boundaries
        .chain(solids.iter().copied().map(solid_collider))
        .map(|(center, yaw, collider)| (center, Quat::from_rotation_y(yaw), collider))
        .collect();
    Collider::compound(shapes)
}

/// Where a city collider is centered, and its collision shape.
fn solid_collider(solid: Solid) -> (Vec3, f32, Collider) {
    // From `float` (the lowest ground, for what doesn't float) up to `base` plus the barrier.
    let standing = |center: Vec2, base: f32, float: f32| {
        let top = base + BARRIER_HEIGHT;
        (
            Vec3::new(center.x, (float + top) / 2.0, center.y),
            top - float,
        )
    };
    match solid {
        Solid::Box {
            center,
            half,
            base,
            yaw,
            float,
        } => {
            let (middle, height) = standing(center, base, float);
            (
                middle,
                yaw,
                Collider::cuboid(2.0 * half.x, height, 2.0 * half.y),
            )
        }
        Solid::Cylinder {
            center,
            radius,
            base,
            float,
        } => {
            let (middle, height) = standing(center, base, float);
            (middle, 0.0, Collider::cylinder(radius, height))
        }
        Solid::Block { center, size, yaw } => {
            (center, yaw, Collider::cuboid(size.x, size.y, size.z))
        }
        Solid::Slope {
            center,
            half,
            yaw,
            rise,
            thickness,
        } => {
            let gradient = rise / (2.0 * half.x);
            let points: Vec<Vec3> = [
                Vec2::new(-1.0, -1.0),
                Vec2::new(1.0, -1.0),
                Vec2::ONE,
                Vec2::new(-1.0, 1.0),
            ]
            .iter()
            .flat_map(|&corner| {
                let local = corner * half;
                let flat = turn_by(local, yaw);
                let top = thickness / 2.0 + gradient * local.x;
                [
                    Vec3::new(flat.x, top, flat.y),
                    Vec3::new(flat.x, top - thickness, flat.y),
                ]
            })
            .collect();
            let slab = Collider::convex_hull(&points)
                .unwrap_or_else(|| Collider::cuboid(2.0 * half.x, thickness, 2.0 * half.y));
            (center, 0.0, slab)
        }
        Solid::Ramp {
            center,
            half,
            low,
            high,
            rises,
            base,
            float,
        } => {
            let gradient = (high - low) / (2.0 * half.dot(rises.abs()));
            let corners = [
                Vec2::new(-1.0, -1.0),
                Vec2::new(1.0, -1.0),
                Vec2::ONE,
                Vec2::new(-1.0, 1.0),
            ]
            .map(|corner| corner * half);
            let points: Vec<Vec3> = corners
                .iter()
                .flat_map(|&c| {
                    let top = base + (low + high) / 2.0 + gradient * rises.dot(c);
                    [Vec3::new(c.x, float, c.y), Vec3::new(c.x, top, c.y)]
                })
                .collect();
            let center = Vec3::new(center.x, 0.0, center.y);
            // A box of eight points always has a hull; the box around it is as good otherwise.
            let wedge = Collider::convex_hull(&points)
                .unwrap_or_else(|| Collider::cuboid(2.0 * half.x, base + high, 2.0 * half.y));
            (center, 0.0, wedge)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::city::Element;

    #[test]
    fn a_turned_box_blocks_where_it_stands_not_where_its_corners_would() {
        // A long box (10 x 2 m) turned by an eighth of a turn: its end lies on the diagonal.
        let yaw = core::f32::consts::FRAC_PI_4;
        let obstacle = Obstacle::from(Solid::Box {
            center: Vec2::ZERO,
            half: Vec2::new(5.0, 1.0),
            base: 0.0,
            yaw,
            float: 0.0,
        });
        let along = turn_by(Vec2::X, yaw);
        // On its axis, 4 m from the middle, it is inside; the same point on the world's x axis is not.
        assert!(obstacle.contains(along * 4.0));
        assert!(!obstacle.contains(Vec2::X * 4.0));
        // Pushed out sideways, a player ends up one radius from the long side.
        let side = turn_by(Vec2::Y, yaw);
        let pushed = obstacle.push_out(side * 0.5, 0.4);
        assert!((pushed.dot(side) - 1.4).abs() < 1e-4, "{pushed}");
        // Along the box, it didn't move.
        assert!((pushed.dot(along) - 0.0).abs() < 1e-4);
    }

    #[test]
    fn players_are_pushed_out_of_obstacles() {
        let arena = town_square();
        // Straight into the eastern fountain (radius 7.15 m, centered on (30, 0)) from the west
        let p = arena.clamp(Vec3::new(23.0, 0.15, 0.0));
        assert!((p.x - (30.0 - 7.15 - player::RADIUS)).abs() < 1e-4, "{p}");
    }

    #[test]
    fn players_step_onto_the_raised_square_and_off_it() {
        let arena = town_square();
        assert_eq!(
            arena.clamp(Vec3::new(0.0, 0.0, 0.0)),
            Vec3::new(0.0, 0.15, 0.0)
        );
        assert_eq!(arena.ground(Vec3::new(0.0, 0.15, 0.0)), 0.15);
        // Off the square, on the south avenue
        assert_eq!(arena.ground(Vec3::new(0.0, 0.15, 60.0)), 0.0);
    }

    #[test]
    fn players_stay_inside_the_city_and_above_the_floor() {
        let arena = town_square();
        let p = arena.clamp(Vec3::new(0.0, -1.0, 500.0));
        assert_eq!(p.y, 0.0);
        assert!(p.z < city::AVENUE_END, "{p}");
    }

    #[test]
    fn lines_stop_at_the_ground_and_at_obstacles() {
        let arena = town_square();
        // Down to the raised square, and to the avenue.
        let square = arena
            .raycast(Vec3::new(0.0, 2.0, 0.0), Vec3::NEG_Y, 10.0)
            .unwrap();
        assert!((square - 1.85).abs() < 1e-3, "{square}");
        let avenue = arena
            .raycast(Vec3::new(2.0, 2.0, 110.0), Vec3::NEG_Y, 10.0)
            .unwrap();
        assert!((avenue - 2.0).abs() < 1e-3, "{avenue}");
        // Into the eastern fountain, where players are stopped too.
        let fountain = arena
            .raycast(Vec3::new(0.0, 1.6, 0.0), Vec3::X, 60.0)
            .unwrap();
        assert!((fountain - (30.0 - 7.15)).abs() < 0.2, "{fountain}");
        // Nothing within range.
        assert_eq!(arena.raycast(Vec3::new(0.0, 1.6, 0.0), Vec3::X, 5.0), None);
        assert_eq!(
            arena.raycast(Vec3::new(0.0, 1.6, 0.0), Vec3::Y, 100.0),
            None
        );
    }

    #[test]
    fn lines_stop_at_the_houses_and_at_the_limits() {
        let arena = town_square();
        for spawn in arena.spawn_points() {
            for direction in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
                let distance = arena.raycast(spawn + Vec3::Y, direction, 1_000.0);
                let end = spawn + direction * distance.expect("a limit");
                assert!(
                    end.x.abs() <= arena.half_extent().x + 1e-2,
                    "{spawn} -> {end}"
                );
                assert!(
                    end.z.abs() <= arena.half_extent().y + 1e-2,
                    "{spawn} -> {end}"
                );
            }
        }
    }

    #[test]
    fn ramps_rise_along_their_slope_and_block_from_the_side() {
        let arena = town_square();
        let (foot, top) = city::steep_ramp();
        let middle = foot.lerp(top, 0.5);
        assert!(
            (arena.ground(middle) - middle.y).abs() < 1e-3,
            "{}",
            arena.ground(middle)
        );
        // Facing up and down the ramp, westwards.
        let normal = arena.ground_normal(middle);
        let slope = city::STEEP_RAMP_DEGREES.to_radians();
        assert!((normal.y - slope.cos()).abs() < 1e-4, "{normal}");
        assert!(normal.x < 0.0 && normal.z.abs() < 1e-6, "{normal}");
        assert_eq!(arena.ground_normal(Vec3::new(0.0, 0.15, 0.0)), Vec3::Y);
        // On the floor beside its high end, it's a wall.
        let beside = Vec3::new(top.x - 0.5, 0.15, top.z + 2.0 + player::RADIUS - 0.1);
        assert!(
            arena.clamp(beside).z > beside.z + 0.05,
            "{}",
            arena.clamp(beside)
        );
        // Lines and props stop on it too.
        let hit = arena
            .raycast(middle + Vec3::Y * 2.0, Vec3::NEG_Y, 10.0)
            .unwrap();
        assert!((hit - 2.0).abs() < 1e-3, "{hit}");
    }

    #[test]
    fn hands_find_the_tops_of_walls_but_not_inside_them() {
        let arena = town_square();
        let low = city::training_wall_foot(0);
        let top = low.y + city::TRAINING_WALL_HEIGHTS[0];
        let above = low + Vec3::new(0.5, 2.3, 0.0);
        assert!((arena.surface_below(above).unwrap() - top).abs() < 1e-4);
        let high = city::training_wall_foot(city::TRAINING_WALL_HEIGHTS.len() - 1);
        assert_eq!(arena.surface_below(high + Vec3::new(0.5, 2.3, 0.0)), None);
        assert_eq!(arena.surface_below(Vec3::new(2.0, 2.3, 110.0)), Some(0.0));
    }

    /// 100 m of open ground around a hill 6 m high at (20, 0), with a tree and a house on it.
    fn hilly() -> Arena {
        use crate::city::{Row, Tree};
        let mut terrain = Terrain::covering(Vec2::splat(60.0), 4.0).unwrap();
        for row in 0..terrain.rows() {
            for column in 0..terrain.columns() {
                let at = terrain.node_position(column, row);
                let height = (6.0 - at.distance(Vec2::new(20.0, 0.0)) * 0.3).max(0.0);
                terrain.set_node(column, row, height);
            }
        }
        let mut map = Map::empty(Vec2::splat(60.0));
        map.spawns = vec![Pose::at(Vec3::new(20.0, 0.0, 0.0))];
        map.terrain = Some(terrain);
        map.elements = vec![
            Element::Ground,
            Element::Tree(Tree {
                at: Vec2::new(20.0, 8.0),
                yaw: 0.0,
                scale: 1.0,
                height: 0.0,
            }),
            Element::Row(Row {
                start: Vec2::new(-30.0, -40.0),
                end: Vec2::new(-10.0, -40.0),
                facing: Vec2::Y,
                height: 0.0,
            }),
        ];
        Arena::new(&map)
    }

    #[test]
    fn the_ground_follows_the_terrain() {
        let arena = hilly();
        let top = arena.ground(Vec3::new(20.0, 10.0, 0.0));
        assert!((top - 6.0).abs() < 1e-3, "{top}");
        assert_eq!(arena.ground(Vec3::new(-50.0, 10.0, 0.0)), 0.0);
        // A player at the foot of the hill stays on it, and one in the air stays in the air.
        let p = Vec3::new(10.0, 0.0, 0.0);
        assert!(arena.clamp(p).y > 1.0);
        let in_the_air = Vec3::new(10.0, 30.0, 0.0);
        assert_eq!(arena.clamp(in_the_air), in_the_air);
        // A slope faces downhill, and leans more than a gentle one.
        let normal = arena.ground_normal(Vec3::new(10.0, 10.0, 0.0));
        assert!(normal.x < -0.1 && normal.y > 0.9, "{normal}");
        assert_eq!(arena.ground_normal(Vec3::new(-50.0, 0.0, 0.0)), Vec3::Y);
        // Hands reaching down find the ground too.
        let hand = arena.surface_below(Vec3::new(20.0, 9.0, 0.0)).unwrap();
        assert!((hand - 6.0).abs() < 1e-3, "{hand}");
    }

    #[test]
    fn spawn_points_rise_to_the_ground() {
        let arena = hilly();
        let spawn = arena.spawn_points().next().unwrap();
        assert!((spawn.y - 6.0).abs() < 1e-3, "{spawn}");
        assert_eq!(arena.clamp(spawn), spawn);
    }

    #[test]
    fn lines_stop_at_the_terrain() {
        let arena = hilly();
        let hit = arena
            .raycast(Vec3::new(20.0, 10.0, 0.0), Vec3::NEG_Y, 20.0)
            .unwrap();
        assert!((10.0 - hit - 6.0).abs() < 1e-2, "{hit}");
        // The collision shape is the very surface the rules walk on.
        for (x, z) in [(14.0, 3.0), (25.0, -7.0), (2.0, 9.0), (36.0, 1.0)] {
            let origin = Vec3::new(x, 12.0, z);
            let hit = arena.raycast(origin, Vec3::NEG_Y, 30.0).unwrap();
            let ground = arena.floor(Vec2::new(x, z));
            assert!((origin.y - hit - ground).abs() < 1e-2, "{x} {z}: {hit}");
        }
    }

    /// Flat ground 4 m up, a straight tunnel 4 m under it along `+x` from the origin, and an
    /// opening of the ground over its middle, as over a station's stairs.
    fn over_a_tunnel() -> Arena {
        let mut map = Map::empty(Vec2::splat(60.0));
        let mut terrain = Terrain::covering(Vec2::splat(60.0), 4.0).unwrap();
        for column in 0..terrain.columns() {
            for row in 0..terrain.rows() {
                terrain.set_node(column, row, 4.0);
            }
        }
        map.terrain = Some(terrain);
        map.elements = vec![
            Element::Module(city::Module {
                kind: city::tunnel::ModuleKind::StraightShort,
                at: Vec2::ZERO,
                height: -4.0,
                yaw: 0.0,
            }),
            Element::Part(city::Part {
                group: 0,
                at: Vec3::new(10.0, 2.0, 0.0),
                yaw: 0.0,
                shape: city::PartShape::Opening {
                    size: Vec3::new(4.0, 8.0, 3.0),
                },
            }),
        ];
        Arena::new(&map)
    }

    #[test]
    fn under_the_terrain_a_tunnel_has_floors_of_its_own() {
        let arena = over_a_tunnel();
        // Down in it, its floor holds a player up; over it, the ground does.
        let down = Vec3::new(4.0, -4.0, 0.0);
        assert!(arena.is_underground(down));
        assert!((arena.ground(down + Vec3::Y * 0.1) + 4.0).abs() < 0.05);
        assert_eq!(arena.clamp(down), down);
        let up = Vec3::new(4.0, 4.0, 0.0);
        assert!(!arena.is_underground(up));
        assert_eq!(arena.ground(up + Vec3::Y), 4.0);
        assert_eq!(arena.ground_normal(down), Vec3::Y);
        // Under the ground but out of any tunnel is in the earth: back up on the ground.
        assert!(!arena.is_underground(Vec3::new(4.0, -3.0, 30.0)));
        assert_eq!(arena.clamp(Vec3::new(4.0, -3.0, 30.0)).y, 4.0);
    }

    #[test]
    fn a_body_falling_onto_the_ground_over_a_tunnel_lands_on_it() {
        let arena = over_a_tunnel();
        let mut state = crate::player::PlayerState {
            position: crate::protocol::Position(Vec3::new(4.0, 20.0, 0.0)),
            ..Default::default()
        };
        for _ in 0..128 {
            let input = crate::protocol::PlayerInput::default();
            state = player::step(input, state, &arena, core::iter::empty(), 1.0 / 64.0);
        }
        assert!((state.position.y - 4.0).abs() < 1e-3, "{state:?}");
    }

    #[test]
    fn the_ground_is_open_over_an_opening() {
        let arena = over_a_tunnel();
        // A line down through it meets the tunnel's ceiling, not the ground.
        let hit = arena
            .raycast(Vec3::new(10.0, 8.0, 0.0), Vec3::NEG_Y, 20.0)
            .unwrap();
        assert!(hit > 5.0, "{hit}");
        let beside = arena
            .raycast(Vec3::new(10.0, 8.0, 8.0), Vec3::NEG_Y, 20.0)
            .unwrap();
        assert!((beside - 4.0).abs() < 1e-2, "{beside}");
        // Nothing holds a body up in it but the city.
        assert!(arena.ground(Vec3::new(10.0, 3.0, 0.0)) < 3.0);
        assert_eq!(arena.surface_under(Vec3::new(10.0, 3.0, 0.0)), None);
    }

    #[test]
    fn the_way_down_and_up_goes_through_the_opening() {
        let arena = over_a_tunnel();
        let (surface, tunnel) = (Vec3::new(40.0, 4.0, 20.0), Vec3::new(4.0, -4.0, 0.0));
        // On the same side, straight there.
        assert_eq!(
            arena.way(surface, Vec3::new(0.0, 4.0, 0.0)),
            Vec3::new(0.0, 4.0, 0.0)
        );
        assert_eq!(arena.way(tunnel, Vec3::new(18.0, -4.0, 0.0)).x, 18.0);
        // Down: in front of its top end, then into it, then past its bottom end.
        let front = arena.way(surface, tunnel);
        assert!(
            (front.xz() - Vec2::new(14.0, 0.0)).length() < 1e-3,
            "{front}"
        );
        let top = arena.way(Vec3::new(13.0, 4.0, 0.0), tunnel);
        assert!(top.x < 12.0 && top.x > 10.0, "{top}");
        let past = arena.way(Vec3::new(11.0, 4.0, 0.0), tunnel);
        assert!(past.x < 8.0, "{past}");
        // Up: to its bottom end, then out past its top end.
        let bottom = arena.way(tunnel, surface);
        assert!(bottom.x > 8.0 && bottom.x < 10.0, "{bottom}");
        let out = arena.way(Vec3::new(9.0, 1.0, 0.0), surface);
        assert!(out.x > 12.0, "{out}");
    }

    #[test]
    fn what_is_built_stands_on_the_ground_under_it() {
        let arena = hilly();
        // The tree's trunk blocks players at its foot, up the hill.
        let foot = arena.floor(Vec2::new(20.0, 8.0));
        assert!(foot > 3.0, "{foot}");
        let into_trunk = Vec3::new(20.0, foot, 8.0);
        assert!(arena.clamp(into_trunk).xz().distance(into_trunk.xz()) > 0.3);
        // And a house of the row, on the flat ground, stops them where it always did.
        let into_house = Vec3::new(-20.0, 0.0, -45.0);
        assert_ne!(arena.clamp(into_house), into_house);
    }

    #[test]
    fn spawn_points_are_free() {
        let arena = town_square();
        for spawn in arena.spawn_points() {
            assert_eq!(arena.clamp(spawn), spawn, "spawn {spawn} is blocked");
        }
    }

    #[test]
    fn spawn_points_have_room_in_every_direction() {
        let arena = town_square();
        for spawn in arena.spawn_points() {
            for direction in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
                let step = Vec3::new(direction.x, 0.0, direction.y) * 0.05;
                let mut p = spawn;
                for _ in 0..(SPAWN_ROOM / 0.05) as usize {
                    p = arena.clamp(p + step);
                }
                let expected = spawn + step * (SPAWN_ROOM / 0.05).floor();
                assert!(
                    p.distance(expected) < 0.01,
                    "spawn {spawn} is blocked towards {direction}: {p}"
                );
            }
        }
    }
}
