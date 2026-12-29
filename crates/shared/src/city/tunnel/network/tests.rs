use super::*;
use crate::arena::Arena;
use crate::city::tunnel::Portal;
use crate::city::turn_by;
use core::f32::consts::TAU;

fn same_angle(a: f32, b: f32) -> bool {
    let d = (a - b).rem_euclid(TAU);
    d.min(TAU - d) < 1e-3
}

/// A hash of the network as its map file writes it: a change of a single millimetre changes it.
fn fingerprint(network: &Network) -> u64 {
    hash(&network.map().to_ron().expect("written"))
}

fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[test]
fn the_exact_turns_agree_with_the_modules() {
    for &kind in ModuleKind::ALL {
        for portal in kind.portals() {
            let eighths = portal.yaw / FRAC_PI_4;
            assert!((eighths - eighths.round()).abs() < 1e-4, "{kind:?}");
        }
        for octant in 0..8u8 {
            let at = Vec2::new(12.5, -7.25);
            let module = Module {
                kind,
                at,
                height: 0.0,
                yaw: f32::from(octant) * FRAC_PI_4,
            };
            let world = module.portals();
            assert_eq!(world.len(), shape(kind).exits.len() + 1, "{kind:?}");
            for (&(exit, turn, _), portal) in shape(kind).exits.iter().zip(&world[1..]) {
                let placed = place(exit, at, octant);
                let actual = Vec2::new(portal.at.x, portal.at.z);
                assert!(placed.distance(actual) < 1e-3, "{kind:?} {octant}");
                let yaw = f32::from((turn + octant) % 8) * FRAC_PI_4;
                assert!(same_angle(yaw, portal.yaw), "{kind:?} {octant}");
            }
        }
        for rail in kind.rails() {
            for s in [0.0, rail.length / 3.0, rail.length] {
                let p = rail.point(s);
                assert!(point(&rail, s).distance(Vec2::new(p.x, p.z)) < 1e-3);
            }
        }
    }
}

#[test]
fn the_same_seed_grows_the_same_network() {
    let params = NetworkParams::default();
    assert_eq!(generate(7, &params), generate(7, &params));
    assert_ne!(generate(7, &params).modules, generate(8, &params).modules);
}

/// Grown on another machine (the CI's), the networks must be these. A module changed in the
/// editor changes them too: then check the networks by eye (the `tunnel_network` example) and
/// write the new values.
#[test]
fn the_network_is_the_same_on_every_machine() {
    let params = NetworkParams::default();
    let prints: Vec<u64> = [1, 2, 3]
        .iter()
        .map(|&seed| fingerprint(&generate(seed, &params)))
        .collect();
    assert_eq!(
        prints,
        [
            4451393790563896287,
            14257510272111231090,
            18108164514496695622
        ]
    );
    // What a journey has in its tunnels as well.
    let journey = generate(1, &NetworkParams::JOURNEY).map_with(&[]).map;
    let text = journey.to_ron().expect("written");
    assert_eq!(hash(&text), 18091093339375422006);
}

/// Points along the middle of every shell and rail of a module, in the world.
fn shell_points(module: &Module) -> Vec<Vec2> {
    module
        .kind
        .parts()
        .filter_map(|part| part.placed(module.pivot(), module.yaw).stretch())
        .flat_map(|stretch| {
            let pieces = (stretch.length / 1.0).ceil() as usize;
            (0..=pieces).map(move |i| {
                let p = stretch.point(stretch.length * i as f32 / pieces as f32);
                Vec2::new(p.x, p.z)
            })
        })
        .collect()
}

/// Whether two modules are joined: a portal of one on a portal of the other.
fn joined(a: &Module, b: &Module) -> bool {
    let theirs = b.portals();
    a.portals()
        .iter()
        .any(|p| theirs.iter().any(|q| p.at.distance(q.at) < 0.01))
}

/// Whether a point is in a chamber's box, or nearer to it than a shell's radius.
fn in_chamber(station: &Module, p: Vec2) -> bool {
    let local = turn_by(p - station.at, -station.yaw);
    let (min, max) = station.kind.extent();
    let margin = RADIUS - 0.05;
    (min.x..=max.x).contains(&local.x) && (min.z - margin..=max.z + margin).contains(&local.y)
}

