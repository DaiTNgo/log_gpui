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

/// A search needle folded once and matched many times.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Needle {
    folded: Vec<char>,
}

impl Needle {
    pub(crate) fn new(text: &str) -> Self {
        Self {
            folded: fold(text).chars().collect(),
        }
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
        let mut idx = 0;
        let mut at = pos;
        let mut scratch: Vec<char> = Vec::new();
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
                scratch.clear();
                push_folded(segment, &mut scratch);
                if idx + scratch.len() > self.folded.len()
                    || self.folded[idx..idx + scratch.len()] != scratch[..]
                {
                    return None;
                }
                idx += scratch.len();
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
        let first = self.folded[0];
        let bytes = hay.as_bytes();
        let mut pos = from;
        while pos < hay.len() {
            // Cheap rejection: an ASCII byte that cannot start a match.
            if first.is_ascii() && bytes[pos] < 0x80 && bytes[pos].to_ascii_lowercase() as char != first {
                pos += 1;
                continue;
            }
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
