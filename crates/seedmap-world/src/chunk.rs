//! Chunk NBT: generation status, and the top block of every column.
//!
//! Handles the palette formats from 1.13 on: 1.13–1.17 keep everything under
//! a `Level` compound with numeric biomes; 1.18+ moves sections to the root,
//! with per-section biome palettes and a world bottom below zero.

use std::cell::OnceCell;

use fastnbt::{LongArray, Value};
use serde::Deserialize;

use crate::blocks::{self, BiomeTint, BlockInfo, Kind, Tint};

// ---------------------------------------------------------------- status

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Status {
    Missing = 0,
    /// Generation started but the chunk was never fully loaded by a player.
    Partial = 1,
    Full = 2,
}

fn find_string_tag<'a>(b: &'a [u8], name: &[u8]) -> Option<&'a [u8]> {
    let mut pat = vec![8u8];
    pat.extend_from_slice(&(name.len() as u16).to_be_bytes());
    pat.extend_from_slice(name);
    let at = b.windows(pat.len()).position(|w| w == pat.as_slice())? + pat.len();
    let len = u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?) as usize;
    b.get(at + 2..at + 2 + len)
}

fn find_byte_tag(b: &[u8], name: &[u8]) -> Option<i8> {
    let mut pat = vec![1u8];
    pat.extend_from_slice(&(name.len() as u16).to_be_bytes());
    pat.extend_from_slice(name);
    let at = b.windows(pat.len()).position(|w| w == pat.as_slice())? + pat.len();
    b.get(at).map(|&v| v as i8)
}

fn classify(status: &[u8]) -> Status {
    let s = status.strip_prefix(b"minecraft:").unwrap_or(status);
    match s {
        // "postprocessed" and "fullchunk" are 1.13's names for the last steps.
        b"full" | b"postprocessed" | b"fullchunk" => Status::Full,
        _ => Status::Partial,
    }
}

/// Status from the start of a chunk's NBT, or `None` if the tag isn't there
/// (it may be further in; call again with the whole chunk).
pub fn status_in(nbt: &[u8], whole: bool) -> Option<Status> {
    if let Some(s) = find_string_tag(nbt, b"Status") {
        return Some(classify(s));
    }
    if let Some(p) = find_byte_tag(nbt, b"TerrainPopulated") {
        return Some(if p != 0 { Status::Full } else { Status::Partial });
    }
    // Very old chunks without either tag: if it was saved, it was played.
    whole.then_some(Status::Full)
}

// ---------------------------------------------------------------- raw NBT

#[derive(Deserialize)]
struct RawChunk {
    #[serde(rename = "yPos")]
    y_pos: Option<i32>,
    #[serde(rename = "Heightmaps")]
    heightmaps: Option<RawHeightmaps>,
    sections: Option<Vec<RawSection>>,
    #[serde(rename = "Level")]
    level: Option<RawLevel>,
}

#[derive(Deserialize)]
#[allow(non_snake_case)]
struct RawHeightmaps {
    MOTION_BLOCKING: Option<LongArray>,
}

#[derive(Deserialize)]
struct RawSection {
    #[serde(rename = "Y")]
    y: i32,
    block_states: Option<RawStates>,
    biomes: Option<RawBiomes>,
}

#[derive(Deserialize)]
struct RawStates {
    palette: Vec<RawBlock>,
    data: Option<LongArray>,
}

#[derive(Deserialize)]
struct RawBlock {
    #[serde(rename = "Name")]
    name: String,
}

#[derive(Deserialize)]
struct RawBiomes {
    palette: Vec<String>,
    data: Option<LongArray>,
}

#[derive(Deserialize)]
struct RawLevel {
    #[serde(rename = "Heightmaps")]
    heightmaps: Option<RawHeightmaps>,
    #[serde(rename = "Sections")]
    sections: Option<Vec<RawOldSection>>,
    #[serde(rename = "Biomes")]
    biomes: Option<Value>,
}

#[derive(Deserialize)]
struct RawOldSection {
    #[serde(rename = "Y")]
    y: i32,
    #[serde(rename = "Palette")]
    palette: Option<Vec<RawBlock>>,
    #[serde(rename = "BlockStates")]
    block_states: Option<LongArray>,
}

// ---------------------------------------------------------------- decoded

