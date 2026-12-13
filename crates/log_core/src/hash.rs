//! FNV-1a (64-bit): a hash that is the same across runs, builds and
//! platforms, unlike `std`'s hasher. Its output names cache folders on disk
//! and picks Phrase hues, so it must never change (pinned in
//! `tests/fnv_pins.rs`).

const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const PRIME: u64 = 0x0000_0100_0000_01b3;

fn feed(hash: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(hash, |hash, &b| (hash ^ u64::from(b)).wrapping_mul(PRIME))
}

/// FNV-1a of `bytes`.
pub(crate) fn fnv1a(bytes: &[u8]) -> u64 {
    feed(OFFSET, bytes)
}

/// FNV-1a of `parts`, each followed by a `0xff` byte so that moving bytes
/// from one part to the next changes the hash.
pub(crate) fn fnv1a_parts(parts: &[&[u8]]) -> u64 {
    parts.iter().fold(OFFSET, |hash, part| feed(feed(hash, part), &[0xff]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outputs_are_pinned() {
        assert_eq!(fnv1a(b""), 0xcbf29ce484222325);
        assert_eq!(fnv1a(b"a"), 0xaf63dc4c8601ec8c);
        assert_eq!(fnv1a(b"/var/log/app.log"), 0x5e1ffe1aabd36f6a);
        assert_eq!(fnv1a_parts(&[]), 0xcbf29ce484222325);
        assert_eq!(fnv1a_parts(&[b""]), 0xaf64724c8602eb6e);
        // An archive cache folder: path, size, modification time.
        let parts: [&[u8]; 3] = [b"/tmp/a.zip", &1234u64.to_le_bytes(), &5678u128.to_le_bytes()];
        assert_eq!(fnv1a_parts(&parts), 0x299ce413c5937093);
    }
}
