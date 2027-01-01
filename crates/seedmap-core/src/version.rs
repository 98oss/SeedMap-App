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
        if id > 0 {
            return Ok(McVersion(id));
        }
        // Patch releases cubiomes doesn't list by name, such as "26.4.1".
        Self::for_release(s).ok_or_else(|| Error::UnknownVersion(s.into()))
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

    /// Name for the version picker. Entries whose patch releases generate
    /// identical worlds list them, so players can find the exact release
    /// they play ("26.4 and 26.4.1").
    pub fn label(self) -> String {
        const PATCHES: &[(&str, &str)] = &[("26.4", "26.4.1")];
        let name = self.name();
        match PATCHES.iter().find(|(n, _)| *n == name) {
            Some((_, last)) => format!("{name} and {last}"),
            None => name,
        }
    }

    pub fn is_noise_based(self) -> bool {
        self >= Self::v1_18()
    }

    /// The first game release each entry covers. A few cubiomes entries are
    /// named after the last release of a range ("1.16" is 1.16.2–1.16.5).
    fn first_release(self) -> Option<(u32, u32, u32)> {
        let name = self.name();
        Some(match name.as_str() {
            "1.16.1" => (1, 16, 0),
            "1.16" => (1, 16, 2),
            "1.19.2" => (1, 19, 0),
            "1.19" => (1, 19, 3),
            "1.21.1" => (1, 21, 0),
            "1.21.3" => (1, 21, 2),
            _ => release_tuple(&name)?,
        })
    }

    /// The entry that generates worlds for a game release name such as
    /// "26.1.2", "1.20.4" or "26.4-snapshot-2" (snapshots use the release
    /// they lead up to). `None` for names without a release number, such
    /// as weekly snapshots ("25w14a").
    pub fn for_release(name: &str) -> Option<McVersion> {
        let want = release_tuple(name)?;
        Self::all()
            .into_iter()
            .filter_map(|v| Some((v.first_release()?, v)))
            .filter(|(start, _)| *start <= want)
            .max_by_key(|(start, _)| *start)
            .map(|(_, v)| v)
    }

    /// Fallback for worlds whose version name isn't a release number:
    /// picks the newest release with a data version at or below `dv`.
    pub fn for_data_version(dv: i32) -> Option<McVersion> {
        // (data version of the first release, release)
        const TABLE: &[(i32, &str)] = &[
            (169, "1.9"), (510, "1.10"), (819, "1.11"), (1139, "1.12"), (1519, "1.13"),
            (1952, "1.14"), (2225, "1.15"), (2566, "1.16"), (2578, "1.16.2"), (2724, "1.17"),
            (2860, "1.18"), (3105, "1.19"), (3218, "1.19.3"), (3463, "1.20"), (3953, "1.21"),
            (4080, "1.21.2"), (4189, "1.21.4"), (4325, "1.21.5"), (4435, "1.21.6"),
            (4554, "1.21.9"), (4671, "1.21.11"), (4790, "26.1"), (4903, "26.2"), (5023, "26.3"),
        ];
        let (_, name) = TABLE.iter().rev().find(|(d, _)| *d <= dv)?;
        Self::for_release(name)
    }
}

/// Leading "a.b.c" of a version name, missing parts as 0.
fn release_tuple(name: &str) -> Option<(u32, u32, u32)> {
    let head: String = name.trim().chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let mut it = head.split('.').filter(|s| !s.is_empty()).map(|s| s.parse::<u32>());
    let a = it.next()?.ok()?;
    let b = it.next()?.ok()?;
    let c = it.next().and_then(|r| r.ok()).unwrap_or(0);
    Some((a, b, c))
}

#[cfg(test)]
mod release_tests {
    use super::*;

    #[test]
    fn maps_release_names_to_entries() {
        let n = |s: &str| McVersion::for_release(s).map(|v| v.name());
        assert_eq!(n("26.1.2").as_deref(), Some("26.1"));
        assert_eq!(n("26.4.1").as_deref(), Some("26.4"));
        assert_eq!(McVersion::parse("26.4").unwrap().label(), "26.4 and 26.4.1");
        assert_eq!(McVersion::parse("26.4.1").unwrap(), McVersion::parse("26.4").unwrap());
        assert_eq!(n("26.4-snapshot-2").as_deref(), Some("26.4"));
        assert_eq!(n("1.21.10").as_deref(), Some("1.21.9"));
        assert_eq!(n("1.21.8").as_deref(), Some("1.21.6"));
        assert_eq!(n("1.21.2").as_deref(), Some("1.21.3"));
        assert_eq!(n("1.21").as_deref(), Some("1.21.1"));
        assert_eq!(n("1.20.4").as_deref(), Some("1.20"));
        assert_eq!(n("1.19.4").as_deref(), Some("1.19"));
        assert_eq!(n("1.19.2").as_deref(), Some("1.19.2"));
        assert_eq!(n("1.16.5").as_deref(), Some("1.16"));
        assert_eq!(n("1.16.1").as_deref(), Some("1.16.1"));
        assert_eq!(n("1.8.9").as_deref(), Some("1.8"));
        assert_eq!(n("25w14a"), None);
        let d = |dv| McVersion::for_data_version(dv).map(|v| v.name());
        assert_eq!(d(4790).as_deref(), Some("26.1"));
        assert_eq!(d(3700).as_deref(), Some("1.20"));
        assert_eq!(d(100), None);
    }
}

impl std::fmt::Display for McVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name())
    }
}
