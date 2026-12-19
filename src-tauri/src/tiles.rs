//! `tile://` custom protocol: renders map tiles on worker threads.
//!
//! Paths:
//!   /biome/{mc}/{large}/{dim}/{seed}/{y}/{shade}/{z}/{x}/{ty}.png
//!   /slime/{seed}/{z}/{x}/{ty}.png
//!   /terrain/{world}/{dim}/{z}/{x}/{ty}.png    saved blocks of an opened world
//!   /explored/{world}/{dim}/{z}/{x}/{ty}.png   fog over chunks never generated
//!
//! Requests are served newest-first (a stack), so after a fast pan or zoom
//! the tiles now on screen render before stale ones. When the backlog grows
//! too large the oldest requests are dropped; Leaflet re-requests any tile
//! that is still needed.

use std::num::NonZeroUsize;
use std::sync::{Arc, Condvar, Mutex, OnceLock};

use lru::LruCache;
use seedmap_core::render::{self, RenderOptions};
use seedmap_core::tile::TilePlan;
use seedmap_core::{Dimension, GenKey, McVersion};
use tauri::http::{Request, Response, StatusCode};
use tauri::UriSchemeResponder;

use crate::worlds::Worlds;

const MAX_BACKLOG: usize = 768;
const CACHE_TILES: usize = 4096;

struct Job {
    path: String,
    responder: UriSchemeResponder,
}

struct Shared {
    stack: Mutex<Vec<Job>>,
    ready: Condvar,
    cache: Mutex<LruCache<String, Arc<Vec<u8>>>>,
    worlds: Arc<Worlds>,
}

#[derive(Clone)]
pub struct TileService {
    shared: Arc<Shared>,
}

impl TileService {
    pub fn new(worlds: Arc<Worlds>) -> Self {
        let shared = Arc::new(Shared {
            stack: Mutex::new(Vec::new()),
            ready: Condvar::new(),
            cache: Mutex::new(LruCache::new(NonZeroUsize::new(CACHE_TILES).unwrap())),
            worlds,
        });
        let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(2, 16);
        for i in 0..workers {
            let s = shared.clone();
            std::thread::Builder::new()
                .name(format!("tile-worker-{i}"))
                .spawn(move || worker(s))
                .expect("spawn tile worker");
        }
        TileService { shared }
    }

    pub fn handle(&self, request: Request<Vec<u8>>, responder: UriSchemeResponder) {
        let path = request.uri().path().to_string();
        if let Some(bytes) = self.shared.cache.lock().unwrap().get(&path).cloned() {
            responder.respond(png_response(bytes.as_ref().clone()));
            return;
        }
        let dropped = {
            let mut stack = self.shared.stack.lock().unwrap();
            stack.push(Job { path, responder });
            if stack.len() > MAX_BACKLOG {
                Some(stack.remove(0))
            } else {
                None
            }
        };
        self.shared.ready.notify_one();
        if let Some(old) = dropped {
            old.responder.respond(status(StatusCode::SERVICE_UNAVAILABLE));
        }
    }
}

fn worker(s: Arc<Shared>) {
    loop {
        let job = {
            let mut stack = s.stack.lock().unwrap();
            loop {
                if let Some(j) = stack.pop() {
                    break j;
                }
                stack = s.ready.wait(stack).unwrap();
            }
        };
        // Another worker may have finished the same tile meanwhile.
        if let Some(bytes) = s.cache.lock().unwrap().get(&job.path).cloned() {
            job.responder.respond(png_response(bytes.as_ref().clone()));
            continue;
        }
        match render_path(&s.worlds, &job.path) {
            Ok(png) => {
                s.cache.lock().unwrap().put(job.path, Arc::new(png.clone()));
                job.responder.respond(png_response(png));
            }
            Err(e) => {
                eprintln!("tile {}: {e}", job.path);
                job.responder.respond(status(StatusCode::BAD_REQUEST));
            }
        }
    }
}

fn render_path(worlds: &Worlds, path: &str) -> anyhow::Result<Vec<u8>> {
    let parts: Vec<&str> = path.trim_start_matches('/').trim_end_matches(".png").split('/').collect();
    let int = |s: &str| -> anyhow::Result<i32> { Ok(s.parse::<i32>()?) };
    match parts.as_slice() {
        ["biome", mc, large, dim, seed, y, shade, z, x, ty] => {
            let key = GenKey {
                mc: McVersion(int(mc)?),
                large_biomes: *large == "1",
                dim: parse_dim(dim)?,
                seed: seed.parse()?,
            };
            let plan = TilePlan::new(int(z)?, int(x)?, int(ty)?).ok_or_else(|| anyhow::anyhow!("zoom out of range"))?;
            let opts = RenderOptions { y: int(y)?, shading: *shade == "1" };
            let rgba = render::render_biome_tile(key, &plan, opts)?;
            Ok(render::encode_png(&rgba, 256, 256)?)
        }
        ["slime", seed, z, x, ty] => {
            let plan = TilePlan::new(int(z)?, int(x)?, int(ty)?).ok_or_else(|| anyhow::anyhow!("zoom out of range"))?;
            let rgba = render::render_slime_tile(seed.parse()?, &plan);
            Ok(render::encode_png(&rgba, 256, 256)?)
        }
        [layer @ ("terrain" | "explored"), id, dim, z, x, ty] => {
            let Some(world) = worlds.get(id.parse()?) else { return Ok(blank_png()) };
            let dim = parse_dim(dim)?;
            let (z, x, ty) = (int(z)?, int(x)?, int(ty)?);
            let rgba = if *layer == "terrain" { world.terrain_tile(dim, z, x, ty) } else { world.explored_tile(dim, z, x, ty) };
            match rgba {
                Some(rgba) => Ok(render::encode_png(&rgba, 256, 256)?),
                None => Ok(blank_png()),
            }
        }
        _ => anyhow::bail!("unknown tile path"),
    }
}

/// A fully transparent tile, encoded once.
fn blank_png() -> Vec<u8> {
    static BLANK: OnceLock<Vec<u8>> = OnceLock::new();
    BLANK.get_or_init(|| render::encode_png(&vec![0u8; 256 * 256 * 4], 256, 256).expect("encode blank tile")).clone()
}

pub fn parse_dim(s: &str) -> anyhow::Result<Dimension> {
    Ok(match s {
        "overworld" => Dimension::Overworld,
        "nether" => Dimension::Nether,
        "end" => Dimension::End,
        _ => anyhow::bail!("bad dimension {s}"),
    })
}

fn png_response(bytes: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .status(StatusCode::OK)
        .header("Content-Type", "image/png")
        .header("Access-Control-Allow-Origin", "*")
        .header("Cache-Control", "max-age=31536000, immutable")
        .body(bytes)
        .unwrap()
}

fn status(code: StatusCode) -> Response<Vec<u8>> {
    Response::builder().status(code).header("Access-Control-Allow-Origin", "*").body(Vec::new()).unwrap()
}
