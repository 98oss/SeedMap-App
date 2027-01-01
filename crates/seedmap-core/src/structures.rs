use std::ffi::CStr;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::generator::{with_generator, Dimension, GenKey, Generator};
use crate::{McVersion, Result};

/// Structure types that make sense as map markers. Discriminants are
/// SeedMap's own stable ids (`enum SmStruct` in the shim), which the shim
/// maps to cubiomes' enum by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(i32)]
pub enum StructureKind {
    DesertPyramid = 1,
    JungleTemple = 2,
    SwampHut = 3,
    Igloo = 4,
    Village = 5,
    OceanRuin = 6,
    Shipwreck = 7,
    Monument = 8,
    Mansion = 9,
    Outpost = 10,
    RuinedPortal = 11,
    RuinedPortalNether = 12,
    AncientCity = 13,
    BuriedTreasure = 14,
    Fortress = 18,
    Bastion = 19,
    EndCity = 20,
    TrailRuins = 23,
    TrialChambers = 24,
    AbandonedCamp = 25,
    /// The small gateways scattered over the End Highlands (1.13+).
    EndGateway = 26,
}

impl StructureKind {
    pub const ALL: [StructureKind; 21] = [
        StructureKind::Village,
        StructureKind::DesertPyramid,
        StructureKind::JungleTemple,
        StructureKind::SwampHut,
        StructureKind::Igloo,
        StructureKind::Outpost,
        StructureKind::Mansion,
        StructureKind::Monument,
        StructureKind::OceanRuin,
        StructureKind::Shipwreck,
        StructureKind::BuriedTreasure,
        StructureKind::RuinedPortal,
        StructureKind::AncientCity,
        StructureKind::TrailRuins,
        StructureKind::TrialChambers,
        StructureKind::AbandonedCamp,
        StructureKind::RuinedPortalNether,
        StructureKind::Fortress,
        StructureKind::Bastion,
        StructureKind::EndCity,
        StructureKind::EndGateway,
    ];

    pub fn id(self) -> i32 {
        self as i32
    }

