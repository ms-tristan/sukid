//! What a journey meets in its tunnels: rockfalls that block the track, the map of the lines to find, which
//! shows them, and what others left on the rails, for a crew to take (see the server's `trains/wrecks.rs`): a
//! flat wagon at the end of a side branch, its headlamp still shining, another crew's handcar at the end of
//! another, and a metro car, dead, at the end of the last: never on the way, to be looked for.
//!
//! Only a network that begins with the introduction has any: its players all start there, so which side of a
//! rockfall they are on is known. What clears it, a barrel, is always on theirs (see [`super::super::dressing`]):
//! each rockfall has a station of its own before it, with nothing else in between. None is on the way to a
//! town, whose guns set the barrels off, nor to the map, nor to the wagon or the metro car left on the rails.

use bevy::math::{Vec2, Vec3};
use core::f32::consts::{FRAC_PI_4, PI};

use super::{Course, ModuleKind, Network, place, shape};
use crate::city::rng::Rng;
use crate::city::tunnel::dressing;
use crate::city::{Element, Module, ParkedTrain};
use crate::decorations::DecorationKind;
use crate::gate;
use crate::map::{Map, Placement};
use crate::props::PropKind;
use crate::train::CarKind;

/// How many rockfalls a journey has at most: fewer where its lines have no place for them.
const ROCKFALLS: usize = 2;
/// What stands at the end of a side branch, the nearest first: the best of it the furthest.
const LEFT: [CarKind; 3] = [CarKind::Flat, CarKind::Handcar, CarKind::Metro];
/// How far from the end of the rail there, in meters.
const FROM_THE_END: f32 = 0.4;
/// How many modules a side branch has at most, from its junction to its end.
const BRANCH: usize = 3;
/// Which of the modules of the gate is the gate's own.
const GATE: usize = 4;

impl Network {
    /// Adds the rockfalls and the map to find to `map`, whose towns are over the modules `towns`, if the
    /// network is a journey's.
    pub(super) fn furnish(&self, map: &mut Map, towns: &[usize]) {
        if (self.modules.iter()).all(|module| module.kind != ModuleKind::Introduction) {
            return;
        }
        let mut free: Vec<usize> = towns.to_vec();
        if let Some((station, spot)) = self.map_spot(towns) {
            free.push(station);
            map.props.push(spot);
        }
        let left = self.left();
        // Another crew's handcar may take a barrel to get to.
        let near = left
            .iter()
            .filter(|(_, train)| train.kind != CarKind::Handcar);
        free.extend(near.map(|&(module, _)| module));
        // One thing in the way at a time.
        free.extend(self.gate().map(|first| first + GATE));
        (map.elements).extend(left.into_iter().map(|(_, train)| Element::Train(train)));
        for module in self.blocked(&free) {
            map.props.push(rockfall(&self.modules[module]));
        }
    }

    /// The first of the modules of its sealed gate, its station (see [`gate::COURSES`]).
    fn gate(&self) -> Option<usize> {
        gate::find(&self.modules)
    }

    /// How far each module's entry is from the first station's, along the track, in meters.
    fn distances(&self) -> Vec<f32> {
        let mut distances: Vec<f32> = Vec::with_capacity(self.modules.len());
        for before in self.before() {
            distances.push(before.map_or(0.0, |before| {
                distances[before] + shape(self.modules[before].kind).track
            }));
        }
        distances
    }

    /// The trains others left on the rails, and the module each is in: at the ends of the nearest side branches.
    fn left(&self) -> Vec<(usize, ParkedTrain)> {
        let (before, distances) = (self.before(), self.distances());
        let course = |module: usize| self.modules[module].kind.course();
        let way = |module: usize| {
            core::iter::successors(Some(module), |&module| before[module]).collect::<Vec<_>>()
        };
        let is_junction = |module: usize| self.modules[module].kind.course().exits().len() == 2;
        let mut ends: Vec<usize> = (1..self.modules.len())
            .filter(|&module| course(module) == Course::DeadEnd && before[module].is_some())
            .filter(|&end| way(end).into_iter().take(BRANCH + 1).any(is_junction))
            // The gate's camp has something else.
            .filter(|&end| self.gate().is_none_or(|first| end != first + GATE + 1))
            .collect();
        ends.sort_by(|&a, &b| distances[a].total_cmp(&distances[b]));
        let standing = |module: usize, along: f32, kind: CarKind| {
            let module = &self.modules[module];
            let octant = (module.yaw / FRAC_PI_4).round() as u8 % 8;
            ParkedTrain {
                at: place(Vec2::new(along, 0.0), module.at, octant),
                height: module.height,
                cars: 1,
                kind,
                dead: true,
            }
        };
        let left: Vec<_> = (ends.into_iter().zip(LEFT))
            .map(|(end, kind)| {
                let rail = shape(self.modules[end].kind).track;
                let along = rail - kind.length() / 2.0 - FROM_THE_END;
                (end, standing(end, along, kind))
            })
            .collect();
        left
    }

