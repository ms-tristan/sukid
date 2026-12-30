//! The relief of a map: a grid of heights the ground follows.
//!
//! It is part of the [`Map`](crate::map::Map), so the server, the clients and the editor all read
//! the same one, and movement stays a pure function of the [`Arena`](crate::arena::Arena) built
//! from it. Heights are whole centimeters (`u16`), never below the old flat floor at 0: that keeps
//! the file small (every player downloads it) and makes sampling exact on every machine.
//!
//! The grid is centered on the origin. Between two samples the ground is made of triangles, cut
//! along the diagonal from the corner closest to the origin: the collision shape, the picture and
//! [`Terrain::height_at`] all use these very triangles, so they can't disagree.

use bevy::math::{Vec2, Vec3, Vec3Swizzles};
use core::fmt::Write;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// The most samples a terrain may have: each one is a vertex of the collision mesh and of the drawn
/// one (about 32,000 triangles at most), and a few bytes that every player downloads.
pub const MAX_SAMPLES: usize = 16_384;

/// How far apart two samples are by default, in meters.
pub const DEFAULT_CELL: f32 = 4.0;

/// The highest the ground may be, in meters.
pub const MAX_HEIGHT: f32 = u16::MAX as f32 * UNIT;

/// How high one unit of the stored heights is, in meters.
const UNIT: f32 = 0.01;

/// Why a terrain can't be used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TerrainError {
    #[error("a terrain needs at least two samples along each side")]
    TooSmall,
    #[error("a terrain has at most {MAX_SAMPLES} samples")]
    TooBig,
    #[error("the distance between samples must be positive")]
    NoCell,
    #[error("the terrain doesn't have as many heights as it says")]
    WrongSize,
    #[error("a row of the terrain isn't made of 4 hexadecimal digits per sample")]
    BadRow,
    #[error("the surfaces of the terrain don't match its cells")]
    BadSurfaces,
}

/// What the ground is made of, as painted on one cell of the grid: it decides which texture the
/// ground is drawn with there. The game draws them; the rules don't care.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Surface {
    #[default]
    Grass,
    Dirt,
    Sand,
    Rock,
    Cobbles,
    Flagstones,
    /// A texture the map brings: its place among the pack's textures (see [`crate::pack`]).
    Custom(u8),
}

impl Surface {
    /// How many textures of the pack the ground can be painted with.
    pub const CUSTOM_SLOTS: u8 = 10;

    /// The surfaces the game has, in the order of the editor's palette.
    pub const BUILT_IN: [Self; 6] = [
        Self::Grass,
        Self::Dirt,
        Self::Sand,
        Self::Rock,
        Self::Cobbles,
        Self::Flagstones,
    ];

    /// What the editor calls it.
    pub fn label(self) -> &'static str {
        match self {
            Self::Grass => "Grass",
            Self::Dirt => "Dirt",
            Self::Sand => "Sand",
            Self::Rock => "Rock",
            Self::Cobbles => "Cobbles",
            Self::Flagstones => "Flagstones",
            Self::Custom(_) => "Imported texture",
        }
    }

    /// The number a file stores it as: one hexadecimal digit.
    fn index(self) -> u8 {
        match self {
            Self::Grass => 0,
            Self::Dirt => 1,
            Self::Sand => 2,
            Self::Rock => 3,
            Self::Cobbles => 4,
            Self::Flagstones => 5,
            Self::Custom(slot) => 6 + slot,
        }
    }

    fn from_index(index: u8) -> Option<Self> {
        match index {
            0 => Some(Self::Grass),
            1 => Some(Self::Dirt),
            2 => Some(Self::Sand),
            3 => Some(Self::Rock),
            4 => Some(Self::Cobbles),
            5 => Some(Self::Flagstones),
            _ => {
                let slot = index - 6;
                (slot < Self::CUSTOM_SLOTS).then_some(Self::Custom(slot))
            }
        }
    }

    /// The pack's texture it is painted with, if it is one the map brings.
    pub fn custom_slot(self) -> Option<u8> {
        match self {
            Self::Custom(slot) => Some(slot),
            _ => None,
        }
    }
}

/// Where there is no ground (see [`crate::city::PartShape::Opening`]): a box, turned by `yaw`
/// around the vertical, `half` its size around `center`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hole {
    pub center: Vec3,
    pub half: Vec3,
    pub yaw: f32,
}

