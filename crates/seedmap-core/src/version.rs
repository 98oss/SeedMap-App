use std::ffi::{CStr, CString};

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// A cubiomes `MC_*` version id. Ordering matches release order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct McVersion(pub i32);

impl McVersion {
    pub fn newest() -> Self {
        McVersion(unsafe { cubiomes_sys::sm_mc_newest() })
    }

    /// First version with the 1.18 noise-based biome generator.
    pub fn v1_18() -> Self {
        Self::parse("1.18").expect("1.18 is a known version")
    }

    pub fn parse(s: &str) -> Result<Self> {
        let c = CString::new(s.trim()).map_err(|_| Error::UnknownVersion(s.into()))?;
        let id = unsafe { cubiomes_sys::sm_str_to_mc(c.as_ptr()) };
        if id <= 0 {
            return Err(Error::UnknownVersion(s.into()));
        }
        Ok(McVersion(id))
    }

    pub fn name(self) -> String {
        let p = unsafe { cubiomes_sys::sm_mc_name(self.0) };
        if p.is_null() {
            return "?".into();
        }
        unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
    }

    /// Every version cubiomes supports, oldest first.
    pub fn all() -> Vec<McVersion> {
        let newest = Self::newest().0;
        (1..=newest)
            .map(McVersion)
            .filter(|v| {
                let n = v.name();
                n != "?" && !n.is_empty()
            })
            .collect()
    }

    pub fn is_noise_based(self) -> bool {
        self >= Self::v1_18()
    }
}

impl std::fmt::Display for McVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name())
    }
}
