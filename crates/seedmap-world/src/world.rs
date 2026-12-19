//! An opened world: metadata plus cached per-region data for map tiles.
//!
//! Each region (32×32 chunks, 512×512 blocks) is read at most once per cache
//! lifetime. Its explored-chunk statuses are 1 KiB and kept for good; its
//! terrain is drawn at one pixel per block and reduced into mip levels down to
//! 2×2 px, so zoomed-out tiles only touch small images. Full-size images live
//! in an LRU; the small levels (32 px and below) are kept for every region.

use std::collections::{HashMap, HashSet};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use lru::LruCache;
use rayon::prelude::*;
use seedmap_core::Dimension;

use crate::chunk::{self, Chunk, Column, Status};
use crate::level::{self, Layout, WorldInfo};
use crate::region::{self, Region};
use crate::Result;

const REGION_PX: usize = 512;
/// Mip levels 0..=8: 512 px down to 2 px (one tile pixel per 256 blocks).
const LEVELS: usize = 9;
/// Levels from here down are small enough to keep for every region.
const SMALL_FROM: usize = 4;
const BIG_CACHE: usize = 160;

type Key = (i32, i32);
type Mips = Vec<Arc<Vec<u8>>>;

struct DimStore {
    dir: PathBuf,
    nether: bool,
    regions: HashSet<Key>,
    status: Mutex<HashMap<Key, Arc<[u8; region::CHUNKS]>>>,
    big: Mutex<LruCache<Key, Mips>>,
    small: Mutex<HashMap<Key, Mips>>,
    locks: Mutex<HashMap<Key, Arc<Mutex<()>>>>,
}

pub struct LoadedWorld {
    pub info: WorldInfo,
    dims: HashMap<Dimension, DimStore>,
}

/// Fog over the explored layer, in the app's "void" colour.
const FOG: [u8; 3] = [21, 24, 28];
const FOG_MISSING: u8 = 170;
const FOG_PARTIAL: u8 = 95;

impl LoadedWorld {
    pub fn open(path: &Path) -> Result<LoadedWorld> {
        let layout: Layout = level::layout(path)?;
        let info = level::read_info(&layout)?;
        let dims = layout
            .region_dirs
            .iter()
            .map(|(&d, dir)| {
                let store = DimStore {
                    dir: dir.clone(),
                    nether: d == Dimension::Nether,
                    regions: region::list(dir).into_iter().collect(),
                    status: Mutex::new(HashMap::new()),
                    big: Mutex::new(LruCache::new(NonZeroUsize::new(BIG_CACHE).unwrap())),
                    small: Mutex::new(HashMap::new()),
                    locks: Mutex::new(HashMap::new()),
                };
                (d, store)
            })
            .collect();
        Ok(LoadedWorld { info, dims })
    }

    /// Read every region's chunk statuses ahead of time (background work).
    pub fn warm_explored(&self) {
        for store in self.dims.values() {
            let keys: Vec<Key> = store.regions.iter().copied().collect();
            keys.par_iter().for_each(|&k| {
                store.statuses(k);
            });
        }
    }

    /// Number of fully generated chunks in a dimension (reads every region).
    pub fn explored_chunks(&self, dim: Dimension) -> usize {
        let Some(store) = self.dims.get(&dim) else { return 0 };
        let keys: Vec<Key> = store.regions.iter().copied().collect();
        keys.par_iter()
            .map(|&k| store.statuses(k).iter().filter(|&&s| s == Status::Full as u8).count())
            .sum()
    }

    /// 256×256 RGBA: darkens chunks that were never fully generated.
    pub fn explored_tile(&self, dim: Dimension, zoom: i32, tx: i32, ty: i32) -> Option<Vec<u8>> {
        let g = TileGeom::new(zoom, tx, ty)?;
        let mut out = vec![0u8; 256 * 256 * 4];
        let fill = |out: &mut [u8], i: usize, a: u8| {
            out[i * 4..i * 4 + 4].copy_from_slice(&[FOG[0], FOG[1], FOG[2], a]);
        };
        let Some(store) = self.dims.get(&dim) else {
            (0..256 * 256).for_each(|i| fill(&mut out, i, FOG_MISSING));
            return Some(out);
        };
        let keys = g.regions(&store.regions);
        let stats: HashMap<Key, Arc<[u8; region::CHUNKS]>> =
            keys.par_iter().map(|&k| (k, store.statuses(k))).collect();
        for py in 0..256i64 {
            let bz = g.bz0 + py * g.bpp + g.bpp / 2;
            let cz = bz.div_euclid(16);
            for px in 0..256i64 {
                let bx = g.bx0 + px * g.bpp + g.bpp / 2;
                let cx = bx.div_euclid(16);
                let key = (cx.div_euclid(32) as i32, cz.div_euclid(32) as i32);
                let s = stats.get(&key).map_or(0, |s| s[(cz.rem_euclid(32) * 32 + cx.rem_euclid(32)) as usize]);
                let a = match s {
                    2 => 0,
                    1 => FOG_PARTIAL,
                    _ => FOG_MISSING,
                };
                if a > 0 {
                    fill(&mut out, (py * 256 + px) as usize, a);
                }
            }
        }
        Some(out)
    }

