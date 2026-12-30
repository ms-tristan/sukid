//! Towns laid over a network's stations: a map made around a station with stairs to the surface
//! (Kedrovy around its [`ModuleKind::StationExit`]) is turned and moved so that its station is one
//! of the network's, which takes its place; its terrain is laid over the snowfield as a
//! [`Patch`], and the snowfield climbs or falls to meet its edges.
//!
//! The network grows as it does alone: the towns only choose among its stations, at random from the
//! seed among those they fit over. A town fits where nothing of the tunnels comes up through its
//! ground but its own station, no other station's stairs come up on it, inside its fog (see
//! [`crate::relief::FOG`]), and it overlaps no other town; one that fits nowhere is left out.

use bevy::math::{Vec2, Vec3, Vec3Swizzles};

use super::{Network, SURFACE, waiting_at};
use crate::city::rng::Rng;
use crate::city::{Element, Module};
use crate::pack::{AssetKind, MapPack};
use crate::relief::Patch;
use crate::terrain::Surface;

/// How many networks are grown for one with room for the towns: Kedrovy fits over one in four, and the store beside it
/// over one in seven.
const TRIES: u64 = 64;

/// The network of `seed` and its map, `towns` laid over it (see [`Network::map_with`]): grown again
/// from seeds derived from it until every town has room, as missions need them. The first one if
/// none has.
pub fn generate_under(
    seed: u64,
    params: &super::NetworkParams,
    towns: &[MapPack],
) -> (Network, MapPack) {
    let grown = |attempt: u64| {
        let derived = seed.wrapping_add(attempt.wrapping_mul(0xD1B5_4A32_D192_ED03));
        let network = super::generate(derived, params);
        let pack = network.map_with(towns);
        (network, pack)
    };
    (0..TRIES)
        .map(grown)
        .find(|(_, pack)| pack.map.patches.len() == towns.len())
        .unwrap_or_else(|| grown(0))
}

/// How far from a town's edge the snowfield climbs or falls to meet it, in meters.
const RAMP: f32 = 40.0;
/// How steep the snowfield's swell over a tunnel near a town is: gentle, its grid being coarse.
const SWELL: f32 = 0.1;

/// A vector of the ground plane turned by `yaw` (with `libm`, as the network's arcs: the same on
/// every machine, where [`crate::city::turn_by`] isn't, since what fits decides the network).
fn turned(v: Vec2, yaw: f32) -> Vec2 {
    let (sin, cos) = (libm::sinf(yaw), libm::cosf(yaw));
    Vec2::new(v.x * cos + v.y * sin, -v.x * sin + v.y * cos)
}

/// Where `p` of the map is on `patch`'s grid (see [`Patch::local`]).
fn local_on(patch: &Patch, p: Vec2) -> Vec2 {
    turned(p - patch.at, -patch.yaw)
}

/// Where a point of `patch`'s grid is on the map (see [`Patch::world`]).
fn world_on(patch: &Patch, local: Vec2) -> Vec2 {
    patch.at + turned(local, patch.yaw)
}
/// How deep what of the tunnels lies under a town stays under its ground, at least, in meters.
const COVER: f32 = 0.5;

/// How a town is moved over its station: turned by `turn` around its station's pivot `from`, which
/// goes to `to`.
#[derive(Clone, Copy, Debug)]
struct Placing {
    from: Vec3,
    to: Vec3,
    turn: f32,
}

impl Placing {
    fn turned(&self, v: Vec2) -> Vec2 {
        turned(v, self.turn)
    }

    /// Where a point of the town's ground plane goes.
    fn flat(&self, p: Vec2) -> Vec2 {
        self.to.xz() + self.turned(p - self.from.xz())
    }

    /// Where a point of the town goes, raised as its station is.
    fn point(&self, p: Vec3) -> Vec3 {
        let flat = self.flat(p.xz());
        Vec3::new(flat.x, p.y + self.rise(), flat.y)
    }