struct Section {
    palette: Vec<BlockInfo>,
    bits: usize,
    spanning: bool,
    data: Option<LongArray>,
    decoded: OnceCell<Box<[u16; 4096]>>,
    /// Biome tint per 4×4×4 cell (1.18+), or `None` to use the chunk's.
    biome: Option<Box<[BiomeTint; 64]>>,
}

enum LegacyBiomes {
    None,
    /// 1.15–1.17: 4×4×4 cells, 64 high.
    Cells(Vec<BiomeTint>),
    /// 1.13–1.14: one per column.
    Columns(Vec<BiomeTint>),
}

pub struct Chunk {
    min_section: i32,
    sections: Vec<Option<Section>>,
    heightmap: Option<[u16; 256]>,
    legacy_biomes: LegacyBiomes,
}

fn ceil_log2(n: usize) -> usize {
    if n <= 1 {
        0
    } else {
        (usize::BITS - (n - 1).leading_zeros()) as usize
    }
}

/// Unpack `out.len()` values of `bits` each. 1.16+ never splits a value
/// across two longs; 1.13–1.15 packs them back to back.
fn unpack(data: &[i64], bits: usize, spanning: bool, out: &mut [u16]) -> bool {
    if bits == 0 || bits > 16 {
        return false;
    }
    let mask = (1u64 << bits) - 1;
    if spanning {
        if data.len() * 64 < out.len() * bits {
            return false;
        }
        for (i, o) in out.iter_mut().enumerate() {
            let bit = i * bits;
            let (li, off) = (bit / 64, bit % 64);
            let mut v = (data[li] as u64) >> off;
            if off + bits > 64 {
                v |= (data[li + 1] as u64) << (64 - off);
            }
            *o = (v & mask) as u16;
        }
    } else {
        let per = 64 / bits;
        if data.len() * per < out.len() {
            return false;
        }
        for (i, o) in out.iter_mut().enumerate() {
            let l = data[i / per] as u64;
            *o = ((l >> ((i % per) * bits)) & mask) as u16;
        }
    }
    true
}

fn decode_heightmap(data: &[i64]) -> Option<[u16; 256]> {
    let mut out = [0u16; 256];
    for bits in 1..=16usize {
        let per = 64 / bits;
        if (256 + per - 1) / per == data.len() {
            return unpack(data, bits, false, &mut out).then_some(out);
        }
        if 256 * bits / 64 == data.len() {
            return unpack(data, bits, true, &mut out).then_some(out);
        }
    }
    None
}

fn make_section(palette: Vec<BlockInfo>, data: Option<LongArray>, biome: Option<Box<[BiomeTint; 64]>>) -> Section {
    let bits = ceil_log2(palette.len()).max(4);
    // Back-to-back packing (1.13–1.15) is recognisable by its length.
    let per = 64 / bits;
    let spanning = data.as_ref().map_or(false, |d| d.len() != (4096 + per - 1) / per && d.len() == 64 * bits);
    Section { palette, bits, spanning, data, decoded: OnceCell::new(), biome }
}

impl Section {
    fn get(&self, i: usize) -> BlockInfo {
        if self.palette.len() <= 1 {
            return self.palette.first().copied().unwrap_or(blocks::AIR);
        }
        let idx = self.decoded.get_or_init(|| {
            let mut out = Box::new([0u16; 4096]);
            if let Some(d) = &self.data {
                if !unpack(d, self.bits, self.spanning, &mut out[..]) {
                    out.fill(0);
                }
            }
            out
        });
        self.palette.get(idx[i] as usize).copied().unwrap_or(blocks::AIR)
    }
}

