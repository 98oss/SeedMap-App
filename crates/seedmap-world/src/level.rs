//! World metadata from `level.dat` and friends: seed, version, spawn,
//! generator settings, players. Handles three save layouts:
//!   * 26.x: `dimensions/minecraft/<dim>/region`, `players/data`, seed in
//!     `data/minecraft/world_gen_settings.dat`
//!   * 1.16–1.21: `region`, `DIM-1`, `DIM1`, `playerdata`, seed in
//!     `Data.WorldGenSettings`
//!   * older: seed in `Data.RandomSeed`, generator in `Data.generatorName`
//! Server folders work too: a folder with `server.properties` resolves to its
//! `level-name` world, and Bukkit-style `world_nether` / `world_the_end`
//! siblings are found.

use std::collections::{BTreeSet, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};

use fastnbt::Value;
use seedmap_core::{Dimension, McVersion};
use serde::Serialize;

use crate::chunk::{self, Status};
use crate::region::{self, Region};
use crate::{Error, Result};

// ---------------------------------------------------------------- NBT helpers

pub fn read_nbt_file(path: &Path) -> Result<Value> {
    let raw = std::fs::read(path)?;
    let bytes = if raw.starts_with(&[0x1f, 0x8b]) {
        let mut out = Vec::new();
        flate2::read::GzDecoder::new(&raw[..]).read_to_end(&mut out)?;
        out
    } else {
        raw
    };
    fastnbt::from_bytes(&bytes).map_err(|e| Error::Corrupt(format!("{}: {e}", path.display())))
}

fn get<'a>(v: &'a Value, path: &[&str]) -> Option<&'a Value> {
    let mut cur = v;
    for k in path {
        match cur {
            Value::Compound(m) => cur = m.get(*k)?,
            _ => return None,
        }
    }
    Some(cur)
}

fn int(v: Option<&Value>) -> Option<i64> {
    match v? {
        Value::Byte(x) => Some(*x as i64),
        Value::Short(x) => Some(*x as i64),
        Value::Int(x) => Some(*x as i64),
        Value::Long(x) => Some(*x),
        _ => None,
    }
}

fn float(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Float(x) => Some(*x as f64),
        Value::Double(x) => Some(*x),
        other => int(Some(other)).map(|x| x as f64),
    }
}

fn string(v: Option<&Value>) -> Option<&str> {
    match v? {
        Value::String(s) => Some(s),
        _ => None,
    }
}

fn int3(v: Option<&Value>) -> Option<[i32; 3]> {
    match v? {
        Value::IntArray(a) if a.len() == 3 => Some([a[0], a[1], a[2]]),
        Value::List(l) if l.len() == 3 => {
            Some([float(l.first())? as i32, float(l.get(1))? as i32, float(l.get(2))? as i32])
        }
        _ => None,
    }
}

fn uuid_from_ints(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::IntArray(a) if a.len() == 4 => {
            let hex: String = a.iter().map(|x| format!("{:08x}", *x as u32)).collect();
            Some(format!("{}-{}-{}-{}-{}", &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32]))
        }
        _ => None,
    }
}

fn dim_from(v: Option<&Value>) -> Option<Dimension> {
    match v {
        None => Some(Dimension::Overworld),
        Some(Value::String(s)) => match s.as_str() {
            "minecraft:overworld" | "overworld" => Some(Dimension::Overworld),
            "minecraft:the_nether" | "the_nether" => Some(Dimension::Nether),
            "minecraft:the_end" | "the_end" => Some(Dimension::End),
            _ => None,
        },
        other => match int(other)? {
            0 => Some(Dimension::Overworld),
            -1 => Some(Dimension::Nether),
            1 => Some(Dimension::End),
            _ => None,
        },
    }
}