    fn rise(&self) -> f32 {
        self.to.y - self.from.y
    }
}

/// The station a town was made around: its one module with stairs to the surface.
fn anchor(town: &MapPack) -> Option<Module> {
    let mut stations = town
        .map
        .elements
        .iter()
        .filter_map(|element| match element {
            Element::Module(module) if module.kind.reaches_the_surface() => Some(*module),
            _ => None,
        });
    let anchor = stations.next()?;
    stations.next().is_none().then_some(anchor)
}

/// Whether an element can turn any amount: rows of houses and what is laid out along the axes
/// can't.
fn turns_freely(element: &Element) -> bool {
    match element {
        Element::Part(_) | Element::Module(_) | Element::Ground => true,
        Element::Ambient(_) | Element::Train(_) => true,
        other => other.freedom().turn.is_some(),
    }
}

impl Network {
    /// The network as a map (see [`Network::map`]), furnished for a journey if it is one's (see
    /// [`super::journey`]), with `towns` laid over some of its stations,
    /// each over one of the stations of its own station's kind it fits over (see the module's
    /// documentation), chosen from the seed. A town that fits nowhere, or wasn't made around one
    /// station with stairs to the surface, is left out.
    pub fn map_with(&self, towns: &[MapPack]) -> MapPack {
        let mut pack = MapPack::of(self.map());
        let mut taken: Vec<usize> = Vec::new();
        let mut rng = Rng::new(self.seed ^ 0x7057_5357);
        let parts = self.parts();
        let exits = crate::city::openings(&pack.map);
        for (number, town) in towns.iter().enumerate() {
            let Some(anchor) = anchor(town) else {
                continue;
            };
            let Some(terrain) = town.map.terrain.as_ref() else {
                continue;
            };
            let playable = town.map.half_extent;
            let free = town.map.elements.iter().all(turns_freely);
            let hosts: Vec<(usize, Patch, Placing)> =
                self.stations
                    .iter()
                    .map(|station| station.module)
                    .filter(|module| !taken.contains(module))
                    .filter_map(|index| {
                        let host = self.modules[index];
                        let placing = Placing {
                            from: anchor.pivot(),
                            to: host.pivot(),
                            turn: host.yaw - anchor.yaw,
                        };
                        let straight = placing.turned(Vec2::X).abs_diff_eq(Vec2::X, 1e-4);
                        if host.kind != anchor.kind || !(free || straight) {
                            return None;
                        }
                        let mut patch = Patch {
                            at: placing.flat(Vec2::ZERO),
                            yaw: placing.turn,
                            terrain: terrain.clone(),
                            sky: Some(town.map.sky),
                        };
                        raise(&mut patch, placing.rise());
                        soften(&mut patch, playable);
                        let others = parts.iter().filter(|part| part.module != index);
                        let on_its_ground = |at: Vec2| {
                            let half = patch.terrain.half_size();
                            local_on(&patch, at).abs().cmple(half).all()
                        };
                        let the_only_way_up = exits.iter().all(|exit| {
                            host.contains(exit.center) || !on_its_ground(exit.center.xz())
                        });
                        let fits =
                            the_only_way_up
                                && others.clone().all(|part| part.under(&patch, playable))
                                && pack.map.patches.iter().all(|other| {
                                    !other.bounds().overlaps(&patch.bounds().corners())
                                });
                        fits.then(|| {
                            embank(&mut patch, playable, others);
                            (index, patch, placing)
                        })
                    })
                    .collect();
            if hosts.is_empty() {
                continue;
            }
            let (host, patch, placing) = hosts[rng.pick(hosts.len())].clone();
            taken.push(host);
            lay(&mut pack, town, patch, placing, number + 1);
        }
        // The train waiting at the first station waits at one no town is over: the town's platform
        // is where players wake, its stairs leading into it.
        let free = self
            .stations
            .iter()
            .map(|s| s.module)
            .find(|m| !taken.contains(m));
        if taken.contains(&0)
            && let Some(train) = free.and_then(|free| waiting_at(&self.modules[free]))
            && let Some(waiting) =
                (pack.map.elements.iter_mut()).find(|element| matches!(element, Element::Train(_)))
        {
            *waiting = train;
        }
        meet_the_towns(&mut pack.map, &parts);
        self.furnish(&mut pack.map, &taken);
        pack
    }