impl Hole {
    /// Where `p` of its own frame, from its center, is in the world.
    pub fn world(&self, p: Vec3) -> Vec3 {
        let flat = crate::city::turn_by(p.xz(), self.yaw);
        self.center + Vec3::new(flat.x, p.y, flat.y)
    }

    /// Where `p` is in its own frame, from its center.
    pub fn local(&self, p: Vec3) -> Vec3 {
        let flat = crate::city::turn_by((p - self.center).xz(), -self.yaw);
        Vec3::new(flat.x, p.y - self.center.y, flat.y)
    }

    /// Whether `p` is in it.
    pub fn contains(&self, p: Vec3) -> bool {
        self.local(p).abs().cmple(self.half).all()
    }

    /// The height of its bottom: what stands under it is the city's.
    pub fn bottom(&self) -> f32 {
        self.center.y - self.half.y
    }

    /// The point `along` its length from its middle (towards its yaw), on its floor.
    pub fn along(&self, along: f32) -> Vec3 {
        let flat = crate::city::turn_by(Vec2::new(along, 0.0), self.yaw);
        Vec3::new(
            self.center.x + flat.x,
            self.bottom(),
            self.center.z + flat.y,
        )
    }

    /// Where a body at `from` heads for to go through it: up its stairs and out if `down`
    /// (underground), down them otherwise. Into it from its bottom end, or from in front of its
    /// top end (it is walled on its sides), then on past its other end.
    pub fn way(&self, from: Vec3, down: bool) -> Vec3 {
        let (length, local) = (self.half.x, self.local(from));
        let ahead = local.x > length - 0.1 && local.z.abs() < self.half.z;
        match (down, self.contains(from)) {
            (true, true) => self.along(length + 2.0),
            (false, true) => self.along(-length - 2.0),
            (true, false) => self.along(-length + 0.5),
            (false, false) if ahead => self.along(length - 0.5),
            (false, false) => self.along(length + 2.0),
        }
    }

    /// Its corners on the ground plane.
    pub(crate) fn corners(&self) -> [Vec2; 4] {
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, z)| {
            self.center.xz() + crate::city::turn_by(Vec2::new(x, z) * self.half.xz(), self.yaw)
        })
    }

    /// What is left of the convex `polygon` (on the ground plane, its heights carried along) out
    /// of it: convex pieces, cut along its sides.
    fn cut(&self, polygon: Vec<Vec3>) -> Vec<Vec<Vec3>> {
        let corners = self.corners();
        let mut pieces = Vec::new();
        let mut rest = polygon;
        for i in 0..4 {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            // Outwards, whichever way the corners turn.
            let mut out = (b - a).perp();
            if out.dot(self.center.xz() - a) > 0.0 {
                out = -out;
            }
            let outside = clip(&rest, -out, -out.dot(a));
            if outside.len() >= 3 && area(&outside) > 1e-6 {
                pieces.push(outside);
            }
            rest = clip(&rest, out, out.dot(a));
            if rest.len() < 3 {
                break;
            }
        }
        pieces
    }

    /// Whether it overlaps `polygon` (convex) on the ground plane: no axis of either separates
    /// them.
    pub(crate) fn overlaps(&self, polygon: &[Vec2]) -> bool {
        let corners = self.corners();
        let edges = |points: &[Vec2]| -> Vec<Vec2> {
            (0..points.len())
                .map(|i| (points[(i + 1) % points.len()] - points[i]).perp())
                .collect()
        };
        let span = |points: &[Vec2], axis: Vec2| {
            points
                .iter()
                .map(|p| p.dot(axis))
                .fold((f32::MAX, f32::MIN), |(lo, hi), d| (lo.min(d), hi.max(d)))
        };
        edges(&corners)
            .into_iter()
            .chain(edges(polygon))
            .all(|axis| {
                let (a, b) = (span(&corners, axis), span(polygon, axis));
                // Touching along an edge isn't overlapping.
                let margin = 1e-4 * axis.length();
                a.1 > b.0 + margin && b.1 > a.0 + margin
            })
    }
}

