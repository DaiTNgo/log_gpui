//! Unicode-aware text matching shared by Search and Filter.
//!
//! Matching is case-insensitive per Unicode, compares text in NFC form (so
//! composed and decomposed characters match each other), and never ignores
//! diacritics. Match offsets are byte offsets into the original text.

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::canonical_combining_class;

/// First code point that can be a combining mark; anything below it is a
/// stand-alone character, which lets ASCII/Latin text skip normalization.
const FIRST_COMBINING: char = '\u{300}';

fn is_mark(c: char) -> bool {
    c >= FIRST_COMBINING && canonical_combining_class(c) != 0
}

/// End byte offset of the segment (a character plus its combining marks)
/// that starts at `pos`.
/// Whether the character at byte `pos` of `text` is a combining mark.
fn starts_with_mark(text: &str, pos: usize) -> bool {
    text[pos..].chars().next().is_some_and(is_mark)
}

fn segment_end(text: &str, pos: usize) -> usize {
    let mut chars = text[pos..].char_indices();
    let Some((_, first)) = chars.next() else {
        return pos;
    };
    let mut end = pos + first.len_utf8();
    for (i, c) in chars {
        if is_mark(c) {
            end = pos + i + c.len_utf8();
        } else {
            break;
        }
    }
    end
}

fn push_folded(segment: &str, out: &mut Vec<char>) {
    for c in segment.nfc() {
        out.extend(c.to_lowercase());
    }
}

/// Fold `text` for comparison: NFC, then Unicode lowercase.
pub fn fold(text: &str) -> String {
    folded(text).into_owned()
}

/// `fold` without a copy when there is nothing to fold: ASCII text is
/// folded byte by byte (it is already NFC), and borrowed when it has no
/// capital letter.
pub fn folded(text: &str) -> std::borrow::Cow<'_, str> {
    if text.is_ascii() {
        return if text.bytes().any(|b| b.is_ascii_uppercase()) {
            text.to_ascii_lowercase().into()
        } else {
            text.into()
        };
    }
    fold_unicode(text).into()
}

fn fold_unicode(text: &str) -> String {
    let mut out = Vec::with_capacity(text.len());
    let mut pos = 0;
    while pos < text.len() {
        let end = segment_end(text, pos);
        push_folded(&text[pos..end], &mut out);
        pos = end;
    }
    out.into_iter().collect()
}

/// The characters at or above U+0080 that fold (NFC, then lowercase) to text
/// starting with an ASCII character, with that character. A needle whose
/// folded text starts with one of these ASCII characters can match where the
/// haystack holds the non-ASCII one, so the SIMD scan for its first byte also
/// looks for the first UTF-8 byte of the non-ASCII one. Checked against every
/// Unicode scalar value by `non_ascii_folding_to_ascii_is_complete`.
const NON_ASCII_FOLDING_TO_ASCII: [(char, u8); 4] = [
    ('\u{130}', b'i'),  // LATIN CAPITAL LETTER I WITH DOT ABOVE -> "i\u{307}"
    ('\u{37E}', b';'),  // GREEK QUESTION MARK -> ';'
    ('\u{1FEF}', b'`'), // GREEK VARIA -> '`'
    ('\u{212A}', b'k'), // KELVIN SIGN -> 'k'
];

/// The bytes that can start a match of a needle whose folded text starts with
/// the ASCII character `first`: its lowercase and uppercase forms and the
/// first UTF-8 byte of any non-ASCII character that folds to it. Lead bytes
/// of multi-byte characters never occur inside one, so every hit is a
/// character start (it may be a combining mark, which `match_at` rejects).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FirstBytes {
    bytes: [u8; 3],
    len: u8,
}