    /// The nearest station to the first one no town is over, and the map of the lines standing on its platform.
    fn map_spot(&self, towns: &[usize]) -> Option<(usize, Placement)> {
        /// Half the room the map takes, and a little more.
        const HALF: Vec3 = Vec3::new(0.7, 1.5, 0.7);
        let mut stations: Vec<_> = (self.stations.iter().skip(1))
            .filter(|station| !towns.contains(&station.module))
            .collect();
        stations.sort_by(|a, b| a.distance.total_cmp(&b.distance));
        stations.into_iter().find_map(|station| {
            let module = &self.modules[station.module];
            let foot = dressing::free_spot(module.kind, HALF)?;
            let kind = PropKind::Decoration(DecorationKind::LineMap);
            let size = kind.definition().shape.size();
            // Its back to the wall.
            let at = foot + Vec3::new(0.0, size.y / 2.0 + 0.02, -size.z / 2.0 - 0.15);
            Some((station.module, set(module, kind, at, PI)))
        })
    }

    /// The modules a rockfall blocks: straight ones that lead to a station, each with a station of its own
    /// before it, none on the way to the modules `free`.
    fn blocked(&self, free: &[usize]) -> Vec<usize> {
        let before = self.before();
        let way = |module: usize| {
            core::iter::successors(Some(module), |&module| before[module]).collect::<Vec<_>>()
        };
        let kept: Vec<usize> = free.iter().flat_map(|&module| way(module)).collect();
        let leads: Vec<usize> = (self.stations.iter())
            .flat_map(|station| way(station.module))
            .collect();
        let supply = |module: usize| {
            let is_a_station =
                |other: &usize| self.modules[*other].kind.course() == Course::Station;
            way(module).into_iter().find(is_a_station)
        };
        // Each with the station before it.
        let mut places: Vec<(usize, usize)> = (0..self.modules.len())
            .filter(|module| self.modules[*module].kind.course() == Course::Straight)
            .filter(|module| leads.contains(module) && !kept.contains(module))
            .filter_map(|module| Some((module, supply(module)?)))
            .collect();
        let mut rng = Rng::new(self.seed ^ 0x524F_434B);
        // The first numbers of seeds close together are close too.
        rng.unit();
        let mut blocked = Vec::new();
        while blocked.len() < ROCKFALLS && !places.is_empty() {
            let (module, station) = places[rng.pick(places.len())];
            blocked.push(module);
            places.retain(|&(_, other)| other != station);
        }
        blocked
    }

    /// The module each one was joined to, on the way back to the first station, which has none.
    fn before(&self) -> Vec<Option<usize>> {
        let portals: Vec<_> = self.modules.iter().map(Module::portals).collect();
        (self.modules.iter().enumerate())
            .map(|(index, module)| {
                (portals[..index].iter()).position(|others| {
                    (others.iter()).any(|portal| portal.at.distance(module.pivot()) < 0.01)
                })
            })
            .collect()
    }
}

/// A rockfall in the middle of a straight `module`.
fn rockfall(module: &Module) -> Placement {
    let height = PropKind::Rockfall.definition().shape.size().y;
    let middle = Vec3::new(shape(module.kind).track / 2.0, height / 2.0, 0.0);
    set(module, PropKind::Rockfall, middle, 0.0)
}