/// The part of the convex `polygon` where `normal · p <= offset` on the ground plane
/// (Sutherland-Hodgman): its points in the same order, new ones on its edges.
fn clip(polygon: &[Vec3], normal: Vec2, offset: f32) -> Vec<Vec3> {
    let side = |p: Vec3| normal.dot(p.xz()) - offset;
    let mut kept = Vec::with_capacity(polygon.len() + 1);
    for (i, &a) in polygon.iter().enumerate() {
        let b = polygon[(i + 1) % polygon.len()];
        let (da, db) = (side(a), side(b));
        if da <= 0.0 {
            kept.push(a);
        }
        if (da < 0.0 && db > 0.0) || (da > 0.0 && db < 0.0) {
            kept.push(a.lerp(b, da / (da - db)));
        }
    }
    kept
}

/// The area of a polygon on the ground plane.
fn area(polygon: &[Vec3]) -> f32 {
    let n = polygon.len();
    (0..n)
        .map(|i| polygon[i].xz().perp_dot(polygon[(i + 1) % n].xz()))
        .sum::<f32>()
        .abs()
        / 2.0
}

/// A grid of heights.
#[derive(Clone, Debug, PartialEq)]
pub struct Terrain {
    /// Distance between two samples, in meters.
    cell: f32,
    columns: usize,
    rows: usize,
    /// Row after row, west to east then north to south: in centimeters.
    heights: Vec<u16>,
    /// What each cell (the square between four samples) is made of, row after row: one less in
    /// each direction than the samples.
    surfaces: Vec<u8>,
}

impl Terrain {
    /// Flat ground at height 0, with `columns` × `rows` samples `cell` meters apart.
    pub fn flat(cell: f32, columns: usize, rows: usize) -> Result<Self, TerrainError> {
        let heights = vec![0; columns.saturating_mul(rows).min(MAX_SAMPLES + 1)];
        Self::from_parts(cell, columns, rows, heights)
    }

    /// Flat ground covering at least `half_extent` around the origin, in as few samples as
    /// `MAX_SAMPLES` allows, `cell` meters apart or further.
    pub fn covering(half_extent: Vec2, cell: f32) -> Result<Self, TerrainError> {
        if cell.is_nan() || cell <= 0.0 {
            return Err(TerrainError::NoCell);
        }
        let samples = |half: f32, cell: f32| (2.0 * half / cell).ceil() as usize + 1;
        let mut cell = cell;
        // Coarser until it fits.
        while samples(half_extent.x, cell).saturating_mul(samples(half_extent.y, cell))
            > MAX_SAMPLES
        {
            cell *= 1.25;
        }
        Self::flat(
            cell,
            samples(half_extent.x, cell),
            samples(half_extent.y, cell),
        )
    }

    fn from_parts(
        cell: f32,
        columns: usize,
        rows: usize,
        heights: Vec<u16>,
    ) -> Result<Self, TerrainError> {
        if cell.is_nan() || cell <= 0.0 || !cell.is_finite() {
            return Err(TerrainError::NoCell);
        }
        if columns < 2 || rows < 2 {
            return Err(TerrainError::TooSmall);
        }
        if columns.saturating_mul(rows) > MAX_SAMPLES {
            return Err(TerrainError::TooBig);
        }
        if heights.len() != columns * rows {
            return Err(TerrainError::WrongSize);
        }
        let surfaces = vec![0; (columns - 1) * (rows - 1)];
        Ok(Self {
            cell,
            columns,
            rows,
            heights,
            surfaces,
        })
    }

    /// The same, painted as `surfaces` says (one number per cell, see [`Surface`]): nothing
    /// painted at all means grass everywhere.
    fn with_surfaces(mut self, surfaces: Vec<u8>) -> Result<Self, TerrainError> {
        if surfaces.is_empty() {
            return Ok(self);
        }
        let known = surfaces.iter().all(|&s| Surface::from_index(s).is_some());
        if surfaces.len() != self.surfaces.len() || !known {
            return Err(TerrainError::BadSurfaces);
        }
        self.surfaces = surfaces;
        Ok(self)
    }

    /// What the cell at `column`, `row` (the square east and south of that sample) is made of.
    pub fn surface(&self, column: usize, row: usize) -> Surface {
        let index = row * (self.columns - 1) + column;
        self.surfaces
            .get(index)
            .and_then(|&s| Surface::from_index(s))
            .unwrap_or_default()
    }

