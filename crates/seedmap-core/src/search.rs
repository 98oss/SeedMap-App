//! Multi-threaded seed finder.
//!
//! Structure *candidate* positions depend only on the lower 48 bits of the
//! seed, so structure criteria are first checked without biomes. In random
//! mode a passing lower-48 "family" is then expanded over the upper 16 bits,
//! which is the standard trick for finding rare structure layouts quickly.

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::generator::{Dimension, Generator};
use crate::structures::{self, StructureKind};
use crate::{McVersion, Result};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Criterion {
    /// At least `count` structures of `kind` within `radius` blocks of (x, z).
    Structure { kind: StructureKind, x: i32, z: i32, radius: i32, count: u32 },
    /// `biome` occurs somewhere within `radius` blocks of (x, z) (surface level).
    Biome { biome: i32, x: i32, z: i32, radius: i32 },
    /// World spawn is in `biome`.
    SpawnBiome { biome: i32 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SearchMode {
    /// Random 64-bit seeds (structure families expanded when useful).
    Random,
    /// Consecutive seeds starting at `start`.
    Sequential { start: i64 },
    /// Only the given seeds.
    List { seeds: Vec<i64> },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchParams {
    pub mc: McVersion,
    #[serde(default)]
    pub large_biomes: bool,
    pub criteria: Vec<Criterion>,
    pub mode: SearchMode,
    /// Stop after this many matches.
    pub max_results: usize,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Progress {
    pub checked: u64,
    pub found: usize,
    pub seeds_per_sec: f64,
    pub done: bool,
}

/// Matches kept per lower-48 family before moving on (avoids near-duplicates).
const PER_FAMILY: usize = 3;
const BATCH: u64 = 1 << 14;

struct Checker<'a> {
    params: &'a SearchParams,
}

impl Checker<'_> {
    fn structure_crits(&self) -> impl Iterator<Item = (StructureKind, i32, i32, i32, u32)> + '_ {
        self.params.criteria.iter().filter_map(|c| match *c {
            Criterion::Structure { kind, x, z, radius, count } => Some((kind, x, z, radius, count)),
            _ => None,
        })
    }

    fn has_structure_crits(&self) -> bool {
        self.structure_crits().next().is_some()
    }

    /// Candidate positions of `kind` within the circle (no biome check).
    fn candidates(&self, kind: StructureKind, seed: i64, x: i32, z: i32, r: i32) -> Vec<(i32, i32)> {
        let mc = self.params.mc;
        let Some(cfg) = kind.config(mc) else { return vec![] };
        let ((rx0, rx1), (rz0, rz1)) = structures::region_range(&cfg, x - r, z - r, x + r, z + r);
        let r2 = r as i64 * r as i64;
        let mut out = Vec::new();
        for rz in rz0..=rz1 {
            for rx in rx0..=rx1 {
                if let Some((px, pz)) = structures::region_candidate(kind, mc, seed, rx, rz) {
                    let (dx, dz) = ((px - x) as i64, (pz - z) as i64);
                    if dx * dx + dz * dz <= r2 {
                        out.push((px, pz));
                    }
                }
            }
        }
        out
    }

    /// Stage 1: lower-48-bit structure placement only.
    fn passes_layout(&self, seed: i64) -> bool {
        self.structure_crits()
            .all(|(kind, x, z, r, n)| self.candidates(kind, seed, x, z, r).len() >= n.max(1) as usize)
    }

    /// Stage 2: full check with biomes. `gens` is a per-thread generator per dimension.
    fn passes_full(&self, seed: i64, gens: &mut Gens) -> bool {
        // Cheapest first: structure viability, then biome areas, then spawn.
        for (kind, x, z, r, n) in self.structure_crits() {
            let Some(cfg) = kind.config(self.params.mc) else { return false };
            let g = gens.get(cfg.dim, seed);
            let mut ok = 0;
            for (px, pz) in self.candidates(kind, seed, x, z, r) {
                if structures::is_viable(kind, g, px, pz) {
                    ok += 1;
                    if ok >= n.max(1) {
                        break;
                    }
                }
            }
            if ok < n.max(1) {
                return false;
            }
        }
        for c in &self.params.criteria {
            match *c {
                Criterion::Biome { biome, x, z, radius } => {
                    let g = gens.get(Dimension::Overworld, seed);
                    if !biome_within(g, biome, x, z, radius) {
                        return false;
                    }
                }
                Criterion::SpawnBiome { biome } => {
                    let g = gens.get(Dimension::Overworld, seed);
                    let (mut sx, mut sz) = (0, 0);
                    unsafe { cubiomes_sys::sm_spawn(g.raw_const(), 0, &mut sx, &mut sz) };
                    if g.biome_at(4, sx >> 2, 63 >> 2, sz >> 2) != biome {
                        return false;
                    }
                }
                Criterion::Structure { .. } => {}
            }
        }
        true
    }
}

fn biome_within(g: &Generator, biome: i32, x: i32, z: i32, r: i32) -> bool {
    let scale = if r <= 1024 { 4 } else { 16 };
    let (x0, z0) = ((x - r).div_euclid(scale), (z - r).div_euclid(scale));
    let w = (2 * r / scale).max(1) + 1;
    let Ok(ids) = g.biomes(scale, x0, z0, w, w, 63) else { return false };
    let (cx, cz) = (x.div_euclid(scale) - x0, z.div_euclid(scale) - z0);
    let rr = (r / scale) as i64;
    ids.iter().enumerate().any(|(i, &id)| {
        if id != biome {
            return false;
        }
        let (ix, iz) = ((i as i32 % w - cx) as i64, (i as i32 / w - cz) as i64);
        ix * ix + iz * iz <= rr * rr
    })
}

/// One lazily seeded generator per dimension.
struct Gens {
    mc: McVersion,
    large: bool,
    slots: [(Option<Generator>, i64); 3],
}

impl Gens {
    fn new(mc: McVersion, large: bool) -> Self {
        Gens { mc, large, slots: [(None, 0), (None, 0), (None, 0)] }
    }

    fn get(&mut self, dim: Dimension, seed: i64) -> &mut Generator {
        let i = match dim {
            Dimension::Overworld => 0,
            Dimension::Nether => 1,
            Dimension::End => 2,
        };
        let (mc, large) = (self.mc, self.large);
        let slot = &mut self.slots[i];
        if slot.0.is_none() {
            let mut g = Generator::new(mc, large).expect("generator alloc");
            g.apply_seed(dim, seed);
            *slot = (Some(g), seed);
        } else if slot.1 != seed {
            slot.0.as_mut().unwrap().apply_seed(dim, seed);
            slot.1 = seed;
        }
        slot.0.as_mut().unwrap()
    }
}

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Run a search until done, cancelled, or `max_results` reached.
/// `on_result` is called for each match; `on_progress` roughly every batch.
pub fn run(
    params: &SearchParams,
    cancel: &AtomicBool,
    on_progress: impl Fn(Progress) + Sync,
    on_result: impl Fn(i64) + Sync,
) -> Result<Progress> {
    // Validate the version up front.
    Generator::new(params.mc, params.large_biomes)?;
    let checker = Checker { params };
    let found = AtomicUsize::new(0);
    let checked = AtomicU64::new(0);
    let started = Instant::now();
    let emitted = Mutex::new(());

    let report = |done: bool| {
        let c = checked.load(Ordering::Relaxed);
        let secs = started.elapsed().as_secs_f64().max(1e-6);
        Progress { checked: c, found: found.load(Ordering::Relaxed), seeds_per_sec: c as f64 / secs, done }
    };
    let should_stop = || cancel.load(Ordering::Relaxed) || found.load(Ordering::Relaxed) >= params.max_results;
    let emit = |seed: i64| {
        let _g = emitted.lock().unwrap();
        if found.load(Ordering::Relaxed) < params.max_results {
            found.fetch_add(1, Ordering::Relaxed);
            on_result(seed);
        }
    };
    let new_gens = || Gens::new(params.mc, params.large_biomes);

    // Checks a single seed (both stages).
    let check_one = |gens: &mut Gens, seed: i64| {
        if !should_stop() && checker.passes_layout(seed) && checker.passes_full(seed, gens) {
            emit(seed);
        }
    };

    match &params.mode {
        SearchMode::List { seeds } => {
            for chunk in seeds.chunks(BATCH as usize) {
                if should_stop() {
                    break;
                }
                chunk.par_iter().for_each_init(new_gens, |g, &s| check_one(g, s));
                checked.fetch_add(chunk.len() as u64, Ordering::Relaxed);
                on_progress(report(false));
            }
        }
        SearchMode::Sequential { start } => {
            let mut base = *start;
            while !should_stop() {
                (0..BATCH).into_par_iter().for_each_init(new_gens, |g, i| check_one(g, base.wrapping_add(i as i64)));
                checked.fetch_add(BATCH, Ordering::Relaxed);
                base = base.wrapping_add(BATCH as i64);
                on_progress(report(false));
            }
        }
        SearchMode::Random => {
            let mut rng = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(42);
            let families = checker.has_structure_crits();
            while !should_stop() {
                let batch_seed = splitmix64(&mut rng);
                if families {
                    // Scan random lower-48 values; expand those whose layout passes.
                    let hits: Vec<i64> = (0..BATCH)
                        .into_par_iter()
                        .filter_map(|i| {
                            let mut st = batch_seed ^ i.wrapping_mul(0x9E37_79B9);
                            let low = (splitmix64(&mut st) & ((1 << 48) - 1)) as i64;
                            checker.passes_layout(low).then_some(low)
                        })
                        .collect();
                    checked.fetch_add(BATCH, Ordering::Relaxed);
                    for low in hits {
                        if should_stop() {
                            break;
                        }
                        let fam_found = AtomicUsize::new(0);
                        (0..65536i64).into_par_iter().for_each_init(new_gens, |g, hi| {
                            if fam_found.load(Ordering::Relaxed) >= PER_FAMILY || should_stop() {
                                return;
                            }
                            let seed = (hi << 48) | low;
                            if checker.passes_full(seed, g) {
                                fam_found.fetch_add(1, Ordering::Relaxed);
                                emit(seed);
                            }
                        });
                        checked.fetch_add(1, Ordering::Relaxed);
                    }
                } else {
                    (0..BATCH).into_par_iter().for_each_init(new_gens, |g, i| {
                        let mut st = batch_seed ^ i.wrapping_mul(0x9E37_79B9);
                        check_one(g, splitmix64(&mut st) as i64);
                    });
                    checked.fetch_add(BATCH, Ordering::Relaxed);
                }
                on_progress(report(false));
            }
        }
    }
    let p = report(true);
    on_progress(p);
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn list_mode_matches_direct_check() {
        let mc = McVersion::parse("1.20").unwrap();
        let params = SearchParams {
            mc,
            large_biomes: false,
            criteria: vec![Criterion::Structure { kind: StructureKind::Village, x: 0, z: 0, radius: 1000, count: 1 }],
            mode: SearchMode::List { seeds: (0..200).collect() },
            max_results: 1000,
        };
        let out = Mutex::new(Vec::new());
        run(&params, &AtomicBool::new(false), |_| {}, |s| out.lock().unwrap().push(s)).unwrap();
        let mut got = out.into_inner().unwrap();
        got.sort();
        assert!(!got.is_empty());
        // Every reported seed really has a village in range.
        for s in &got {
            let key = crate::GenKey { mc, large_biomes: false, dim: Dimension::Overworld, seed: *s };
            let r = structures::find_in_rect(key, StructureKind::Village, (-1000, -1000, 1000, 1000), 10_000).unwrap();
            assert!(r.hits.iter().any(|h| (h.x as i64).pow(2) + (h.z as i64).pow(2) <= 1_000_000), "seed {s}");
        }
    }

    #[test]
    fn random_mode_finds_mushroom_near_origin() {
        let mc = McVersion::newest();
        let mushroom = (0..256).find(|&id| crate::biomes::name(mc, id).as_deref() == Some("mushroom_fields")).unwrap();
        let params = SearchParams {
            mc,
            large_biomes: false,
            criteria: vec![Criterion::Biome { biome: mushroom, x: 0, z: 0, radius: 600 }],
            mode: SearchMode::Random,
            max_results: 1,
        };
        let out = Mutex::new(Vec::new());
        let p = run(&params, &AtomicBool::new(false), |_| {}, |s| out.lock().unwrap().push(s)).unwrap();
        assert_eq!(p.found, 1);
        let seed = out.into_inner().unwrap()[0];
        let mut g = Generator::new(mc, false).unwrap();
        g.apply_seed(Dimension::Overworld, seed);
        assert!(biome_within(&g, mushroom, 0, 0, 600));
    }

    #[test]
    fn cancel_stops() {
        let params = SearchParams {
            mc: McVersion::newest(),
            large_biomes: false,
            criteria: vec![Criterion::SpawnBiome { biome: 9999 }],
            mode: SearchMode::Sequential { start: 0 },
            max_results: 1,
        };
        let cancel = AtomicBool::new(false);
        let p = run(&params, &cancel, |p| if p.checked >= BATCH { cancel.store(true, Ordering::Relaxed) }, |_| {}).unwrap();
        assert!(p.done && p.found == 0);
    }
}