/// A prop at a place of `module`, in its coordinates, turned by `yaw` there: with the exact turns of the
/// network, for the same seed to give the same map everywhere.
fn set(module: &Module, kind: PropKind, at: Vec3, yaw: f32) -> Placement {
    let octant = (module.yaw / FRAC_PI_4).round() as u8 % 8;
    let flat = place(Vec2::new(at.x, at.z), module.at, octant);
    let position = Vec3::new(flat.x, module.height + at.y, flat.y);
    Placement::new(kind, position, module.yaw + yaw)
}

#[cfg(test)]
mod tests {
    use super::super::{NetworkParams, generate, generate_under};
    use super::*;
    use crate::arena::Arena;
    use crate::pack::MapPack;

    /// The modules players get to from the first station, not past `rockfalls`.
    fn within_reach(network: &Network, rockfalls: &[usize]) -> Vec<usize> {
        let mut reached = vec![0];
        for (module, before) in network.before().into_iter().enumerate().skip(1) {
            let before = before.expect("joined to something");
            if reached.contains(&before) && !rockfalls.contains(&module) {
                reached.push(module);
            }
        }
        reached
    }

    /// The modules the rockfalls of `map` are in.
    fn rockfalls(network: &Network, map: &Map) -> Vec<usize> {
        (map.props.iter())
            .filter(|prop| prop.kind == PropKind::Rockfall)
            .map(|rock| {
                (network.modules.iter())
                    .position(|module| rockfall(module).pose == rock.pose)
                    .expect("in the middle of a module")
            })
            .collect()
    }

    #[test]
    fn a_rockfall_always_has_its_barrel_on_the_players_side() {
        let mut blocked = [0; ROCKFALLS + 1];
        for seed in 0..60 {
            let network = generate(seed, &NetworkParams::JOURNEY);
            let map = network.map_with(&[]).map;
            let mut left = rockfalls(&network, &map);
            blocked[left.len()] += 1;
            // The map to find is within reach at once.
            let free = within_reach(&network, &left);
            let (station, spot) = network.map_spot(&[]).expect("a map to find");
            assert!(free.contains(&station), "seed {seed}");
            assert!(map.props.contains(&spot));
            // Each is cleared with a barrel of a station within reach: one of them is always one more.
            let mut used = 0;
            while !left.is_empty() {
                let reached = within_reach(&network, &left);
                let barrels = (network.stations.iter())
                    .filter(|station| reached.contains(&station.module))
                    .count();
                assert!(barrels > used, "seed {seed}: no barrel left");
                let next = (left.iter())
                    .position(|&module| reached.contains(&network.before()[module].unwrap()));
                left.remove(next.expect("one stands on the way"));
                used += 1;
            }
        }
        // Most journeys have some, many have two.
        assert!(blocked[0] < 10 && blocked[ROCKFALLS] > 15, "{blocked:?}");
    }

    #[test]
    fn what_others_left_on_the_rails_is_within_reach_in_every_journey() {
        for seed in 0..60 {
            let network = generate(seed, &NetworkParams::JOURNEY);
            let map = network.map_with(&[]).map;
            let left = network.left();
            let kinds: Vec<_> = left.iter().map(|(_, train)| train.kind).collect();
            let wanted = [CarKind::Flat, CarKind::Handcar, CarKind::Metro];
            assert_eq!(kinds, wanted, "seed {seed}");
            let reached = within_reach(&network, &rockfalls(&network, &map));
            assert!(
                (left.iter())
                    .filter(|(_, train)| train.kind != CarKind::Handcar)
                    .all(|(module, _)| reached.contains(module)),
                "seed {seed}: {left:?}, {reached:?}"
            );
            // The metro car isn't the first thing met.
            let far = network.distances()[left[2].0];
            assert!(far > 200.0, "seed {seed}: {far} m");
            // Whole on the rails, each where it was meant to be, and apart; and the introduction's handcar.
            let arena = Arena::new(&map);
            let trains = arena.trains();
            assert_eq!(trains.len(), left.len() + 1, "seed {seed}");
            for (train, (_, parked)) in trains.iter().zip(&left) {
                assert!(train.dead && train.kind == parked.kind);
                let half = train.kind.length() / 2.0;
                assert!(
                    crate::train::rail::fits(arena.rails(), train.middle, half),
                    "seed {seed}: {parked:?}"
                );
                let at = crate::train::rail::point(arena.rails(), train.middle);
                assert!(at.distance(parked.point()) < 0.1, "seed {seed}: {at}");
            }
        }
    }