    /// The bounds of every part of every module, on the map.
    fn parts(&self) -> Vec<Bounds> {
        self.modules
            .iter()
            .enumerate()
            .flat_map(|(index, module)| {
                module.kind.parts().map(move |part| {
                    let (center, half, yaw) = part.placed(module.pivot(), module.yaw).bounds();
                    Bounds {
                        module: index,
                        center,
                        half,
                        sin_cos: (libm::sinf(yaw), libm::cosf(yaw)),
                    }
                })
            })
            .collect()
    }
}

/// The box a module's part takes, turned round the vertical: as [`crate::city::Part::bounds`]
/// says, of the `module`th module.
struct Bounds {
    module: usize,
    center: Vec3,
    half: Vec3,
    sin_cos: (f32, f32),
}

impl Bounds {
    fn top(&self) -> f32 {
        self.center.y + self.half.y
    }

    /// How high the ground at `p` of a grid of `cell` meters must be for it to stay [`COVER`]
    /// under: flat over it and a cell's diagonal around (the ground between samples is no lower
    /// than the lowest of a cell's corners), falling by `slope` beyond.
    fn cover(&self, p: Vec2, cell: f32, slope: f32) -> f32 {
        let beyond = (self.distance(p) - cell * core::f32::consts::SQRT_2).max(0.0);
        self.top() + COVER + 0.1 - slope * beyond
    }

    /// How far `p` of the ground plane is from it, seen from above.
    fn distance(&self, p: Vec2) -> f32 {
        let (sin, cos) = self.sin_cos;
        let d = p - self.center.xz();
        // Turned back by its yaw, into its own frame.
        let local = Vec2::new(d.x * cos - d.y * sin, d.x * sin + d.y * cos);
        (local.abs() - self.half.xz()).max(Vec2::ZERO).length()
    }

    /// Whether it lies under the ground of `patch` where the town is played (`playable` around
    /// its middle): over its whole footprint, a metre apart.
    fn under(&self, patch: &Patch, playable: Vec2) -> bool {
        let (sin, cos) = self.sin_cos;
        let half = patch.terrain.half_size();
        let steps = (self.half.xz() * 2.0).ceil().max(Vec2::ONE);
        let (columns, rows) = (steps.x as u32, steps.y as u32);
        (0..=columns).all(|i| {
            (0..=rows).all(|j| {
                let t = Vec2::new(i as f32 / steps.x, j as f32 / steps.y) * 2.0 - Vec2::ONE;
                let v = t * self.half.xz();
                let p = self.center.xz() + Vec2::new(v.x * cos + v.y * sin, -v.x * sin + v.y * cos);
                let local = local_on(patch, p);
                local.abs().cmpgt(half.min(playable)).any()
                    || self.top() < patch.terrain.height_at(local) - COVER
            })
        })
    }
}

/// Raises the ground of `patch` by `rise`, as its town is raised.
fn raise(patch: &mut Patch, rise: f32) {
    let terrain = &mut patch.terrain;
    for row in 0..terrain.rows() {
        for column in 0..terrain.columns() {
            terrain.set_node(column, row, terrain.node(column, row) + rise);
        }
    }
}

