use rayon::prelude::*;

use crate::biomes;
use crate::generator::{with_generator, Dimension, GenKey};
use crate::slime::is_slime_chunk;
use crate::tile::{TilePlan, TILE_PX};
use crate::{Error, Result};

#[derive(Debug, Clone, Copy)]
pub struct RenderOptions {
    /// Block Y level to sample biomes at (matters for 1.18+ cave biomes).
    pub y: i32,
    /// Add relief shading from approximate surface height (1.18+ Overworld only).
    pub shading: bool,
}

impl Default for RenderOptions {
    fn default() -> Self {
        RenderOptions { y: 320, shading: true }
    }
}

/// Raw biome id grid for a tile (cells × cells). Noise-based versions
/// (1.18+) are split into row bands generated in parallel to cut latency;
/// older layered versions are fast enough and benefit from one call.
pub fn tile_biomes(key: GenKey, plan: &TilePlan, y: i32) -> Result<Vec<i32>> {
    let (sx, sz) = plan.scaled_origin();
    let n = plan.cells;
    if !key.mc.is_noise_based() || key.dim != Dimension::Overworld || n < 64 {
        return with_generator(key, |g| g.biomes(plan.scale, sx, sz, n, n, y))?;
    }
    const BANDS: i32 = 8;
    let rows = n / BANDS;
    let bands: Vec<Result<Vec<i32>>> = (0..BANDS)
        .into_par_iter()
        .map(|b| with_generator(key, |g| g.biomes(plan.scale, sx, sz + b * rows, n, rows, y))?)
        .collect();
    let mut out = Vec::with_capacity((n * n) as usize);
    for b in bands {
        out.extend(b?);
    }
    Ok(out)
}

