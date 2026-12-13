//! Guard against new literal lengths, font weights, and hex colors in `log_nsh`
//! UI files outside `src/kit.rs` (ticket 11).
//!
//! Counted per `.rs` file under `src/` (skipping `kit.rs` and `#[cfg(test)]` /
//! `#[test]` items):
//! - `px(<number>)` where `<number>` is any numeric literal other than `0` or `1`
//! - `FontWeight(<number>)`
//! - 6-digit (`0xRRGGBB`) or 8-digit (`0xRRGGBBAA`) hex color literals
//!
//! Each file starts with today's count as its ceiling (`CEILINGS`). Unlisted
//! files have a ceiling of `0`, so files already at `0` (and new files) stay at
//! `0`. As token tickets migrate a file, lower or remove its entry in
//! `CEILINGS`.
//!
//! A line with genuinely bespoke geometry or a non-color hex ID can opt out
//! with `// token-ok: <reason>` (at least 3 characters explaining why).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Per-file literal ceilings (relative to `crates/log_nsh/src/`, using `/`).
/// Any file omitted here has ceiling `0`.
const CEILINGS: &[(&str, usize)] = &[
    ("bookmarks.rs", 58),
    ("bottom/dnd.rs", 19),
    ("bottom/view.rs", 51),
    ("commands/dock.rs", 118),
    ("commands/tab.rs", 122),
    ("devices/dock.rs", 60),
    ("devices/files.rs", 126),
    ("devices/settings.rs", 65),
    ("devices/tab.rs", 61),
    ("file.rs", 2),
    ("filter_hl.rs", 6),
    ("focus_pane.rs", 30),
    ("grid.rs", 33),
    ("history.rs", 21),
    ("inspector.rs", 22),
    ("layers.rs", 1),
    ("left_dock.rs", 34),
    ("lib.rs", 2),
    ("live/picker.rs", 69),
    ("live/ui.rs", 28),
    ("log_format_ui.rs", 154),
    ("palette_ui.rs", 51),
    ("picker_ui.rs", 114),
    ("right_dock.rs", 191),
    ("settings.rs", 114),
    ("space_ask.rs", 18),
    ("start.rs", 39),
    ("status_bar.rs", 40),
    ("tab_bar.rs", 16),
    ("terminal.rs", 86),
    ("theme_ui.rs", 41),
    ("title.rs", 18),
    ("view_bar.rs", 1),
    ("view_nav.rs", 4),
];

const INT_SUFFIXES: &[&str] = &[
    "u128", "i128", "usize", "isize", "u64", "i64", "u32", "i32", "u16", "i16", "u8", "i8",
];

const NUM_SUFFIXES: &[&str] = &[
    "f64", "f32", "u128", "i128", "usize", "isize", "u64", "i64", "u32", "i32", "u16", "i16", "u8",
    "i8",
];