    /// Paints a cell.
    pub fn set_surface(&mut self, column: usize, row: usize, surface: Surface) {
        if column < self.columns - 1 && row < self.rows - 1 {
            self.surfaces[row * (self.columns - 1) + column] = surface.index();
        }
    }

    /// Where a cell is on the ground plane: its middle.
    pub fn cell_position(&self, column: usize, row: usize) -> Vec2 {
        self.node_position(column, row) + Vec2::splat(self.cell / 2.0)
    }

    /// The highest slot of the pack's textures that the ground is painted with, if any.
    pub fn highest_custom_slot(&self) -> Option<u8> {
        self.surfaces
            .iter()
            .filter_map(|&s| Surface::from_index(s)?.custom_slot())
            .max()
    }

    /// What the ground is made of at `p` (beyond the grid, what its edge is made of).
    pub fn surface_at(&self, p: Vec2) -> Surface {
        let grid = (p + self.half_size()) / self.cell;
        let column = (grid.x.floor().max(0.0) as usize).min(self.columns - 2);
        let row = (grid.y.floor().max(0.0) as usize).min(self.rows - 2);
        self.surface(column, row)
    }

    /// Distance between two samples, in meters.
    pub fn cell(&self) -> f32 {
        self.cell
    }

    /// How many samples there are from west to east.
    pub fn columns(&self) -> usize {
        self.columns
    }

    /// How many samples there are from north to south.
    pub fn rows(&self) -> usize {
        self.rows
    }

    /// Half the size of the grid on the ground plane, in meters: beyond it, the ground stays as
    /// high as the edge.
    pub fn half_size(&self) -> Vec2 {
        Vec2::new((self.columns - 1) as f32, (self.rows - 1) as f32) * self.cell / 2.0
    }

    /// Where a sample is on the ground plane.
    pub fn node_position(&self, column: usize, row: usize) -> Vec2 {
        Vec2::new(column as f32, row as f32) * self.cell - self.half_size()
    }

    /// The height of a sample, in meters.
    pub fn node(&self, column: usize, row: usize) -> f32 {
        f32::from(self.heights[row * self.columns + column]) * UNIT
    }

    /// Sets the height of a sample, in meters: kept between 0 and [`MAX_HEIGHT`], to the
    /// centimeter.
    pub fn set_node(&mut self, column: usize, row: usize, height: f32) {
        let units = (height / UNIT).round().clamp(0.0, f32::from(u16::MAX));
        self.heights[row * self.columns + column] = units as u16;
    }

    /// The highest sample, in meters.
    pub fn highest(&self) -> f32 {
        f32::from(self.heights.iter().copied().max().unwrap_or(0)) * UNIT
    }

    /// The same relief on another grid of `columns` × `rows` samples `cell` meters apart, centered
    /// on the same point (what is beyond the old grid stays as high as its edge).
    pub fn resampled(&self, cell: f32, columns: usize, rows: usize) -> Result<Self, TerrainError> {
        let mut new = Self::flat(cell, columns, rows)?;
        for row in 0..rows {
            for column in 0..columns {
                let height = self.height_at(new.node_position(column, row));
                new.set_node(column, row, height);
            }
        }
        // What was painted stays where it was.
        for row in 0..rows - 1 {
            for column in 0..columns - 1 {
                let surface = self.surface_at(new.cell_position(column, row));
                new.set_surface(column, row, surface);
            }
        }
        Ok(new)
    }

    /// Which cell a point is in, and where in it: `(column, row, x, z)` with `x` and `z` in 0..=1.
    fn cell_of(&self, p: Vec2) -> (usize, usize, f32, f32) {
        let grid = (p + self.half_size()) / self.cell;
        let max = Vec2::new((self.columns - 1) as f32, (self.rows - 1) as f32);
        let grid = grid.clamp(Vec2::ZERO, max);
        let column = (grid.x.floor() as usize).min(self.columns - 2);
        let row = (grid.y.floor() as usize).min(self.rows - 2);
        (column, row, grid.x - column as f32, grid.y - row as f32)
    }

    /// The heights at the corners of a cell: north-west, north-east, south-west, south-east.
    fn corners(&self, column: usize, row: usize) -> [f32; 4] {
        [
            self.node(column, row),
            self.node(column + 1, row),
            self.node(column, row + 1),
            self.node(column + 1, row + 1),
        ]
    }

