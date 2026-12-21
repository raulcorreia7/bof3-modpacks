//! Texture replacement keys shared by project imports and direct links.
pub(crate) fn hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

pub(crate) fn dimensions(key: &str) -> Option<(u32, u32)> {
    let (size, digest) = key.split_once('-')?;
    let (w, h) = size.split_once('x')?;
    let valid =
        |n: &str| n.len() <= 4 && !n.starts_with('0') && n.bytes().all(|c| c.is_ascii_digit());
    if !valid(w) || !valid(h) || !hex(digest, 16) {
        return None;
    }
    Some((w.parse().ok()?, h.parse().ok()?))
}
