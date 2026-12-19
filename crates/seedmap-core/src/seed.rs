/// Parse a seed the way Minecraft does: an integer literal is used directly,
/// any other text is hashed with Java's `String.hashCode()`.
pub fn parse_seed(input: &str) -> Option<i64> {
    let s = input.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(v) = s.parse::<i64>() {
        return Some(v);
    }
    // Java String.hashCode over UTF-16 code units, sign-extended to long.
    let mut h: i32 = 0;
    for u in s.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(u as i32);
    }
    Some(h as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_and_text_seeds() {
        assert_eq!(parse_seed("12345"), Some(12345));
        assert_eq!(parse_seed("-4172144997902289642"), Some(-4172144997902289642));
        // Known Minecraft text seed hashes.
        assert_eq!(parse_seed("hello"), Some(99162322));
        assert_eq!(parse_seed("a"), Some(97));
        assert_eq!(parse_seed(""), None);
    }
}