    /// The height of the ground at `p`, in meters.
    pub fn height_at(&self, p: Vec2) -> f32 {
        let (column, row, x, z) = self.cell_of(p);
        let [nw, ne, sw, se] = self.corners(column, row);
        // The diagonal runs from the north-west corner to the south-east one.
        if x >= z {
            nw + (ne - nw) * x + (se - ne) * z
        } else {
            nw + (se - sw) * x + (sw - nw) * z
        }
    }

    /// Which way the ground faces at `p`: a unit vector, up on flat ground.
    pub fn normal_at(&self, p: Vec2) -> Vec3 {
        let (column, row, x, z) = self.cell_of(p);
        let [nw, ne, sw, se] = self.corners(column, row);
        let (along_x, along_z) = if x >= z {
            (ne - nw, se - ne)
        } else {
            (se - sw, sw - nw)
        };
        Vec3::new(-along_x / self.cell, 1.0, -along_z / self.cell).normalize()
    }

    /// The vertices of the ground, row after row (then those where holes cut it), and its
    /// triangles (counter-clockwise seen from above) as indices into them, cut around its holes:
    /// the very triangles bodies meet.
    pub fn mesh(&self, holes: &[Hole]) -> (Vec<Vec3>, Vec<[u32; 3]>) {
        let mut vertices: Vec<Vec3> = (0..self.rows)
            .flat_map(|row| (0..self.columns).map(move |column| (column, row)))
            .map(|(column, row)| {
                let at = self.node_position(column, row);
                Vec3::new(at.x, self.node(column, row), at.y)
            })
            .collect();
        let at = |column: usize, row: usize| (row * self.columns + column) as u32;
        let mut triangles = Vec::with_capacity(2 * (self.columns - 1) * (self.rows - 1));
        for row in 0..self.rows - 1 {
            for column in 0..self.columns - 1 {
                let (nw, ne) = (at(column, row), at(column + 1, row));
                let (sw, se) = (at(column, row + 1), at(column + 1, row + 1));
                for triangle in [[nw, se, ne], [nw, sw, se]] {
                    let flat = triangle.map(|i| vertices[i as usize].xz());
                    let cutting: Vec<&Hole> =
                        holes.iter().filter(|hole| hole.overlaps(&flat)).collect();
                    if cutting.is_empty() {
                        triangles.push(triangle);
                        continue;
                    }
                    // Cut along the holes' sides: the pieces left, on the triangle's plane.
                    let mut pieces = vec![triangle.map(|i| vertices[i as usize]).to_vec()];
                    for hole in cutting {
                        pieces = pieces
                            .into_iter()
                            .flat_map(|piece| {
                                let flat: Vec<Vec2> = piece.iter().map(|p| p.xz()).collect();
                                if hole.overlaps(&flat) {
                                    hole.cut(piece)
                                } else {
                                    vec![piece]
                                }
                            })
                            .collect();
                    }
                    for piece in pieces {
                        let first = vertices.len() as u32;
                        let count = piece.len() as u32;
                        vertices.extend(piece);
                        triangles.extend((1..count - 1).map(|k| [first, first + k, first + k + 1]));
                    }
                }
            }
        }
        (vertices, triangles)
    }

    /// The normal of the ground at a sample: its neighbours' slopes, averaged.
    pub fn smooth_normal(&self, column: usize, row: usize) -> Vec3 {
        let before = |at: usize| at.saturating_sub(1);
        let after = |at: usize, len: usize| (at + 1).min(len - 1);
        let (west, east) = (before(column), after(column, self.columns));
        let (north, south) = (before(row), after(row, self.rows));
        let across_x = (east - west) as f32 * self.cell;
        let across_z = (south - north) as f32 * self.cell;
        let dx = (self.node(east, row) - self.node(west, row)) / across_x;
        let dz = (self.node(column, south) - self.node(column, north)) / across_z;
        Vec3::new(-dx, 1.0, -dz).normalize()
    }
}

/// How a terrain is written in a text file: one line of hexadecimal digits per row, 4 per sample.
#[derive(Serialize, Deserialize)]
#[serde(rename = "Terrain")]
struct Text {
    cell: f32,
    rows: Vec<String>,
    /// One hexadecimal digit per cell (see [`Surface`]), a line per row of cells; left out when
    /// the whole ground is grass.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    surfaces: Vec<String>,
}