impl FirstBytes {
    fn of(first: u8) -> Self {
        let mut bytes = [first.to_ascii_lowercase(), 0, 0];
        let mut len = 1;
        let upper = first.to_ascii_uppercase();
        if upper != bytes[0] {
            bytes[len] = upper;
            len += 1;
        }
        for (c, a) in NON_ASCII_FOLDING_TO_ASCII {
            if a == bytes[0] {
                let mut buf = [0u8; 4];
                bytes[len] = c.encode_utf8(&mut buf).as_bytes()[0];
                len += 1;
            }
        }
        Self { bytes, len: len as u8 }
    }

    /// The first position at or after `from` holding one of the bytes.
    #[inline]
    fn find(&self, hay: &[u8], from: usize) -> Option<usize> {
        let hay_from = &hay[from..];
        let [a, b, c] = self.bytes;
        match self.len {
            1 => memchr::memchr(a, hay_from),
            2 => memchr::memchr2(a, b, hay_from),
            _ => memchr::memchr3(a, b, c, hay_from),
        }
        .map(|i| from + i)
    }
}

/// A search needle folded once and matched many times.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Needle {
    folded: Vec<char>,
    /// The folded text as bytes when it is all ASCII: a window of ASCII
    /// haystack bytes then matches by a byte-wise ASCII case-insensitive
    /// comparison, without decoding UTF-8.
    ascii: Option<Box<[u8]>>,
    /// When the folded text starts with an ASCII character: the bytes a
    /// match can start with, found with SIMD (`memchr`).
    first: Option<FirstBytes>,
}

impl Needle {
    pub(crate) fn new(text: &str) -> Self {
        let folded: Vec<char> = fold(text).chars().collect();
        let ascii = folded.iter().all(char::is_ascii).then(|| folded.iter().map(|&c| c as u8).collect());
        let first = folded.first().filter(|c| c.is_ascii()).map(|&c| FirstBytes::of(c as u8));
        Self { folded, ascii, first }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.folded.is_empty()
    }

    /// If the needle matches `hay` starting exactly at byte `pos`, return the
    /// end byte offset of the match. The match must start and end on
    /// character boundaries (a base character is never matched apart from its
    /// combining marks).
    pub(crate) fn match_at(&self, hay: &str, pos: usize) -> Option<usize> {
        if self.folded.is_empty() || pos >= hay.len() || !hay.is_char_boundary(pos) {
            return None;
        }
        if let Some(ascii) = &self.ascii {
            let bytes = hay.as_bytes();
            let end = pos + ascii.len();
            match bytes.get(pos..end) {
                // Equal ignoring ASCII case means every byte of the window is
                // ASCII, so each is a character of its own; only a combining
                // mark right after the window can still change the outcome.
                Some(window) if window.eq_ignore_ascii_case(ascii) => {
                    if bytes.get(end).is_none_or(|&b| b < 0x80) || !starts_with_mark(hay, end) {
                        return Some(end);
                    }
                }
                // An all-ASCII window that differs: no non-ASCII character in
                // it could fold to the missing ASCII one.
                Some(window) if window.is_ascii() => return None,
                None if bytes[pos..].is_ascii() => return None,
                _ => {}
            }
        }
        self.match_at_unicode(hay, pos)
    }

    /// `match_at` one segment (a character plus its combining marks) at a
    /// time, folding the non-ASCII segments; allocates nothing.
    fn match_at_unicode(&self, hay: &str, pos: usize) -> Option<usize> {
        let mut idx = 0;
        let mut at = pos;
        while idx < self.folded.len() {
            if at >= hay.len() {
                return None;
            }
            let end = segment_end(hay, at);
            let segment = &hay[at..end];
            if segment.len() == 1 {
                // Fast path: a lone ASCII character needs no normalization.
                let c = segment.as_bytes()[0].to_ascii_lowercase() as char;
                if self.folded[idx] != c {
                    return None;
                }
                idx += 1;
            } else {
                for c in segment.nfc().flat_map(char::to_lowercase) {
                    if self.folded.get(idx) != Some(&c) {
                        return None;
                    }
                    idx += 1;
                }
            }
            at = end;
        }
        Some(at)
    }