/// Lowers the ground of `patch` outside where the town is played (`playable` around its middle) to
/// rise from its edge at 45° at most: what was the back of its horizon, a cliff no one saw, faces
/// the snowfield now.
fn soften(patch: &mut Patch, playable: Vec2) {
    let half = patch.terrain.half_size();
    let edges: Vec<f32> = (0..patch.terrain.rows())
        .flat_map(|row| (0..patch.terrain.columns()).map(move |column| (column, row)))
        .map(|(column, row)| {
            let local = patch.terrain.node_position(column, row);
            let inward = half - local.abs();
            // The nearest point of the edge.
            let edge = if inward.x < inward.y {
                Vec2::new(half.x.copysign(local.x), local.y)
            } else {
                Vec2::new(local.x, half.y.copysign(local.y))
            };
            patch.terrain.height_at(edge) + inward.min_element()
        })
        .collect();
    for row in 0..patch.terrain.rows() {
        for column in 0..patch.terrain.columns() {
            let local = patch.terrain.node_position(column, row);
            let cap = edges[row * patch.terrain.columns() + column];
            if local.abs().cmpgt(playable).any() && patch.terrain.node(column, row) > cap {
                patch.terrain.set_node(column, row, cap);
            }
        }
    }
}

/// Raises the ground of `patch` over the parts of tunnels it would leave uncovered, outside where
/// the town is played (`playable` around its middle, which they don't reach): into an embankment
/// over them, its sides at 45°.
fn embank<'a>(patch: &mut Patch, playable: Vec2, parts: impl Iterator<Item = &'a Bounds> + Clone) {
    for row in 0..patch.terrain.rows() {
        for column in 0..patch.terrain.columns() {
            let local = patch.terrain.node_position(column, row);
            if local.abs().cmple(playable).all() {
                continue;
            }
            let p = world_on(patch, local);
            let ground = patch.terrain.node(column, row);
            let needed = parts
                .clone()
                .map(|part| part.cover(p, patch.terrain.cell(), 1.0))
                .fold(ground, f32::max);
            if needed > ground {
                patch.terrain.set_node(column, row, needed);
            }
        }
    }
}

/// Lays `town`, the `number`th, over the network's map in `pack`: everything of it but its tunnels
/// and its flat ground, which the network has, moved as `placing` says.
fn lay(pack: &mut MapPack, town: &MapPack, mut patch: Patch, placing: Placing, number: usize) {
    let map = &mut pack.map;
    // Its assets go after the network's (and the other towns'): what refers to them by their
    // place among those of their kind counts from there.
    let count = |kind: AssetKind| {
        let count = pack.assets.iter().filter(|a| a.kind == kind).count();
        u8::try_from(count).unwrap_or(u8::MAX)
    };
    let (models, textures) = (count(AssetKind::Model), count(AssetKind::Texture));
    pack.assets.extend(town.assets.iter().cloned());
    let groups = u16::try_from(map.groups.len()).unwrap_or(u16::MAX);
    map.groups.extend(
        town.map
            .groups
            .iter()
            .map(|group| format!("Town {number}/{group}")),
    );
    // What stands beyond its terrain is its horizon, which the network's snowfield replaces.
    let half = patch.terrain.half_size();
    let on_its_ground = |at: Vec2| at.abs().cmple(half).all();
    for element in &town.map.elements {
        let mut element = *element;
        let at = match &element {
            Element::Part(part) => Some(part.at.xz()),
            other => other.anchor(),
        };
        if !at.is_none_or(on_its_ground) {
            continue;
        }
        match &mut element {
            Element::Module(_) | Element::Ground => continue,
            Element::Part(part) => {
                part.at = placing.point(part.at);
                part.yaw += placing.turn;
                if part.group > 0 {
                    part.group = part.group.saturating_add(groups);
                }
            }
            other => {
                if let Element::Imported(model) = other {
                    model.asset = model.asset.saturating_add(models);
                    model.texture = model.texture.map(|t| t.saturating_add(textures));
                }
                if let Some(pose) = other.pose() {
                    let at = placing.flat(pose.ground_position());
                    // Lifted to the ground, which is raised with it.
                    other.set_pose(crate::pose::Pose {
                        position: Vec3::new(at.x, pose.position.y, at.y),
                        yaw: pose.yaw + placing.turn,
                        ..pose
                    });
                } else {
                    other.translate(placing.flat(Vec2::ZERO));
                }
            }
        }
        map.elements.push(element);
    }
    let moved = |pose: crate::pose::Pose| crate::pose::Pose {
        position: placing.point(pose.position),
        yaw: pose.yaw + placing.turn,
        ..pose
    };
    for prop in town
        .map
        .props
        .iter()
        .filter(|p| on_its_ground(p.pose.ground_position()))
    {
        let mut prop = *prop;
        prop.pose = moved(prop.pose);
        map.props.push(prop);
    }
    for creature in town.map.creatures.iter().filter(|c| on_its_ground(c.at())) {
        let mut creature = *creature;
        creature.pose = moved(creature.pose);
        map.creatures.push(creature);
    }
    map.spawns
        .extend(town.map.spawns.iter().copied().map(moved));
    let terrain = &mut patch.terrain;
    for row in 0..terrain.rows() - 1 {
        for column in 0..terrain.columns() - 1 {
            if let Some(slot) = terrain.surface(column, row).custom_slot() {
                let slot = slot.saturating_add(textures);
                terrain.set_surface(column, row, Surface::Custom(slot));
            }
        }
    }
    // The map holds the town whole, and room around it.
    let half = terrain.half_size();
    for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let corner = patch.world(Vec2::new(x, z) * half);
        map.half_extent = map.half_extent.max(corner.abs() + Vec2::splat(RAMP));
    }
    map.patches.push(patch);
}