    /// 256×256 RGBA of the saved blocks seen from above; `None` when the tile
    /// has no saved regions (nothing to draw).
    pub fn terrain_tile(&self, dim: Dimension, zoom: i32, tx: i32, ty: i32) -> Option<Vec<u8>> {
        let g = TileGeom::new(zoom, tx, ty)?;
        let store = self.dims.get(&dim)?;
        let keys = g.regions(&store.regions);
        if keys.is_empty() {
            return None;
        }
        let level = g.level;
        let imgs: Vec<(Key, Arc<Vec<u8>>)> = keys.par_iter().map(|&k| (k, store.mip(k, level))).collect();
        let size = (REGION_PX >> level) as i64;
        let mut out = vec![0u8; 256 * 256 * 4];
        let mut any = false;
        for ((rx, rz), img) in imgs {
            let ox = (rx as i64 * REGION_PX as i64 - g.bx0) / g.bpp;
            let oz = (rz as i64 * REGION_PX as i64 - g.bz0) / g.bpp;
            let (x0, x1) = (ox.max(0), (ox + size).min(256));
            if x0 >= x1 {
                continue;
            }
            for y in 0..size {
                let ty = oz + y;
                if !(0..256).contains(&ty) {
                    continue;
                }
                let src = ((y * size + (x0 - ox)) * 4) as usize;
                let dst = ((ty * 256 + x0) * 4) as usize;
                let n = ((x1 - x0) * 4) as usize;
                out[dst..dst + n].copy_from_slice(&img[src..src + n]);
                any = true;
            }
        }
        any.then_some(out)
    }
}

struct TileGeom {
    level: usize,
    bpp: i64,
    bx0: i64,
    bz0: i64,
}

impl TileGeom {
    fn new(zoom: i32, tx: i32, ty: i32) -> Option<TileGeom> {
        if !(-8..=0).contains(&zoom) {
            return None;
        }
        let level = (-zoom) as usize;
        let bpp = 1i64 << level;
        Some(TileGeom { level, bpp, bx0: tx as i64 * 256 * bpp, bz0: ty as i64 * 256 * bpp })
    }

    /// Saved regions this tile overlaps.
    fn regions(&self, have: &HashSet<Key>) -> Vec<Key> {
        let span = 256 * self.bpp;
        let r = |a: i64| a.div_euclid(REGION_PX as i64) as i32;
        let (rx0, rx1, rz0, rz1) = (r(self.bx0), r(self.bx0 + span - 1), r(self.bz0), r(self.bz0 + span - 1));
        if (rx1 - rx0 + 1) as usize * (rz1 - rz0 + 1) as usize > have.len() {
            return have.iter().copied().filter(|&(x, z)| (rx0..=rx1).contains(&x) && (rz0..=rz1).contains(&z)).collect();
        }
        let mut out = Vec::new();
        for rz in rz0..=rz1 {
            for rx in rx0..=rx1 {
                if have.contains(&(rx, rz)) {
                    out.push((rx, rz));
                }
            }
        }
        out
    }
}

impl DimStore {
    fn lock_for(&self, k: Key) -> Arc<Mutex<()>> {
        self.locks.lock().unwrap().entry(k).or_default().clone()
    }

    fn statuses(&self, k: Key) -> Arc<[u8; region::CHUNKS]> {
        if let Some(s) = self.status.lock().unwrap().get(&k) {
            return s.clone();
        }
        let lock = self.lock_for(k);
        let _g = lock.lock().unwrap();
        if let Some(s) = self.status.lock().unwrap().get(&k) {
            return s.clone();
        }
        let s = Arc::new(read_statuses(&self.dir, k));
        self.status.lock().unwrap().insert(k, s.clone());
        s
    }

    fn mip(&self, k: Key, level: usize) -> Arc<Vec<u8>> {
        if let Some(m) = self.cached_mip(k, level) {
            return m;
        }
        let lock = self.lock_for(k);
        let _g = lock.lock().unwrap();
        if let Some(m) = self.cached_mip(k, level) {
            return m;
        }
        let (mips, stats) = render_region(&self.dir, k, self.nether);
        self.status.lock().unwrap().entry(k).or_insert_with(|| Arc::new(stats));
        self.small.lock().unwrap().insert(k, mips[SMALL_FROM..].to_vec());
        let m = mips[level].clone();
        self.big.lock().unwrap().put(k, mips);
        m
    }

