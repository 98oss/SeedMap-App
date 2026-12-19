//! Anvil region files (`r.X.Z.mca`): a 4 KiB table of chunk locations, then
//! chunks stored as length + compression type + compressed NBT.

use std::io::Read;
use std::path::{Path, PathBuf};

use crate::{Error, Result};

pub const CHUNKS: usize = 1024;

pub struct Region {
    data: Vec<u8>,
    dir: PathBuf,
    rx: i32,
    rz: i32,
}

impl Region {
    /// `None` when the file is missing or holds no chunks.
    pub fn open(dir: &Path, rx: i32, rz: i32) -> Result<Option<Region>> {
        let path = dir.join(format!("r.{rx}.{rz}.mca"));
        let data = match std::fs::read(&path) {
            Ok(d) => d,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        if data.len() < 8192 {
            return Ok(None);
        }
        Ok(Some(Region { data, dir: dir.to_path_buf(), rx, rz }))
    }

    fn location(&self, i: usize) -> Option<(usize, usize)> {
        let l = u32::from_be_bytes(self.data[i * 4..i * 4 + 4].try_into().unwrap());
        if l == 0 {
            return None;
        }
        Some(((l >> 8) as usize * 4096, (l & 0xff) as usize * 4096))
    }

    pub fn has_chunk(&self, i: usize) -> bool {
        self.location(i).is_some()
    }

    /// Compression type and the compressed payload of chunk `i`
    /// (`i = (z & 31) * 32 + (x & 31)`).
    fn payload(&self, i: usize) -> Result<Option<(u8, std::borrow::Cow<'_, [u8]>)>> {
        let Some((off, _)) = self.location(i) else { return Ok(None) };
        if off + 5 > self.data.len() {
            return Ok(None);
        }
        let len = u32::from_be_bytes(self.data[off..off + 4].try_into().unwrap()) as usize;
        let comp = self.data[off + 4];
        if comp & 0x80 != 0 {
            // Oversized chunk stored in its own file next to the region.
            let cx = self.rx * 32 + (i % 32) as i32;
            let cz = self.rz * 32 + (i / 32) as i32;
            let ext = self.dir.join(format!("c.{cx}.{cz}.mcc"));
            let bytes = std::fs::read(ext)?;
            return Ok(Some((comp & 0x7f, std::borrow::Cow::Owned(bytes))));
        }
        if len < 1 || off + 4 + len > self.data.len() {
            return Ok(None);
        }
        Ok(Some((comp, std::borrow::Cow::Borrowed(&self.data[off + 5..off + 4 + len]))))
    }

    /// Fully decompressed NBT of chunk `i`.
    pub fn chunk(&self, i: usize) -> Result<Option<Vec<u8>>> {
        let Some((comp, body)) = self.payload(i)? else { return Ok(None) };
        Ok(Some(decompress(comp, &body, usize::MAX)?))
    }

    /// The first `max` bytes of chunk `i`'s NBT; cheap for zlib since the
    /// stream stops early.
    pub fn chunk_prefix(&self, i: usize, max: usize) -> Result<Option<Vec<u8>>> {
        let Some((comp, body)) = self.payload(i)? else { return Ok(None) };
        Ok(Some(decompress(comp, &body, max)?))
    }
}

fn decompress(comp: u8, body: &[u8], max: usize) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let limit = max as u64;
    match comp {
        1 => {
            flate2::read::GzDecoder::new(body).take(limit).read_to_end(&mut out)?;
        }
        2 => {
            flate2::read::ZlibDecoder::new(body).take(limit).read_to_end(&mut out)?;
        }
        3 => out.extend_from_slice(&body[..body.len().min(max)]),
        4 => {
            out = lz4_java_block(body)?;
            out.truncate(max);
        }
        c => return Err(Error::Corrupt(format!("unknown chunk compression {c}"))),
    }
    Ok(out)
}

/// The framing of lz4-java's `LZ4BlockOutputStream`, which Minecraft uses for
/// compression type 4: repeated "LZ4Block" headers, each followed by one block.
fn lz4_java_block(mut b: &[u8]) -> Result<Vec<u8>> {
    let bad = || Error::Corrupt("bad LZ4 chunk".into());
    let mut out = Vec::new();
    loop {
        if b.len() < 21 || &b[..8] != b"LZ4Block" {
            return Err(bad());
        }
        let token = b[8];
        let clen = u32::from_le_bytes(b[9..13].try_into().unwrap()) as usize;
        let dlen = u32::from_le_bytes(b[13..17].try_into().unwrap()) as usize;
        b = &b[21..];
        if dlen == 0 {
            return Ok(out);
        }
        if b.len() < clen {
            return Err(bad());
        }
        match token & 0xf0 {
            0x10 => out.extend_from_slice(&b[..clen]),
            0x20 => {
                let start = out.len();
                out.resize(start + dlen, 0);
                lz4_flex::block::decompress_into(&b[..clen], &mut out[start..]).map_err(|_| bad())?;
            }
            _ => return Err(bad()),
        }
        b = &b[clen..];
    }
}

/// Region coordinates of every non-empty `r.X.Z.mca` in `dir`.
pub fn list(dir: &Path) -> Vec<(i32, i32)> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let mut out = Vec::new();
    for e in rd.flatten() {
        let name = e.file_name();
        let Some(name) = name.to_str() else { continue };
        let Some(rest) = name.strip_prefix("r.").and_then(|r| r.strip_suffix(".mca")) else { continue };
        let mut it = rest.split('.');
        let (Some(x), Some(z), None) = (it.next(), it.next(), it.next()) else { continue };
        let (Ok(x), Ok(z)) = (x.parse(), z.parse()) else { continue };
        if e.metadata().map(|m| m.len() >= 8192).unwrap_or(false) {
            out.push((x, z));
        }
    }
    out
}
