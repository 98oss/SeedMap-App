//! "What's near here" searches: the nearest places with a biome, a structure
//! or a kind of spawner, measured from a point on the map.

use std::sync::atomic::{AtomicBool, Ordering};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::generator::{with_generator, Dimension, GenKey};
use crate::structures::{find_in_rect, StructureKind};
use crate::{biomes, spawn, Result};

/// Spawners that follow from the seed alone. Dungeon spawners (zombie,
/// skeleton, spider) are missing on purpose: whether a dungeon generates
/// depends on the exact caves around it, which cubiomes doesn't model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Spawner {
    /// In Nether Fortress spawner rooms.
    Blaze,
    /// In each Stronghold's portal room.
    Silverfish,
    /// In some Mineshaft corridors.
    CaveSpider,
    /// Trial spawners, in Trial Chambers.
    Trial,
}

impl Spawner {
    pub const ALL: [Spawner; 4] = [Spawner::Blaze, Spawner::Silverfish, Spawner::CaveSpider, Spawner::Trial];

    pub fn dim(self) -> Dimension {
        match self {
            Spawner::Blaze => Dimension::Nether,
            _ => Dimension::Overworld,
        }
    }

    pub fn available(self, mc: crate::McVersion) -> bool {
        match self {
            Spawner::Blaze => StructureKind::Fortress.available(mc, Dimension::Nether),
            Spawner::Trial => StructureKind::TrialChambers.available(mc, Dimension::Overworld),
            Spawner::Silverfish | Spawner::CaveSpider => true,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Target {
    Biome { id: i32 },
    Structure { kind: StructureKind },
    Stronghold,
    Spawner { spawner: Spawner },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Found {
    pub x: i32,
    pub z: i32,
    /// Blocks from the search point, rounded.
    pub distance: u32,
}

fn found(ox: i32, oz: i32, x: i32, z: i32) -> Found {
    let (dx, dz) = ((x - ox) as f64, (z - oz) as f64);
    Found { x, z, distance: (dx * dx + dz * dz).sqrt().round() as u32 }
}

fn nearest_first(mut v: Vec<Found>, max: usize) -> Vec<Found> {
    v.sort_by_key(|f| (f.distance, f.x, f.z));
    v.dedup_by_key(|f| (f.x, f.z));
    v.truncate(max);
    v
}

/// Biome searches stop this far out.
pub const BIOME_RADIUS: i32 = 8192;
/// Biome results are at least this far apart, so they are different patches
/// rather than neighbouring cells of one.
pub const BIOME_SPACING: i32 = 256;

/// The `max` nearest places for `target` around block (ox, oz). Biomes are
/// sampled at `y` (cave biomes at their own depth). Returns early, with what
/// it has, once `cancel` is set.
pub fn find(key: GenKey, target: Target, ox: i32, oz: i32, y: i32, max: usize, cancel: &AtomicBool) -> Result<Vec<Found>> {
    match target {
        Target::Biome { id } => nearest_biome(key, id, y, ox, oz, max, cancel),
        Target::Structure { kind } => nearest_structures(key, kind, ox, oz, max, cancel),
        Target::Stronghold => {
            let mut v: Vec<Found> = spawn::strongholds(key, 128)?.into_iter().map(|(x, z)| found(ox, oz, x, z)).collect();
            v = nearest_first(v, max);
            Ok(v)
        }
        Target::Spawner { spawner } => nearest_spawners(key, spawner, ox, oz, max, cancel),
    }
}

// ------------------------------------------------------------------ biomes

const TILE: i32 = 512; // blocks per square, 128 cells at 1:4
const CELLS: i32 = TILE / 4;
const THIN: i32 = 8; // keep one cell per 8×8 cells (32 blocks)

/// Cave biomes only exist underground, so they are sampled at their depth
/// whatever height the map shows.
fn sample_y(key: GenKey, id: i32, y: i32) -> i32 {
    match biomes::name(key.mc, id).as_deref() {
        Some("deep_dark") => -48,
        Some("lush_caves") | Some("dripstone_caves") => 0,
        _ => y,
    }
}

/// Scans squares in rings outward from the point, so the first results
/// found are the nearest, and stops once nothing further out can beat them.
fn nearest_biome(key: GenKey, id: i32, y: i32, ox: i32, oz: i32, max: usize, cancel: &AtomicBool) -> Result<Vec<Found>> {
    let y = sample_y(key, id, y);
    let rings = BIOME_RADIUS / TILE;
    let mut hits: Vec<Found> = Vec::new();
    let mut picked = Vec::new();
    for k in 0..=rings {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let tiles: Vec<(i32, i32)> = ring(k).collect();
        let per_tile: Vec<Result<Vec<Found>>> = tiles
            .par_iter()
            .map(|&(i, j)| {
                if cancel.load(Ordering::Relaxed) {
                    return Ok(vec![]);
                }
                let cx = (ox + i * TILE - TILE / 2).div_euclid(4);
                let cz = (oz + j * TILE - TILE / 2).div_euclid(4);
                let ids = with_generator(key, |g| g.biomes(4, cx, cz, CELLS, CELLS, y))??;
                Ok(thin(&ids, id, cx, cz, ox, oz))
            })
            .collect();
        for t in per_tile {
            hits.extend(t?);
        }
        hits.sort_by_key(|f| f.distance);
        picked = spread(&hits, max);
        // Ring k+1 starts this far away; nothing there can be nearer.
        let next = (k * TILE + TILE / 2) as u32;
        if picked.len() >= max && picked.last().is_some_and(|f| f.distance <= next) {
            break;
        }
    }
    Ok(picked)
}

/// Tile offsets (in tiles) at Chebyshev distance k.
fn ring(k: i32) -> impl Iterator<Item = (i32, i32)> {
    (-k..=k).flat_map(move |j| (-k..=k).filter(move |&i| i.abs().max(j.abs()) == k).map(move |i| (i, j)))
}

/// Matching cells, keeping only the nearest one per THIN×THIN block.
fn thin(ids: &[i32], id: i32, cx: i32, cz: i32, ox: i32, oz: i32) -> Vec<Found> {
    let blocks = (CELLS / THIN) as usize;
    let mut best: Vec<Option<Found>> = vec![None; blocks * blocks];
    for (n, &b) in ids.iter().enumerate() {
        if b != id {
            continue;
        }
        let (i, j) = ((n as i32) % CELLS, (n as i32) / CELLS);
        let f = found(ox, oz, (cx + i) * 4 + 2, (cz + j) * 4 + 2);
        let slot = &mut best[(j / THIN) as usize * blocks + (i / THIN) as usize];
        if slot.is_none_or(|s| f.distance < s.distance) {
            *slot = Some(f);
        }
    }
    best.into_iter().flatten().collect()
}

/// Nearest-first picks at least BIOME_SPACING apart. `hits` is sorted.
fn spread(hits: &[Found], max: usize) -> Vec<Found> {
    let sep = (BIOME_SPACING as i64).pow(2);
    let mut out: Vec<Found> = Vec::new();
    for h in hits {
        if out.len() >= max {
            break;
        }
        let far = out.iter().all(|o| {
            let (dx, dz) = ((o.x - h.x) as i64, (o.z - h.z) as i64);
            dx * dx + dz * dz >= sep
        });
        if far {
            out.push(*h);
        }
    }
    out
}

// -------------------------------------------------------------- structures

/// Structure searches stop this far out.
pub const STRUCTURE_RADIUS: i32 = 24_000;

/// Grows a square around the point until it holds `max` structures inside
/// the circle it's sure of.
fn nearest_structures(key: GenKey, kind: StructureKind, ox: i32, oz: i32, max: usize, cancel: &AtomicBool) -> Result<Vec<Found>> {
    let Some(cfg) = kind.config(key.mc) else { return Ok(vec![]) };
    let rb = cfg.region_blocks();
    // Keep the square to about 250 × 250 regions.
    let cap = (rb * 125).clamp(2048, STRUCTURE_RADIUS);
    let mut r = (rb * 2).clamp(512, cap);
    loop {
        let res = find_in_rect(key, kind, (ox - r, oz - r, ox + r, oz + r), usize::MAX)?;
        let all = nearest_first(res.hits.iter().map(|h| found(ox, oz, h.x, h.z)).collect(), usize::MAX);
        let sure = all.iter().take_while(|f| f.distance <= r as u32).count();
        if sure >= max || r >= cap || cancel.load(Ordering::Relaxed) {
            let mut out = all;
            out.truncate(max);
            return Ok(out);
        }
        r = (r * 2).min(cap);
    }
}

// ---------------------------------------------------------------- spawners

fn nearest_spawners(key: GenKey, spawner: Spawner, ox: i32, oz: i32, max: usize, cancel: &AtomicBool) -> Result<Vec<Found>> {
    let mc = key.mc.0;
    let seed = key.seed as u64;
    if !spawner.available(key.mc) {
        return Ok(vec![]);
    }
    match spawner {
        Spawner::Trial => nearest_structures(key, StructureKind::TrialChambers, ox, oz, max, cancel),
        Spawner::Silverfish => {
            let near = find(key, Target::Stronghold, ox, oz, 0, max, cancel)?;
            let v = near
                .iter()
                .filter_map(|s| {
                    let (mut x, mut z) = (0, 0);
                    let ok = unsafe { cubiomes_sys::sm_stronghold_portal(mc, seed, s.x, s.z, &mut x, &mut z) } != 0;
                    ok.then(|| found(ox, oz, x, z))
                })
                .collect();
            Ok(nearest_first(v, max))
        }
        Spawner::Blaze => {
            // The nearest spawner can be in the second-nearest fortress.
            let forts = nearest_structures(key, StructureKind::Fortress, ox, oz, max + 2, cancel)?;
            let v: Vec<Found> = forts
                .par_iter()
                .flat_map_iter(|f| {
                    pairs(16, |out, n| unsafe { cubiomes_sys::sm_fortress_spawners(mc, seed, f.x, f.z, out, n) })
                        .into_iter()
                        .map(|(x, z)| found(ox, oz, x, z))
                })
                .collect();
            Ok(nearest_first(v, max))
        }
        Spawner::CaveSpider => {
            // Mineshafts are common (0.4% of chunks), so this rarely grows far.
            let mut r = 256;
            loop {
                let c = |b: i32| b.div_euclid(16);
                let starts = pairs(8192, |out, n| unsafe {
                    cubiomes_sys::sm_mineshafts(mc, seed, c(ox - r), c(oz - r), c(ox + r), c(oz + r), out, n)
                });
                // Corridors reach up to ~100 blocks from their start.
                let v: Vec<Found> = starts
                    .par_iter()
                    .flat_map_iter(|&(sx, sz)| {
                        pairs(64, |out, n| unsafe { cubiomes_sys::sm_mineshaft_spiders(mc, seed, sx, sz, out, n) })
                            .into_iter()
                            .map(|(x, z)| found(ox, oz, x, z))
                    })
                    .collect();
                let all = nearest_first(v, usize::MAX);
                let sure = all.iter().take_while(|f| f.distance + 112 <= r as u32).count();
                if sure >= max || r >= 4096 || cancel.load(Ordering::Relaxed) {
                    return Ok(all.into_iter().take(max).collect());
                }
                r *= 2;
            }
        }
    }
}

/// Calls a shim function that fills up to `n` (x, z) pairs and returns the count.
fn pairs(n: usize, f: impl FnOnce(*mut i32, i32) -> i32) -> Vec<(i32, i32)> {
    let mut buf = vec![0i32; n * 2];
    let k = f(buf.as_mut_ptr(), n as i32).clamp(0, n as i32) as usize;
    buf.chunks_exact(2).take(k).map(|p| (p[0], p[1])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::McVersion;
    use std::time::Instant;

    fn key(v: &str, dim: Dimension) -> GenKey {
        GenKey { mc: McVersion::parse(v).unwrap(), large_biomes: false, dim, seed: 1234 }
    }

    fn biome_id(k: GenKey, name: &str) -> i32 {
        biomes::list(k.mc).into_iter().find(|b| b.key == name).unwrap_or_else(|| panic!("{name}")).id
    }

    #[test]
    fn finds_nearest_biomes_nearest_first() {
        let stop = AtomicBool::new(false);
        for (v, name) in [("26.4", "cherry_grove"), ("26.4", "mushroom_fields"), ("1.16", "jungle"), ("26.4", "deep_dark")] {
            let k = key(v, Dimension::Overworld);
            let id = biome_id(k, name);
            let t = Instant::now();
            let r = find(k, Target::Biome { id }, 300, -200, 320, 5, &stop).unwrap();
            eprintln!("{v} {name}: {:?} in {:?}", r.first(), t.elapsed());
            assert!(!r.is_empty(), "{v}: no {name}");
            assert!(r.windows(2).all(|w| w[0].distance <= w[1].distance), "not nearest first");
            let y = sample_y(k, id, 320);
            with_generator(k, |g| {
                for f in &r {
                    assert_eq!(g.biome_at(4, f.x >> 2, y >> 2, f.z >> 2), id, "{v}: {f:?} isn't {name}");
                }
            })
            .unwrap();
        }
    }

    #[test]
    fn nearest_biome_is_really_the_nearest() {
        // Brute force on a small area: plains should be found at the closest cell.
        let k = key("26.4", Dimension::Overworld);
        let id = biome_id(k, "desert");
        let r = find(k, Target::Biome { id }, 0, 0, 320, 1, &AtomicBool::new(false)).unwrap();
        let best = r[0].distance;
        let span = best as i32 + 8;
        let ids = with_generator(k, |g| g.biomes(4, (-span) >> 2, (-span) >> 2, (2 * span) >> 2, (2 * span) >> 2, 320)).unwrap().unwrap();
        let n = (2 * span) >> 2;
        let brute = ids
            .iter()
            .enumerate()
            .filter(|(_, &b)| b == id)
            .map(|(i, _)| found(0, 0, (((-span) >> 2) + i as i32 % n) * 4 + 2, (((-span) >> 2) + i as i32 / n) * 4 + 2).distance)
            .min()
            .unwrap();
        assert!(best <= brute + 32, "search said {best}, brute force {brute}");
    }

    #[test]
    fn finds_structures_and_spawners() {
        let stop = AtomicBool::new(false);
        let ow = key("26.4", Dimension::Overworld);
        let nether = key("26.4", Dimension::Nether);
        let cases = [
            ("village", ow, Target::Structure { kind: StructureKind::Village }),
            ("mansion", ow, Target::Structure { kind: StructureKind::Mansion }),
            ("stronghold", ow, Target::Stronghold),
            ("silverfish", ow, Target::Spawner { spawner: Spawner::Silverfish }),
            ("cave spider", ow, Target::Spawner { spawner: Spawner::CaveSpider }),
            ("trial", ow, Target::Spawner { spawner: Spawner::Trial }),
            ("blaze", nether, Target::Spawner { spawner: Spawner::Blaze }),
        ];
        for (name, k, t) in cases {
            let time = Instant::now();
            let r = find(k, t, 100, 100, 320, 5, &stop).unwrap();
            eprintln!("{name}: {} found, nearest {:?} in {:?}", r.len(), r.first(), time.elapsed());
            assert!(!r.is_empty(), "no {name}");
            assert!(r.windows(2).all(|w| w[0].distance <= w[1].distance));
        }
        // A stronghold's portal room lies inside the stronghold.
        let s = find(ow, Target::Stronghold, 100, 100, 0, 1, &stop).unwrap()[0];
        let p = find(ow, Target::Spawner { spawner: Spawner::Silverfish }, s.x, s.z, 0, 1, &stop).unwrap()[0];
        assert!((p.x - s.x).abs() < 200 && (p.z - s.z).abs() < 200, "portal {p:?} far from stronghold {s:?}");
        // Blaze spawners sit in a fortress.
        let f = find(nether, Target::Structure { kind: StructureKind::Fortress }, 100, 100, 0, 1, &stop).unwrap()[0];
        let b = find(nether, Target::Spawner { spawner: Spawner::Blaze }, f.x, f.z, 0, 1, &stop).unwrap()[0];
        assert!((b.x - f.x).abs() < 250 && (b.z - f.z).abs() < 250, "spawner {b:?} far from fortress {f:?}");
    }

    #[test]
    fn cancel_stops_a_search() {
        let k = key("26.4", Dimension::Overworld);
        let id = biome_id(k, "mushroom_fields");
        let stop = AtomicBool::new(true);
        let t = Instant::now();
        let _ = find(k, Target::Biome { id }, 5_000_000, 0, 320, 5, &stop).unwrap();
        assert!(t.elapsed().as_millis() < 200);
    }
}