/// How a terrain travels over the network: the heights, as they are.
#[derive(Serialize, Deserialize)]
#[serde(rename = "Terrain")]
struct Binary {
    cell: f32,
    columns: u16,
    heights: Vec<u16>,
    /// One byte per cell, or none when the whole ground is grass.
    surfaces: Vec<u8>,
}

impl Serialize for Terrain {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if serializer.is_human_readable() {
            let rows = self
                .heights
                .chunks(self.columns)
                .map(|row| {
                    row.iter()
                        .fold(String::with_capacity(row.len() * 4), |mut text, height| {
                            // Writing to a String never fails.
                            let _ = write!(text, "{height:04x}");
                            text
                        })
                })
                .collect();
            let surfaces = if self.surfaces.iter().all(|&s| s == 0) {
                Vec::new()
            } else {
                self.surfaces
                    .chunks(self.columns - 1)
                    .map(|row| {
                        row.iter()
                            .map(|&s| char::from_digit(u32::from(s), 16).unwrap_or('0'))
                            .collect()
                    })
                    .collect()
            };
            Text {
                cell: self.cell,
                rows,
                surfaces,
            }
            .serialize(serializer)
        } else {
            Binary {
                cell: self.cell,
                columns: self.columns as u16,
                heights: self.heights.clone(),
                surfaces: if self.surfaces.iter().all(|&s| s == 0) {
                    Vec::new()
                } else {
                    self.surfaces.clone()
                },
            }
            .serialize(serializer)
        }
    }
}

