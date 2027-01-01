use std::collections::HashMap;
use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lru::LruCache;
use rayon::prelude::*;
use seedmap_core::search::{self, Criterion, SearchMode, SearchParams};
use seedmap_core::structures::{self, EndGateway, StructureKind};
use seedmap_core::{nearby, terrain};
use seedmap_core::{biomes, parse_seed, render, spawn, with_generator, Dimension, GenKey, McVersion};
use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;
use tauri::State;

use crate::worlds::Worlds;

type CmdResult<T> = Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// World selection as sent by the frontend. Seeds are strings because JS
/// numbers cannot hold 64-bit integers exactly.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct World {
    pub mc: i32,
    #[serde(default)]
    pub large_biomes: bool,
    pub dim: Dimension,
    pub seed: String,
}

impl World {
    fn key(&self) -> CmdResult<GenKey> {
        let seed = parse_seed(&self.seed).ok_or("invalid seed")?;
        Ok(GenKey { mc: McVersion(self.mc), large_biomes: self.large_biomes, dim: self.dim, seed })
    }
}

type RegionKey = (i32, bool, i64, StructureKind, i32, i32);

type RegionCache = Arc<Mutex<LruCache<RegionKey, Option<(i32, i32)>>>>;

/// End Ship per End City, keyed by seed and city position.
type ShipCache = Arc<Mutex<LruCache<(i64, i32, i32), Option<(i32, i32)>>>>;

pub struct AppState {
    regions: RegionCache,
    ships: ShipCache,
    strongholds: Arc<Mutex<LruCache<(i32, bool, i64), Vec<(i32, i32)>>>>,
    gateways: Arc<Mutex<LruCache<(i32, i64), Vec<EndGateway>>>>,
    searches: Mutex<HashMap<u32, Arc<AtomicBool>>>,
    /// The running "find nearby" search; a new one cancels it.
    nearby: Mutex<Option<Arc<AtomicBool>>>,
    next_search: AtomicU32,
    search_pool: Arc<rayon::ThreadPool>,
    worlds: Arc<Worlds>,
}

impl AppState {
    pub fn new(worlds: Arc<Worlds>) -> Self {
        let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
        // Leave a couple of cores for map tiles while a search runs.
        let threads = cores.saturating_sub(2).max(1);
        AppState {
            regions: Arc::new(Mutex::new(LruCache::new(NonZeroUsize::new(500_000).unwrap()))),
            ships: Arc::new(Mutex::new(LruCache::new(NonZeroUsize::new(50_000).unwrap()))),
            strongholds: Arc::new(Mutex::new(LruCache::new(NonZeroUsize::new(64).unwrap()))),
            gateways: Arc::new(Mutex::new(LruCache::new(NonZeroUsize::new(64).unwrap()))),
            searches: Mutex::new(HashMap::new()),
            nearby: Mutex::new(None),
            next_search: AtomicU32::new(1),
            search_pool: Arc::new(
                rayon::ThreadPoolBuilder::new()
                    .num_threads(threads)
                    .thread_name(|i| format!("search-{i}"))
                    .build()
                    .expect("search pool"),
            ),
            worlds,
        }
    }
}

// ---------------------------------------------------------------- metadata

#[derive(Serialize)]
pub struct VersionInfo {
    id: i32,
    name: String,
    label: String,
    noise_based: bool,
}

#[tauri::command]
pub fn get_versions() -> Vec<VersionInfo> {
    let mut v: Vec<_> = McVersion::all()
        .into_iter()
        .map(|v| VersionInfo { id: v.0, name: v.name(), label: v.label(), noise_based: v.is_noise_based() })
        .collect();
    v.reverse();
    v
}

#[tauri::command]
pub fn get_biomes(mc: i32) -> Vec<biomes::BiomeInfo> {
    biomes::list(McVersion(mc))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StructureTypeInfo {
    kind: StructureKind,
    name: &'static str,
    dim: Dimension,
    region_blocks: i32,
}

#[tauri::command]
pub fn get_structure_types(mc: i32) -> Vec<StructureTypeInfo> {
    StructureKind::ALL
        .iter()
        .filter_map(|&k| {
            let cfg = k.config(McVersion(mc))?;
            Some(StructureTypeInfo { kind: k, name: k.display_name(), dim: cfg.dim, region_blocks: cfg.region_blocks() })
        })
        .collect()
}

#[tauri::command]
pub fn parse_seed_text(text: String) -> CmdResult<String> {
    parse_seed(&text).map(|s| s.to_string()).ok_or_else(|| "enter a seed".into())
}

#[tauri::command]
pub fn random_seed() -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let mut z = (t.as_nanos() as u64).wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) as i64).to_string()
}

