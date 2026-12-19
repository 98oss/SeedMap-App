use std::ffi::CStr;
use std::sync::OnceLock;

use serde::Serialize;

use crate::McVersion;

/// RGB colour per biome id (cubiomes' default palette, Amidst-like).
pub fn colors() -> &'static [[u8; 3]; 256] {
    static COLORS: OnceLock<[[u8; 3]; 256]> = OnceLock::new();
    COLORS.get_or_init(|| {
        let mut flat = [0u8; 768];
        unsafe { cubiomes_sys::sm_biome_colors(flat.as_mut_ptr()) };
        let mut out = [[0u8; 3]; 256];
        for (i, c) in out.iter_mut().enumerate() {
            *c = [flat[i * 3], flat[i * 3 + 1], flat[i * 3 + 2]];
        }
        out
    })
}

pub fn name(mc: McVersion, id: i32) -> Option<String> {
    if !(0..256).contains(&id) {
        return None;
    }
    let p = unsafe { cubiomes_sys::sm_biome_name(mc.0, id) };
    if p.is_null() {
        return None;
    }
    Some(unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned())
}

/// Turn cubiomes' snake_case id names into display names.
pub fn display_name(raw: &str) -> String {
    raw.split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Debug, Clone, Serialize)]
pub struct BiomeInfo {
    pub id: i32,
    pub key: String,
    pub name: String,
    pub color: [u8; 3],
    /// -1 nether, 0 overworld, 1 end
    pub dimension: i32,
}

/// All biomes that exist in the given version.
pub fn list(mc: McVersion) -> Vec<BiomeInfo> {
    let colors = colors();
    (0..256)
        .filter(|&id| unsafe { cubiomes_sys::sm_biome_exists(mc.0, id) } != 0)
        .filter_map(|id| {
            let key = name(mc, id)?;
            Some(BiomeInfo {
                id,
                name: display_name(&key),
                key,
                color: colors[id as usize],
                dimension: unsafe { cubiomes_sys::sm_biome_dimension(id) },
            })
        })
        .collect()
}