    /// First match at or after byte `from`.
    pub(crate) fn find_from(&self, hay: &str, from: usize) -> Option<(usize, usize)> {
        if self.folded.is_empty() {
            return None;
        }
        if let Some(first) = &self.first {
            // SIMD scan for the bytes a match can start with.
            let bytes = hay.as_bytes();
            let mut pos = from;
            while pos < bytes.len() {
                let at = first.find(bytes, pos)?;
                if let Some(end) = self.match_at(hay, at) {
                    return Some((at, end));
                }
                pos = at + 1;
            }
            return None;
        }
        let mut pos = from;
        while pos < hay.len() {
            if let Some(end) = self.match_at(hay, pos) {
                return Some((pos, end));
            }
            pos = segment_end(hay, pos);
        }
        None
    }

    /// Whether the needle occurs anywhere in `hay`.
    pub(crate) fn is_in(&self, hay: &str) -> bool {
        self.find_from(hay, 0).is_some()
    }

    /// All non-overlapping matches as byte ranges in `hay`.
    pub(crate) fn find_all(&self, hay: &str) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut from = 0;
        while let Some((s, e)) = self.find_from(hay, from) {
            out.push((s, e));
            from = e;
        }
        out
    }

    /// Whether `hay` equals the needle as a whole.
    pub(crate) fn equals(&self, hay: &str) -> bool {
        self.match_at(hay, 0) == Some(hay.len())
    }
}

#[cfg(test)]
mod fold_tests {
    use super::*;

    #[test]
    fn ascii_folds_like_unicode() {
        for text in ["", "abc", "Hello World", "ERROR [Main] x=1", "\t\0~MiXeD-123"] {
            assert_eq!(fold(text), fold_unicode(text), "{text:?}");
        }
        assert!(matches!(folded("already lower"), std::borrow::Cow::Borrowed(_)));
        assert_eq!(fold("ÉCOLE e\u{301}"), "école é");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `match_at` and `find_from` as they were before the ASCII fast paths:
    /// every segment folded, every segment start tried.
    fn reference_match_at(n: &Needle, hay: &str, pos: usize) -> Option<usize> {
        if n.folded.is_empty() || pos >= hay.len() || !hay.is_char_boundary(pos) {
            return None;
        }
        let mut idx = 0;
        let mut at = pos;
        let mut scratch: Vec<char> = Vec::new();
        while idx < n.folded.len() {
            if at >= hay.len() {
                return None;
            }
            let end = segment_end(hay, at);
            scratch.clear();
            push_folded(&hay[at..end], &mut scratch);
            if idx + scratch.len() > n.folded.len() || n.folded[idx..idx + scratch.len()] != scratch[..] {
                return None;
            }
            idx += scratch.len();
            at = end;
        }
        Some(at)
    }

    fn reference_find_all(n: &Needle, hay: &str) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut pos = 0;
        while pos < hay.len() {
            match reference_match_at(n, hay, pos) {
                Some(end) => {
                    out.push((pos, end));
                    pos = end;
                }
                None => pos = segment_end(hay, pos),
            }
        }
        out
    }

    #[test]
    fn non_ascii_folding_to_ascii_is_complete() {
        // Every scalar value at or above U+0080 whose folded form starts with
        // an ASCII character, alone or followed by combining marks.
        let mut found = Vec::new();
        for c in (0x80u32..=0x10FFFF).filter_map(char::from_u32) {
            for suffix in ["", "\u{301}", "\u{316}", "\u{323}\u{301}"] {
                let folded = fold(&format!("{c}{suffix}"));
                if let Some(f) = folded.chars().next().filter(char::is_ascii) {
                    if suffix.is_empty() {
                        found.push((c, f as u8));
                    } else {
                        assert!(found.contains(&(c, f as u8)), "{c:?}{suffix:?} folds to ASCII {f:?}");
                    }
                }
            }
        }
        assert_eq!(found, NON_ASCII_FOLDING_TO_ASCII.to_vec());
    }