/// Render a biome tile to 256×256 RGBA.
pub fn render_biome_tile(key: GenKey, plan: &TilePlan, opts: RenderOptions) -> Result<Vec<u8>> {
    let ids = tile_biomes(key, plan, opts.y)?;
    let colors = biomes::colors();
    let n = plan.cells as usize;

    let shade = if opts.shading && wants_shading(key) {
        shading_grid(key, plan)?
    } else {
        None
    };

    let ppc = plan.px_per_cell as usize;
    let px = TILE_PX as usize;
    let mut rgba = vec![0u8; px * px * 4];
    for cz in 0..n {
        for cx in 0..n {
            let id = ids[cz * n + cx];
            let mut c = if (0..256).contains(&id) { colors[id as usize] } else { [0, 0, 0] };
            if let Some(s) = &shade {
                let f = s[cz * n + cx];
                for ch in c.iter_mut() {
                    *ch = (*ch as f32 * f).clamp(0.0, 255.0) as u8;
                }
            }
            for dz in 0..ppc {
                let row = (cz * ppc + dz) * px;
                for dx in 0..ppc {
                    let i = (row + cx * ppc + dx) * 4;
                    rgba[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
                }
            }
        }
    }
    Ok(rgba)
}

fn wants_shading(key: GenKey) -> bool {
    match key.dim {
        Dimension::Overworld => key.mc.is_noise_based(),
        // End heights need 3D noise columns (~50µs/sample): not worth it.
        Dimension::End | Dimension::Nether => false,
    }
}

/// Height samples across a tile for relief shading (independent of zoom).
const SHADE_GRID: i32 = 64;

/// Per-cell brightness factors from a NW-lit height gradient. Heights are
/// sampled on a coarse 66×66 lattice (relief is smooth) and the resulting
/// shade is bilinearly interpolated per cell, so shading costs ~6% of a tile.
fn shading_grid(key: GenKey, plan: &TilePlan) -> Result<Option<Vec<f32>>> {
    let g = SHADE_GRID;
    // Lattice spacing in 1:4 units: span_blocks / g / 4.
    let step4 = (plan.span_blocks() / g / 4).max(1);
    let (bx, bz) = (plan.block_x.div_euclid(4), plan.block_z.div_euclid(4));
    let m = (g + 2) as usize; // nodes -1..=g
    let heights: Option<Vec<f32>> = if step4 == 1 {
        with_generator(key, |gen| gen.heights(bx - 1, bz - 1, g + 2, g + 2))?
    } else {
        let rows: Vec<Result<Option<Vec<f32>>>> = (0..(g + 2))
            .into_par_iter()
            .map(|j| {
                with_generator(key, |gen| {
                    (0..(g + 2))
                        .map(|i| gen.heights(bx + (i - 1) * step4, bz + (j - 1) * step4, 1, 1).map(|v| v[0]))
                        .collect::<Option<Vec<f32>>>()
                })
            })
            .collect();
        let mut hs = Vec::with_capacity(m * m);
        let mut ok = true;
        for r in rows {
            match r? {
                Some(row) => hs.extend(row),
                None => ok = false,
            }
        }
        ok.then_some(hs)
    };
    let Some(hs) = heights else { return Ok(None) };
    // Shade at nodes 0..=g (index +1 into hs).
    let gu = g as usize;
    let k = 0.072 / (step4 as f32).sqrt();
    let mut node = vec![1f32; (gu + 1) * (gu + 1)];
    for j in 0..=gu {
        for i in 0..=gu {
            let h = hs[(j + 1) * m + (i + 1)];
            let hw = hs[(j + 1) * m + i];
            let hn = hs[j * m + (i + 1)];
            node[j * (gu + 1) + i] = (1.0 + ((h - hw) + (h - hn)) * k).clamp(0.72, 1.22);
        }
    }
    let n = plan.cells as usize;
    let f = g as f32 / n as f32;
    let mut out = vec![1f32; n * n];
    for cz in 0..n {
        let v = ((cz as f32 + 0.5) * f).min(g as f32 - 1e-3);
        let (j, tv) = (v as usize, v.fract());
        for cx in 0..n {
            let u = ((cx as f32 + 0.5) * f).min(g as f32 - 1e-3);
            let (i, tu) = (u as usize, u.fract());
            let a = node[j * (gu + 1) + i];
            let b = node[j * (gu + 1) + i + 1];
            let c = node[(j + 1) * (gu + 1) + i];
            let d = node[(j + 1) * (gu + 1) + i + 1];
            out[cz * n + cx] = (a * (1.0 - tu) + b * tu) * (1.0 - tv) + (c * (1.0 - tu) + d * tu) * tv;
        }
    }
    Ok(Some(out))
}

/// Transparent overlay with slime chunks filled. Only meaningful when
/// chunks are at least a couple of pixels wide (bpp ≤ 8).
pub fn render_slime_tile(seed: i64, plan: &TilePlan) -> Vec<u8> {
    let px = TILE_PX as usize;
    let mut rgba = vec![0u8; px * px * 4];
    if plan.bpp > 8 {
        return rgba;
    }
    let chunk_px = (16 / plan.bpp) as usize;
    let cx0 = plan.block_x.div_euclid(16);
    let cz0 = plan.block_z.div_euclid(16);
    let chunks = px / chunk_px;
    for j in 0..chunks {
        for i in 0..chunks {
            if !is_slime_chunk(seed, cx0 + i as i32, cz0 + j as i32) {
                continue;
            }
            for dz in 0..chunk_px {
                for dx in 0..chunk_px {
                    let edge = chunk_px >= 4 && (dx == 0 || dz == 0 || dx == chunk_px - 1 || dz == chunk_px - 1);
                    let idx = ((j * chunk_px + dz) * px + i * chunk_px + dx) * 4;
                    let a = if edge { 220 } else { 120 };
                    rgba[idx..idx + 4].copy_from_slice(&[64, 220, 96, a]);
                }
            }
        }
    }
    rgba
}

/// Encode RGBA to PNG quickly (speed over size: tiles never leave the machine).
pub fn encode_png(rgba: &[u8], w: u32, h: u32) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(rgba.len() / 4);
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        enc.set_filter(png::FilterType::Sub);
        let mut wr = enc.write_header().map_err(|e| Error::Png(e.to_string()))?;
        wr.write_image_data(rgba).map_err(|e| Error::Png(e.to_string()))?;
    }
    Ok(out)
}

/// Render an arbitrary block-aligned area (used for PNG export / CLI).
pub fn render_area(key: GenKey, scale: i32, x: i32, z: i32, w: i32, h: i32, y: i32) -> Result<Vec<u8>> {
    let ids = with_generator(key, |g| g.biomes(scale, x.div_euclid(scale), z.div_euclid(scale), w, h, y))??;
    let colors = biomes::colors();
    let mut rgba = Vec::with_capacity(ids.len() * 4);
    for id in ids {
        let c = if (0..256).contains(&id) { colors[id as usize] } else { [0, 0, 0] };
        rgba.extend_from_slice(&[c[0], c[1], c[2], 255]);
    }
    Ok(rgba)
}
