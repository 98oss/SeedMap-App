//! seedmap render  --seed S [--mc 1.21] [--dim overworld] [--x 0 --z 0] [--size 1024] [--scale 4] [--y 63] --out map.png
//! seedmap bench   [--seed S] [--mc 1.21]
//! seedmap structs --seed S [--mc 1.21] [--radius 2000]
//! seedmap versions

use std::collections::HashMap;
use std::time::Instant;

use rayon::prelude::*;
use seedmap_core::render::{self, RenderOptions};
use seedmap_core::tile::TilePlan;
use seedmap_core::{parse_seed, spawn, structures, Dimension, GenKey, McVersion, StructureKind};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().cloned() else {
        eprintln!("usage: seedmap <render|bench|structs|versions> [--flags]");
        std::process::exit(2);
    };
    let flags = parse_flags(&args[1..]);
    let result = match cmd.as_str() {
        "render" => cmd_render(&flags),
        "bench" => cmd_bench(&flags),
        "structs" => cmd_structs(&flags),
        "versions" => {
            for v in McVersion::all() {
                println!("{:>3}  {}", v.0, v.name());
            }
            Ok(())
        }
        other => Err(format!("unknown command {other}")),
    };
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn parse_flags(args: &[String]) -> HashMap<String, String> {
    let mut m = HashMap::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if let Some(k) = a.strip_prefix("--") {
            m.insert(k.to_string(), it.next().cloned().unwrap_or_default());
        }
    }
    m
}

fn get<T: std::str::FromStr>(f: &HashMap<String, String>, k: &str, default: T) -> Result<T, String> {
    match f.get(k) {
        Some(v) => v.parse().map_err(|_| format!("bad value for --{k}: {v}")),
        None => Ok(default),
    }
}

fn key_from(f: &HashMap<String, String>) -> Result<GenKey, String> {
    let seed = parse_seed(f.get("seed").map(String::as_str).unwrap_or("0")).ok_or("bad seed")?;
    let mc = match f.get("mc") {
        Some(v) => McVersion::parse(v).map_err(|e| e.to_string())?,
        None => McVersion::newest(),
    };
    let dim = match f.get("dim").map(String::as_str).unwrap_or("overworld") {
        "overworld" => Dimension::Overworld,
        "nether" => Dimension::Nether,
        "end" => Dimension::End,
        d => return Err(format!("bad dim {d}")),
    };
    Ok(GenKey { mc, large_biomes: f.contains_key("large"), dim, seed })
}

fn cmd_render(f: &HashMap<String, String>) -> Result<(), String> {
    let key = key_from(f)?;
    let size: i32 = get(f, "size", 1024)?;
    let scale: i32 = get(f, "scale", 4)?;
    let (cx, cz): (i32, i32) = (get(f, "x", 0)?, get(f, "z", 0)?);
    let y: i32 = get(f, "y", 63)?;
    let out = f.get("out").cloned().unwrap_or_else(|| "map.png".into());
    let half = size * scale / 2;
    let t = Instant::now();
    let rgba = render::render_area(key, scale, cx - half, cz - half, size, size, y).map_err(|e| e.to_string())?;
    let png = render::encode_png(&rgba, size as u32, size as u32).map_err(|e| e.to_string())?;
    std::fs::write(&out, png).map_err(|e| e.to_string())?;
    println!("wrote {out} ({size}x{size} @1:{scale}, MC {}, seed {}) in {:?}", key.mc, key.seed, t.elapsed());
    Ok(())
}

fn cmd_bench(f: &HashMap<String, String>) -> Result<(), String> {
    let key = key_from(f)?;
    println!("MC {} seed {} — 16 tiles per zoom, parallel, shading on", key.mc, key.seed);
    for zoom in seedmap_core::tile::MIN_ZOOM..=0 {
        let tiles: Vec<(i32, i32)> = (-2..2).flat_map(|x| (-2..2).map(move |y| (x, y))).collect();
        let t = Instant::now();
        tiles.par_iter().for_each(|&(tx, ty)| {
            let plan = TilePlan::new(zoom, tx, ty).unwrap();
            let opts = RenderOptions { shading: !f.contains_key("noshade"), ..RenderOptions::default() };
            let rgba = render::render_biome_tile(key, &plan, opts).unwrap();
            render::encode_png(&rgba, 256, 256).unwrap();
        });
        let el = t.elapsed();
        let plan = TilePlan::new(zoom, 0, 0).unwrap();
        println!(
            "zoom {zoom:>3}  1:{:<3} {:>3} cells  {:>8.2} ms total  {:>7.2} ms/tile (wall, amortised)",
            plan.scale,
            plan.cells,
            el.as_secs_f64() * 1e3,
            el.as_secs_f64() * 1e3 / tiles.len() as f64
        );
    }
    Ok(())
}

fn cmd_structs(f: &HashMap<String, String>) -> Result<(), String> {
    let key = key_from(f)?;
    let r: i32 = get(f, "radius", 2000)?;
    let t = Instant::now();
    let (sx, sz) = spawn::spawn(key, false).map_err(|e| e.to_string())?;
    println!("spawn (estimate): {sx}, {sz}");
    let sh = spawn::strongholds(key, 3).map_err(|e| e.to_string())?;
    println!("first strongholds: {sh:?}");
    for kind in StructureKind::ALL {
        if !kind.available(key.mc, key.dim) {
            continue;
        }
        let res = structures::find_in_rect(key, kind, (-r, -r, r, r), 100_000).map_err(|e| e.to_string())?;
        let mut hits = res.hits;
        hits.sort_by_key(|h| (h.x as i64).pow(2) + (h.z as i64).pow(2));
        let list: Vec<String> = hits.iter().take(4).map(|h| format!("({}, {})", h.x, h.z)).collect();
        println!("{:<24} {:>4}  nearest: {}", kind.display_name(), hits.len(), list.join(" "));
    }
    println!("done in {:?}", t.elapsed());
    Ok(())
}