    #[test]
    fn ascii_needles_match_ignoring_case() {
        let n = Needle::new("Error");
        assert_eq!(n.find_all("ERROR error eRrOr err"), vec![(0, 5), (6, 11), (12, 17)]);
        assert!(n.equals("eRRoR"));
        assert!(!n.equals("errors"));
        assert_eq!(Needle::new("=u42").find_all("user=U42 x=u4"), vec![(4, 8)]);
        assert_eq!(Needle::new("aa").find_all("aaaaa"), vec![(0, 2), (2, 4)]);
        assert_eq!(Needle::new("x").find_from("abc", 0), None);
    }

    #[test]
    fn ascii_needles_keep_combining_mark_boundaries() {
        // A base character is never matched apart from its combining marks.
        let n = Needle::new("cafe");
        assert_eq!(n.find_all("cafe\u{301} cafe"), vec![(7, 11)]);
        assert_eq!(n.find_all("cafe\u{301}"), vec![]);
        assert_eq!(Needle::new("q").find_all("q\u{307} q"), vec![(4, 5)]);
        // ... but the mark may be typed too.
        assert_eq!(Needle::new("q\u{307}").find_all("Q\u{307} q"), vec![(0, 3)]);
        // Composed and decomposed forms match each other.
        assert_eq!(Needle::new("café").find_all("CAFE\u{301} Café"), vec![(0, 6), (7, 12)]);
        assert_eq!(Needle::new("cafe\u{301}").find_all("café"), vec![(0, 5)]);
    }

    #[test]
    fn ascii_needles_match_non_ascii_that_folds_to_ascii() {
        // KELVIN SIGN folds to 'k', İ to "i\u{307}".
        assert_eq!(Needle::new("ok").find_all("o\u{212A} ok"), vec![(0, 4), (5, 7)]);
        assert_eq!(Needle::new("\u{212A}m").find_all("5km 5\u{212A}M"), vec![(1, 3), (5, 9)]);
        assert_eq!(Needle::new("i\u{307}x").find_all("İX"), vec![(0, 3)]);
        assert_eq!(Needle::new("ix").find_all("İX ix"), vec![(4, 6)]);
        assert_eq!(Needle::new("a;").find_all("a\u{37E} a;"), vec![(0, 3), (4, 6)]);
    }

    #[test]
    fn non_ascii_needles_match_as_before() {
        assert_eq!(Needle::new("größe").find_all("GRÖSSE Größe GRÖßE"), vec![(8, 15), (16, 23)]);
        assert_eq!(Needle::new("ΣΟΦΊΑ").find_all("σοφία"), vec![(0, 10)]);
        assert_eq!(Needle::new("\u{301}").find_all("\u{301}x"), vec![(0, 2)]);
    }

    #[test]
    fn fast_paths_agree_with_the_reference() {
        let hays = [
            "2024-05-01 ERROR [worker-7] user=u42 took 5ms",
            "cafe\u{301} CAFÉ café Cafe cafe\u{301}\u{316}",
            "o\u{212A} OK ok İX ix i\u{307}x KELVIN \u{212A}elvin",
            "q\u{307}q\u{323}\u{307} Q a\u{37E}; `\u{1FEF}`",
            "日本語 error 日本語ERROR\u{301}Error",
            "\u{301}leading mark, then aaaa and AAA",
            "",
        ];
        let needles = [
            "error", "ERROR", "e", "k", "ok", "kelvin", "i", "ix", "i\u{307}x", "q", "q\u{307}", "a;", ";", "`",
            "cafe", "café", "cafe\u{301}", "aa", "aaa", "日本", "\u{301}", "\u{301}l", "x", "=u42", "e\u{301}",
        ];
        for h in hays {
            for t in needles {
                let n = Needle::new(t);
                assert_eq!(n.find_all(h), reference_find_all(&n, h), "needle {t:?} in {h:?}");
                for pos in 0..=h.len() {
                    assert_eq!(n.match_at(h, pos), reference_match_at(&n, h, pos), "needle {t:?} at {pos} of {h:?}");
                }
            }
        }
    }
}
