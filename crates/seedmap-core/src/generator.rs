use std::cell::RefCell;

use serde::{Deserialize, Serialize};

use crate::{Error, McVersion, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dimension {
    Overworld,
    Nether,
    End,
}

impl Dimension {
    pub fn to_ffi(self) -> i32 {
        match self {
            Dimension::Overworld => cubiomes_sys::DIM_OVERWORLD,
            Dimension::Nether => cubiomes_sys::DIM_NETHER,
            Dimension::End => cubiomes_sys::DIM_END,
        }
    }

    pub fn from_ffi(d: i32) -> Option<Self> {
        match d {
            cubiomes_sys::DIM_OVERWORLD => Some(Dimension::Overworld),
            cubiomes_sys::DIM_NETHER => Some(Dimension::Nether),
            cubiomes_sys::DIM_END => Some(Dimension::End),
            _ => None,
        }
    }
}

/// Everything that determines a generator's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GenKey {
    pub mc: McVersion,
    pub large_biomes: bool,
    pub dim: Dimension,
    pub seed: i64,
}

/// RAII wrapper around a cubiomes generator. Not thread-safe to share, but
/// may be moved between threads.
pub struct Generator {
    ptr: *mut cubiomes_sys::SmGen,
    mc: McVersion,
    flags: u32,
}

// The C struct owns no thread-affine resources.
unsafe impl Send for Generator {}

impl Generator {
    pub fn new(mc: McVersion, large_biomes: bool) -> Result<Self> {
        let flags = if large_biomes { cubiomes_sys::LARGE_BIOMES } else { 0 };
        let ptr = unsafe { cubiomes_sys::sm_gen_new(mc.0, flags) };
        if ptr.is_null() {
            return Err(Error::Alloc);
        }
        Ok(Generator { ptr, mc, flags })
    }

    pub fn for_key(key: GenKey) -> Result<Self> {
        let mut g = Self::new(key.mc, key.large_biomes)?;
        g.apply_seed(key.dim, key.seed);
        Ok(g)
    }

    pub fn apply_seed(&mut self, dim: Dimension, seed: i64) {
        unsafe { cubiomes_sys::sm_gen_apply_seed(self.ptr, dim.to_ffi(), seed as u64) }
    }

    pub fn mc(&self) -> McVersion {
        self.mc
    }

    pub fn large_biomes(&self) -> bool {
        self.flags & cubiomes_sys::LARGE_BIOMES != 0
    }

    pub fn dim(&self) -> Option<Dimension> {
        Dimension::from_ffi(unsafe { cubiomes_sys::sm_gen_dim(self.ptr) })
    }

    pub fn seed(&self) -> i64 {
        unsafe { cubiomes_sys::sm_gen_seed(self.ptr) as i64 }
    }

    /// Biome ids for a `w`×`h` area at the given scale (1, 4, 16, 64 or 256).
    /// `x`/`z` are in scaled coordinates; `y` is in blocks and converted to
    /// the scale's vertical resolution. Output is row-major (`z*w + x`).
    pub fn biomes(&self, scale: i32, x: i32, z: i32, w: i32, h: i32, y_block: i32) -> Result<Vec<i32>> {
        assert!(w > 0 && h > 0);
        let y = if scale == 1 { y_block } else { y_block >> 2 };
        let len = unsafe { cubiomes_sys::sm_gen_min_cache_size(self.ptr, scale, w, h) };
        let mut buf = vec![0i32; len.max((w * h) as usize)];
        let rc = unsafe { cubiomes_sys::sm_gen_biomes(self.ptr, scale, x, z, w, h, y, buf.as_mut_ptr()) };
        if rc != 0 {
            return Err(Error::GenerationFailed(rc));
        }
        buf.truncate((w * h) as usize);
        Ok(buf)
    }

    /// Biome at a block (scale 1) or biome-cell (scale 4) position.
    pub fn biome_at(&self, scale: i32, x: i32, y: i32, z: i32) -> i32 {
        unsafe { cubiomes_sys::sm_get_biome_at(self.ptr, scale, x, y, z) }
    }

    /// Approximate surface height at 1:4 scale; `None` if unsupported.
    pub fn heights(&self, x4: i32, z4: i32, w: i32, h: i32) -> Option<Vec<f32>> {
        let mut out = vec![0f32; (w * h) as usize];
        let rc = unsafe { cubiomes_sys::sm_gen_heights(self.ptr, x4, z4, w, h, out.as_mut_ptr()) };
        (rc == 0).then_some(out)
    }

    pub(crate) fn raw(&mut self) -> *mut cubiomes_sys::SmGen {
        self.ptr
    }

    pub(crate) fn raw_const(&self) -> *const cubiomes_sys::SmGen {
        self.ptr
    }
}

impl Drop for Generator {
    fn drop(&mut self) {
        unsafe { cubiomes_sys::sm_gen_free(self.ptr) }
    }
}

thread_local! {
    static CACHED: RefCell<Vec<(GenKey, Generator)>> = const { RefCell::new(Vec::new()) };
}

/// Number of generators each thread keeps around (one per recently used key).
const PER_THREAD: usize = 4;

/// Run `f` with a thread-local generator configured for `key`, reusing an
/// existing one when possible (setup + seeding is relatively expensive).
pub fn with_generator<R>(key: GenKey, f: impl FnOnce(&mut Generator) -> R) -> Result<R> {
    CACHED.with(|cell| {
        let mut cache = cell.borrow_mut();
        let idx = match cache.iter().position(|(k, _)| *k == key) {
            Some(i) => i,
            None => {
                // Reuse a generator for the same version/flags if we must evict.
                let gen = if cache.len() >= PER_THREAD {
                    let (_, mut g) = cache.remove(0);
                    if g.mc() == key.mc && g.large_biomes() == key.large_biomes {
                        g.apply_seed(key.dim, key.seed);
                        g
                    } else {
                        Generator::for_key(key)?
                    }
                } else {
                    Generator::for_key(key)?
                };
                cache.push((key, gen));
                cache.len() - 1
            }
        };
        Ok(f(&mut cache[idx].1))
    })
}