    #[test]
    fn a_journey_has_one_gate_all_it_needs_before_it_and_the_rest_of_the_world_behind() {
        for seed in 0..200 {
            let network = generate(seed, &NetworkParams::JOURNEY);
            let gates = network
                .modules
                .iter()
                .filter(|m| m.kind == ModuleKind::Gate);
            assert_eq!(gates.count(), 1, "seed {seed}");
            let first = network.gate().expect("a gate");
            let before = within_reach(&network, &[first + GATE]);
            for module in first..first + gate::COURSES.len() {
                assert!(
                    before.contains(&module) != (module == first + GATE),
                    "seed {seed}"
                );
            }
            // It is the second station of the journey, and none is reached without opening it.
            let (near, far): (Vec<_>, Vec<_>) = (network.stations.iter())
                .map(|station| station.module)
                .partition(|station| before.contains(station));
            assert_eq!(near, [0, first], "seed {seed}");
            assert!(
                far.len() >= 2,
                "seed {seed}: {} stations behind it",
                far.len()
            );
            // Nothing else is in the way there.
            let blocked = rockfalls(&network, &network.map_with(&[]).map);
            assert!(
                blocked.iter().all(|module| !before.contains(module)),
                "seed {seed}"
            );
        }
    }

    #[test]
    fn nothing_blocks_the_way_to_the_towns() {
        let towns: [&[u8]; 2] = [
            include_bytes!("../../../../maps/kedrovy.sukmap"),
            include_bytes!("../../../../maps/mall.sukmap"),
        ];
        let towns = towns.map(|town| MapPack::from_bytes(town).unwrap());
        let (network, pack) = generate_under(3, &NetworkParams::JOURNEY, &towns);
        assert_eq!(pack.map.patches.len(), 2, "no towns: this tests nothing");
        let arena = Arena::new(&pack.map);
        let reached = within_reach(&network, &rockfalls(&network, &pack.map));
        let of_a_town = (network.stations.iter()).filter(|station| {
            let middle = network.modules[station.module].portals();
            let middle = (middle[0].at + middle[1].at) / 2.0;
            arena.is_in_a_town(middle) && station.surface
        });
        let of_a_town: Vec<_> = of_a_town.map(|station| station.module).collect();
        assert_eq!(of_a_town.len(), 2);
        assert!(of_a_town.iter().all(|station| reached.contains(station)));
    }

    #[test]
    fn only_a_journey_is_blocked() {
        let map = generate(1, &NetworkParams::default()).map_with(&[]).map;
        assert!(map.props.is_empty());
    }

    #[test]
    fn a_rockfall_fills_the_tunnel_and_the_map_stands_free() {
        use crate::obstacles::Obstacle;
        use avian3d::collision::collider::contact_query::intersection_test;
        for seed in 0..6 {
            let map = generate(seed, &NetworkParams::JOURNEY).map_with(&[]).map;
            let arena = Arena::new(&map);
            for prop in &map.props {
                let (at, turn) = (prop.pose.position, prop.pose.rotation());
                if prop.kind == PropKind::Rockfall {
                    // On the track, and no gap at its sides nor over it.
                    let size = prop.kind.definition().shape.size();
                    assert!(arena.ground(at) < 0.3, "seed {seed}");
                    for (way, half) in [(Vec3::Y, size.y), (Vec3::Z, size.z), (Vec3::NEG_Z, size.z)]
                    {
                        let wall = arena.raycast(at, turn * way, 10.0).expect("a wall");
                        assert!(wall < half / 2.0 + 0.05, "seed {seed}: {wall} m of {half}");
                    }
                    continue;
                }
                let prop = prop.kind.definition().shape.collider();
                let stand = Obstacle {
                    collider: &prop,
                    position: at,
                    orientation: turn,
                };
                let hit = intersection_test(
                    stand.collider,
                    stand.position,
                    stand.orientation,
                    arena.collider(),
                    Vec3::ZERO,
                    bevy::math::Quat::IDENTITY,
                );
                assert_eq!(hit, Ok(false), "seed {seed}: the map is in a wall");
                assert!(
                    at.y - arena.surface_below(at).unwrap() < 0.75,
                    "seed {seed}"
                );
            }
        }
    }
}