impl Chunk {
    /// Parse a chunk; `None` for formats without block palettes (before 1.13).
    pub fn parse(nbt: &[u8]) -> Option<Chunk> {
        let raw: RawChunk = fastnbt::from_bytes(nbt).ok()?;
        if let Some(sections) = raw.sections {
            let min_section = raw.y_pos.unwrap_or_else(|| sections.iter().map(|s| s.y).min().unwrap_or(0));
            let heightmap = raw.heightmaps.and_then(|h| h.MOTION_BLOCKING).and_then(|d| decode_heightmap(&d));
            let mut out: Vec<Option<Section>> = Vec::new();
            for s in sections {
                let Some(states) = s.block_states else { continue };
                let idx = s.y - min_section;
                if !(0..64).contains(&idx) {
                    continue;
                }
                let palette = states.palette.iter().map(|b| blocks::block_info(&b.name)).collect();
                let biome = s.biomes.map(|b| {
                    let tints: Vec<BiomeTint> = b.palette.iter().map(|n| blocks::biome_tint(n)).collect();
                    let mut cells = Box::new([tints.first().copied().unwrap_or(0); 64]);
                    if tints.len() > 1 {
                        if let Some(d) = &b.data {
                            let mut idx = [0u16; 64];
                            if unpack(d, ceil_log2(tints.len()), false, &mut idx) {
                                for (c, i) in cells.iter_mut().zip(idx) {
                                    *c = tints.get(i as usize).copied().unwrap_or(0);
                                }
                            }
                        }
                    }
                    cells
                });
                let idx = idx as usize;
                if out.len() <= idx {
                    out.resize_with(idx + 1, || None);
                }
                out[idx] = Some(make_section(palette, states.data, biome));
            }
            return Some(Chunk { min_section, sections: out, heightmap, legacy_biomes: LegacyBiomes::None });
        }
        let level = raw.level?;
        let old = level.sections?;
        if !old.iter().any(|s| s.palette.is_some()) {
            return None; // pre-1.13 numeric block ids
        }
        let heightmap = level.heightmaps.and_then(|h| h.MOTION_BLOCKING).and_then(|d| decode_heightmap(&d));
        let legacy_biomes = match level.biomes {
            Some(Value::IntArray(a)) if a.len() == 1024 => {
                LegacyBiomes::Cells(a.iter().map(|&b| blocks::legacy_biome_tint(b)).collect())
            }
            Some(Value::IntArray(a)) if a.len() == 256 => {
                LegacyBiomes::Columns(a.iter().map(|&b| blocks::legacy_biome_tint(b)).collect())
            }
            _ => LegacyBiomes::None,
        };
        let mut out: Vec<Option<Section>> = Vec::new();
        for s in old {
            let (Some(palette), true) = (s.palette, (0..16).contains(&s.y)) else { continue };
            let palette = palette.iter().map(|b| blocks::block_info(&b.name)).collect();
            let i = s.y as usize;
            if out.len() <= i {
                out.resize_with(i + 1, || None);
            }
            out[i] = Some(make_section(palette, s.block_states, None));
        }
        Some(Chunk { min_section: 0, sections: out, heightmap, legacy_biomes })
    }

    fn min_y(&self) -> i32 {
        self.min_section * 16
    }

    fn max_y(&self) -> i32 {
        (self.min_section + self.sections.len() as i32) * 16 - 1
    }

    fn block(&self, x: usize, y: i32, z: usize) -> BlockInfo {
        let si = (y >> 4) - self.min_section;
        if si < 0 {
            return blocks::AIR;
        }
        match self.sections.get(si as usize) {
            Some(Some(s)) => s.get(((y & 15) as usize) * 256 + z * 16 + x),
            _ => blocks::AIR,
        }
    }

    fn tint(&self, x: usize, y: i32, z: usize) -> BiomeTint {
        let si = (y >> 4) - self.min_section;
        if let Some(Some(s)) = self.sections.get(si.max(0) as usize) {
            if let Some(b) = &s.biome {
                return b[((((y & 15) >> 2) as usize) << 4) | ((z >> 2) << 2) | (x >> 2)];
            }
        }
        match &self.legacy_biomes {
            LegacyBiomes::Cells(c) => c.get(((((y >> 2) & 63) as usize) << 4) | ((z >> 2) << 2) | (x >> 2)).copied().unwrap_or(0),
            LegacyBiomes::Columns(c) => c.get(z * 16 + x).copied().unwrap_or(0),
            LegacyBiomes::None => 0,
        }
    }

    fn color(&self, b: BlockInfo, x: usize, y: i32, z: usize) -> [u8; 3] {
        if b.tint == Tint::None {
            return b.rgb;
        }
        let t = blocks::tint_color(self.tint(x, y, z), b.tint);
        let k = if b.kind == Kind::Leaves { 0.82 } else { 0.95 };
        [0, 1, 2].map(|i| (b.rgb[i] as f32 * t[i] as f32 / 255.0 * k) as u8)
    }