/// The snowfield climbs or falls to meet the towns' edges, over [`RAMP`] meters around each, and
/// covers the whole map; where that leaves a tunnel's `parts` too little cover, it swells over them.
fn meet_the_towns(map: &mut crate::map::Map, parts: &[Bounds]) {
    if map.patches.is_empty() {
        return;
    }
    let Ok(mut snowfield) =
        crate::terrain::Terrain::covering(map.half_extent, crate::terrain::DEFAULT_CELL)
    else {
        return;
    };
    for row in 0..snowfield.rows() {
        for column in 0..snowfield.columns() {
            let p = snowfield.node_position(column, row);
            let nearest = map
                .patches
                .iter()
                .map(|patch| {
                    let local = local_on(patch, p);
                    let half = patch.terrain.half_size();
                    let edge = local.clamp(-half, half);
                    (local.distance(edge), patch.terrain.height_at(edge))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((distance, edge)) = nearest.filter(|&(distance, _)| distance < RAMP) else {
                snowfield.set_node(column, row, SURFACE);
                continue;
            };
            let t = distance / RAMP;
            let height = edge + (SURFACE - edge) * t * t * (3.0 - 2.0 * t);
            // Where it was lowered to meet a town, over what the snowfield covers alone (not a
            // station's entrance standing on it).
            let needed = parts
                .iter()
                .filter(|part| part.top() + COVER < SURFACE && part.top() + COVER + 0.1 > height)
                .map(|part| part.cover(p, snowfield.cell(), SWELL))
                .fold(height, f32::max);
            snowfield.set_node(column, row, needed);
        }
    }
    // The towns' edges follow the snowfield where it is cut along them: no crack between the two.
    for patch in &mut map.patches {
        let (columns, rows) = (patch.terrain.columns(), patch.terrain.rows());
        for row in 0..rows {
            for column in 0..columns {
                if row == 0 || column == 0 || row == rows - 1 || column == columns - 1 {
                    let p = world_on(patch, patch.terrain.node_position(column, row));
                    patch.terrain.set_node(column, row, snowfield.height_at(p));
                }
            }
        }
    }
    map.terrain = Some(snowfield);
}