fn check(network: &Network, params: &NetworkParams) {
    let seed = network.seed;
    let modules = &network.modules;
    assert!(
        network.track >= 0.9 * params.length,
        "seed {seed}: {} m",
        network.track
    );
    assert_eq!(network.junctions, params.junctions, "seed {seed}");
    assert!(network.stations.len() >= 2, "seed {seed}");
    assert!(network.stations.iter().any(|s| s.surface), "seed {seed}");

    // Every portal meets another, facing it: no tunnel is left open.
    let portals: Vec<(usize, Portal)> = modules
        .iter()
        .enumerate()
        .flat_map(|(i, m)| m.portals().into_iter().map(move |p| (i, p)))
        .collect();
    for &(i, p) in &portals {
        let met = portals
            .iter()
            .filter(|&&(j, q)| {
                j != i
                    && p.at.distance(q.at) < 0.01
                    && same_angle(p.yaw, q.yaw + core::f32::consts::PI)
            })
            .count();
        assert_eq!(met, 1, "seed {seed}: module {i} at {}", p.at);
    }

    // One track: from the first rail, every rail is reached, whichever way it was laid.
    let rails: Vec<(usize, Stretch)> = modules
        .iter()
        .enumerate()
        .flat_map(|(i, m)| m.rails().into_iter().map(move |r| (i, r)))
        .collect();
    let ends = |r: &Stretch| [r.start, r.end().0];
    let mut reached = vec![false; rails.len()];
    let mut stack = vec![0];
    reached[0] = true;
    while let Some(a) = stack.pop() {
        for b in 0..rails.len() {
            let touch = ends(&rails[a].1)
                .iter()
                .any(|p| ends(&rails[b].1).iter().any(|q| p.distance(*q) < 0.01));
            if !reached[b] && touch {
                reached[b] = true;
                stack.push(b);
            }
        }
    }
    assert!(reached.iter().all(|&r| r), "seed {seed}: the track is cut");
    for station in &network.stations {
        assert!(rails.iter().any(|&(i, _)| i == station.module));
    }

    // No two tunnels that aren't joined come within two shells' radii of each other, nor into a
    // station's hall; nothing goes past the limits.
    let points: Vec<Vec<Vec2>> = modules.iter().map(shell_points).collect();
    let limit = params.half_extent - RADIUS + 0.05;
    for (i, a) in modules.iter().enumerate() {
        assert!(
            points[i].iter().all(|p| p.abs().max_element() <= limit),
            "seed {seed}: module {i} past the limits"
        );
        for (j, b) in modules.iter().enumerate().skip(i + 1) {
            if joined(a, b) || a.at.distance(b.at) > 200.0 {
                continue;
            }
            for p in &points[i] {
                for q in &points[j] {
                    assert!(
                        p.distance(*q) >= 2.0 * RADIUS - 0.05,
                        "seed {seed}: modules {i} and {j} overlap at {p}"
                    );
                }
            }
            for (station, other) in [(a, j), (b, i)] {
                let chamber = matches!(
                    station.kind.course(),
                    Course::Station | Course::JunctionLeft | Course::JunctionRight
                );
                if chamber {
                    assert!(
                        !points[other].iter().any(|&p| in_chamber(station, p)),
                        "seed {seed}: module {other} runs through the chamber at {}",
                        station.at
                    );
                }
            }
        }
    }
}

#[test]
fn networks_never_overlap_and_are_one_track_with_stations_to_the_surface() {
    let params = NetworkParams::default();
    for seed in 0..200 {
        check(&generate(seed, &params), &params);
    }
}

#[test]
fn small_and_crowded_networks_hold_too() {
    let params = NetworkParams {
        length: 800.0,
        junctions: 3,
        spurs: 0,
        station_spacing: 150.0,
        surface_share: 0.2,
        half_extent: 220.0,
        introduction: false,
    };
    for seed in 0..200 {
        check(&generate(seed, &params), &params);
    }
}

