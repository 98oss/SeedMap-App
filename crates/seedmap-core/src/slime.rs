//! Slime chunks: Java's `new Random(seed + ...).nextInt(10) == 0`.

const MULT: i64 = 0x5DEECE66D;
const MASK: i64 = (1 << 48) - 1;

pub fn is_slime_chunk(seed: i64, cx: i32, cz: i32) -> bool {
    // Mirrors Java int/long arithmetic exactly (int ops wrap at 32 bits).
    let a = cx.wrapping_mul(cx).wrapping_mul(0x4c1906) as i64;
    let b = cx.wrapping_mul(0x5ac0db) as i64;
    let c = (cz.wrapping_mul(cz) as i64).wrapping_mul(0x4307a7);
    let d = cz.wrapping_mul(0x5f24f) as i64;
    let s = seed.wrapping_add(a).wrapping_add(b).wrapping_add(c).wrapping_add(d) ^ 0x3ad8025f;

    let mut state = (s ^ MULT) & MASK;
    loop {
        state = (state.wrapping_mul(MULT).wrapping_add(0xB)) & MASK;
        let bits = (state >> 17) as i32; // next(31)
        let val = bits % 10;
        if bits - val + 9 >= 0 {
            return val == 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_cubiomes() {
        for &seed in &[0i64, 1, -1, 123456789, -4172144997902289642, i64::MAX, i64::MIN] {
            for cx in -40..40 {
                for cz in -40..40 {
                    let expect = unsafe { cubiomes_sys::sm_is_slime_chunk(seed as u64, cx, cz) } != 0;
                    assert_eq!(is_slime_chunk(seed, cx, cz), expect, "seed {seed} chunk {cx},{cz}");
                }
            }
        }
        // Far coordinates exercise the wrapping int arithmetic.
        for &(cx, cz) in &[(1_800_000, -1_800_000), (46341, 46341), (-123457, 98765)] {
            let expect = unsafe { cubiomes_sys::sm_is_slime_chunk(42, cx, cz) } != 0;
            assert_eq!(is_slime_chunk(42, cx, cz), expect);
        }
    }

    #[test]
    fn roughly_ten_percent() {
        let n = (0..100).flat_map(|x| (0..100).map(move |z| (x, z))).filter(|&(x, z)| is_slime_chunk(987, x, z)).count();
        assert!((800..1200).contains(&n), "{n}");
    }
}