    /// The top of each column as seen from above, row-major (z * 16 + x).
    /// In the Nether this looks below the bedrock roof.
    pub fn surface(&self, nether: bool) -> Box<[Column; 256]> {
        let mut out = Box::new([Column::EMPTY; 256]);
        let (lo, hi) = (self.min_y(), self.max_y());
        for z in 0..16 {
            for x in 0..16 {
                let open = |b: BlockInfo| matches!(b.kind, Kind::Air | Kind::Plant);
                let mut y = if nether {
                    let mut y = hi.min(118);
                    while y > lo && !open(self.block(x, y, z)) {
                        y -= 1;
                    }
                    y
                } else {
                    match &self.heightmap {
                        Some(h) if h[z * 16 + x] == 0 => continue, // void
                        Some(h) => (lo + h[z * 16 + x] as i32).min(hi), // one above the top block
                        None => hi,
                    }
                };
                while y > lo && open(self.block(x, y, z)) {
                    y -= 1;
                }
                let b = self.block(x, y, z);
                if open(b) {
                    continue;
                }
                let col = &mut out[z * 16 + x];
                col.present = true;
                col.h = y as i16;
                match b.kind {
                    Kind::Water => {
                        let surface = y;
                        let mut fy = y - 1;
                        while fy > lo && surface - fy < 48 && matches!(self.block(x, fy, z).kind, Kind::Water | Kind::Plant) {
                            fy -= 1;
                        }
                        let floor = self.block(x, fy, z);
                        let water = self.color(b, x, y, z);
                        let ground = if floor.kind == Kind::Water || open(floor) { water } else { self.color(floor, x, fy, z) };
                        let depth = (surface - fy).clamp(1, 255);
                        let a = (0.6 + depth as f32 * 0.03).min(0.92);
                        let dark = 1.0 - (depth as f32 * 0.012).min(0.35);
                        col.rgb = [0, 1, 2].map(|i| ((water[i] as f32 * a + ground[i] as f32 * (1.0 - a)) * dark) as u8);
                        col.water = true;
                    }
                    Kind::Snow => col.rgb = b.rgb,
                    _ => {
                        let above = self.block(x, y + 1, z);
                        col.rgb = if above.kind == Kind::Snow { above.rgb } else { self.color(b, x, y, z) };
                    }
                }
            }
        }
        out
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Column {
    pub rgb: [u8; 3],
    pub h: i16,
    pub present: bool,
    pub water: bool,
}

impl Column {
    pub const EMPTY: Column = Column { rgb: [0; 3], h: 0, present: false, water: false };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpacks_both_layouts() {
        // 5-bit values 0..=12 packed without spanning: 12 per long.
        let vals: Vec<u16> = (0..24).map(|v| v % 32).collect();
        let mut longs = vec![0i64; 2];
        for (i, v) in vals.iter().enumerate() {
            longs[i / 12] |= (*v as i64) << ((i % 12) * 5);
        }
        let mut out = vec![0u16; 24];
        assert!(unpack(&longs, 5, false, &mut out));
        assert_eq!(out, vals);
        // Spanning: values straddle long boundaries.
        let mut longs = vec![0u64; 2];
        for (i, v) in vals.iter().enumerate() {
            let bit = i * 5;
            longs[bit / 64] |= (*v as u64) << (bit % 64);
            if bit % 64 + 5 > 64 {
                longs[bit / 64 + 1] |= (*v as u64) >> (64 - bit % 64);
            }
        }
        let longs: Vec<i64> = longs.into_iter().map(|v| v as i64).collect();
        assert!(unpack(&longs, 5, true, &mut out));
        assert_eq!(out, vals);
    }

    #[test]
    fn heightmap_layout_from_length() {
        assert!(decode_heightmap(&[0i64; 37]).is_some()); // 1.16+: 9 bits, 7 per long
        assert!(decode_heightmap(&[0i64; 36]).is_some()); // 1.13–1.15: spanning
    }

    #[test]
    fn status_tags() {
        let mut nbt = vec![10, 0, 0, 8, 0, 6];
        nbt.extend_from_slice(b"Status");
        nbt.extend_from_slice(&14u16.to_be_bytes());
        nbt.extend_from_slice(b"minecraft:full");
        assert_eq!(status_in(&nbt, false), Some(Status::Full));
        assert_eq!(status_in(&[10, 0, 0, 0], false), None);
    }
}