#[test]
fn a_network_may_begin_with_the_introduction() {
    let params = NetworkParams {
        introduction: true,
        ..Default::default()
    };
    for seed in 0..200 {
        let network = generate(seed, &params);
        let [first, introduction, ..] = network.modules[..] else {
            panic!("seed {seed}: no introduction");
        };
        assert_eq!(introduction.kind, ModuleKind::Introduction, "seed {seed}");
        assert_eq!(introduction.portals()[0].at, first.portals()[0].at);
        check(&network, &params);
    }
}

#[test]
fn a_journeys_spurs_end_after_a_module_or_two() {
    let params = NetworkParams::JOURNEY;
    for seed in 0..200 {
        let network = generate(seed, &params);
        check(&network, &params);
        assert_eq!(network.spurs, params.spurs, "seed {seed}");
        // From each junction's branch, on to its dead end.
        let next = |at: Vec3, from: usize| {
            (network.modules.iter().enumerate()).find(|(index, module)| {
                *index != from && module.portals()[0].at.distance(at) < 0.01
            })
        };
        let short = (network.modules.iter().enumerate())
            .filter(|(_, module)| module.kind.course().exits().len() == 2)
            .filter(|&(junction, module)| {
                let mut from = junction;
                let mut at = module.portals()[2].at;
                for _ in 0..3 {
                    let Some((index, module)) = next(at, from) else {
                        return false;
                    };
                    let Some(exit) = module.portals().get(1).copied() else {
                        return module.kind.course() == Course::DeadEnd;
                    };
                    (from, at) = (index, exit.at);
                }
                false
            })
            .count();
        assert!(short >= params.spurs, "seed {seed}: {short}");
    }
}

#[test]
fn its_map_is_a_map_of_its_modules() {
    let network = generate(5, &NetworkParams::default());
    let map = network.map();
    map.check().expect("a sound map");
    let arena = Arena::new(&map);
    let rails: usize = network.modules.iter().map(|m| m.rails().len()).sum();
    assert_eq!(arena.rails().len(), rails);
    // One switch a junction, wherever its rails were turned round.
    let junctions = (network.modules.iter())
        .filter(|m| m.kind.course().exits().len() == 2)
        .count();
    assert!(junctions > 0);
    assert_eq!(arena.rails().switches().len(), junctions);
    assert!(network.reach.cmplt(map.half_extent).all());
    // Under a snowfield, which only the stations' stairs come up through.
    let terrain = map.terrain.as_ref().expect("a surface");
    assert!(terrain.half_size().cmpge(map.half_extent).all());
    assert_eq!(terrain.height_at(Vec2::ZERO), SURFACE);
    for kind in ModuleKind::ALL
        .iter()
        .filter(|kind| !kind.reaches_the_surface())
    {
        let top = kind.extent().1.y;
        assert!(top < SURFACE - 0.5, "{kind:?} rises {top} m");
    }
    for spawn in arena.spawn_points() {
        assert!(
            !arena.is_underground(spawn) && arena.clamp(spawn) == spawn,
            "{spawn}"
        );
    }
}

/// What a module is made of is inside its footprint: every corner of its solid blocks is within a
/// circle (lamps and cables hang inside the shells).
#[test]
fn the_footprint_covers_every_block() {
    for &kind in ModuleKind::ALL {
        for part in kind.parts() {
            let crate::city::PartShape::Box { .. } = part.shape else {
                continue;
            };
            let (center, half, yaw) = part.bounds();
            for (sx, sz) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
                let corner = Vec2::new(center.x, center.z)
                    + turn_by(Vec2::new(sx * half.x, sz * half.z), yaw);
                let covered = shape(kind)
                    .circles
                    .iter()
                    .any(|c| c.distance(corner) <= RADIUS + 0.1);
                assert!(covered, "{kind:?}: {corner} is outside");
            }
        }
    }
}

#[test]
fn a_train_waits_at_the_first_platform() {
    let arena = Arena::new(&generate(1, &NetworkParams::default()).map());
    let [train] = arena.trains() else {
        panic!("{:?}", arena.trains());
    };
    assert_eq!((train.cars, train.dead), (FIRST_TRAIN, false));
    let middle = &train.middle;
    // Where trains stop, a short walk from where players appear.
    assert_eq!(Some(middle), arena.stops().first());
    let at = crate::train::rail::point(arena.rails(), *middle);
    assert!(
        at.distance(arena.spawn_points().next().unwrap()) < 50.0,
        "{at}"
    );
}
