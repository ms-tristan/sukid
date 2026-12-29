//! The whole ground of a map: its [`Terrain`], and the finer terrains of the towns laid over it
//! ([`Patch`]). A network of tunnels spans a kilometre under a coarse snowfield, and a town over one
//! of its stations keeps the fine grid its dug shelter and pits were made on: one grid can't hold
//! both (see [`crate::terrain::MAX_SAMPLES`]).
//!
//! Inside a patch's bounds the ground is the patch's, and the map's terrain is cut away there, as
//! at a hole: the collision shape, the picture and the heights all read the same grid at a point.

use bevy::math::{Vec2, Vec3, Vec3Swizzles};
use serde::{Deserialize, Serialize};

use crate::city::turn_by;
use crate::sky::MapSky;
use crate::terrain::{Hole, MAX_HEIGHT, Surface, Terrain};

/// How wide the fog round a town is, in meters: the last of its ground on every side, its horizon,
/// where nothing is played. It is thickest halfway, and nobody walks through that, from the town
/// nor from the snowfield: a town is left by its station alone.
pub const FOG: f32 = 60.0;
/// How much of the way to the middle of the fog leads to its thickest: what is left is as thick, a
/// few meters no one gets into.
const THICKEST: f32 = 0.9;

/// A town's terrain laid over the map's: its grid centered on `at`, turned by `yaw`, and the sky
/// over it, the town's own (a winter night over Kedrovy), which clients see while they are in it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Patch {
    pub at: Vec2,
    pub yaw: f32,
    pub terrain: Terrain,
    #[serde(default)]
    pub sky: Option<MapSky>,
}

impl Patch {
    /// Where `p` of the map is on its grid.
    pub fn local(&self, p: Vec2) -> Vec2 {
        turn_by(p - self.at, -self.yaw)
    }

    /// Where a point of its grid is on the map.
    pub fn world(&self, local: Vec2) -> Vec2 {
        self.at + turn_by(local, self.yaw)
    }

    /// Whether its ground is the ground at `p`.
    pub fn covers(&self, p: Vec2) -> bool {
        self.local(p).abs().cmple(self.terrain.half_size()).all()
    }

    /// How thick the fog round the town is at `p`: from 0, out of it, to 1.
    pub fn fog(&self, p: Vec2) -> f32 {
        thickness(self.off_the_middle(self.local(p)).max_element())
    }

    /// Half the size of its ground the fog leaves clear.
    pub fn clear(&self) -> Vec2 {
        (self.terrain.half_size() - FOG).max(Vec2::ZERO)
    }

    /// How far `local` (on its grid) is out of the middle of the fog, along each side: below zero on
    /// the town's side of it.
    fn off_the_middle(&self, local: Vec2) -> Vec2 {
        local.abs() - (self.terrain.half_size() - FOG / 2.0)
    }

    /// The `velocity` a body at `p` keeps in the fog: the thicker it is, the slower it goes further
    /// in, to a stop where it is thickest. Along it and back out, it goes as fast as ever.
    pub fn slowed(&self, p: Vec2, velocity: Vec2) -> Vec2 {
        if self.fog(p) == 0.0 {
            return velocity;
        }
        let local = self.local(p);
        let off = self.off_the_middle(local);
        let kept = Vec2::new(1.0 - thickness(off.x), 1.0 - thickness(off.y));
        // Away from the town's middle, along each side.
        let out = local.signum();
        let mut speed = turn_by(velocity, -self.yaw) * out;
        if off.max_element() < 0.0 {
            speed = speed.min(speed * kept);
        } else if off.x > off.y {
            speed.x = speed.x.max(speed.x * kept.x);
        } else {
            speed.y = speed.y.max(speed.y * kept.y);
        }
        turn_by(speed * out, self.yaw)
    }