impl<'de> Deserialize<'de> for Terrain {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        if deserializer.is_human_readable() {
            let Text {
                cell,
                rows,
                surfaces,
            } = Text::deserialize(deserializer)?;
            let columns = rows.first().map_or(0, |row| row.len() / 4);
            let mut heights = Vec::with_capacity(rows.len() * columns);
            for row in &rows {
                if row.len() != columns * 4 || !row.is_ascii() {
                    return Err(D::Error::custom(TerrainError::BadRow));
                }
                for digits in row.as_bytes().chunks(4) {
                    let digits = core::str::from_utf8(digits).map_err(D::Error::custom)?;
                    let height = u16::from_str_radix(digits, 16)
                        .map_err(|_| D::Error::custom(TerrainError::BadRow))?;
                    heights.push(height);
                }
            }
            let mut painted = Vec::new();
            for row in &surfaces {
                for digit in row.chars() {
                    let value = digit
                        .to_digit(16)
                        .ok_or_else(|| D::Error::custom(TerrainError::BadSurfaces))?;
                    painted.push(value as u8);
                }
            }
            Self::from_parts(cell, columns, rows.len(), heights)
                .and_then(|terrain| terrain.with_surfaces(painted))
                .map_err(D::Error::custom)
        } else {
            let Binary {
                cell,
                columns,
                heights,
                surfaces,
            } = Binary::deserialize(deserializer)?;
            let columns = usize::from(columns);
            let rows = heights.len().checked_div(columns).unwrap_or(0);
            Self::from_parts(cell, columns, rows, heights)
                .and_then(|terrain| terrain.with_surfaces(surfaces))
                .map_err(D::Error::custom)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hill() -> Terrain {
        let mut terrain = Terrain::flat(4.0, 5, 5).unwrap();
        terrain.set_node(2, 2, 3.0);
        terrain
    }

    #[test]
    fn the_ground_remembers_what_was_painted_on_it() {
        let mut terrain = Terrain::flat(4.0, 5, 5).unwrap();
        assert_eq!(terrain.surface_at(Vec2::new(3.0, 3.0)), Surface::Grass);
        terrain.set_surface(3, 1, Surface::Sand);
        let at = terrain.cell_position(3, 1);
        assert_eq!(terrain.surface_at(at), Surface::Sand);
        assert_eq!(terrain.surface_at(Vec2::new(500.0, -500.0)), Surface::Grass);
        // Text and binary files keep it, and an unpainted ground writes nothing for it.
        let text = ron::to_string(&terrain).unwrap();
        assert_eq!(ron::from_str::<Terrain>(&text).unwrap(), terrain);
        let binary = postcard::to_stdvec(&terrain).unwrap();
        assert_eq!(postcard::from_bytes::<Terrain>(&binary).unwrap(), terrain);
        let plain = ron::to_string(&Terrain::flat(4.0, 5, 5).unwrap()).unwrap();
        assert!(!plain.contains("surfaces"), "{plain}");
        // A bigger grid keeps the paint where it was on the ground.
        let finer = terrain.resampled(2.0, 9, 9).unwrap();
        assert_eq!(finer.surface_at(at), Surface::Sand);
    }

    #[test]
    fn flat_ground_is_at_height_zero_everywhere() {
        let terrain = Terrain::flat(4.0, 5, 5).unwrap();
        for p in [Vec2::ZERO, Vec2::new(3.3, -7.1), Vec2::splat(1_000.0)] {
            assert_eq!(terrain.height_at(p), 0.0);
            assert_eq!(terrain.normal_at(p), Vec3::Y);
        }
    }

    #[test]
    fn the_ground_goes_through_the_samples_and_between_them() {
        let terrain = hill();
        assert_eq!(terrain.height_at(Vec2::ZERO), 3.0);
        assert_eq!(terrain.height_at(Vec2::new(4.0, 0.0)), 0.0);
        // Halfway down a slope of 3 m over 4 m.
        let halfway = terrain.height_at(Vec2::new(2.0, 0.0));
        assert!((halfway - 1.5).abs() < 1e-5, "{halfway}");
        // Beyond the grid, it stays as high as its edge.
        assert_eq!(terrain.height_at(Vec2::new(100.0, 0.0)), 0.0);
    }

    #[test]
    fn slopes_face_downhill() {
        let terrain = hill();
        let east = terrain.normal_at(Vec2::new(2.0, 0.5));
        assert!(east.x > 0.3 && east.y > 0.0, "{east}");
        let north = terrain.normal_at(Vec2::new(0.5, -2.0));
        assert!(north.z < -0.3, "{north}");
        assert!((east.length() - 1.0).abs() < 1e-5);
    }

    #[test]
    fn the_mesh_is_the_surface_height_at_samples() {
        let terrain = hill();
        let (vertices, triangles) = terrain.mesh(&[]);
        assert_eq!(vertices.len(), 25);
        assert_eq!(triangles.len(), 32);
        for (index, vertex) in vertices.iter().enumerate() {
            let (column, row) = (index % 5, index / 5);
            assert_eq!(vertex.y, terrain.node(column, row));
            assert_eq!(vertex.xz(), terrain.node_position(column, row));
        }
        // Every triangle faces up, and lies on the surface at its middle.
        for [a, b, c] in triangles {
            let [a, b, c] = [a, b, c].map(|i| vertices[i as usize]);
            assert!((b - a).cross(c - a).y > 0.0);
            let middle = (a + b + c) / 3.0;
            assert!((terrain.height_at(middle.xz()) - middle.y).abs() < 1e-4);
        }
    }

    #[test]
    fn a_hole_is_cut_out_of_the_ground_exactly() {
        // On a hill's slope, turned: it cuts into four cells' triangles.
        let terrain = hill();
        let hole = Hole {
            center: Vec3::new(-2.0, 0.0, 0.0),
            half: Vec3::new(1.5, 1.0, 0.5),
            yaw: 0.3,
        };
        let (vertices, triangles) = terrain.mesh(&[hole]);
        // What is left is the ground but the hole, every piece facing up, on the ground.
        let left: f32 = triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| vertices[i as usize]);
                let normal = (b - a).cross(c - a);
                assert!(normal.y > -1e-6, "{t:?} faces down");
                let middle = (a + b + c) / 3.0;
                assert!((terrain.height_at(middle.xz()) - middle.y).abs() < 1e-4);
                normal.y / 2.0
            })
            .sum();
        assert!((left - (256.0 - 3.0)).abs() < 1e-2, "{left}");
        // No ground over it, ground everywhere else, sampled finely.
        let inner = Hole {
            half: hole.half - Vec3::splat(0.01),
            ..hole
        };
        let outer = Hole {
            half: hole.half + Vec3::splat(0.01),
            ..hole
        };
        for x in -30..30 {
            for z in -30..30 {
                let p = Vec3::new(x as f32 * 0.1 - 2.0, 0.0, z as f32 * 0.1);
                let covered = triangles.iter().any(|t| {
                    let [a, b, c] = t.map(|i| vertices[i as usize].xz());
                    let side = |u: Vec2, v: Vec2| (v - u).perp_dot(p.xz() - u);
                    let s = [side(a, b), side(b, c), side(c, a)];
                    s.iter().all(|&d| d > -1e-4) || s.iter().all(|&d| d < 1e-4)
                });
                assert!(!(inner.contains(p) && covered), "ground over {p}");
                assert!(outer.contains(p) || covered, "no ground at {p}");
            }
        }
        // Far from it, the ground is whole.
        let east = Hole {
            center: Vec3::new(100.0, 0.0, 0.0),
            ..hole
        };
        assert_eq!(terrain.mesh(&[east]).1.len(), 32);
        assert!(hole.contains(hole.along(1.4) + Vec3::Y * 0.5));
        assert!(!hole.contains(hole.along(1.6) + Vec3::Y * 0.5));
    }

    #[test]
    fn heights_are_kept_to_the_centimeter_and_in_range() {
        let mut terrain = Terrain::flat(4.0, 3, 3).unwrap();
        terrain.set_node(1, 1, 1.234);
        assert_eq!(terrain.node(1, 1), 1.23);
        terrain.set_node(1, 1, -5.0);
        assert_eq!(terrain.node(1, 1), 0.0);
        terrain.set_node(1, 1, 1.0e9);
        assert_eq!(terrain.node(1, 1), MAX_HEIGHT);
    }

    #[test]
    fn grids_that_cannot_work_are_refused() {
        assert_eq!(Terrain::flat(4.0, 1, 5), Err(TerrainError::TooSmall));
        assert_eq!(Terrain::flat(0.0, 5, 5), Err(TerrainError::NoCell));
        assert_eq!(Terrain::flat(f32::NAN, 5, 5), Err(TerrainError::NoCell));
        assert_eq!(Terrain::flat(4.0, 200, 200), Err(TerrainError::TooBig));
    }

    #[test]
    fn covering_a_map_gets_coarser_until_it_fits() {
        let terrain = Terrain::covering(Vec2::splat(220.0), 4.0).unwrap();
        assert_eq!((terrain.columns(), terrain.rows()), (111, 111));
        assert!(terrain.half_size().cmpge(Vec2::splat(220.0)).all());
        let huge = Terrain::covering(Vec2::splat(2_000.0), 1.0).unwrap();
        assert!(huge.columns() * huge.rows() <= MAX_SAMPLES);
        assert!(huge.half_size().cmpge(Vec2::splat(2_000.0)).all());
    }

    #[test]
    fn resampling_keeps_the_relief() {
        let finer = hill().resampled(2.0, 9, 9).unwrap();
        assert_eq!(finer.height_at(Vec2::ZERO), 3.0);
        let halfway = finer.height_at(Vec2::new(2.0, 0.0));
        assert!((halfway - 1.5).abs() < 0.011, "{halfway}");
    }

    #[test]
    fn it_round_trips_in_text_and_on_the_wire() {
        let terrain = hill();
        let text = ron::to_string(&terrain).unwrap();
        assert!(text.contains("0000"), "{text}");
        assert_eq!(ron::from_str::<Terrain>(&text).unwrap(), terrain);
        let wire = postcard::to_allocvec(&terrain).unwrap();
        // Two bytes or fewer per sample, plus the header.
        assert!(wire.len() < 25 * 2 + 12, "{} bytes", wire.len());
        assert_eq!(postcard::from_bytes::<Terrain>(&wire).unwrap(), terrain);
    }

    #[test]
    fn broken_text_is_refused() {
        assert!(ron::from_str::<Terrain>("(cell: 4.0, rows: [\"00\", \"00\"])").is_err());
        assert!(ron::from_str::<Terrain>("(cell: 4.0, rows: [\"zzzz\", \"0000\"])").is_err());
        assert!(ron::from_str::<Terrain>("(cell: 4.0, rows: [\"0000\", \"00000000\"])").is_err());
        assert!(ron::from_str::<Terrain>("(cell: 4.0, rows: [])").is_err());
    }
}
