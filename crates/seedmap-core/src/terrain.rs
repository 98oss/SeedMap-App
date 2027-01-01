//! Block-level ground heights and surface biomes for the 3D view.

use rayon::prelude::*;

use crate::generator::{with_generator, Dimension, GenKey};
use crate::{Error, McVersion, Result};

/// Whether the 3D view can show this world: the Nether has a roof, and
/// worlds before 1.9 are left out (their End and old terrain aren't modelled).
pub fn supported(mc: McVersion, dim: Dimension) -> bool {
    dim != Dimension::Nether && mc >= McVersion::parse("1.9").expect("known version")
}

/// An n×n grid of samples `step` blocks apart, starting at block (x0, z0).
pub struct Terrain {
    pub x0: i32,
    pub z0: i32,
    pub step: i32,
    pub n: i32,
    /// Y of the first air block above the ground (water isn't modelled), row-major by z.
    pub heights: Vec<i16>,
    /// Biome id at each sample, as the map shows it.
    pub biomes: Vec<u8>,
}

/// Heights and biomes on a grid centred on (cx, cz). `step` is rounded so
/// samples sit on noise-cell corners when it is at least a cell wide, which
/// is several times faster.
pub fn terrain(key: GenKey, cx: i32, cz: i32, n: i32, step: i32, biome_y: i32) -> Result<Terrain> {
    if !supported(key.mc, key.dim) {
        return Err(Error::Unsupported("3D terrain".into()));
    }
    let cell = if key.dim == Dimension::End { 8 } else { 4 };
    let step = step.max(1);
    let half = n / 2 * step;
    // Align the grid to noise cells (and to whole blocks of the biome grid).
    let x0 = (cx - half).div_euclid(cell) * cell;
    let z0 = (cz - half).div_euclid(cell) * cell;

    const BANDS: i32 = 16;
    let rows = (n + BANDS - 1) / BANDS;
    let flags = if key.large_biomes { cubiomes_sys::LARGE_BIOMES } else { 0 };
    let bands: Vec<Result<Vec<i16>>> = (0..BANDS)
        .into_par_iter()
        .map(|b| {
            let j0 = b * rows;
            let h = rows.min(n - j0);
            if h <= 0 {
                return Ok(vec![]);
            }
            let mut out = vec![0i16; (n * h) as usize];
            let rc = unsafe {
                cubiomes_sys::sm_terrain_heights(
                    key.mc.0, flags, key.dim.to_ffi(), key.seed as u64, x0, z0 + j0 * step, n, h, step, out.as_mut_ptr(),
                )
            };
            if rc != 0 {
                return Err(Error::GenerationFailed(rc));
            }
            Ok(out)
        })
        .collect();
    let mut heights = Vec::with_capacity((n * n) as usize);
    for b in bands {
        heights.extend(b?);
    }

    let biomes = surface_biomes(key, x0, z0, n, step, biome_y)?;
    Ok(Terrain { x0, z0, step, n, heights, biomes })
}

/// Biomes at 1:4 over the area, picked per sample.
fn surface_biomes(key: GenKey, x0: i32, z0: i32, n: i32, step: i32, y: i32) -> Result<Vec<u8>> {
    let (bx, bz) = (x0.div_euclid(4), z0.div_euclid(4));
    let span = ((n - 1) * step).div_euclid(4) + 1;
    let rows: Vec<Result<Vec<i32>>> = (0..span)
        .into_par_iter()
        .step_by(16)
        .map(|r| with_generator(key, |g| g.biomes(4, bx, bz + r, span, 16.min(span - r), y))?)
        .collect();
    let mut grid = Vec::with_capacity((span * span) as usize);
    for r in rows {
        grid.extend(r?);
    }
    let mut out = Vec::with_capacity((n * n) as usize);
    for j in 0..n {
        for i in 0..n {
            let gi = (i * step).div_euclid(4).min(span - 1);
            let gj = (j * step).div_euclid(4).min(span - 1);
            out.push(grid[(gj * span + gi) as usize].clamp(0, 255) as u8);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn key(v: &str, dim: Dimension) -> GenKey {
        GenKey { mc: McVersion::parse(v).unwrap(), large_biomes: false, dim, seed: 1234 }
    }

    #[test]
    fn ground_heights_are_plausible() {
        for (v, dim) in [("26.4", Dimension::Overworld), ("1.21.11", Dimension::Overworld), ("1.16", Dimension::Overworld), ("1.12", Dimension::Overworld), ("26.4", Dimension::End)] {
            for (n, step) in [(257, 1), (257, 4)] {
                let t = Instant::now();
                let cx = if dim == Dimension::End { 1200 } else { 0 };
                let r = terrain(key(v, dim), cx, 0, n, step, 320).unwrap();
                let hs = &r.heights;
                let (lo, hi) = (*hs.iter().min().unwrap(), *hs.iter().max().unwrap());
                let mean = hs.iter().map(|&h| h as f64).sum::<f64>() / hs.len() as f64;
                eprintln!("{v} {dim:?} n={n} step={step}: y {lo}..{hi}, mean {mean:.0} in {:?}", t.elapsed());
                assert_eq!(hs.len(), (n * n) as usize);
                assert_eq!(r.biomes.len(), (n * n) as usize);
                if dim == Dimension::Overworld {
                    assert!((-64..=320).contains(&lo) && hi <= 320, "{v}: heights {lo}..{hi}");
                    assert!((20.0..140.0).contains(&mean), "{v}: mean height {mean}");
                    assert!(hi > lo, "{v}: flat");
                }
            }
        }
        assert!(terrain(key("26.4", Dimension::Nether), 0, 0, 9, 4, 0).is_err());
    }

    /// The fast corner-only path and the interpolating path agree where they overlap.
    #[test]
    fn aligned_and_interpolated_paths_agree() {
        let k = key("26.4", Dimension::Overworld);
        let coarse = terrain(k, 512, -256, 33, 4, 320).unwrap();
        let fine = terrain(k, 512, -256, 129, 1, 320).unwrap();
        assert_eq!((coarse.x0, coarse.z0), (fine.x0 + 0, fine.z0 + 0), "grids start differently");
        let mut diff = 0;
        for j in 0..33 {
            for i in 0..33 {
                let a = coarse.heights[(j * 33 + i) as usize];
                let b = fine.heights[(j * 4 * 129 + i * 4) as usize];
                diff += (a != b) as i32;
            }
        }
        assert_eq!(diff, 0, "{diff} samples differ");
    }
}