// ---------------------------------------------------------------- types

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Place {
    pub dim: Dimension,
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerInfo {
    pub uuid: String,
    pub name: Option<String>,
    /// The singleplayer owner of the world.
    pub owner: bool,
    pub pos: Option<Place>,
    pub respawn: Option<Place>,
    pub death: Option<Place>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DimInfo {
    pub dim: Dimension,
    pub regions: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldInfo {
    pub name: String,
    pub path: String,
    /// String because JS can't hold 64-bit integers.
    pub seed: Option<String>,
    pub version_name: Option<String>,
    /// SeedMap version id to generate this world with.
    pub mc: Option<i32>,
    pub data_version: Option<i32>,
    pub large_biomes: bool,
    pub spawn: Option<[i32; 3]>,
    pub dims: Vec<DimInfo>,
    pub players: Vec<PlayerInfo>,
    pub warnings: Vec<String>,
    /// Chunks use block palettes (1.13+), so real terrain can be drawn.
    pub terrain_supported: bool,
    pub is_server: bool,
}

pub struct Layout {
    pub world_dir: PathBuf,
    pub server_root: Option<PathBuf>,
    pub region_dirs: HashMap<Dimension, PathBuf>,
}

// ---------------------------------------------------------------- locating

/// Accepts a world folder, its `level.dat`, or a server folder.
pub fn resolve(path: &Path) -> Result<(PathBuf, Option<PathBuf>)> {
    let path = if path.is_file() { path.parent().unwrap_or(path).to_path_buf() } else { path.to_path_buf() };
    let props = path.join("server.properties");
    if props.is_file() {
        let name = std::fs::read_to_string(&props)
            .ok()
            .and_then(|t| {
                t.lines()
                    .filter_map(|l| l.strip_prefix("level-name="))
                    .map(|v| v.trim().to_string())
                    .find(|v| !v.is_empty())
            })
            .unwrap_or_else(|| "world".into());
        let w = path.join(&name);
        if w.join("level.dat").is_file() {
            return Ok((w, Some(path)));
        }
        return Err(Error::NotAWorld(format!(
            "This server folder names its world \"{name}\", but that folder has no level.dat yet."
        )));
    }
    if path.join("level.dat").is_file() {
        // A world inside a server folder still gets the server's player names.
        let root = path.parent().filter(|p| p.join("server.properties").is_file()).map(Path::to_path_buf);
        return Ok((path, root));
    }
    // One world one level down (someone picked the folder around it).
    let inner: Vec<PathBuf> = std::fs::read_dir(&path)
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.join("level.dat").is_file()).collect())
        .unwrap_or_default();
    if inner.len() == 1 {
        return resolve(&inner[0]);
    }
    Err(Error::NotAWorld(if inner.len() > 1 {
        "This folder holds several worlds. Open one of them instead.".into()
    } else {
        "No Minecraft world here. Pick the folder that contains level.dat.".into()
    }))
}

/// A relative path written with '/', built with the platform's separator.
fn rel(s: &str) -> PathBuf {
    s.split('/').collect()
}

fn region_dir(world: &Path, dim: Dimension) -> Option<PathBuf> {
    let name = world.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let parent = world.parent().unwrap_or(world);
    let candidates: Vec<PathBuf> = match dim {
        Dimension::Overworld => vec![world.join(rel("dimensions/minecraft/overworld/region")), world.join("region")],
        Dimension::Nether => vec![
            world.join(rel("dimensions/minecraft/the_nether/region")),
            world.join(rel("DIM-1/region")),
            parent.join(rel(&format!("{name}_nether/DIM-1/region"))),
            parent.join(rel(&format!("{name}_nether/dimensions/minecraft/the_nether/region"))),
        ],
        Dimension::End => vec![
            world.join(rel("dimensions/minecraft/the_end/region")),
            world.join(rel("DIM1/region")),
            parent.join(rel(&format!("{name}_the_end/DIM1/region"))),
            parent.join(rel(&format!("{name}_the_end/dimensions/minecraft/the_end/region"))),
        ],
    };
    candidates.iter().find(|d| !region::list(d).is_empty()).or_else(|| candidates.iter().find(|d| d.is_dir())).cloned()
}

pub fn layout(path: &Path) -> Result<Layout> {
    let (world_dir, server_root) = resolve(path)?;
    let mut region_dirs = HashMap::new();
    for d in [Dimension::Overworld, Dimension::Nether, Dimension::End] {
        if let Some(r) = region_dir(&world_dir, d) {
            region_dirs.insert(d, r);
        }
    }
    Ok(Layout { world_dir, server_root, region_dirs })
}

// ---------------------------------------------------------------- reading

pub fn read_info(layout: &Layout) -> Result<WorldInfo> {
    let w = &layout.world_dir;
    let level = read_nbt_file(&w.join("level.dat"))?;
    let data = get(&level, &["Data"]).ok_or_else(|| Error::Corrupt("level.dat has no Data".into()))?;
    let mut warnings = Vec::new();

    let wgs_file = w.join(rel("data/minecraft/world_gen_settings.dat"));
    let wgs_doc = if wgs_file.is_file() { read_nbt_file(&wgs_file).ok() } else { None };
    let wgs = wgs_doc.as_ref().and_then(|d| get(d, &["data"])).or_else(|| get(data, &["WorldGenSettings"]));

    let seed = int(wgs.and_then(|g| get(g, &["seed"]))).or_else(|| int(get(data, &["RandomSeed"])));

    // Generator: flat, amplified, large biomes, or something custom.
    let mut large_biomes = false;
    if let Some(gen) = wgs.and_then(|g| get(g, &["dimensions", "minecraft:overworld", "generator"])) {
        let ty = string(get(gen, &["type"])).unwrap_or("");
        let settings = string(get(gen, &["settings"]));
        let source = get(gen, &["biome_source"]);
        let source_ty = source.and_then(|s| string(get(s, &["type"]))).unwrap_or("");
        large_biomes = settings == Some("minecraft:large_biomes") || int(source.and_then(|s| get(s, &["large_biomes"]))) == Some(1);
        if ty == "minecraft:flat" {
            warnings.push("This is a superflat world, so the generated map won't match it. Real terrain still shows what's saved.".into());
        } else if ty == "minecraft:debug" {
            warnings.push("This is a debug world, so the generated map won't match it.".into());
        } else if settings == Some("minecraft:amplified") {
            warnings.push("Amplified world: biomes and structures match, but relief shading doesn't.".into());
        } else if !matches!(ty, "minecraft:noise" | "")
            || settings.is_none()
            || !matches!(source_ty, "minecraft:multi_noise" | "minecraft:vanilla_layered" | "")
            || source.and_then(|s| get(s, &["preset"])).is_none() && source_ty == "minecraft:multi_noise"
        {
            warnings.push("This world uses custom world generation, so the generated map may not match. Real terrain still shows what's saved.".into());
        }
    } else if let Some(g) = string(get(data, &["generatorName"])) {
        match g.to_ascii_lowercase().as_str() {
            "largebiomes" => large_biomes = true,
            "flat" => warnings.push("This is a superflat world, so the generated map won't match it. Real terrain still shows what's saved.".into()),
            "amplified" => warnings.push("Amplified world: biomes and structures match, but relief shading doesn't.".into()),
            "default" | "default_1_1" => {}
            _ => warnings.push("This world uses custom world generation, so the generated map may not match.".into()),
        }
    }

    // Version.
    let version_name = string(get(data, &["Version", "Name"])).map(str::to_string);
    let data_version = int(get(data, &["DataVersion"])).map(|v| v as i32);
    let mc = version_name
        .as_deref()
        .and_then(McVersion::for_release)
        .or_else(|| data_version.and_then(McVersion::for_data_version));
    match (&version_name, mc) {
        (_, None) => warnings.push("Couldn't tell which game version made this world. Pick it under World.".into()),
        (Some(n), Some(v)) if is_snapshot(n) => {
            warnings.push(format!("Made with snapshot {n}; the map uses {}, the nearest release.", v.name()))
        }
        _ => {}
    }
    let terrain_supported = data_version.map_or(false, |d| d >= 1519);
    if !terrain_supported {
        warnings.push("Real terrain needs a world last saved in 1.13 or later.".into());
    }

    // Spawn: 26.x keeps a `spawn` compound, older saves SpawnX/Y/Z.
    let spawn = int3(get(data, &["spawn", "pos"])).or_else(|| {
        Some([
            int(get(data, &["SpawnX"]))? as i32,
            int(get(data, &["SpawnY"]))? as i32,
            int(get(data, &["SpawnZ"]))? as i32,
        ])
    });

    // Datapacks that change world generation.
    let packs = worldgen_datapacks(&w.join("datapacks"));
    if !packs.is_empty() {
        warnings.push(format!(
            "Datapacks in this world change world generation ({}), so the generated map may not match.",
            packs.join(", ")
        ));
    }
    // Modded biomes near spawn (mods like Terralith don't show up anywhere else).
    if let (Some(dir), Some(s)) = (layout.region_dirs.get(&Dimension::Overworld), spawn) {
        let mods = modded_biomes_near(dir, s[0] >> 4, s[2] >> 4);
        if !mods.is_empty() {
            warnings.push(format!(
                "This world has modded biomes ({}), so the generated map won't match. Turn on Real terrain to see what's saved.",
                mods.into_iter().collect::<Vec<_>>().join(", ")
            ));
        }
    }

    let dims = [Dimension::Overworld, Dimension::Nether, Dimension::End]
        .into_iter()
        .filter_map(|d| {
            let n = layout.region_dirs.get(&d).map(|r| region::list(r).len()).unwrap_or(0);
            (n > 0).then_some(DimInfo { dim: d, regions: n })
        })
        .collect();

    let name = string(get(data, &["LevelName"]))
        .map(str::to_string)
        .unwrap_or_else(|| w.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());

    Ok(WorldInfo {
        name,
        path: w.display().to_string(),
        seed: seed.map(|s| s.to_string()),
        version_name,
        mc: mc.map(|v| v.0),
        data_version,
        large_biomes,
        spawn,
        dims,
        players: read_players(layout, data),
        warnings,
        terrain_supported,
        is_server: layout.server_root.is_some(),
    })
}

fn is_snapshot(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.contains("snapshot") || n.contains("-pre") || n.contains("-rc") || n.contains("pre-release")
        || n.contains("release candidate") || (n.len() >= 6 && n.as_bytes()[2] == b'w')
}

fn worldgen_datapacks(dir: &Path) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let mut out = Vec::new();
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().trim_end_matches(".zip").to_string();
        let changes = if p.is_dir() {
            has_worldgen_dir(&p.join("data"))
        } else if p.extension().map_or(false, |x| x.eq_ignore_ascii_case("zip")) {
            // Zip entry names are stored uncompressed in the central directory.
            std::fs::read(&p).map_or(false, |b| {
                b.windows(10).any(|w| w == b"/worldgen/") || b.windows(11).any(|w| w == b"/dimension/")
            })
        } else {
            false
        };
        if changes {
            out.push(name);
        }
    }
    out.sort();
    out
}