#[derive(Debug, Clone, PartialEq, Eq)]
struct Hit {
    line: usize,
    token: String,
    snippet: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct OptOutError {
    line: usize,
    message: String,
    snippet: String,
}

#[derive(Debug, Default)]
struct FileScan {
    hits: Vec<Hit>,
    opt_out_errors: Vec<OptOutError>,
}

struct LineComment {
    line: usize,
    byte_offset: usize,
    body: String,
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Replaces comments, string literals, raw strings, and character literals with
/// ASCII spaces while keeping all `\n` bytes in place, and records `//` line
/// comments with their byte offsets.
fn scrub_comments_and_strings(src: &str) -> (String, Vec<LineComment>) {
    let bytes = src.as_bytes();
    let n = bytes.len();
    let mut out = bytes.to_vec();
    let mut comments = Vec::new();
    let mut line = 1usize;
    let mut i = 0usize;

    while i < n {
        let b = bytes[i];
        if b == b'\n' {
            line += 1;
            i += 1;
            continue;
        }

        // Line comment: `// ...` up to `\n`.
        if b == b'/' && i + 1 < n && bytes[i + 1] == b'/' {
            let start = i;
            let body_start = i + 2;
            i += 2;
            while i < n && bytes[i] != b'\n' {
                i += 1;
            }
            comments.push(LineComment {
                line,
                byte_offset: start,
                body: src[body_start..i].to_string(),
            });
            out[start..i].fill(b' ');
            continue;
        }

        // Nested block comment: `/* ... */`.
        if b == b'/' && i + 1 < n && bytes[i + 1] == b'*' {
            let mut depth = 1usize;
            out[i] = b' ';
            out[i + 1] = b' ';
            i += 2;
            while i < n && depth > 0 {
                if bytes[i] == b'\n' {
                    line += 1;
                    i += 1;
                } else if bytes[i] == b'/' && i + 1 < n && bytes[i + 1] == b'*' {
                    depth += 1;
                    out[i] = b' ';
                    out[i + 1] = b' ';
                    i += 2;
                } else if bytes[i] == b'*' && i + 1 < n && bytes[i + 1] == b'/' {
                    depth -= 1;
                    out[i] = b' ';
                    out[i + 1] = b' ';
                    i += 2;
                } else {
                    out[i] = b' ';
                    i += 1;
                }
            }
            continue;
        }

        // Raw string literal: `r#"..."#`, `br#"..."#`, `cr#"..."#`.
        if matches!(b, b'r' | b'b' | b'c') && (i == 0 || !is_ident_byte(bytes[i - 1])) {
            let mut r_pos = i;
            if matches!(bytes[r_pos], b'b' | b'c') && r_pos + 1 < n && bytes[r_pos + 1] == b'r' {
                r_pos += 1;
            }
            if bytes[r_pos] == b'r' {
                let mut k = r_pos + 1;
                let mut hashes = 0usize;
                while k < n && bytes[k] == b'#' {
                    hashes += 1;
                    k += 1;
                }
                if k < n && bytes[k] == b'"' {
                    out[i..=k].fill(b' ');
                    i = k + 1;
                    while i < n {
                        if bytes[i] == b'\n' {
                            line += 1;
                            i += 1;
                        } else if bytes[i] == b'"'
                            && i + 1 + hashes <= n
                            && bytes[i + 1..i + 1 + hashes].iter().all(|&h| h == b'#')
                        {
                            out[i..i + 1 + hashes].fill(b' ');
                            i += 1 + hashes;
                            break;
                        } else {
                            out[i] = b' ';
                            i += 1;
                        }
                    }
                    continue;
                }
            }
        }

        // Normal string literal: `"..."`.
        if b == b'"' {
            out[i] = b' ';
            i += 1;
            while i < n {
                if bytes[i] == b'\n' {
                    line += 1;
                    i += 1;
                } else if bytes[i] == b'\\' && i + 1 < n {
                    out[i] = b' ';
                    if bytes[i + 1] == b'\n' {
                        line += 1;
                    } else {
                        out[i + 1] = b' ';
                    }
                    i += 2;
                } else if bytes[i] == b'"' {
                    out[i] = b' ';
                    i += 1;
                    break;
                } else {
                    out[i] = b' ';
                    i += 1;
                }
            }
            continue;
        }

        // Character literal (`'x'`, `'\n'`, `'\''`) vs lifetime (`'a`, `'static`).
        if b == b'\'' {
            if i + 1 < n && bytes[i + 1] == b'\\' {
                let mut j = i + 2;
                while j < n && bytes[j] != b'\n' && bytes[j] != b'\'' {
                    if bytes[j] == b'\\' && j + 1 < n {
                        j += 2;
                    } else {
                        j += 1;
                    }
                }
                if j < n && bytes[j] == b'\'' {
                    out[i..=j].fill(b' ');
                    i = j + 1;
                    continue;
                }
            } else {
                let mut chars = src[i + 1..].chars();
                if let (Some(ch), Some('\'')) = (chars.next(), chars.next())
                    && ch != '\''
                    && ch != '\\'
                    && ch != '\n'
                {
                    let end = i + 1 + ch.len_utf8() + 1;
                    out[i..end].fill(b' ');
                    i = end;
                    continue;
                }
            }
        }

        i += 1;
    }

    let scrubbed = String::from_utf8(out).expect("ASCII space scrubbing preserves valid UTF-8");
    (scrubbed, comments)
}

fn is_test_attribute(attr_inner: &str) -> bool {
    let compact: String = attr_inner.chars().filter(|c| !c.is_whitespace()).collect();
    compact == "cfg(test)" || compact == "test" || compact.ends_with("::test")
}

/// Blanks out `#[cfg(test)]` and `#[test]` items in `scrubbed` (preserving
/// `\n`), returning the stripped code and a byte mask of stripped test spans.
fn strip_test_items(scrubbed: &str) -> (String, Vec<bool>) {
    let mut out = scrubbed.as_bytes().to_vec();
    let n = out.len();
    let mut in_test = vec![false; n];
    let mut i = 0usize;

    while i < n {
        if out[i] == b'#' {
            let mut k = i + 1;
            while k < n && out[k].is_ascii_whitespace() {
                k += 1;
            }
            if k < n && out[k] == b'[' {
                let inner_start = k + 1;
                let mut depth = 1usize;
                let mut m = inner_start;
                while m < n && depth > 0 {
                    if out[m] == b'[' {
                        depth += 1;
                    } else if out[m] == b']' {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    m += 1;
                }
                if m < n && depth == 0 {
                    let inner = std::str::from_utf8(&out[inner_start..m]).unwrap_or("");
                    if is_test_attribute(inner) {
                        let mut j = m + 1;
                        let mut brace = 0usize;
                        let mut paren = 0usize;
                        let mut bracket = 0usize;
                        let mut saw_brace = false;

                        while j < n {
                            match out[j] {
                                b'{' => {
                                    brace += 1;
                                    saw_brace = true;
                                    j += 1;
                                }
                                b'}' => {
                                    if !saw_brace && brace == 0 {
                                        break;
                                    }
                                    brace -= 1;
                                    j += 1;
                                    if saw_brace && brace == 0 {
                                        break;
                                    }
                                }
                                b'(' => {
                                    paren += 1;
                                    j += 1;
                                }
                                b')' => {
                                    paren = paren.saturating_sub(1);
                                    j += 1;
                                }
                                b'[' => {
                                    bracket += 1;
                                    j += 1;
                                }
                                b']' => {
                                    bracket = bracket.saturating_sub(1);
                                    j += 1;
                                }
                                b';' if !saw_brace && brace == 0 && paren == 0 && bracket == 0 => {
                                    j += 1;
                                    break;
                                }
                                _ => {
                                    j += 1;
                                }
                            }
                        }

                        for idx in i..j {
                            in_test[idx] = true;
                            if out[idx] != b'\n' {
                                out[idx] = b' ';
                            }
                        }
                        i = j;
                        continue;
                    }
                }
            }
        }
        i += 1;
    }

    let stripped = String::from_utf8(out).expect("ASCII space blanking preserves valid UTF-8");
    (stripped, in_test)
}

/// Checks whether a line comment contains `token-ok`.
/// Returns:
/// - `Ok(true)` if the comment carries a valid `token-ok: <reason>` (>= 3 chars)
/// - `Ok(false)` if the comment does not mention `token-ok`
/// - `Err(msg)` if `token-ok` is present without `: <reason>` (>= 3 chars)
fn check_token_ok(comment_body: &str) -> Result<bool, String> {
    const MARKER: &str = "token-ok";
    let bytes = comment_body.as_bytes();
    let mut search_from = 0usize;

    while let Some(rel) = comment_body[search_from..].find(MARKER) {
        let idx = search_from + rel;
        let before_ok = idx == 0 || {
            let b = bytes[idx - 1];
            !b.is_ascii_alphanumeric() && b != b'_' && b != b'-'
        };
        let after_idx = idx + MARKER.len();
        let after_ok = after_idx == bytes.len() || {
            let b = bytes[after_idx];
            !b.is_ascii_alphanumeric() && b != b'_' && b != b'-'
        };

        if before_ok && after_ok {
            let rest = &comment_body[after_idx..];
            let Some(after_colon) = rest.strip_prefix(':') else {
                return Err(
                    "opt-out marker must be `// token-ok: <reason>` (missing `: <reason>`)"
                        .to_string(),
                );
            };
            let reason = after_colon.trim();
            if reason.chars().count() < 3 {
                return Err(
                    "opt-out marker `// token-ok:` requires a reason of at least 3 characters"
                        .to_string(),
                );
            }
            return Ok(true);
        }

        search_from = after_idx;
    }

    Ok(false)
}

fn parse_number_literal(raw: &str) -> Option<f64> {
    let mut s = raw.trim();
    if s.is_empty() {
        return None;
    }
    for suf in NUM_SUFFIXES {
        if let Some(stem) = s.strip_suffix(suf)
            && stem
                .bytes()
                .last()
                .is_some_and(|b| b.is_ascii_digit() || b == b'.' || b == b'_')
        {
            s = stem;
            break;
        }
    }

    let (neg, digits_part) = if let Some(rest) = s.strip_prefix('-') {
        (true, rest.trim_start())
    } else if let Some(rest) = s.strip_prefix('+') {
        (false, rest.trim_start())
    } else {
        (false, s)
    };

    let mut has_digit = false;
    let mut dots = 0usize;
    let mut clean = String::with_capacity(digits_part.len());
    for ch in digits_part.chars() {
        if ch.is_ascii_digit() {
            has_digit = true;
            clean.push(ch);
        } else if ch == '.' {
            dots += 1;
            if dots > 1 {
                return None;
            }
            clean.push(ch);
        } else if ch == '_' {
            continue;
        } else {
            return None;
        }
    }

    if !has_digit {
        return None;
    }
    let val: f64 = clean.parse().ok()?;
    Some(if neg { -val } else { val })
}

fn matching_paren(line: &[u8], open_paren: usize) -> Option<usize> {
    debug_assert_eq!(line[open_paren], b'(');
    let mut depth = 1usize;
    let mut i = open_paren + 1;
    while i < line.len() {
        match line[i] {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn scan_code_line(code_line: &str, line_no: usize, orig_line: &str, hits: &mut Vec<Hit>) {
    let bytes = code_line.as_bytes();
    let n = bytes.len();
    let snippet = orig_line.trim().to_string();
    let mut i = 0usize;

    while i < n {
        // 1) `px(<number>)` other than 0 and 1 (excluding `.px(...)` method calls).
        if i + 2 <= n
            && &bytes[i..i + 2] == b"px"
            && (i == 0 || (!is_ident_byte(bytes[i - 1]) && bytes[i - 1] != b'.'))
            && (i + 2 == n || !is_ident_byte(bytes[i + 2]))
        {
            let mut p = i + 2;
            while p < n && (bytes[p] == b' ' || bytes[p] == b'\t') {
                p += 1;
            }
            if p < n
                && bytes[p] == b'('
                && let Some(close) = matching_paren(bytes, p)
            {
                let arg = &code_line[p + 1..close];
                if let Some(v) = parse_number_literal(arg)
                    && v != 0.0
                    && v != 1.0
                {
                    hits.push(Hit {
                        line: line_no,
                        token: format!("px({})", arg.trim()),
                        snippet: snippet.clone(),
                    });
                }
            }
            i += 2;
            continue;
        }

        // 2) `FontWeight(<number>)`.
        const FW: &[u8] = b"FontWeight";
        if i + FW.len() <= n
            && &bytes[i..i + FW.len()] == FW
            && (i == 0 || !is_ident_byte(bytes[i - 1]))
            && (i + FW.len() == n || !is_ident_byte(bytes[i + FW.len()]))
        {
            let mut p = i + FW.len();
            while p < n && (bytes[p] == b' ' || bytes[p] == b'\t') {
                p += 1;
            }
            if p < n
                && bytes[p] == b'('
                && let Some(close) = matching_paren(bytes, p)
            {
                let arg = &code_line[p + 1..close];
                if parse_number_literal(arg).is_some() {
                    hits.push(Hit {
                        line: line_no,
                        token: format!("FontWeight({})", arg.trim()),
                        snippet: snippet.clone(),
                    });
                }
            }
            i += FW.len();
            continue;
        }

        // 3) `0xRRGGBB` (6 hex digits) or `0xRRGGBBAA` (8 hex digits).
        if i + 2 < n
            && bytes[i] == b'0'
            && matches!(bytes[i + 1], b'x' | b'X')
            && (i == 0 || (!is_ident_byte(bytes[i - 1]) && bytes[i - 1] != b'.'))
        {
            let mut j = i + 2;
            let mut hex_digits = 0usize;
            while j < n && (bytes[j].is_ascii_hexdigit() || bytes[j] == b'_') {
                if bytes[j].is_ascii_hexdigit() {
                    hex_digits += 1;
                }
                j += 1;
            }
            let suffix_start = j;
            while j < n && is_ident_byte(bytes[j]) {
                j += 1;
            }
            let suffix = &code_line[suffix_start..j];
            let valid_suffix = suffix.is_empty() || INT_SUFFIXES.contains(&suffix);
            if valid_suffix && (hex_digits == 6 || hex_digits == 8) {
                hits.push(Hit {
                    line: line_no,
                    token: code_line[i..j].to_string(),
                    snippet: snippet.clone(),
                });
            }
            i = j.max(i + 2);
            continue;
        }

        i += 1;
    }
}

fn scan_source(src: &str) -> FileScan {
    let (scrubbed, comments) = scrub_comments_and_strings(src);
    let (stripped, in_test) = strip_test_items(&scrubbed);

    let orig_lines: Vec<&str> = src.split('\n').collect();
    let code_lines: Vec<&str> = stripped.split('\n').collect();
    assert_eq!(orig_lines.len(), code_lines.len());

    let mut opted_out_lines = BTreeSet::new();
    let mut scan = FileScan::default();

    for c in comments {
        if c.byte_offset < in_test.len() && in_test[c.byte_offset] {
            continue;
        }
        let orig = orig_lines.get(c.line - 1).copied().unwrap_or("").trim();
        match check_token_ok(&c.body) {
            Ok(true) => {
                opted_out_lines.insert(c.line);
            }
            Ok(false) => {}
            Err(message) => {
                scan.opt_out_errors.push(OptOutError {
                    line: c.line,
                    message,
                    snippet: orig.to_string(),
                });
            }
        }
    }

    for (idx, code_line) in code_lines.iter().enumerate() {
        let line_no = idx + 1;
        if opted_out_lines.contains(&line_no) {
            continue;
        }
        scan_code_line(code_line, line_no, orig_lines[idx], &mut scan.hits);
    }

    scan
}

fn collect_rs_files(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", dir.display()))
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();

    for path in entries {
        if path.is_dir() {
            collect_rs_files(root, &path, out);
        } else if path.extension().and_then(|s| s.to_str()) == Some("rs") {
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if rel != "kit.rs" {
                out.push((rel, path));
            }
        }
    }
}

#[test]
fn ui_literals_stay_within_per_file_ratchet() {
    let src_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    collect_rs_files(&src_dir, &src_dir, &mut files);
    files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut ceiling_map = BTreeMap::new();
    for &(rel, max) in CEILINGS {
        assert!(
            rel != "kit.rs",
            "kit.rs owns the design tokens and must not appear in CEILINGS"
        );
        assert!(
            ceiling_map.insert(rel, max).is_none(),
            "duplicate file in CEILINGS: {rel}"
        );
    }

    let known_files: BTreeSet<&str> = files.iter().map(|(rel, _)| rel.as_str()).collect();
    for &rel in ceiling_map.keys() {
        assert!(
            known_files.contains(rel),
            "CEILINGS lists `{rel}`, which does not exist under crates/log_nsh/src/"
        );
    }

    let mut failures = Vec::new();

    for (rel, path) in &files {
        let content = std::fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
        let scan = scan_source(&content);

        for err in &scan.opt_out_errors {
            failures.push(format!(
                "src/{rel}:{}: {} — `{}`",
                err.line, err.message, err.snippet
            ));
        }

        let actual = scan.hits.len();
        let ceiling = ceiling_map.get(rel.as_str()).copied().unwrap_or(0);
        if actual > ceiling {
            let mut block = format!(
                "src/{rel}: {actual} UI literals exceed ceiling {ceiling} (actual {actual} > ceiling {ceiling}):"
            );
            for hit in &scan.hits {
                block.push_str(&format!(
                    "\n  src/{rel}:{}: `{}` in `{}`",
                    hit.line, hit.token, hit.snippet
                ));
            }
            failures.push(block);
        }
    }

    assert!(
        failures.is_empty(),
        "UI literal ratchet failed (use tokens from `kit.rs`, or `// token-ok: <reason>` for bespoke values):\n\n{}",
        failures.join("\n\n")
    );
}

#[test]
fn detects_px_font_weight_and_hex_colors_while_allowing_0_and_1() {
    let sample = r#"
        fn build() {
            let _ok = view()
                .min_w(px(0.0))
                .min_h(px(0))
                .border_b(px(1.0))
                .border_t(px(1))
                .h(px(size::BAR_H))
                .px(px(sp::MD));
            let _mask = 0xFF & 0x08 & 0xffff;
            let _str_ignored = "px(12.0) FontWeight(600) 0xFFC98A";
            /* px(24.0) /* FontWeight(700) */ 0x112233 */
            let _bad = view()
                .px(px(12.0))
                .mb(px(-1.0))
                .font_weight(FontWeight(600))
                .bg(rgb(0xFFC98A))
                .border_color(rgba(0x11223344));
        }
    "#;

    let scan = scan_source(sample);
    assert!(scan.opt_out_errors.is_empty(), "{:?}", scan.opt_out_errors);
    let tokens: Vec<&str> = scan.hits.iter().map(|h| h.token.as_str()).collect();
    assert_eq!(
        tokens,
        vec![
            "px(12.0)",
            "px(-1.0)",
            "FontWeight(600)",
            "0xFFC98A",
            "0x11223344",
        ]
    );
}

#[test]
fn token_ok_with_reason_exempts_line_and_bare_token_ok_is_rejected() {
    let valid = r#"
        fn row() {
            let _exempt = view().h(px(19.0)).bg(rgb(0xFFC98A)); // token-ok: bespoke geometry
            let _counted = view().h(px(26.0));
        }
    "#;
    let scan = scan_source(valid);
    assert!(scan.opt_out_errors.is_empty(), "{:?}", scan.opt_out_errors);
    assert_eq!(scan.hits.len(), 1);
    assert_eq!(scan.hits[0].token, "px(26.0)");

    for bad_comment in [
        "let _x = px(12.0); // token-ok",
        "let _x = px(12.0); // token-ok:",
        "let _x = px(12.0); // token-ok:   ",
        "let _x = px(12.0); // token-ok: xy",
    ] {
        let scan = scan_source(bad_comment);
        assert_eq!(
            scan.opt_out_errors.len(),
            1,
            "expected opt-out error for `{bad_comment}`, got {:?}",
            scan
        );
    }
}

#[test]
fn cfg_test_modules_and_items_are_ignored() {
    let sample = r#"
        #[cfg(test)]
        use crate::something::only_for_tests;

        pub fn prod_view() {
            let _ = px(14.0);
        }

        #[cfg(test)]
        fn test_helper() -> u32 {
            0xAABBCC
        }

        #[test]
        fn standalone_test() {
            let _ = (px(30.0), FontWeight(700), 0x123456);
        }

        #[cfg(test)]
        mod tests {
            #[test]
            fn inside_mod() {
                let _ = (px(12.0), FontWeight(600), 0xFFC98A);
            }
        }
    "#;

    let scan = scan_source(sample);
    assert!(scan.opt_out_errors.is_empty());
    let tokens: Vec<&str> = scan.hits.iter().map(|h| h.token.as_str()).collect();
    assert_eq!(tokens, vec!["px(14.0)"]);
}
