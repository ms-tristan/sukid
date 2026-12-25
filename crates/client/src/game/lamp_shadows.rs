//! The shadows of the map's lamps. A lamp of the city never moves, nor do the walls around it: how far
//! its light goes each way is found once, by rays, when the map is loaded, and kept as a small square
//! picture, the lamp's tile of one atlas that every material reads (retro.wesl's `unshadowed`). So any
//! number of lamps cast shadows, at the price of a few texture reads.
//!
//! A tile is an octahedron unfolded around the way the lamp points, its seams behind the lamp. Who moves
//! isn't in it: bodies stop the light themselves, in the shader (`past_bodies`).

use super::render::Lamp;
use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::tasks::{ComputeTaskPool, ParallelSlice};
use sukid_shared::arena::Arena;

/// The side of a tile, in texels, and how many tiles a row of the atlas has: retro.wesl's.
const TILE: usize = 48;
const TILES: usize = 32;
/// How many lamps the atlas has room for: the shader's list has as many.
pub(super) const MOST: usize = TILES * TILES;

/// Two axes across `n`: retro.wesl's `across`.
fn across(n: Vec3) -> Mat3 {
    let helper = if n.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
    let u = helper.cross(n).normalize();
    Mat3::from_cols(u, n.cross(u), n)
}

/// The way of the light at `at` of a tile (0 to 1), the lamp pointing along z, as a place on the
/// octahedron: retro.wesl's `folded`, the inverse of its `unfold`.
fn folded(at: Vec2) -> Vec3 {
    let p = at * 2.0 - 1.0;
    let z = 1.0 - p.x.abs() - p.y.abs();
    let under = (-z).max(0.0);
    let side = |v: f32| if v >= 0.0 { -under } else { under };
    Vec3::new(p.x + side(p.x), p.y + side(p.y), z)
}

/// How near what stops the light of `lamp` is each way: its range over how far that is, measured on
/// the octahedron (as many times its place there), which makes a flat wall even across the tile. 0
/// where nothing does.
fn tile(lamp: &Lamp, arena: &Arena) -> Vec<f32> {
    let axes = across(lamp.aim);
    (0..TILE * TILE)
        .map(|i| {
            let at = Vec2::new((i % TILE) as f32 + 0.5, (i / TILE) as f32 + 0.5) / TILE as f32;
            let way = folded(at);
            let long = way.length();
            arena
                .light_stops(lamp.position, axes * (way / long), lamp.range)
                .map_or(0.0, |distance| lamp.range * long / distance.max(1e-3))
        })
        .collect()
}

/// The atlas of `lamps`, one tile each in their order.
pub(super) fn atlas(lamps: &[Lamp], arena: &Arena) -> Image {
    let lamps = &lamps[..lamps.len().min(MOST)];
    let tiles: Vec<Vec<f32>> = lamps
        .par_splat_map(ComputeTaskPool::get(), None, |_, lamps| {
            lamps
                .iter()
                .map(|lamp| tile(lamp, arena))
                .collect::<Vec<_>>()
        })
        .into_iter()
        .flatten()
        .collect();
    let rows = lamps.len().div_ceil(TILES).max(1);
    let (width, height) = (TILES * TILE, rows * TILE);
    let mut texels = vec![0.0; width * height];
    for (index, tile) in tiles.iter().enumerate() {
        let corner = (index / TILES) * TILE * width + (index % TILES) * TILE;
        for (row, line) in tile.as_chunks::<TILE>().0.iter().enumerate() {
            let start = corner + row * width;
            texels[start..start + TILE].copy_from_slice(line);
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: width as u32,
            height: height as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        texels.iter().flat_map(|t: &f32| t.to_le_bytes()).collect(),
        TextureFormat::R32Float,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::nearest();
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    /// retro.wesl's `unfold`, to check that the shader reads what the rays wrote.
    fn unfold(d: Vec3) -> Vec2 {
        let p = d.xy() / d.abs().element_sum();
        let sign = Vec2::select(p.cmpge(Vec2::ZERO), Vec2::ONE, Vec2::NEG_ONE);
        let turned = (Vec2::ONE - p.yx().abs()) * sign;
        (if d.z >= 0.0 { p } else { turned }) * 0.5 + 0.5
    }

    #[test]
    fn the_shader_reads_each_way_where_its_ray_was_written() {
        for i in 0..TILE * TILE {
            let at = Vec2::new((i % TILE) as f32 + 0.5, (i / TILE) as f32 + 0.5) / TILE as f32;
            assert!(unfold(folded(at)).distance(at) < 1e-4, "{at}");
        }
    }

    #[test]
    fn a_lamp_s_axes_are_square_to_each_other() {
        for aim in [Vec3::NEG_Y, Vec3::X, Vec3::new(0.3, -0.8, 0.5).normalize()] {
            let axes = across(aim);
            assert!((axes * Vec3::Z).distance(aim) < 1e-6);
            assert!((axes.determinant() - 1.0).abs() < 1e-5);
        }
    }
}