fn has_worldgen_dir(data: &Path) -> bool {
    let Ok(rd) = std::fs::read_dir(data) else { return false };
    rd.flatten().any(|ns| ns.path().join("worldgen").is_dir() || ns.path().join("dimension").is_dir())
}

#[derive(serde::Deserialize)]
struct BiomeProbe {
    sections: Option<Vec<BiomeProbeSection>>,
}
#[derive(serde::Deserialize)]
struct BiomeProbeSection {
    biomes: Option<BiomeProbePalette>,
}
#[derive(serde::Deserialize)]
struct BiomeProbePalette {
    palette: Vec<String>,
}

/// Namespaces of non-vanilla biomes in a few saved chunks around a point.
fn modded_biomes_near(dir: &Path, cx: i32, cz: i32) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let Ok(Some(r)) = Region::open(dir, cx >> 5, cz >> 5) else { return found };
    let mut checked = 0;
    for i in 0..region::CHUNKS {
        if checked >= 24 {
            break;
        }
        let Ok(Some(nbt)) = r.chunk(i) else { continue };
        if chunk::status_in(&nbt, true) != Some(Status::Full) {
            continue;
        }
        checked += 1;
        let Ok(p) = fastnbt::from_bytes::<BiomeProbe>(&nbt) else { continue };
        for s in p.sections.into_iter().flatten() {
            for b in s.biomes.into_iter().flat_map(|b| b.palette) {
                if let Some((ns, _)) = b.split_once(':') {
                    if ns != "minecraft" {
                        found.insert(ns.to_string());
                    }
                }
            }
        }
    }
    found
}