    pub fn display_name(self) -> &'static str {
        match self {
            StructureKind::DesertPyramid => "Desert Pyramid",
            StructureKind::JungleTemple => "Jungle Temple",
            StructureKind::SwampHut => "Swamp Hut",
            StructureKind::Igloo => "Igloo",
            StructureKind::Village => "Village",
            StructureKind::OceanRuin => "Ocean Ruin",
            StructureKind::Shipwreck => "Shipwreck",
            StructureKind::Monument => "Ocean Monument",
            StructureKind::Mansion => "Woodland Mansion",
            StructureKind::Outpost => "Pillager Outpost",
            StructureKind::RuinedPortal => "Ruined Portal",
            StructureKind::RuinedPortalNether => "Ruined Portal (Nether)",
            StructureKind::AncientCity => "Ancient City",
            StructureKind::BuriedTreasure => "Buried Treasure",
            StructureKind::Fortress => "Nether Fortress",
            StructureKind::Bastion => "Bastion Remnant",
            StructureKind::EndCity => "End City",
            StructureKind::TrailRuins => "Trail Ruins",
            StructureKind::TrialChambers => "Trial Chambers",
            StructureKind::AbandonedCamp => "Abandoned Camp",
            StructureKind::EndGateway => "Scattered End Gateway",
        }
    }

    /// cubiomes' internal name, for debugging.
    pub fn cubiomes_name(self) -> String {
        let p = unsafe { cubiomes_sys::sm_struct_name(self.id()) };
        if p.is_null() {
            return String::new();
        }
        unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
    }

    pub fn config(self, mc: McVersion) -> Option<StructConfig> {
        let mut c = cubiomes_sys::SmStructConfig::default();
        let ok = unsafe { cubiomes_sys::sm_struct_config(self.id(), mc.0, &mut c) } != 0;
        if !ok || c.region_size <= 0 {
            return None;
        }
        Some(StructConfig {
            region_chunks: c.region_size,
            dim: Dimension::from_ffi(c.dim)?,
        })
    }

    /// Whether the structure generates in `mc` and in `dim`.
    pub fn available(self, mc: McVersion, dim: Dimension) -> bool {
        self.config(mc).is_some_and(|c| c.dim == dim)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct StructConfig {
    pub region_chunks: i32,
    pub dim: Dimension,
}

impl StructConfig {
    pub fn region_blocks(&self) -> i32 {
        self.region_chunks * 16
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct StructHit {
    pub kind: StructureKind,
    pub x: i32,
    pub z: i32,
}

/// Candidate position in a region, ignoring biomes (depends only on the lower 48 seed bits).
pub fn region_candidate(kind: StructureKind, mc: McVersion, seed: i64, rx: i32, rz: i32) -> Option<(i32, i32)> {
    let (mut x, mut z) = (0, 0);
    let ok = unsafe { cubiomes_sys::sm_struct_pos(kind.id(), mc.0, seed as u64, rx, rz, &mut x, &mut z) } != 0;
    ok.then_some((x, z))
}

/// Biome/terrain check. `g` must be seeded for the structure's dimension.
pub fn is_viable(kind: StructureKind, g: &mut Generator, x: i32, z: i32) -> bool {
    unsafe { cubiomes_sys::sm_struct_viable(kind.id(), g.raw(), x, z) != 0 }
}

/// The structure generated in region (rx, rz), if any.
pub fn find_in_region(kind: StructureKind, g: &mut Generator, rx: i32, rz: i32) -> Option<(i32, i32)> {
    let (x, z) = region_candidate(kind, g.mc(), g.seed(), rx, rz)?;
    is_viable(kind, g, x, z).then_some((x, z))
}

/// The End Ship of the End City at (x, z), if it has one: the ship's centre, where
/// the elytra hangs. City layouts depend only on the seed and chunk.
pub fn end_city_ship(seed: i64, x: i32, z: i32) -> Option<(i32, i32)> {
    let (mut sx, mut sz) = (0, 0);
    let ok = unsafe { cubiomes_sys::sm_end_city_ship(seed as u64, x, z, &mut sx, &mut sz) } != 0;
    ok.then_some((sx, sz))
}

/// One of the 20 gateways around the End's main island.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EndGateway {
    /// Block position of the gateway on the main island (it sits at y 75).
    pub x: i32,
    pub z: i32,
    /// Where it leads: the outer gateway's x, z and the ground height under
    /// it. `None` before 1.13.
    pub exit: Option<[i32; 3]>,
    /// No land was found out there, so the game builds a small island for
    /// the exit (its top is at y 75).
    pub built_island: bool,
}

/// The main island's gateways in the order they open, one per dragon kill.
/// Empty before 1.9, which had none.
pub fn end_gateways(mc: McVersion, seed: i64) -> Vec<EndGateway> {
    let mut out = [0i32; 120];
    let n = unsafe { cubiomes_sys::sm_end_gateways(mc.0, seed as u64, out.as_mut_ptr()) };
    out.chunks_exact(6)
        .take(n.max(0) as usize)
        .map(|g| EndGateway {
            x: g[0],
            z: g[1],
            exit: (g[4] >= 0).then_some([g[2], g[3], g[4]]),
            built_island: g[5] != 0,
        })
        .collect()
}

/// Inclusive region index ranges overlapping a block rectangle.
pub fn region_range(cfg: &StructConfig, x0: i32, z0: i32, x1: i32, z1: i32) -> ((i32, i32), (i32, i32)) {
    let rb = cfg.region_blocks();
    ((x0.div_euclid(rb), x1.div_euclid(rb)), (z0.div_euclid(rb), z1.div_euclid(rb)))
}

#[derive(Debug, Clone, Serialize)]
pub struct RectResult {
    pub hits: Vec<StructHit>,
    /// True when the area had too many regions and was skipped.
    pub too_many: bool,
}

/// All structures of `kind` inside a block rectangle, searched in parallel.
/// `key.dim` is ignored: the structure's own dimension is used.
pub fn find_in_rect(
    key: GenKey,
    kind: StructureKind,
    (x0, z0, x1, z1): (i32, i32, i32, i32),
    max_regions: usize,
) -> Result<RectResult> {
    let Some(cfg) = kind.config(key.mc) else {
        return Ok(RectResult { hits: vec![], too_many: false });
    };
    let key = GenKey { dim: cfg.dim, ..key };
    let ((rx0, rx1), (rz0, rz1)) = region_range(&cfg, x0, z0, x1, z1);
    let count = (rx1 - rx0 + 1) as usize * (rz1 - rz0 + 1) as usize;
    if count > max_regions {
        return Ok(RectResult { hits: vec![], too_many: true });
    }
    let rows: Vec<Result<Vec<StructHit>>> = (rz0..=rz1)
        .into_par_iter()
        .map(|rz| {
            with_generator(key, |g| {
                (rx0..=rx1)
                    .filter_map(|rx| find_in_region(kind, g, rx, rz))
                    .filter(|&(x, z)| x >= x0 && x <= x1 && z >= z0 && z <= z1)
                    .map(|(x, z)| StructHit { kind, x, z })
                    .collect()
            })
        })
        .collect();
    let mut hits = Vec::new();
    for r in rows {
        hits.extend(r?);
    }
    Ok(RectResult { hits, too_many: false })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_map_to_the_right_cubiomes_structures() {
        let expect = [
            (StructureKind::DesertPyramid, "desert_pyramid"),
            (StructureKind::JungleTemple, "jungle_pyramid"),
            (StructureKind::SwampHut, "swamp_hut"),
            (StructureKind::Igloo, "igloo"),
            (StructureKind::Village, "village"),
            (StructureKind::OceanRuin, "ocean_ruin"),
            (StructureKind::Shipwreck, "shipwreck"),
            (StructureKind::Monument, "monument"),
            (StructureKind::Mansion, "mansion"),
            (StructureKind::Outpost, "pillager_outpost"),
            (StructureKind::RuinedPortal, "ruined_portal"),
            (StructureKind::RuinedPortalNether, "ruined_portal_nether"),
            (StructureKind::AncientCity, "ancient_city"),
            (StructureKind::BuriedTreasure, "buried_treasure"),
            (StructureKind::Fortress, "fortress"),
            (StructureKind::Bastion, "bastion_remnant"),
            (StructureKind::EndCity, "end_city"),
            (StructureKind::TrailRuins, "trail_ruins"),
            (StructureKind::TrialChambers, "trial_chambers"),
            (StructureKind::AbandonedCamp, "abandoned_camp"),
            (StructureKind::EndGateway, "end_gateway"),
        ];
        assert_eq!(expect.len(), StructureKind::ALL.len());
        for (k, name) in expect {
            assert_eq!(k.cubiomes_name(), name, "{k:?}");
        }
    }

    #[test]
    fn availability() {
        let new = McVersion::newest();
        let old = McVersion::parse("1.12").unwrap();
        assert!(StructureKind::TrialChambers.available(new, Dimension::Overworld));
        assert!(!StructureKind::TrialChambers.available(old, Dimension::Overworld));
        assert!(StructureKind::Fortress.available(new, Dimension::Nether));
        assert!(StructureKind::EndCity.available(new, Dimension::End));
        assert!(!StructureKind::Village.available(new, Dimension::Nether));
        assert!(StructureKind::AbandonedCamp.available(new, Dimension::Overworld));
        assert!(!StructureKind::AbandonedCamp.available(McVersion::parse("26.2").unwrap(), Dimension::Overworld));
    }

    /// A view of ~560 × 560 chunks (the map's zoom -2) must stay quick to scan.
    #[test]
    fn finds_buried_treasure_over_a_wide_view() {
        for v in ["1.16", "1.21.11", "26.4"] {
            let key = GenKey { mc: McVersion::parse(v).unwrap(), large_biomes: false, dim: Dimension::Overworld, seed: 1234 };
            let t = std::time::Instant::now();
            let r = find_in_rect(key, StructureKind::BuriedTreasure, (-4500, -4500, 4500, 4500), 400_000).unwrap();
            assert!(!r.too_many);
            assert!(!r.hits.is_empty(), "{v}: no buried treasure");
            assert!(r.hits.iter().all(|h| h.x.rem_euclid(16) == 9 && h.z.rem_euclid(16) == 9), "{v}: chest not at chunk 9,9");
            eprintln!("{v}: {} buried treasure in {:?}", r.hits.len(), t.elapsed());
        }
    }

    /// About a fifth to a third of End Cities have a ship, and it sits within the city.
    #[test]
    fn some_end_cities_have_ships() {
        let key = GenKey { mc: McVersion::newest(), large_biomes: false, dim: Dimension::End, seed: 1234 };
        let r = find_in_rect(key, StructureKind::EndCity, (-20_000, -20_000, 20_000, 20_000), 100_000).unwrap();
        let ships: Vec<_> = r.hits.iter().filter_map(|h| end_city_ship(1234, h.x, h.z).map(|s| (h, s))).collect();
        let share = ships.len() as f64 / r.hits.len() as f64;
        eprintln!("{} of {} End Cities have a ship ({:.0}%)", ships.len(), r.hits.len(), share * 100.0);
        assert!(r.hits.len() > 50, "only {} cities", r.hits.len());
        assert!((0.1..0.6).contains(&share), "ship share {share}");
        for (h, (sx, sz)) in ships {
            assert!((sx - h.x).abs() < 160 && (sz - h.z).abs() < 160, "ship {sx},{sz} far from city {},{}", h.x, h.z);
        }
    }

    /// The 20 main-island gateways sit 96 blocks out, each spot used once, and
    /// each leads to land roughly 1000 blocks further out along the same line.
    #[test]
    fn end_gateways_ring_the_main_island() {
        assert!(end_gateways(McVersion::parse("1.8").unwrap(), 1234).is_empty());
        let old = end_gateways(McVersion::parse("1.12").unwrap(), 1234);
        assert_eq!(old.len(), 20);
        assert!(old.iter().all(|g| g.exit.is_none()));

        for v in ["1.16", "1.21.11", "26.4"] {
            let mc = McVersion::parse(v).unwrap();
            for seed in [1234i64, -5_000_000_000, 3122954253559898113, 1, 7920] {
                let t = std::time::Instant::now();
                let gs = end_gateways(mc, seed);
                eprintln!("{v} {seed}: {:?} in {:?}", gs[0], t.elapsed());
                assert_eq!(gs.len(), 20);
                let mut spots: Vec<_> = gs.iter().map(|g| (g.x, g.z)).collect();
                spots.sort();
                spots.dedup();
                assert_eq!(spots.len(), 20, "{v}: a spot repeats");
                for g in &gs {
                    let r = ((g.x * g.x + g.z * g.z) as f64).sqrt();
                    assert!((94.0..98.0).contains(&r), "{v}: gateway {g:?} at radius {r}");
                    let [ex, ez, ey] = g.exit.expect("1.13+ has exits");
                    let er = ((ex * ex + ez * ez) as f64).sqrt();
                    assert!((700.0..1400.0).contains(&er), "{v}: exit {ex},{ez} at radius {er}");
                    let cos = (g.x * ex + g.z * ez) as f64 / (r * er);
                    assert!(cos > 0.98, "{v}: exit {ex},{ez} not in line with {},{}", g.x, g.z);
                    assert!(ey > 0, "{v}: exit {ex},{ez} has no ground");
                }
            }
        }
        // Different seeds open the gateways in a different order.
        let a = end_gateways(McVersion::newest(), 1);
        let b = end_gateways(McVersion::newest(), 2);
        assert_ne!((a[0].x, a[0].z), (b[0].x, b[0].z));
    }

    #[test]
    fn finds_scattered_end_gateways_in_the_highlands() {
        let key = GenKey { mc: McVersion::newest(), large_biomes: false, dim: Dimension::End, seed: 1234 };
        let r = find_in_rect(key, StructureKind::EndGateway, (-4000, -4000, 4000, 4000), 400_000).unwrap();
        eprintln!("{} scattered gateways", r.hits.len());
        assert!(!r.too_many);
        assert!(r.hits.len() > 20, "only {} scattered gateways", r.hits.len());
        assert!(r.hits.iter().all(|h| h.x * h.x + h.z * h.z > 1000 * 1000), "a gateway inside the void ring");
        assert!(!StructureKind::EndGateway.available(McVersion::parse("1.12").unwrap(), Dimension::End));
    }

    #[test]
    fn finds_villages() {
        for v in ["1.7", "1.12", "1.16", "1.18", "1.21.4", "1.21.11", "26.1", "26.4"] {
            let key = GenKey { mc: McVersion::parse(v).unwrap(), large_biomes: false, dim: Dimension::Overworld, seed: 1234 };
            let r = find_in_rect(key, StructureKind::Village, (-5000, -5000, 5000, 5000), 10_000).unwrap();
            assert!(!r.too_many);
            assert!(r.hits.len() > 5, "{v}: only {} villages", r.hits.len());
        }
    }
}