    fn cached_mip(&self, k: Key, level: usize) -> Option<Arc<Vec<u8>>> {
        if level >= SMALL_FROM {
            if let Some(m) = self.small.lock().unwrap().get(&k) {
                return Some(m[level - SMALL_FROM].clone());
            }
        }
        self.big.lock().unwrap().get(&k).map(|m| m[level].clone())
    }
}

fn read_statuses(dir: &Path, (rx, rz): Key) -> [u8; region::CHUNKS] {
    let mut out = [0u8; region::CHUNKS];
    let Ok(Some(r)) = Region::open(dir, rx, rz) else { return out };
    for (i, o) in out.iter_mut().enumerate() {
        if !r.has_chunk(i) {
            continue;
        }
        let st = r
            .chunk_prefix(i, 1024)
            .ok()
            .flatten()
            .and_then(|p| chunk::status_in(&p, false))
            .or_else(|| r.chunk(i).ok().flatten().and_then(|full| chunk::status_in(&full, true)))
            .unwrap_or(Status::Partial);
        *o = st as u8;
    }
    out
}

/// Draw a region at one pixel per block, shade it, and build its mips.
fn render_region(dir: &Path, (rx, rz): Key, nether: bool) -> (Mips, [u8; region::CHUNKS]) {
    let mut stats = [0u8; region::CHUNKS];
    let blank = || -> Mips {
        (0..LEVELS).map(|l| Arc::new(vec![0u8; (REGION_PX >> l) * (REGION_PX >> l) * 4])).collect()
    };
    let Ok(Some(r)) = Region::open(dir, rx, rz) else { return (blank(), stats) };
    let chunks: Vec<(Status, Option<Box<[Column; 256]>>)> = (0..region::CHUNKS)
        .into_par_iter()
        .map(|i| {
            if !r.has_chunk(i) {
                return (Status::Missing, None);
            }
            let Ok(Some(nbt)) = r.chunk(i) else { return (Status::Partial, None) };
            let st = chunk::status_in(&nbt, true).unwrap_or(Status::Partial);
            if st != Status::Full {
                return (st, None);
            }
            (st, Chunk::parse(&nbt).map(|c| c.surface(nether)))
        })
        .collect();

    let n = REGION_PX;
    let mut rgba = vec![0u8; n * n * 4];
    let mut height = vec![i16::MIN; n * n];
    let mut water = vec![false; n * n];
    for (i, (st, cols)) in chunks.into_iter().enumerate() {
        stats[i] = st as u8;
        let Some(cols) = cols else { continue };
        let (cx, cz) = ((i % 32) * 16, (i / 32) * 16);
        for (j, c) in cols.iter().enumerate() {
            if !c.present {
                continue;
            }
            let p = (cz + j / 16) * n + cx + j % 16;
            rgba[p * 4..p * 4 + 4].copy_from_slice(&[c.rgb[0], c.rgb[1], c.rgb[2], 255]);
            height[p] = c.h;
            water[p] = c.water;
        }
    }
    // Light from the north-west, like the game's own maps: higher than the
    // block to the north reads brighter, lower reads darker.
    for z in 1..n {
        for x in 0..n {
            let p = z * n + x;
            let q = p - n;
            if height[p] == i16::MIN || height[q] == i16::MIN || water[p] {
                continue;
            }
            let d = (height[p] as i32 - height[q] as i32).clamp(-3, 3);
            let f = if d > 0 { 1.0 + 0.06 * d as f32 } else { 1.0 + 0.08 * d as f32 };
            for c in 0..3 {
                rgba[p * 4 + c] = (rgba[p * 4 + c] as f32 * f).min(255.0) as u8;
            }
        }
    }
    let mut mips: Mips = vec![Arc::new(rgba)];
    for l in 1..LEVELS {
        let prev = mips[l - 1].clone();
        mips.push(Arc::new(downsample(&prev, REGION_PX >> (l - 1))));
    }
    (mips, stats)
}

/// Halve an RGBA image, averaging colour by coverage so edges don't darken.
fn downsample(src: &[u8], size: usize) -> Vec<u8> {
    let h = size / 2;
    let mut out = vec![0u8; h * h * 4];
    for y in 0..h {
        for x in 0..h {
            let (mut r, mut g, mut b, mut a) = (0u32, 0u32, 0u32, 0u32);
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let i = ((y * 2 + dy) * size + x * 2 + dx) * 4;
                let pa = src[i + 3] as u32;
                r += src[i] as u32 * pa;
                g += src[i + 1] as u32 * pa;
                b += src[i + 2] as u32 * pa;
                a += pa;
            }
            if a > 0 {
                let o = (y * h + x) * 4;
                out[o..o + 4].copy_from_slice(&[(r / a) as u8, (g / a) as u8, (b / a) as u8, (a / 4) as u8]);
            }
        }
    }
    out
}