    /// Its bounds, as a hole of the ground under it (whatever the height).
    pub fn bounds(&self) -> Hole {
        let half = self.terrain.half_size();
        Hole {
            center: Vec3::new(self.at.x, MAX_HEIGHT / 2.0, self.at.y),
            half: Vec3::new(half.x, MAX_HEIGHT, half.y),
            yaw: self.yaw,
        }
    }

    /// A hole of the map, on its grid.
    fn hole_on(&self, hole: &Hole) -> Hole {
        let flat = self.local(hole.center.xz());
        Hole {
            center: Vec3::new(flat.x, hole.center.y, flat.y),
            yaw: hole.yaw - self.yaw,
            ..*hole
        }
    }
}

/// How thick a town's fog is `off` meters from its middle, on either side.
fn thickness(off: f32) -> f32 {
    ((1.0 - off.abs() / (FOG / 2.0)) / THICKEST).clamp(0.0, 1.0)
}

/// How far down a patch's edge hangs, in meters: where the map's coarser grid meets it, the two
/// differ by centimetres between their samples, and the cracks would let the sky through.
const SKIRT: f32 = 1.0;

/// A grid of the ground, where it lies on the map and the holes cut in it (on the grid).
pub struct Grid<'a> {
    pub terrain: &'a Terrain,
    pub at: Vec2,
    pub yaw: f32,
    pub holes: Vec<Hole>,
    /// Whether it is a patch, whose edge hangs down (see [`Grid::skirt`]).
    pub patch: bool,
}

impl Grid<'_> {
    /// Where a point of the grid is on the map.
    pub fn world(&self, local: Vec3) -> Vec3 {
        let flat = self.at + turn_by(local.xz(), self.yaw);
        Vec3::new(flat.x, local.y, flat.y)
    }

    /// The quads hanging [`SKIRT`] down from a patch's edge, on the grid, round it: none for
    /// the map's terrain. Drawn from both sides.
    pub fn skirt(&self) -> Vec<[Vec3; 4]> {
        if !self.patch {
            return Vec::new();
        }
        let terrain = self.terrain;
        let (last_column, last_row) = (terrain.columns() - 1, terrain.rows() - 1);
        let ring = (0..last_column)
            .map(|c| (c, 0))
            .chain((0..last_row).map(|r| (last_column, r)))
            .chain((1..=last_column).rev().map(|c| (c, last_row)))
            .chain((1..=last_row).rev().map(|r| (0, r)));
        let point = |(column, row): (usize, usize)| {
            let at = terrain.node_position(column, row);
            Vec3::new(at.x, terrain.node(column, row), at.y)
        };
        let nodes: Vec<Vec3> = ring.map(point).collect();
        (0..nodes.len())
            .map(|i| {
                let (a, b) = (nodes[i], nodes[(i + 1) % nodes.len()]);
                [a, b, b - Vec3::Y * SKIRT, a - Vec3::Y * SKIRT]
            })
            .collect()
    }

    /// A direction of the grid, on the map.
    pub fn turned(&self, local: Vec3) -> Vec3 {
        let flat = turn_by(local.xz(), self.yaw);
        Vec3::new(flat.x, local.y, flat.y)
    }
}

/// The ground of a map, as its [`Terrain`] and [`Patch`]es say: flat at 0 if it has neither.
#[derive(Clone, Copy, Debug, Default)]
pub struct Relief<'a> {
    pub terrain: Option<&'a Terrain>,
    pub patches: &'a [Patch],
}

impl<'a> Relief<'a> {
    /// Whether the ground is the old flat floor, without relief.
    pub fn is_flat(self) -> bool {
        self.terrain.is_none() && self.patches.is_empty()
    }

    /// The grid the ground at `p` is on, `p` on it, and how it is turned.
    fn grid_at(self, p: Vec2) -> Option<(&'a Terrain, Vec2, f32)> {
        self.patches
            .iter()
            .find(|patch| patch.covers(p))
            .map(|patch| (&patch.terrain, patch.local(p), patch.yaw))
            .or_else(|| self.terrain.map(|terrain| (terrain, p, 0.0)))
    }