// ---------------------------------------------------------------- players

fn place(v: Option<&Value>) -> Option<Place> {
    let v = v?;
    let p = int3(get(v, &["pos"]))?;
    Some(Place { dim: dim_from(get(v, &["dimension"]))?, x: p[0], y: p[1], z: p[2] })
}

fn player_from(v: &Value, uuid: String, names: &HashMap<String, String>, owner: bool) -> PlayerInfo {
    let pos = match get(v, &["Pos"]) {
        Some(Value::List(l)) if l.len() == 3 => dim_from(get(v, &["Dimension"])).and_then(|dim| {
            Some(Place { dim, x: float(l.first())?.floor() as i32, y: float(l.get(1))?.floor() as i32, z: float(l.get(2))?.floor() as i32 })
        }),
        _ => None,
    };
    let respawn = place(get(v, &["respawn"])).or_else(|| {
        Some(Place {
            dim: dim_from(get(v, &["SpawnDimension"]))?,
            x: int(get(v, &["SpawnX"]))? as i32,
            y: int(get(v, &["SpawnY"]))? as i32,
            z: int(get(v, &["SpawnZ"]))? as i32,
        })
    });
    let name = names
        .get(&uuid)
        .cloned()
        .or_else(|| string(get(v, &["bukkit", "lastKnownName"])).map(str::to_string));
    PlayerInfo { uuid, name, owner, pos, respawn, death: place(get(v, &["LastDeathLocation"])) }
}

