use crate::generator::{with_generator, Dimension, GenKey};
use crate::Result;

fn overworld(key: GenKey) -> GenKey {
    GenKey { dim: Dimension::Overworld, ..key }
}

/// World spawn. `exact` uses cubiomes' slow, grass-aware search.
pub fn spawn(key: GenKey, exact: bool) -> Result<(i32, i32)> {
    with_generator(overworld(key), |g| {
        let (mut x, mut z) = (0, 0);
        unsafe { cubiomes_sys::sm_spawn(g.raw_const(), exact as i32, &mut x, &mut z) };
        (x, z)
    })
}

/// Stronghold block positions (up to `max`; 128 exist from 1.9).
pub fn strongholds(key: GenKey, max: usize) -> Result<Vec<(i32, i32)>> {
    with_generator(overworld(key), |g| {
        let mut xs = vec![0i32; max];
        let mut zs = vec![0i32; max];
        let n = unsafe { cubiomes_sys::sm_strongholds(g.raw(), max as i32, xs.as_mut_ptr(), zs.as_mut_ptr()) };
        xs.into_iter().zip(zs).take(n.max(0) as usize).collect()
    })
}
