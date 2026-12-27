//! What a journey meets in its tunnels: rockfalls that block the track, and the map of the lines to find,
//! which shows them.
//!
//! Only a network that begins with the introduction has any: its players all start there, so which side of a
//! rockfall they are on is known. What clears it, a barrel, is always on theirs (see [`super::super::dressing`]):
//! each rockfall has a station of its own before it, with nothing else in between. None is on the way to a
//! town, whose guns set the barrels off, nor to the map.

use bevy::math::{Vec2, Vec3};
use core::f32::consts::{FRAC_PI_4, PI};

use super::{Course, ModuleKind, Network, place, shape};
use crate::city::Module;
use crate::city::rng::Rng;
use crate::city::tunnel::dressing;
use crate::decorations::DecorationKind;
use crate::map::{Map, Placement};
use crate::props::PropKind;

/// How many rockfalls a journey has at most: fewer where its lines have no place for them.
const ROCKFALLS: usize = 2;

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
        for module in self.blocked(&free) {
            map.props.push(rockfall(&self.modules[module]));
        }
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
        // Most journeys have some.
        assert!(blocked[0] < 6 && blocked[ROCKFALLS] > 30, "{blocked:?}");
    }

    #[test]
    fn nothing_blocks_the_way_to_the_town() {
        let kedrovy = include_bytes!("../../../../maps/kedrovy.sukmap");
        let kedrovy = MapPack::from_bytes(kedrovy).unwrap();
        let (network, pack) = generate_under(3, &NetworkParams::JOURNEY, &[kedrovy]);
        assert!(!pack.map.patches.is_empty(), "no town: this tests nothing");
        let arena = Arena::new(&pack.map);
        let reached = within_reach(&network, &rockfalls(&network, &pack.map));
        let is_reached = (network.stations.iter()).any(|station| {
            let middle = network.modules[station.module].portals();
            let middle = (middle[0].at + middle[1].at) / 2.0;
            arena.is_in_a_town(middle) && reached.contains(&station.module)
        });
        assert!(is_reached);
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