    /// The height of the ground at `p`, if there is relief.
    pub fn height_at(self, p: Vec2) -> Option<f32> {
        self.grid_at(p)
            .map(|(terrain, local, _)| terrain.height_at(local))
    }

    /// Which way the ground faces at `p`, if there is relief.
    pub fn normal_at(self, p: Vec2) -> Option<Vec3> {
        self.grid_at(p).map(|(terrain, local, yaw)| {
            let normal = terrain.normal_at(local);
            let flat = turn_by(normal.xz(), yaw);
            Vec3::new(flat.x, normal.y, flat.y)
        })
    }

    /// What the ground at `p` is painted with, if there is relief.
    pub fn surface_at(self, p: Vec2) -> Option<Surface> {
        self.grid_at(p)
            .map(|(terrain, local, _)| terrain.surface_at(local))
    }

    /// The highest imported texture any grid is painted with (see [`Surface::Custom`]).
    pub fn highest_custom_slot(self) -> Option<u8> {
        self.terrain
            .into_iter()
            .chain(self.patches.iter().map(|patch| &patch.terrain))
            .filter_map(Terrain::highest_custom_slot)
            .max()
    }

    /// Every grid of the ground with the holes cut in it: the map's terrain where no patch lies,
    /// each patch over its bounds, a hole of the ground cut in the grid its middle is on.
    pub fn grids(self, holes: &[Hole]) -> Vec<Grid<'a>> {
        let on_a_patch = |hole: &Hole| {
            self.patches
                .iter()
                .position(|patch| patch.covers(hole.center.xz()))
        };
        let base = self.terrain.map(|terrain| Grid {
            terrain,
            at: Vec2::ZERO,
            yaw: 0.0,
            holes: holes
                .iter()
                .filter(|hole| on_a_patch(hole).is_none())
                .copied()
                .chain(self.patches.iter().map(Patch::bounds))
                .collect(),
            patch: false,
        });
        let patches = self.patches.iter().enumerate().map(|(index, patch)| Grid {
            terrain: &patch.terrain,
            at: patch.at,
            yaw: patch.yaw,
            holes: holes
                .iter()
                .filter(|hole| on_a_patch(hole) == Some(index))
                .map(|hole| patch.hole_on(hole))
                .collect(),
            patch: true,
        });
        base.into_iter().chain(patches).collect()
    }

    /// The triangles bodies meet, on the map: every grid's (see [`Terrain::mesh`]).
    pub fn mesh(self, holes: &[Hole]) -> (Vec<Vec3>, Vec<[u32; 3]>) {
        let mut vertices = Vec::new();
        let mut triangles = Vec::new();
        for grid in self.grids(holes) {
            let (own, faces) = grid.terrain.mesh(&grid.holes);
            let first = vertices.len() as u32;
            vertices.extend(own.into_iter().map(|v| grid.world(v)));
            triangles.extend(faces.into_iter().map(|face| face.map(|i| i + first)));
        }
        (vertices, triangles)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f32::consts::FRAC_PI_2;

    /// A map's flat terrain at 1 m, and a patch at 3 m a quarter turn round, 10 m east.
    fn ground() -> (Terrain, Vec<Patch>) {
        let mut base = Terrain::flat(4.0, 11, 11).unwrap();
        let mut fine = Terrain::flat(1.0, 5, 3).unwrap();
        for (terrain, height) in [(&mut base, 1.0), (&mut fine, 3.0)] {
            for column in 0..terrain.columns() {
                for row in 0..terrain.rows() {
                    terrain.set_node(column, row, height);
                }
            }
        }
        let patch = Patch {
            at: Vec2::new(10.0, 0.0),
            yaw: FRAC_PI_2,
            terrain: fine,
            sky: None,
        };
        (base, vec![patch])
    }

    #[test]
    fn the_ground_is_the_patchs_over_it_and_the_terrains_around() {
        let (base, patches) = ground();
        let relief = Relief {
            terrain: Some(&base),
            patches: &patches,
        };
        // Two meters long, one wide, turned a quarter: two meters along z.
        assert_eq!(relief.height_at(Vec2::new(10.0, 1.9)), Some(3.0));
        assert_eq!(relief.height_at(Vec2::new(10.0, 2.1)), Some(1.0));
        assert_eq!(relief.height_at(Vec2::new(11.1, 0.0)), Some(1.0));
        assert_eq!(Relief::default().height_at(Vec2::ZERO), None);
    }

    #[test]
    fn the_fog_stops_who_goes_in_from_either_side_and_lets_them_back_out() {
        let patch = Patch {
            at: Vec2::new(10.0, 0.0),
            yaw: 0.4,
            terrain: Terrain::flat(10.0, 31, 21).unwrap(),
            sky: None,
        };
        // 150 m by 100 m around its middle, the fog over the last 60 m, thickest at 120 m by 70 m.
        assert_eq!(patch.clear(), Vec2::new(90.0, 40.0));
        assert_eq!(patch.fog(patch.world(Vec2::new(89.0, 39.0))), 0.0);
        assert_eq!(patch.fog(patch.world(Vec2::new(0.0, -70.0))), 1.0);
        assert_eq!(patch.fog(patch.world(Vec2::new(151.0, 0.0))), 0.0);
        let walk = |from: Vec2, way: Vec2| {
            let mut at = patch.world(from);
            let velocity = turn_by(way.normalize() * 10.0, patch.yaw);
            for _ in 0..(120 * 64) {
                at += patch.slowed(at, velocity) / 64.0;
            }
            patch.local(at)
        };
        let is_in = |p: Vec2| p.abs().cmplt(Vec2::new(120.0, 70.0)).all();
        for i in 0..48 {
            let way = Vec2::from_angle(i as f32 * core::f32::consts::TAU / 48.0);
            for from in [Vec2::new(60.0, 30.0), Vec2::new(-85.0, -35.0)] {
                assert!(is_in(walk(from, way)), "out from {from} along {way}");
            }
            // From outside, towards every place of the town.
            let from = way * 250.0;
            for to in [Vec2::ZERO, Vec2::new(110.0, 60.0), Vec2::new(-110.0, 65.0)] {
                let mut at = patch.world(from);
                for _ in 0..(60 * 64) {
                    let velocity = (patch.world(to) - at).normalize() * 10.0;
                    at += patch.slowed(at, velocity) / 64.0;
                }
                assert!(!is_in(patch.local(at)), "in from {from} to {to}");
            }
        }
        // Where it is thickest, nothing goes further in, and nothing slows who turns back.
        let deep = patch.world(Vec2::new(119.0, 0.0));
        let out = turn_by(Vec2::X * 6.0, patch.yaw);
        assert!(patch.slowed(deep, out).length() < 1e-4);
        assert!(patch.slowed(deep, -out).distance(-out) < 1e-4);
    }

    #[test]
    fn the_terrain_is_cut_where_a_patch_lies_and_the_patch_drawn_there() {
        let (base, patches) = ground();
        let relief = Relief {
            terrain: Some(&base),
            patches: &patches,
        };
        let (vertices, triangles) = relief.mesh(&[]);
        let area = |height: f32| {
            triangles
                .iter()
                .map(|t| t.map(|i| vertices[i as usize]))
                .filter(|t| t.iter().all(|v| (v.y - height).abs() < 1e-3))
                .map(|[a, b, c]| (b - a).cross(c - a).length() / 2.0)
                .sum::<f32>()
        };
        let grids = relief.grids(&[]);
        assert!(grids[0].skirt().is_empty());
        // Round the patch: four cells along, two across, twice.
        assert_eq!(grids[1].skirt().len(), 12);
        // The patch is 4 m by 2 m; the terrain 40 m square, less that.
        assert!((area(3.0) - 8.0).abs() < 1e-3, "{}", area(3.0));
        assert!((area(1.0) - 1592.0).abs() < 1e-2, "{}", area(1.0));
    }
}