fn read_players(layout: &Layout, data: &Value) -> Vec<PlayerInfo> {
    let w = &layout.world_dir;
    // Server player names: usercache.json beside the world.
    let mut names = HashMap::new();
    for root in layout.server_root.as_deref().into_iter().chain(w.parent()) {
        if let Ok(text) = std::fs::read_to_string(root.join("usercache.json")) {
            if let Ok(serde_json::Value::Array(list)) = serde_json::from_str::<serde_json::Value>(&text) {
                for e in list {
                    if let (Some(n), Some(u)) = (e["name"].as_str(), e["uuid"].as_str()) {
                        names.insert(u.to_ascii_lowercase(), n.to_string());
                    }
                }
            }
        }
    }
    let owner_uuid = uuid_from_ints(get(data, &["singleplayer_uuid"]))
        .or_else(|| uuid_from_ints(get(data, &["Player", "UUID"])));
    let mut out: Vec<PlayerInfo> = Vec::new();
    // Before 26.x the singleplayer owner lives inside level.dat.
    if let Some(p) = get(data, &["Player"]) {
        let uuid = owner_uuid.clone().unwrap_or_else(|| "singleplayer".into());
        out.push(player_from(p, uuid, &names, true));
    }
    for dir in [w.join(rel("players/data")), w.join("playerdata")] {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().map_or(true, |x| x != "dat") {
                continue;
            }
            let uuid = p.file_stem().map(|s| s.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            if out.iter().any(|q| q.uuid == uuid) {
                continue;
            }
            if let Ok(v) = read_nbt_file(&p) {
                let owner = owner_uuid.as_deref() == Some(uuid.as_str());
                out.push(player_from(&v, uuid, &names, owner));
            }
        }
    }
    out.sort_by(|a, b| b.owner.cmp(&a.owner).then_with(|| a.name.cmp(&b.name)).then_with(|| a.uuid.cmp(&b.uuid)));
    out
}