// ---------------------------------------------------------------- queries

#[derive(Serialize)]
pub struct BiomeHit {
    id: i32,
    name: String,
}

#[tauri::command]
pub async fn biome_at(world: World, x: i32, z: i32, y: i32) -> CmdResult<BiomeHit> {
    let key = world.key()?;
    let id = with_generator(key, |g| g.biome_at(1, x, y, z)).map_err(err)?;
    let name = biomes::name(key.mc, id).map(|n| biomes::display_name(&n)).unwrap_or_else(|| "Unknown".into());
    Ok(BiomeHit { id, name })
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Rect {
    x0: i32,
    z0: i32,
    x1: i32,
    z1: i32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KindResult {
    kind: StructureKind,
    hits: Vec<[i32; 2]>,
    too_many: bool,
    /// End Cities only, one per hit: the city's End Ship, or null when it has none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    ships: Vec<Option<[i32; 2]>>,
}

const MAX_REGIONS_PER_KIND: usize = 6000;
/// Buried treasure sits on a one-chunk grid, so it needs far more cells for the same view.
/// A chunk is ruled out by a cheap random roll 99% of the time, so this many stays fast.
const MAX_CHUNKS_PER_KIND: usize = 320_000;

#[tauri::command]
pub async fn get_structures(
    state: State<'_, AppState>,
    world: World,
    rect: Rect,
    kinds: Vec<StructureKind>,
) -> CmdResult<Vec<KindResult>> {
    let key = world.key()?;
    let cache = state.regions.clone();
    let ships = state.ships.clone();
    blocking(move || {
        Ok(kinds
            .iter()
            .map(|&k| {
                let mut r = structures_for(&cache, key, k, rect);
                if k == StructureKind::EndCity {
                    r.ships = ships_for(&ships, key.seed, &r.hits);
                }
                r
            })
            .collect())
    })
    .await
}

/// Run CPU-heavy work off the async executor.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> CmdResult<T> + Send + 'static) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(err)?
}

/// Which End Cities have a ship. Building a city's layout is cheap, but cached anyway
/// since the same cities come back on every pan.
fn ships_for(cache: &ShipCache, seed: i64, hits: &[[i32; 2]]) -> Vec<Option<[i32; 2]>> {
    let mut out: Vec<Option<Option<(i32, i32)>>> = {
        let mut c = cache.lock().unwrap();
        hits.iter().map(|&[x, z]| c.get(&(seed, x, z)).copied()).collect()
    };
    let todo: Vec<usize> = (0..hits.len()).filter(|&i| out[i].is_none()).collect();
    let computed: Vec<(usize, Option<(i32, i32)>)> = todo
        .par_iter()
        .map(|&i| (i, structures::end_city_ship(seed, hits[i][0], hits[i][1])))
        .collect();
    let mut c = cache.lock().unwrap();
    for (i, ship) in computed {
        c.put((seed, hits[i][0], hits[i][1]), ship);
        out[i] = Some(ship);
    }
    out.into_iter().map(|s| s.flatten().map(|(x, z)| [x, z])).collect()
}

fn structures_for(regions: &RegionCache, key: GenKey, kind: StructureKind, r: Rect) -> KindResult {
    let empty = |too_many| KindResult { kind, hits: vec![], too_many, ships: vec![] };
    let Some(cfg) = kind.config(key.mc) else { return empty(false) };
    if cfg.dim != key.dim {
        return empty(false);
    }
    let ((rx0, rx1), (rz0, rz1)) = structures::region_range(&cfg, r.x0, r.z0, r.x1, r.z1);
    let count = (rx1 - rx0 + 1) as usize * (rz1 - rz0 + 1) as usize;
    let per_chunk = cfg.region_chunks == 1;
    if count > if per_chunk { MAX_CHUNKS_PER_KIND } else { MAX_REGIONS_PER_KIND } {
        return empty(true);
    }
    // Per-chunk structures: keep only chunks that pass the roll, so the cache holds
    // the ~1% that need a biome check instead of every chunk in view.
    let cells: Vec<(i32, i32)> = if per_chunk {
        (rz0..=rz1)
            .into_par_iter()
            .flat_map_iter(|rz| {
                (rx0..=rx1)
                    .filter(move |&rx| structures::region_candidate(kind, key.mc, key.seed, rx, rz).is_some())
                    .map(move |rx| (rx, rz))
            })
            .collect()
    } else {
        (rz0..=rz1).flat_map(|rz| (rx0..=rx1).map(move |rx| (rx, rz))).collect()
    };
    let rk = |rx, rz| (key.mc.0, key.large_biomes, key.seed, kind, rx, rz);
    let mut found: Vec<(i32, i32)> = Vec::new();
    let mut todo: Vec<(i32, i32)> = Vec::new();
    {
        let mut cache = regions.lock().unwrap();
        for &(rx, rz) in &cells {
            match cache.get(&rk(rx, rz)) {
                Some(Some(p)) => found.push(*p),
                Some(None) => {}
                None => todo.push((rx, rz)),
            }
        }
    }
    let computed: Vec<((i32, i32), Option<(i32, i32)>)> = todo
        .par_iter()
        .map(|&(rx, rz)| {
            let pos = with_generator(key, |g| structures::find_in_region(kind, g, rx, rz)).ok().flatten();
            ((rx, rz), pos)
        })
        .collect();
    {
        let mut cache = regions.lock().unwrap();
        for &((rx, rz), pos) in &computed {
            cache.put(rk(rx, rz), pos);
            if let Some(p) = pos {
                found.push(p);
            }
        }
    }
    let hits = found
        .into_iter()
        .filter(|&(x, z)| x >= r.x0 && x <= r.x1 && z >= r.z0 && z <= r.z1)
        .map(|(x, z)| [x, z])
        .collect();
    KindResult { kind, hits, too_many: false, ships: vec![] }
}

#[tauri::command]
pub async fn get_strongholds(state: State<'_, AppState>, world: World) -> CmdResult<Vec<[i32; 2]>> {
    let key = world.key()?;
    let ck = (key.mc.0, key.large_biomes, key.seed);
    if let Some(v) = state.strongholds.lock().unwrap().get(&ck) {
        return Ok(v.iter().map(|&(x, z)| [x, z]).collect());
    }
    let v = blocking(move || spawn::strongholds(key, 128).map_err(err)).await?;
    state.strongholds.lock().unwrap().put(ck, v.clone());
    Ok(v.into_iter().map(|(x, z)| [x, z]).collect())
}

/// The five nearest places with a biome, structure or spawner around block
/// (x, z). Starting a search cancels the one before it, which then fails
/// with "cancelled".
#[tauri::command]
pub async fn find_nearby(
    state: State<'_, AppState>,
    world: World,
    target: nearby::Target,
    x: i32,
    z: i32,
    y: i32,
) -> CmdResult<Vec<nearby::Found>> {
    let key = world.key()?;
    let flag = Arc::new(AtomicBool::new(false));
    if let Some(old) = state.nearby.lock().unwrap().replace(flag.clone()) {
        old.store(true, Ordering::Relaxed);
    }
    let f = flag.clone();
    let found = blocking(move || nearby::find(key, target, x, z, y, 5, &f).map_err(err)).await?;
    if flag.load(Ordering::Relaxed) {
        return Err("cancelled".into());
    }
    Ok(found)
}

#[tauri::command]
pub fn cancel_nearby(state: State<'_, AppState>) {
    if let Some(old) = state.nearby.lock().unwrap().take() {
        old.store(true, Ordering::Relaxed);
    }
}

/// Ground heights and biomes for the 3D view: a 257×257 grid centred on
/// block (x, z), `size` blocks across. Sent as bytes, little-endian:
/// x0, z0, step, n as i32, then n² i16 heights, then n² u8 biome ids.
#[tauri::command]
pub async fn terrain_3d(world: World, x: i32, z: i32, size: i32, y: i32) -> CmdResult<tauri::ipc::Response> {
    let key = world.key()?;
    if !terrain::supported(key.mc, key.dim) {
        return Err("The 3D view works in the Overworld and the End, from 1.9 on.".into());
    }
    let step = (size.clamp(128, 4096) / 256).max(1);
    let t = blocking(move || terrain::terrain(key, x, z, 257, step, y).map_err(err)).await?;
    let mut out = Vec::with_capacity(16 + t.heights.len() * 3);
    for v in [t.x0, t.z0, t.step, t.n] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for h in &t.heights {
        out.extend_from_slice(&h.to_le_bytes());
    }
    out.extend_from_slice(&t.biomes);
    Ok(tauri::ipc::Response::new(out))
}

/// The End's 20 main-island gateways in opening order, with where each leads.
#[tauri::command]
pub async fn get_end_gateways(state: State<'_, AppState>, world: World) -> CmdResult<Vec<EndGateway>> {
    let key = world.key()?;
    let ck = (key.mc.0, key.seed);
    if let Some(v) = state.gateways.lock().unwrap().get(&ck) {
        return Ok(v.clone());
    }
    let v = blocking(move || Ok::<_, String>(structures::end_gateways(key.mc, key.seed))).await?;
    state.gateways.lock().unwrap().put(ck, v.clone());
    Ok(v)
}

#[tauri::command]
pub async fn get_spawn(world: World, exact: bool) -> CmdResult<[i32; 2]> {
    let key = world.key()?;
    let (x, z) = blocking(move || spawn::spawn(key, exact).map_err(err)).await?;
    Ok([x, z])
}

// ---------------------------------------------------------------- export

#[tauri::command]
pub async fn export_png(world: World, rect: Rect, y: i32, max_px: i32, path: String) -> CmdResult<[i32; 3]> {
    let key = world.key()?;
    blocking(move || export_blocking(key, rect, y, max_px, path)).await
}

fn export_blocking(key: GenKey, rect: Rect, y: i32, max_px: i32, path: String) -> CmdResult<[i32; 3]> {
    let (w_blocks, h_blocks) = ((r_len(rect.x0, rect.x1)), (r_len(rect.z0, rect.z1)));
    let max_px = max_px.clamp(256, 8192);
    let scale = [1, 4, 16, 64, 256]
        .into_iter()
        .find(|s| w_blocks.max(h_blocks) / s <= max_px)
        .unwrap_or(256);
    let (w, h) = ((w_blocks / scale).max(1), (h_blocks / scale).max(1));
    const BAND: i32 = 64;
    let bands: Vec<CmdResult<Vec<u8>>> = (0..(h + BAND - 1) / BAND)
        .into_par_iter()
        .map(|b| {
            let rows = BAND.min(h - b * BAND);
            render::render_area(key, scale, rect.x0, rect.z0 + b * BAND * scale, w, rows, y).map_err(err)
        })
        .collect();
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for b in bands {
        rgba.extend(b?);
    }
    let png = render::encode_png(&rgba, w as u32, h as u32).map_err(err)?;
    std::fs::write(&path, png).map_err(err)?;
    Ok([w, h, scale])
}

fn r_len(a: i32, b: i32) -> i32 {
    (b - a).max(1)
}

// ---------------------------------------------------------------- saved worlds

#[tauri::command]
pub async fn find_local_worlds() -> CmdResult<Vec<seedmap_world::LocalWorld>> {
    blocking(|| Ok(seedmap_world::find_local_worlds())).await
}

#[derive(Serialize)]
pub struct OpenedWorld {
    id: u32,
    info: seedmap_world::WorldInfo,
}

#[tauri::command]
pub async fn open_world(state: State<'_, AppState>, path: String) -> CmdResult<OpenedWorld> {
    let worlds = state.worlds.clone();
    blocking(move || {
        let (id, w) = worlds.open(std::path::Path::new(&path)).map_err(err)?;
        Ok(OpenedWorld { id, info: w.info.clone() })
    })
    .await
}

#[tauri::command]
pub fn close_world(state: State<'_, AppState>, id: u32) {
    state.worlds.close(id);
}

// ---------------------------------------------------------------- search

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ModeDto {
    Random,
    Sequential { start: String },
    List { seeds: Vec<String> },
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchRequest {
    mc: i32,
    #[serde(default)]
    large_biomes: bool,
    criteria: Vec<Criterion>,
    mode: ModeDto,
    max_results: usize,
}

#[derive(Clone, Serialize)]
#[serde(tag = "event", rename_all = "camelCase")]
pub enum SearchEvent {
    #[serde(rename_all = "camelCase")]
    Progress { checked: u64, found: usize, seeds_per_sec: f64, done: bool },
    Result { seed: String },
    Error { message: String },
}

#[tauri::command]
pub fn start_search(state: State<'_, AppState>, request: SearchRequest, on_event: Channel<SearchEvent>) -> CmdResult<u32> {
    if request.criteria.is_empty() {
        return Err("add at least one condition".into());
    }
    let mode = match request.mode {
        ModeDto::Random => SearchMode::Random,
        ModeDto::Sequential { start } => SearchMode::Sequential { start: parse_seed(&start).ok_or("invalid start seed")? },
        ModeDto::List { seeds } => {
            SearchMode::List { seeds: seeds.iter().filter_map(|s| parse_seed(s)).collect() }
        }
    };
    let params = SearchParams {
        mc: McVersion(request.mc),
        large_biomes: request.large_biomes,
        criteria: request.criteria,
        mode,
        max_results: request.max_results.clamp(1, 10_000),
    };
    let id = state.next_search.fetch_add(1, Ordering::Relaxed);
    let cancel = Arc::new(AtomicBool::new(false));
    state.searches.lock().unwrap().insert(id, cancel.clone());
    let pool = state.search_pool.clone();
    std::thread::Builder::new()
        .name(format!("search-job-{id}"))
        .spawn(move || {
            let last = Mutex::new(Instant::now() - Duration::from_secs(1));
            let ch = on_event.clone();
            let res = pool.install(|| {
                search::run(
                    &params,
                    &cancel,
                    |p| {
                        let mut l = last.lock().unwrap();
                        if p.done || l.elapsed() >= Duration::from_millis(120) {
                            *l = Instant::now();
                            let _ = ch.send(SearchEvent::Progress {
                                checked: p.checked,
                                found: p.found,
                                seeds_per_sec: p.seeds_per_sec,
                                done: p.done,
                            });
                        }
                    },
                    |seed| {
                        let _ = ch.send(SearchEvent::Result { seed: seed.to_string() });
                    },
                )
            });
            if let Err(e) = res {
                let _ = on_event.send(SearchEvent::Error { message: e.to_string() });
            }
        })
        .map_err(err)?;
    Ok(id)
}

#[tauri::command]
pub fn cancel_search(state: State<'_, AppState>, id: u32) {
    if let Some(c) = state.searches.lock().unwrap().remove(&id) {
        c.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// These JSON bodies mirror exactly what `src/lib/api.ts` sends.
    #[test]
    fn frontend_payloads_deserialize() {
        let w: World = serde_json::from_str(r#"{"mc":28,"largeBiomes":false,"dim":"overworld","seed":"-1108478351940505952"}"#).unwrap();
        assert_eq!(w.key().unwrap().seed, -1108478351940505952);
        let _: Rect = serde_json::from_str(r#"{"x0":-10,"z0":-20,"x1":30,"z1":40}"#).unwrap();
        let req: SearchRequest = serde_json::from_str(
            r#"{"mc":28,"largeBiomes":false,"maxResults":20,
                "criteria":[
                  {"type":"structure","kind":"trial_chambers","x":0,"z":0,"radius":300,"count":1},
                  {"type":"biome","biome":14,"x":0,"z":0,"radius":500},
                  {"type":"spawn_biome","biome":185}],
                "mode":{"type":"sequential","start":"123"}}"#,
        )
        .unwrap();
        assert_eq!(req.criteria.len(), 3);
        assert!(matches!(req.mode, ModeDto::Sequential { ref start } if start == "123"));
        let kinds: Vec<StructureKind> = serde_json::from_str(r#"["village","ruined_portal_nether","end_city"]"#).unwrap();
        assert_eq!(kinds.len(), 3);
    }

    #[test]
    fn events_serialize_for_frontend() {
        let p = serde_json::to_value(SearchEvent::Progress { checked: 5, found: 1, seeds_per_sec: 2.5, done: false }).unwrap();
        assert_eq!(p["event"], "progress");
        assert_eq!(p["seedsPerSec"], 2.5);
        let r = serde_json::to_value(SearchEvent::Result { seed: "-5".into() }).unwrap();
        assert_eq!(r["event"], "result");
        assert_eq!(r["seed"], "-5");
        let k = serde_json::to_value(KindResult { kind: StructureKind::TrialChambers, hits: vec![[1, 2]], too_many: false }).unwrap();
        assert_eq!(k["kind"], "trial_chambers");
        assert_eq!(k["tooMany"], false);
    }
}
