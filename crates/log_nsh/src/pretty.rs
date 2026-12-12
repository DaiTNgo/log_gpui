//! Pretty, the Inspector's switch for JSON: the first JSON object or array
//! of a stored line shown indented, one key or element a row. It only
//! breaks the line where JSON allows whitespace: every byte of the stored
//! line stays, in its order, so a row is a stretch of the line
//! ([`PrettyRow::range`]) and the indent is drawn, not typed: the rows are
//! the map between what shows and the stored bytes (byte `d` of a row is
//! byte `range.start + d` of the line). Copying, the Markers and the Matches
//! all count in bytes of the stored line. No nsh in here.

use std::ops::Range;

/// A longer line is never shown Pretty.
pub const MAX_LINE: usize = 256 * 1024;
/// How many `{` / `[` of a line are tried as the start of its JSON.
const TRIES: usize = 8;

/// One row of a line as Pretty shows it: a stretch of the stored line, and
/// how many levels it is indented.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrettyRow {
    pub range: Range<usize>,
    pub depth: usize,
}

/// The first JSON object or array of `line` that is valid and not empty
/// (bytes of `line`): tried from each of the first [`TRIES`] `{` or `[`, up
/// to the `}` or `]` that balances it. None for a line over [`MAX_LINE`].
pub fn find_json(line: &str) -> Option<Range<usize>> {
    if line.len() > MAX_LINE {
        return None;
    }
    let b = line.as_bytes();
    let opens = b.iter().enumerate().filter(|(_, c)| matches!(c, b'{' | b'[')).map(|(i, _)| i).take(TRIES);
    for at in opens {
        let Some(end) = balanced_end(b, at) else { continue };
        let inner = skip_ws(b, at + 1, end);
        if inner + 1 == end {
            // `{}` or `[]`: nothing to lay out.
            continue;
        }
        if serde_json::from_str::<serde::de::IgnoredAny>(&line[at..end]).is_ok() {
            return Some(at..end);
        }
    }
    None
}

/// The rows of `line` with Pretty on: one row, the whole line, when it has no JSON.
pub fn rows(line: &str) -> Vec<PrettyRow> {
    match find_json(line) {
        Some(json) => layout(line, json),
        None => vec![PrettyRow { range: 0..line.len(), depth: 0 }],
    }
}

/// `line` broken into rows around its JSON at `json`: the text before it
/// and the opening `{` on the first row; then a row per key or element,
/// one level deeper per container; a closing `}` or `]` on a row of its
/// own; the text after the JSON stays on the last row. An empty `{}` or
/// `[]` stays on one row. The whitespace after a `,` or an opening
/// bracket ends the row before (it is not lost: it trails there).
pub fn layout(line: &str, json: Range<usize>) -> Vec<PrettyRow> {
    let b = line.as_bytes();
    let end = json.end.min(b.len());
    let mut out = Vec::new();
    let (mut start, mut depth, mut row_depth) = (0usize, 0usize, 0usize);
    let mut i = json.start;
    while i < end {
        match b[i] {
            b'"' => i = skip_string(b, i, end),
            c @ (b'{' | b'[') => {
                let close = if c == b'{' { b'}' } else { b']' };
                let j = skip_ws(b, i + 1, end);
                if j < end && b[j] == close {
                    i = j + 1;
                    continue;
                }
                depth += 1;
                out.push(PrettyRow { range: start..j, depth: row_depth });
                (start, row_depth, i) = (j, depth, j);
            }
            b'}' | b']' => {
                depth = depth.saturating_sub(1);
                if i > start {
                    out.push(PrettyRow { range: start..i, depth: row_depth });
                    start = i;
                }
                row_depth = depth;
                i += 1;
            }
            b',' => {
                let j = skip_ws(b, i + 1, end);
                out.push(PrettyRow { range: start..j, depth: row_depth });
                (start, i) = (j, j);
            }
            _ => i += 1,
        }
    }
    out.push(PrettyRow { range: start..line.len(), depth: row_depth });
    out.retain(|r| !r.range.is_empty() || r.range.start == line.len());
    if out.len() > 1 {
        out.retain(|r| !r.range.is_empty());
    }
    out
}

