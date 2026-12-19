//! Port of cubiomes' `testGeneration` quick check: proves our MSVC build of
//! cubiomes produces bit-identical biomes to upstream's reference hashes.

use seedmap_core::{Dimension, Generator, McVersion};

fn hash32(mut x: u32) -> u32 {
    x ^= x >> 15;
    x = x.wrapping_mul(0xd168aaad);
    x ^= x >> 15;
    x = x.wrapping_mul(0xaf723597);
    x ^= x >> 15;
    x
}

fn reference_hash(mc: McVersion, bits: i32) -> u32 {
    let mut g = Generator::new(mc, false).unwrap();
    let r = 1 << (bits - 1);
    let mut h: u32 = 0;
    for x in -r..r {
        for z in -r..r {
            let s = ((z << bits) ^ x) as i64;
            g.apply_seed(Dimension::Overworld, s);
            let y = ((hash32(s as i32 as u32) & 0x7fff_ffff) % 384) as i32 - 64;
            let id = g.biome_at(4, x, y >> 2, z);
            h ^= hash32((s as i32 ^ (id << (2 * bits))) as u32);
        }
    }
    h
}

#[test]
fn matches_upstream_reference_hashes() {
    let cases = [
        ("1.20", 0x0f8888abu32),
        ("1.19", 0x391c36ec),
        ("1.19.2", 0xea3e8c1c),
        ("1.18", 0xade7f891),
        ("1.16", 0xde9a6574),
        ("1.15", 0x3a568a6d),
        ("1.13", 0x96c97323),
        ("1.12", 0xbc75e996),
        ("1.9", 0xe27a45a2),
        ("1.7", 0xbc75e996),
        ("1.6", 0x15b47206),
        ("1.2", 0x2d7e0fed),
        ("1.1", 0x5cbf4709),
        ("1.0", 0xbd794adb),
    ];
    for (v, expect) in cases {
        let got = reference_hash(McVersion::parse(v).unwrap(), 6);
        assert_eq!(got, expect, "MC {v}: got {got:08x}, expected {expect:08x}");
    }
}

fn id_of(mc: McVersion, key: &str) -> i32 {
    (0..256)
        .find(|&id| seedmap_core::biomes::name(mc, id).as_deref() == Some(key))
        .unwrap_or_else(|| panic!("biome {key} unknown in {mc}"))
}

fn biome(v: &str, dim: Dimension, seed: i64, scale: i32, x: i32, y: i32, z: i32) -> (McVersion, i32) {
    let mc = McVersion::parse(v).unwrap();
    let mut g = Generator::new(mc, false).unwrap();
    g.apply_seed(dim, seed);
    (mc, g.biome_at(scale, x, y, z))
}

/// Spot checks ported from the xpple fork's tests/test_biomes.c, covering
/// the 26.x biome changes (Dappled Forest in 26.3, MC-262252 fix in 26.4).
#[test]
fn matches_fork_spot_checks() {
    let (mc, id) = biome("26.3", Dimension::Overworld, -3829811542736183482, 1, 68148, 77, 80990);
    assert_eq!(id, id_of(mc, "dappled_forest"));
    let (mc, id) = biome("26.3", Dimension::Overworld, 0, 4, -448, 16, -308);
    assert_eq!(id, id_of(mc, "dark_forest"));
    let (mc, id) = biome("26.4", Dimension::Overworld, 0, 4, -448, 16, -308);
    assert_eq!(id, id_of(mc, "lush_caves"));

    let s = 1437905338718953247;
    let checks = [
        (4, 3611 - 8, -141, "wooded_badlands_plateau"),
        (4, -54 >> 2, -23 >> 2, "cold_ocean"),
        (4, 68 >> 2, 47 >> 2, "mushroom_fields"),
        (4, 186 >> 2, 249 >> 2, "frozen_ocean"),
        (4, 3256313 >> 2, -3265404 >> 2, "forest"),
        (1, -47, -64, "mushroom_field_shore"),
    ];
    for (scale, x, z, key) in checks {
        let (mc, id) = biome("1.16.5", Dimension::Overworld, s, scale, x, 0, z);
        assert_eq!(id, id_of(mc, key), "1.16.5 {key} at {x},{z}");
    }
    let (mc, id) = biome("1.16.5", Dimension::Nether, 1551515151585454, 4, 181 >> 2, 0, 209 >> 2);
    assert_eq!(id, id_of(mc, "crimson_forest"));
}

#[test]
fn newest_version_is_26_4_or_later() {
    let newest = McVersion::newest();
    assert!(newest >= McVersion::parse("26.4").unwrap(), "newest is {newest}");
    let names: Vec<String> = McVersion::all().into_iter().map(|v| v.name()).collect();
    for v in ["1.21.5", "1.21.6", "1.21.9", "1.21.11", "26.1", "26.2", "26.3", "26.4"] {
        assert!(names.iter().any(|n| n == v), "{v} missing from {names:?}");
    }
}