// ---------------------------------------------------------------- discovery

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalWorld {
    pub name: String,
    pub path: String,
    /// Where it was found, e.g. "Minecraft Launcher" or "Modrinth: Fabric 26.1".
    pub source: String,
    pub version_name: Option<String>,
    pub last_played: i64,
}

/// Saved worlds in the usual launcher folders, most recently played first.
pub fn find_local_worlds() -> Vec<LocalWorld> {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let appdata = env("APPDATA");
    let home = env("USERPROFILE").or_else(|| env("HOME"));
    // (folder holding saves, label, is it a folder of instances?)
    let mut roots: Vec<(PathBuf, String, bool)> = Vec::new();
    if let Some(a) = &appdata {
        roots.push((a.join(".minecraft"), "Minecraft Launcher".into(), false));
        roots.push((a.join(rel("ModrinthApp/profiles")), "Modrinth".into(), true));
        roots.push((a.join(rel("PrismLauncher/instances")), "Prism".into(), true));
        roots.push((a.join(rel("PolyMC/instances")), "PolyMC".into(), true));
        roots.push((a.join(rel("gdlauncher_next/instances")), "GDLauncher".into(), true));
        roots.push((a.join(rel("ATLauncher/instances")), "ATLauncher".into(), true));
    }
    if let Some(h) = &home {
        roots.push((h.join(rel("curseforge/minecraft/Instances")), "CurseForge".into(), true));
        roots.push((h.join(".minecraft"), "Minecraft Launcher".into(), false));
        roots.push((h.join(rel("Library/Application Support/minecraft")), "Minecraft Launcher".into(), false));
        roots.push((h.join(rel(".local/share/PrismLauncher/instances")), "Prism".into(), true));
    }
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for (root, label, instances) in roots {
        let save_dirs: Vec<(PathBuf, String)> = if instances {
            std::fs::read_dir(&root)
                .map(|rd| {
                    rd.flatten()
                        .flat_map(|e| {
                            let inst = e.file_name().to_string_lossy().into_owned();
                            let label = label.clone();
                            let p = e.path();
                            [p.join("saves"), p.join(rel(".minecraft/saves")), p.join(rel("minecraft/saves"))]
                                .into_iter()
                                .map(move |s| (s, format!("{label}: {inst}")))
                        })
                        .collect()
                })
                .unwrap_or_default()
        } else {
            vec![(root.join("saves"), label.clone())]
        };
        for (saves, source) in save_dirs {
            let Ok(rd) = std::fs::read_dir(&saves) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                let ld = p.join("level.dat");
                if !ld.is_file() || !seen.insert(p.clone()) {
                    continue;
                }
                let Ok(v) = read_nbt_file(&ld) else { continue };
                let data = get(&v, &["Data"]);
                out.push(LocalWorld {
                    name: data
                        .and_then(|d| string(get(d, &["LevelName"])))
                        .map(str::to_string)
                        .unwrap_or_else(|| e.file_name().to_string_lossy().into_owned()),
                    path: p.display().to_string(),
                    source: source.clone(),
                    version_name: data.and_then(|d| string(get(d, &["Version", "Name"]))).map(str::to_string),
                    last_played: data.and_then(|d| int(get(d, &["LastPlayed"]))).unwrap_or(0),
                });
            }
        }
    }
    out.sort_by(|a, b| b.last_played.cmp(&a.last_played));
    out
}