/// The end (after the closing bracket) of the container opened at `at`.
fn balanced_end(b: &[u8], at: usize) -> Option<usize> {
    let mut stack: Vec<u8> = Vec::new();
    let mut i = at;
    while i < b.len() {
        match b[i] {
            b'"' => {
                i = skip_string(b, i, b.len());
                continue;
            }
            b'{' => stack.push(b'}'),
            b'[' => stack.push(b']'),
            c @ (b'}' | b']') => {
                if stack.pop() != Some(c) {
                    return None;
                }
                if stack.is_empty() {
                    return Some(i + 1);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// After the string whose `"` is at `at` (its escapes passed over).
fn skip_string(b: &[u8], at: usize, end: usize) -> usize {
    let mut j = at + 1;
    while j < end {
        match b[j] {
            b'\\' => j += 2,
            b'"' => return j + 1,
            _ => j += 1,
        }
    }
    end
}

fn skip_ws(b: &[u8], mut j: usize, end: usize) -> usize {
    while j < end && matches!(b[j], b' ' | b'\t' | b'\r' | b'\n') {
        j += 1;
    }
    j
}

// ----- what a selection over the Inspector's texts is in the stored lines ----------

/// One text of the Inspector, in document order: a row of stored line `line`
/// (its index in the block), `range` bytes of that line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub line: usize,
    pub range: Range<usize>,
}

/// A selection in the stored lines of a block: from (line, byte) to (line, byte).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picked {
    pub from: (usize, usize),
    pub to: (usize, usize),
    /// The stored text from `from` to `to`, lines joined by `\n`.
    pub text: String,
}

/// What `text`, which starts at UTF-16 offset `start` of the copy of the
/// whole area, is in the stored `lines`. The platform joins the rows of a
/// line with nothing between them (`continues_text`) or, where it does not,
/// with a line break like other texts: both are tried, the stored text
/// first. Without `start`, the first place `text` is.
pub fn picked(lines: &[&str], pieces: &[Piece], text: &str, start: Option<u32>) -> Option<Picked> {
    if text.is_empty() {
        return None;
    }
    let stored = lines.join("\n");
    let mut line_at = Vec::with_capacity(lines.len());
    let mut acc = 0;
    for l in lines {
        line_at.push(acc);
        acc += l.len() + 1;
    }
    // The other join: every piece its own line. (offset there, offset in `stored`, length)
    let mut apart = String::new();
    let mut map: Vec<(usize, usize, usize)> = Vec::with_capacity(pieces.len());
    for (k, p) in pieces.iter().enumerate() {
        if k > 0 {
            apart.push('\n');
        }
        let Some(src) = lines.get(p.line).and_then(|l| l.get(p.range.clone())) else { return None };
        map.push((apart.len(), line_at[p.line] + p.range.start, src.len()));
        apart.push_str(src);
    }
    let at = |hay: &str| -> Option<usize> {
        match start {
            Some(s) => {
                let b = utf16_to_byte(hay, s)?;
                hay[b..].starts_with(text).then_some(b)
            }
            None => hay.find(text),
        }
    };
    let (a, b) = if let Some(b0) = at(&stored) {
        (b0, b0 + text.len())
    } else {
        let b0 = at(&apart)?;
        let back = |off: usize| map.iter().find(|&&(s, _, n)| s <= off && off <= s + n).map(|&(s, t, _)| t + off - s);
        (back(b0)?, back(b0 + text.len())?)
    };
    let place = |off: usize| {
        let l = line_at.iter().rposition(|&s| s <= off).unwrap_or(0);
        (l, off - line_at[l])
    };
    Some(Picked { from: place(a), to: place(b), text: stored[a..b].to_string() })
}

/// UTF-16 offset `at` of `s` as a byte offset; None past its end or inside a character.
fn utf16_to_byte(s: &str, at: u32) -> Option<usize> {
    let mut n = 0u32;
    for (b, c) in s.char_indices() {
        if n == at {
            return Some(b);
        }
        if n > at {
            return None;
        }
        n += c.len_utf16() as u32;
    }
    (n == at).then_some(s.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(line: &str) -> Vec<(String, usize)> {
        rows(line).into_iter().map(|r| (line[r.range].to_string(), r.depth)).collect()
    }

    fn joined(line: &str) -> String {
        rows(line).into_iter().map(|r| &line[r.range]).collect()
    }

    #[test]
    fn json_in_the_middle_of_a_line() {
        let line = r#"10:00:12 INFO req {"user":42,"items":[{"id":1}]} done"#;
        let s = |t: &str, d| (t.to_string(), d);
        assert_eq!(
            shown(line),
            vec![s("10:00:12 INFO req {", 0), s(r#""user":42,"#, 1), s(r#""items":["#, 1), s("{", 2), s(r#""id":1"#, 3), s("}", 2), s("]", 1), s("} done", 0)]
        );
        assert_eq!(joined(line), line);
    }

    #[test]
    fn keys_numbers_strings_and_escapes_stay_as_stored() {
        let line = r#"{"b":1.50,"a":"x\"A, {not}","c":[1e3, -0.0]}"#;
        let r = shown(line);
        assert_eq!(r[1].0, r#""b":1.50,"#);
        assert_eq!(r[2].0, r#""a":"x\"A, {not}","#);
        assert_eq!(r[3].0, r#""c":["#);
        assert_eq!(r[4].0, "1e3, ");
        assert_eq!(r[5].0, "-0.0");
        assert_eq!(joined(line), line);
    }

    #[test]
    fn empty_containers_stay_on_one_row() {
        let line = r#"x {"a":{},"b":[ ]}"#;
        assert_eq!(shown(line), vec![("x {".into(), 0), (r#""a":{},"#.into(), 1), (r#""b":[ ]"#.into(), 1), ("}".into(), 0)]);
        // A line whose only JSON is empty is not laid out.
        assert_eq!(find_json("got {} and []"), None);
    }

    #[test]
    fn braces_that_are_no_json_are_left_alone() {
        assert_eq!(find_json("connection timeout {user}"), None);
        assert_eq!(shown("connection timeout {user}"), vec![("connection timeout {user}".into(), 0)]);
        // The first valid one wins: `{user}` is passed over.
        let line = r#"{user} sent {"a":1}"#;
        assert_eq!(find_json(line), Some(12..19));
        // Unbalanced.
        assert_eq!(find_json(r#"{"a":[1}"#), None);
    }

    #[test]
    fn only_the_first_eight_openers_are_tried() {
        let line = format!("{}{}", "{x} ".repeat(8), r#"{"a":1}"#);
        assert_eq!(find_json(&line), None);
        let line = format!("{}{}", "{x} ".repeat(7), r#"{"a":1}"#);
        assert!(find_json(&line).is_some());
    }

    #[test]
    fn long_lines_are_not_laid_out() {
        let line = format!(r#"{{"a":"{}"}}"#, "x".repeat(MAX_LINE));
        assert_eq!(find_json(&line), None);
    }

    #[test]
    fn whitespace_trails_its_row_and_nothing_is_lost() {
        let line = "{ \"a\" : 1 ,\n  \"b\": [ 2 , 3 ] }";
        assert_eq!(joined(line), line);
        let r = shown(line);
        assert_eq!(r[0].0, "{ ");
        assert_eq!(r[1].0, "\"a\" : 1 ,\n  ");
    }

    #[test]
    fn rows_are_the_map_from_shown_to_stored_bytes() {
        let line = r#"req {"user":42,"items":[{"id":1}]}"#;
        let rows = rows(line);
        // The rows tile the line: byte `d` of row `r` is byte `rows[r].range.start + d` of the line.
        assert_eq!(rows[0].range.start, 0);
        assert_eq!(rows.last().unwrap().range.end, line.len());
        assert!(rows.windows(2).all(|w| w[0].range.end == w[1].range.start));
        // 42 is on the row of "user".
        let at = line.find("42").unwrap();
        let r = rows.iter().find(|r| r.range.contains(&at)).unwrap();
        assert_eq!(&line[r.range.clone()], r#""user":42,"#);
    }

    #[test]
    fn every_selection_over_the_rows_is_a_stretch_of_the_line() {
        let line = r#"10:00:12 INFO req {"user":42,"items":[{"id":1}]}"#;
        let rows = rows(line);
        let pieces: Vec<Piece> = rows.iter().map(|r| Piece { line: 0, range: r.range.clone() }).collect();
        // As a platform without `continues_text` copies: the rows a line apart.
        let apart: String = rows.iter().map(|r| &line[r.range.clone()]).collect::<Vec<_>>().join("\n");
        let u16: Vec<u16> = apart.encode_utf16().collect();
        for a in 0..u16.len() {
            for b in a + 1..=u16.len() {
                let t = String::from_utf16(&u16[a..b]).unwrap();
                let p = picked(&[line], &pieces, &t, Some(a as u32)).unwrap();
                assert!(line.contains(&p.text) && !p.text.contains('\n'), "{t:?} -> {:?}", p.text);
                assert_eq!(p.text, t.replace('\n', ""), "{t:?}");
            }
        }
        // "user" to the end of "items", over two rows.
        let from = apart.find("\"user\"").unwrap();
        let t = &apart[from..apart.find("\"items\"").unwrap() + 7];
        assert_eq!(picked(&[line], &pieces, t, Some(from as u32)).unwrap().text, r#""user":42,"items""#);
        // Select all: the stored line, whichever join the platform uses.
        assert_eq!(picked(&[line], &pieces, &apart, Some(0)).unwrap().text, line);
        assert_eq!(picked(&[line], &pieces, line, Some(0)).unwrap().text, line);
    }

    #[test]
    fn a_selection_over_two_stored_lines() {
        let lines = ["first {\"a\":1}", "  at x.y(Z.java:3)"];
        let mut pieces: Vec<Piece> = rows(lines[0]).into_iter().map(|r| Piece { line: 0, range: r.range }).collect();
        pieces.push(Piece { line: 1, range: 0..lines[1].len() });
        let all = lines.join("\n");
        let p = picked(&lines, &pieces, &all, Some(0)).unwrap();
        assert_eq!((p.from, p.to, p.text.as_str()), ((0, 0), (1, lines[1].len()), all.as_str()));
        // In the second line alone.
        let at = all.find("x.y").unwrap();
        let p = picked(&lines, &pieces, "x.y", Some(at as u32)).unwrap();
        assert_eq!((p.from, p.to), ((1, 5), (1, 8)));
    }
}
