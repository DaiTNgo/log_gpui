//! Themes in Zed's JSON format (schema `v0.2.0`), read into the color tokens
//! of log_nsh.
//!
//! A Theme gives every color token of the app a value. "log_nsh Light" is
//! written here as [`LOG_NSH_LIGHT`] (the colors the app had before themes);
//! the others come from Zed theme files: the bundled ones (One, Ayu,
//! Gruvbox, under MIT, see `assets/themes/LICENSES`) and the user's.
//!
//! The mapping keeps what the colors mean: red only for errors, amber only
//! for warnings, the accent only for what can be pressed or is chosen. So a
//! Syntax Color whose hue is near the error, warning or accent hue is not
//! taken from the theme's `syntax` as is: the next candidate is (see
//! [`pick_hue`]).

use crate::color_math::{contrast_ratio, hue_of, mix};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The name of the default theme.
pub const DEFAULT_THEME: &str = "log_nsh Light";

/// Calls `$m! { NAME = 0xRRGGBB, ... }` with every single color token of the
/// app and its "log_nsh Light" value, so the UI crate can declare one
/// runtime token per name without repeating the list. `BACKDROP*` are
/// `0xRRGGBBAA`; every other value is `0xRRGGBB`.
#[macro_export]
macro_rules! for_each_color_token {
    ($m:ident) => {
        $m! {
            // grounds and lines
            BG = 0xFFFFFF, CHROME = 0xEEF0F4, DOCK = 0xF7F8FA, SUNK = 0xFAFBFC, CONSOLE = 0xFCFCFD, WELL = 0xE6E9EE,
            LINE = 0xDFE3EA, LINE_SOFT = 0xEBEEF2, LINE_FAINT = 0xEEF0F3, CELL_LINE = 0xE6E9EE, SEP = 0xD5D9E0,
            CONTROL_EDGE = 0xB4BECC, TRACK_OFF = 0xC9D0DB, BACKDROP = 0x1F24301A, BACKDROP_STRONG = 0x1F243033,
            SCROLL_THUMB = 0x4B5563,
            // text
            FG = 0x1F2430, FG2 = 0x3A4250, MUTED = 0x5B6474, HINT = 0x6E7787, FAINT = 0x6B7484, GHOST = 0xA3ABB8,
            // the accent
            ACCENT = 0x1D5BD6, ACCENT_HOVER = 0x174BB0, ACCENT_LIFT = 0x2F6BE0, ACCENT_LIFT_EDGE = 0x4A7FE6,
            ACCENT_TEXT = 0x1D4FB0, ACCENT_SOFT = 0xDCE5F6, ACCENT_BORDER = 0xC9D3E4, ACCENT_RING = 0x9DB8F0,
            ACCENT_ROW = 0xE1EAFB, ACCENT_WASH = 0xF3F7FE, ACCENT_WASH_EDGE = 0xC9D7F2, ACCENT_OFF = 0xA9BCE3,
            FIND = 0xFFE27A, FIND_CURRENT = 0xFFC233, PLACEHOLDER = 0x7A4FD6, KEPT = 0x6F95E6,
            HOVER = 0xE8EBF0, ROW_HOVER = 0xF5F7FA, SELECTED = 0xEEF3FC, RULER = 0xFAFBFC, RULER_MATCH = 0x1D5BD6,
            // errors, warnings, success
            ERROR = 0xC2362F, ERROR_SOFT = 0xFBEAEA, ERROR_EDGE = 0xE7B4AF,
            WARN_TEXT = 0x9A5B00, WARN = 0xE09A3A, WARN_DOT = 0xD98A1E, WARN_SOFT = 0xFFF6E5, WARN_EDGE = 0xF1D9A8,
            WARN_INK = 0x5C3A00,
            OK_TEXT = 0x1F7A4D, OK_DOT = 0x1F9D5C, OK_SOFT = 0xE6F4EC, OK_SOFT_HOVER = 0xD3ECDD, OK_EDGE = 0x9FD0B4,
            // log levels
            LV_ERROR = 0xC2362F, LV_WARN = 0x9A5B00, LV_INFO = 0x3A4250, LV_DEBUG = 0x6E7787,
            // Syntax Color
            SYN_TEXT = 0x1F2430, SYN_TIME = 0x5B6474, SYN_KEY = 0x55657A, SYN_NUMBER = 0x0E7490,
            SYN_STRING = 0x1F7A4D, SYN_IDENT = 0x7A3EB1, SYN_MODULE = 0x1D4FB0, SYN_STACK = 0x6E7787,
            SYN_CAUSED = 0xC2362F, SOURCE = 0x7A3EB1,
        }
    };
}

macro_rules! def_tokens {
    ($($name:ident = $v:expr),* $(,)?) => {
        /// A value for every color token of the app.
        #[allow(non_snake_case)]
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub struct Tokens {
            $(pub $name: u32,)*
            /// The 16 ANSI colors of the Terminal: black, red, green, yellow,
            /// blue, magenta, cyan, white, then the bright ones.
            pub ANSI: [u32; 16],
            /// The same 16 as the ground of a cell.
            pub ANSI_BG: [u32; 16],
            /// The ground and the text of each field in the Log Format editor.
            pub FIELD_BG: [u32; 7],
            pub FIELD_FG: [u32; 7],
            /// A dark theme (the Highlight Palette uses its dark tone).
            pub dark: bool,
        }

        /// "log_nsh Light": the colors of the app before themes, unchanged.
        pub const LOG_NSH_LIGHT: Tokens = Tokens {
            $($name: $v,)*
            ANSI: [
                0x1F2430, 0xC2362F, 0x1F7A4D, 0x9A5B00, 0x1D5BD6, 0x9C2F8F, 0x0E7490, 0x5B6474,
                0x6B7484, 0xD12F2F, 0x15803D, 0xA16207, 0x2563EB, 0xA21CAF, 0x0F766E, 0x3A4250,
            ],
            ANSI_BG: [
                0x1F2430, 0xF6DEDC, 0xDAEBE2, 0xF1E6D4, 0xDCE5F6, 0xF0DCEC, 0xD6E9EE, 0xE8EBF0,
                0x5B6474, 0xF8DCDC, 0xD8EDDF, 0xF3E9D6, 0xDEE8FC, 0xF2DAF5, 0xD6EAE8, 0xF5F7FA,
            ],
            FIELD_BG: [0xDCE5F6, 0xDDF0F4, 0xD8F0E0, 0xEADCF7, 0xF5E1F1, 0xE3EEF0, 0xECF3DE],
            FIELD_FG: [0x1D4FB0, 0x0E7490, 0x1F7A4D, 0x7A3EB1, 0x9C2F8F, 0x2F6F7A, 0x3F6212],
            dark: false,
        };
    };
}
for_each_color_token!(def_tokens);

// ----- reading a Zed theme file ----------------------------------------------

/// One theme of a Zed theme file, as written (keys not yet mapped).
#[derive(Debug, Clone)]
struct ZedTheme {
    pub(crate) name: String,
    dark: bool,
    style: Map<String, Value>,
}

/// The themes of one Zed theme file (`{ name, author, themes: [...] }`).
fn parse_file(json: &str) -> Result<Vec<ZedTheme>, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| format!("not valid JSON: {e}"))?;
    let themes = v.get("themes").and_then(Value::as_array).ok_or("no \"themes\" list")?;
    let mut out = Vec::new();
    for (i, t) in themes.iter().enumerate() {
        let name = t.get("name").and_then(Value::as_str).ok_or(format!("theme {} has no \"name\"", i + 1))?;
        let dark = match t.get("appearance").and_then(Value::as_str) {
            Some("dark") => true,
            Some("light") => false,
            _ => return Err(format!("\"{name}\": \"appearance\" is not \"light\" or \"dark\"")),
        };
        let style = t.get("style").and_then(Value::as_object).cloned().ok_or(format!("\"{name}\" has no \"style\""))?;
        out.push(ZedTheme { name: name.to_string(), dark, style });
    }
    if out.is_empty() {
        return Err("the \"themes\" list is empty".into());
    }
    Ok(out)
}

/// `#RRGGBB` or `#RRGGBBAA` (also `#RGB`): the color and its alpha (0..=255).
fn parse_color(s: &str) -> Option<(u32, u8)> {
    let h = s.trim().strip_prefix('#')?;
    if !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    match h.len() {
        3 => {
            let v = u32::from_str_radix(h, 16).ok()?;
            let ch = |s: u32| ((v >> s) & 0xF) * 0x11;
            Some(((ch(8) << 16) | (ch(4) << 8) | ch(0), 0xFF))
        }
        6 => Some((u32::from_str_radix(h, 16).ok()?, 0xFF)),
        8 => {
            let v = u32::from_str_radix(h, 16).ok()?;
            Some((v >> 8, (v & 0xFF) as u8))
        }
        _ => None,
    }
}

impl ZedTheme {
    fn raw(&self, key: &str) -> Option<(u32, u8)> {
        let v = match key.strip_prefix("syntax.") {
            Some(s) => self.style.get("syntax")?.get(s)?.get("color")?,
            None => self.style.get(key)?,
        };
        parse_color(v.as_str()?)
    }

    /// The color of `key` laid over `ground` (so a `#RRGGBBAA` gives a
    /// solid color), none when the key is missing, `null` or fully clear.
    fn on(&self, key: &str, ground: u32) -> Option<u32> {
        let (c, a) = self.raw(key)?;
        (a > 0).then(|| if a == 0xFF { c } else { mix(c, ground, a as f32 / 255.0) })
    }

    fn selection(&self, ground: u32) -> Option<u32> {
        let p = self.style.get("players")?.as_array()?.first()?;
        let (c, a) = parse_color(p.get("selection")?.as_str()?)?;
        Some(mix(c, ground, a as f32 / 255.0))
    }
}

// ----- mapping a Zed theme to the tokens -------------------------------------

/// The theme a theme missing keys takes them from: "log_nsh Light" for a
/// light theme, One Dark for a dark one.
fn base_for(dark: bool) -> &'static Tokens {
    static ONE_DARK: OnceLock<Tokens> = OnceLock::new();
    if !dark {
        return &LOG_NSH_LIGHT;
    }
    ONE_DARK.get_or_init(|| {
        let t = bundled_zed().into_iter().find(|t| t.name == "One Dark").expect("One Dark is bundled");
        map(&t, &LOG_NSH_LIGHT)
    })
}

/// How saturated a color is (0 for a grey), as HSV's S.
fn saturation(c: u32) -> f32 {
    let ch = |s: u32| ((c >> s) & 0xFF) as f32;
    let (max, min) = (ch(16).max(ch(8)).max(ch(0)), ch(16).min(ch(8)).min(ch(0)));
    if max == 0.0 { 0.0 } else { (max - min) / max }
}

fn hue_near(a: u32, b: u32, within: f32) -> bool {
    if saturation(a) < 0.25 || saturation(b) < 0.25 {
        return false;
    }
    let d = (hue_of(a) - hue_of(b)).abs() % 360.0;
    d.min(360.0 - d) < within
}

/// The first candidate that reads on `bg` (3:1) and whose hue is not near
/// any of `avoid`; `fallback` when none is.
fn pick_hue(candidates: &[Option<u32>], avoid: &[u32], bg: u32, fallback: u32) -> u32 {
    candidates
        .iter()
        .flatten()
        .copied()
        .find(|&c| contrast_ratio(c, bg) >= 3.0 && !avoid.iter().any(|&a| hue_near(c, a, 25.0)))
        .unwrap_or(fallback)
}

const ANSI_KEYS: [&str; 8] = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"];

/// `t` as the app's tokens; keys it does not set come from `base`. Text a
/// theme draws too faint on its grounds is made to read (see [`readable`]).
fn map(t: &ZedTheme, base: &Tokens) -> Tokens {
    let mut k = map_raw(t, base);
    readable(&mut k);
    k
}

/// `c` moved toward `to` just as far as it takes to reach `min` contrast on
/// every one of `grounds` (all the way to `to` if it never does).
fn lift(c: u32, grounds: &[u32], min: f32, to: u32) -> u32 {
    (0..=20)
        .map(|i| mix(c, to, 1.0 - i as f32 * 0.05))
        .find(|&x| grounds.iter().all(|&g| contrast_ratio(x, g) >= min))
        .unwrap_or(to)
}

/// How far apart two colors look, hue included (0 to 441, the distance in RGB): a contrast
/// ratio sees only lightness, and a blue tint on a gray ground has none to show.
fn apart(a: u32, b: u32) -> f32 {
    let d = |s: u32| ((a >> s) & 0xFF) as f32 - ((b >> s) & 0xFF) as f32;
    (d(16) * d(16) + d(8) * d(8) + d(0) * d(0)).sqrt()
}

/// `c` moved toward `to`, as far as it takes to be `min` [`apart`] from every one of `grounds`
/// (at most halfway).
fn push_apart(c: u32, grounds: &[u32], min: f32, to: u32) -> u32 {
    (0..=20).map(|i| mix(c, to, 1.0 - i as f32 * 0.025)).find(|&x| grounds.iter().all(|&g| apart(x, g) >= min)).unwrap_or_else(|| mix(c, to, 0.5))
}

/// How far the grounds that show a state keep from the grounds they are painted on ([`apart`]):
/// the soft and the selection tints from the page, the docks, the bars and the well; the selected
/// row of a list, and its hover, from the page.
const SOFT_APART: f32 = 12.0;
const ROW_APART: f32 = 12.0;
const SELECTED_APART: f32 = 12.0;
const ROW_HOVER_APART: f32 = 10.0;

/// Text the app draws on a ground gets 4.5:1 there (hints and marks 3:1):
/// many themes' red, yellow, green and accent are made for a dot or a
/// squiggle, not for words. Each color keeps its hue as far as it can — it
/// moves toward the text color only as far as it must. A ground that text
/// is written on (a search hit) moves toward the page instead.
fn readable(k: &mut Tokens) {
    let (bg, chrome) = (k.BG, k.CHROME);
    // The page's own text first: the others move toward it.
    let ink = if crate::color_math::relative_luminance(bg) > 0.4 { 0x000000 } else { 0xFFFFFF };
    k.FG = lift(k.FG, &[bg, chrome, k.DOCK, k.SUNK], 7.0, ink);
    let fg = k.FG;
    // The grounds of a state (selected, on, hovered) show on every ground they sit on.
    let (grounds, accent) = ([bg, k.DOCK, chrome, k.WELL], k.ACCENT);
    k.ACCENT_SOFT = push_apart(k.ACCENT_SOFT, &grounds, SOFT_APART, accent);
    k.ACCENT_ROW = push_apart(k.ACCENT_ROW, &grounds, ROW_APART, accent);
    k.SELECTED = push_apart(k.SELECTED, &[bg], SELECTED_APART, accent);
    k.ROW_HOVER = push_apart(k.ROW_HOVER, &[bg], ROW_HOVER_APART, fg);
    let pages = [bg, chrome, k.DOCK, k.SUNK, k.HOVER];
    for c in [&mut k.FG2, &mut k.MUTED, &mut k.LV_INFO, &mut k.SYN_TIME] {
        *c = lift(*c, &pages, 4.5, fg);
    }
    for c in [&mut k.HINT, &mut k.FAINT, &mut k.LV_DEBUG, &mut k.SYN_STACK] {
        *c = lift(*c, &pages, 3.0, fg);
    }
    // The accent: words and icons on the page, and the page's color on a
    // filled accent button (the same pair).
    k.ACCENT = lift(k.ACCENT, &[bg], 4.5, fg);
    k.ACCENT_TEXT = lift(k.ACCENT_TEXT, &[bg, k.ACCENT_SOFT, k.ACCENT_ROW, k.SELECTED], 4.5, fg);
    k.RULER_MATCH = k.ACCENT;
    k.SYN_MODULE = lift(k.SYN_MODULE, &[bg], 4.5, fg);
    k.ERROR = lift(k.ERROR, &[bg, k.ERROR_SOFT], 4.5, fg);
    k.LV_ERROR = lift(k.LV_ERROR, &[bg, k.ACCENT_ROW], 4.5, fg);
    k.SYN_CAUSED = lift(k.SYN_CAUSED, &[bg], 4.5, fg);
    k.WARN_TEXT = lift(k.WARN_TEXT, &[bg, k.WARN_SOFT], 4.5, fg);
    k.LV_WARN = lift(k.LV_WARN, &[bg, k.ACCENT_ROW], 4.5, fg);
    k.WARN_INK = lift(k.WARN_INK, &[k.WARN_SOFT, k.WARN], 4.5, fg);
    k.OK_TEXT = lift(k.OK_TEXT, &[bg, k.OK_SOFT], 4.5, fg);
    for c in [&mut k.SYN_KEY, &mut k.SYN_NUMBER, &mut k.SYN_STRING, &mut k.SYN_IDENT, &mut k.SOURCE, &mut k.PLACEHOLDER] {
        *c = lift(*c, &[bg, k.ACCENT_ROW], 4.5, fg);
    }
    for c in k.FIELD_FG.iter_mut() {
        *c = lift(*c, &[bg], 4.5, fg);
    }
    // Grounds text is written on: toward the page until the text reads.
    for g in [&mut k.FIND, &mut k.FIND_CURRENT, &mut k.ACCENT_ROW, &mut k.SELECTED, &mut k.HOVER] {
        *g = lift(*g, &[fg], 4.5, bg);
    }
}

/// The tokens of a Zed theme. A key the theme lacks takes `base`'s value;
/// a token Zed has no key for is worked out from the theme's own colors.
fn map_raw(t: &ZedTheme, base: &Tokens) -> Tokens {
    let b = base;
    let bg = t.on("editor.background", 0).or(t.on("background", 0)).unwrap_or(b.BG);
    let on = |k: &str| t.on(k, bg);
    let fg = on("text").unwrap_or(b.FG);
    let accent = on("text.accent").or(on("border.focused")).unwrap_or(b.ACCENT);
    let line = on("border").unwrap_or(b.LINE);
    let line_soft = on("border.variant").unwrap_or(b.LINE_SOFT);
    let hint = on("text.placeholder").unwrap_or(b.HINT);
    let muted = on("text.muted").unwrap_or(b.MUTED);
    let editor_fg = on("editor.foreground").filter(|&c| c != fg);
    let error = on("error").unwrap_or(b.ERROR);
    let warn = on("warning").unwrap_or(b.WARN);
    let ok = on("success").unwrap_or(b.OK_TEXT);
    let toward = |c: u32, keep: f32| mix(c, bg, keep);

    let mut ansi = b.ANSI;
    for (i, k) in ANSI_KEYS.iter().enumerate() {
        if let Some(c) = on(&format!("terminal.ansi.{k}")) {
            ansi[i] = c;
        }
        if let Some(c) = on(&format!("terminal.ansi.bright_{k}")) {
            ansi[i + 8] = c;
        }
    }
    let mut ansi_bg = [0; 16];
    for i in 0..16 {
        ansi_bg[i] = if matches!(i, 0 | 7 | 8 | 15) && !t.dark || matches!(i, 0 | 8) { ansi[i] } else { mix(ansi[i], bg, 0.18) };
    }

    // Syntax Colors keep off the error, the warning and the accent hues.
    let syn = |k: &str| on(&format!("syntax.{k}"));
    let avoid = [error, warn];
    let avoid_accent = [error, warn, accent];
    let syn_key = pick_hue(&[syn("comment.doc"), syn("comment")], &avoid_accent, bg, muted);
    let syn_number = pick_hue(&[syn("number"), syn("type"), syn("constant"), Some(ansi[6])], &avoid, bg, b.SYN_NUMBER);
    let syn_string = pick_hue(&[syn("string"), Some(ansi[2])], &avoid, bg, b.SYN_STRING);
    let syn_ident = pick_hue(&[syn("function"), syn("keyword"), syn("constructor"), Some(ansi[5])], &avoid_accent, bg, b.SYN_IDENT);
    let placeholder = pick_hue(&[syn("keyword"), syn("preproc"), Some(ansi[5])], &avoid_accent, bg, b.PLACEHOLDER);
    let fg2 = editor_fg.unwrap_or_else(|| mix(fg, bg, 0.88));
    let sunk = on("editor.gutter.background").filter(|&c| c != bg).unwrap_or_else(|| mix(fg, bg, 0.025));
    let field_fg = [accent, syn_number, syn_string, syn_ident, ansi[5], ansi[6], ansi[2]];
    let backdrop = if t.dark { 0x000000 } else { fg };
    let (dim, strong) = if t.dark { (0x66, 0x99) } else { (0x1A, 0x33) };

    Tokens {
        BG: bg,
        CHROME: on("title_bar.background").or(on("tab_bar.background")).unwrap_or(b.CHROME),
        DOCK: on("panel.background").unwrap_or(b.DOCK),
        SUNK: sunk,
        // The ground around the Bottom View's island: the window's own, a step off the panels when it is theirs.
        WELL: on("background").filter(|&c| c != bg && Some(c) != on("panel.background")).unwrap_or_else(|| mix(fg, on("panel.background").unwrap_or(bg), 0.07)),
        CONSOLE: on("terminal.background").unwrap_or(bg),
        LINE: line,
        LINE_SOFT: line_soft,
        LINE_FAINT: mix(line_soft, bg, 0.7),
        CELL_LINE: mix(line, bg, 0.75),
        SEP: mix(line, fg, 0.9),
        CONTROL_EDGE: mix(fg, bg, 0.32),
        TRACK_OFF: mix(fg, bg, 0.22),
        BACKDROP: (backdrop << 8) | dim,
        BACKDROP_STRONG: (backdrop << 8) | strong,
        SCROLL_THUMB: t.raw("scrollbar.thumb.background").map_or_else(|| mix(fg, bg, 0.7), |(c, _)| c),
        FG: fg,
        FG2: fg2,
        MUTED: muted,
        HINT: hint,
        FAINT: hint,
        GHOST: on("text.disabled").filter(|&c| c != hint).unwrap_or_else(|| mix(hint, bg, 0.6)),
        ACCENT: accent,
        ACCENT_HOVER: mix(accent, fg, 0.8),
        ACCENT_LIFT: toward(accent, 0.9),
        ACCENT_LIFT_EDGE: toward(accent, 0.78),
        ACCENT_TEXT: accent,
        ACCENT_SOFT: toward(accent, 0.15),
        ACCENT_BORDER: mix(accent, line, 0.15),
        ACCENT_RING: on("border.focused").unwrap_or_else(|| toward(accent, 0.45)),
        ACCENT_ROW: t.selection(bg).unwrap_or_else(|| toward(accent, 0.13)),
        ACCENT_WASH: toward(accent, 0.05),
        ACCENT_WASH_EDGE: toward(accent, 0.22),
        ACCENT_OFF: toward(accent, 0.4),
        FIND: on("search.match_background").unwrap_or(b.FIND),
        FIND_CURRENT: on("search.active_match_background").unwrap_or(b.FIND_CURRENT),
        PLACEHOLDER: placeholder,
        KEPT: toward(accent, 0.65),
        HOVER: on("element.hover").unwrap_or(b.HOVER),
        ROW_HOVER: mix(fg, bg, 0.04),
        SELECTED: toward(accent, 0.07),
        RULER: sunk,
        RULER_MATCH: accent,
        ERROR: error,
        ERROR_SOFT: on("error.background").unwrap_or_else(|| toward(error, 0.1)),
        ERROR_EDGE: on("error.border").unwrap_or_else(|| toward(error, 0.35)),
        WARN_TEXT: warn,
        WARN: warn,
        WARN_DOT: warn,
        WARN_SOFT: on("warning.background").unwrap_or_else(|| toward(warn, 0.1)),
        WARN_EDGE: on("warning.border").unwrap_or_else(|| toward(warn, 0.35)),
        WARN_INK: mix(warn, fg, 0.45),
        OK_TEXT: ok,
        OK_DOT: ok,
        OK_SOFT: on("success.background").unwrap_or_else(|| toward(ok, 0.1)),
        OK_SOFT_HOVER: mix(ok, on("success.background").unwrap_or_else(|| toward(ok, 0.1)), 0.12),
        OK_EDGE: on("success.border").unwrap_or_else(|| toward(ok, 0.4)),
        LV_ERROR: error,
        LV_WARN: warn,
        LV_INFO: fg2,
        LV_DEBUG: hint,
        SYN_TEXT: fg,
        SYN_TIME: muted,
        SYN_KEY: syn_key,
        SYN_NUMBER: syn_number,
        SYN_STRING: syn_string,
        SYN_IDENT: syn_ident,
        SYN_MODULE: accent,
        SYN_STACK: hint,
        SYN_CAUSED: error,
        SOURCE: syn_ident,
        ANSI: ansi,
        ANSI_BG: ansi_bg,
        FIELD_BG: field_fg.map(|c| toward(c, 0.15)),
        FIELD_FG: field_fg,
        dark: t.dark,
    }
}

// ----- the themes on offer ---------------------------------------------------

const BUNDLED: [(&str, &str); 3] = [
    ("one.json", include_str!("../assets/themes/one.json")),
    ("ayu.json", include_str!("../assets/themes/ayu.json")),
    ("gruvbox.json", include_str!("../assets/themes/gruvbox.json")),
];

/// The license notices of the bundled Zed themes.
#[cfg(test)]
const BUNDLED_LICENSES: &str = include_str!("../assets/themes/LICENSES");

fn bundled_zed() -> Vec<ZedTheme> {
    BUNDLED.iter().flat_map(|(_, json)| parse_file(json).expect("bundled theme parses")).collect()
}

/// Where a theme comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThemeSource {
    BuiltIn,
    File(PathBuf),
}

/// A theme the user can choose.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeEntry {
    pub name: String,
    pub dark: bool,
    pub source: ThemeSource,
    pub tokens: Tokens,
}

/// Every theme on offer, with what went wrong reading the user's files.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Catalog {
    /// Built-in ones first ("log_nsh Light" first of all), then the user's by file name.
    pub themes: Vec<ThemeEntry>,
    /// `(file name, why)` of each user file that could not be read.
    pub errors: Vec<(String, String)>,
    /// `(theme name, file name)` of each user theme a built-in one of the same name hides.
    pub shadowed: Vec<(String, String)>,
}

impl Catalog {
    /// The built-in themes, and the `.json` files of `user_dir` (when given).
    pub fn load(user_dir: Option<&Path>) -> Catalog {
        let mut c = Catalog::default();
        c.themes.push(ThemeEntry { name: DEFAULT_THEME.into(), dark: false, source: ThemeSource::BuiltIn, tokens: LOG_NSH_LIGHT });
        for t in bundled_zed() {
            let tokens = map(&t, base_for(t.dark));
            c.themes.push(ThemeEntry { name: t.name, dark: t.dark, source: ThemeSource::BuiltIn, tokens });
        }
        let Some(dir) = user_dir else { return c };
        let Ok(read) = std::fs::read_dir(dir) else { return c };
        let mut files: Vec<PathBuf> =
            read.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("json"))).collect();
        files.sort();
        let builtin = c.themes.len();
        for path in files {
            let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let parsed = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|s| parse_file(&s));
            match parsed {
                Err(why) => c.errors.push((file, why)),
                Ok(themes) => {
                    for t in themes {
                        if c.themes.iter().any(|e| e.name == t.name) {
                            let hidden_by_builtin = c.themes[..builtin].iter().any(|e| e.name == t.name);
                            if hidden_by_builtin {
                                c.shadowed.push((t.name, file.clone()));
                            }
                            continue;
                        }
                        let tokens = map(&t, base_for(t.dark));
                        c.themes.push(ThemeEntry { name: t.name, dark: t.dark, source: ThemeSource::File(path.clone()), tokens });
                    }
                }
            }
        }
        c
    }

    pub fn find(&self, name: &str) -> Option<&ThemeEntry> {
        self.themes.iter().find(|t| t.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zed(name: &str) -> ZedTheme {
        bundled_zed().into_iter().find(|t| t.name == name).unwrap()
    }

    /// Text and the grounds it is drawn on reach a readable contrast in every
    /// bundled theme: 4.5:1 for text, 3:1 for hints and marks.
    #[test]
    fn text_reads_on_its_grounds_in_every_theme() {
        let mut bad = Vec::new();
        for e in Catalog::load(None).themes {
            let t = &e.tokens;
            let pairs: &[(&str, u32, &str, u32, f32)] = &[
                ("FG", t.FG, "BG", t.BG, 7.0),
                ("FG", t.FG, "CHROME", t.CHROME, 4.5),
                ("FG", t.FG, "DOCK", t.DOCK, 4.5),
                ("FG", t.FG, "SUNK", t.SUNK, 4.5),
                ("FG", t.FG, "HOVER", t.HOVER, 4.5),
                ("FG", t.FG, "ACCENT_ROW", t.ACCENT_ROW, 4.5),
                ("FG", t.FG, "SELECTED", t.SELECTED, 4.5),
                ("FG", t.FG, "FIND", t.FIND, 4.5),
                ("FG", t.FG, "FIND_CURRENT", t.FIND_CURRENT, 4.5),
                ("FG2", t.FG2, "BG", t.BG, 4.5),
                ("MUTED", t.MUTED, "BG", t.BG, 4.5),
                ("MUTED", t.MUTED, "CHROME", t.CHROME, 4.5),
                ("HINT", t.HINT, "BG", t.BG, 3.0),
                ("FAINT", t.FAINT, "BG", t.BG, 3.0),
                ("FAINT", t.FAINT, "CHROME", t.CHROME, 3.0),
                ("ACCENT_TEXT", t.ACCENT_TEXT, "BG", t.BG, 4.5),
                ("ACCENT_TEXT", t.ACCENT_TEXT, "ACCENT_SOFT", t.ACCENT_SOFT, 4.5),
                ("BG", t.BG, "ACCENT", t.ACCENT, 4.5),
                ("ERROR", t.ERROR, "BG", t.BG, 4.5),
                ("ERROR", t.ERROR, "ERROR_SOFT", t.ERROR_SOFT, 4.5),
                ("WARN_TEXT", t.WARN_TEXT, "BG", t.BG, 4.5),
                ("WARN_TEXT", t.WARN_TEXT, "WARN_SOFT", t.WARN_SOFT, 4.5),
                ("WARN_INK", t.WARN_INK, "WARN_SOFT", t.WARN_SOFT, 4.5),
                ("OK_TEXT", t.OK_TEXT, "BG", t.BG, 4.5),
                ("OK_TEXT", t.OK_TEXT, "OK_SOFT", t.OK_SOFT, 4.5),
                ("LV_ERROR", t.LV_ERROR, "BG", t.BG, 4.5),
                ("LV_WARN", t.LV_WARN, "BG", t.BG, 4.5),
                ("LV_INFO", t.LV_INFO, "BG", t.BG, 4.5),
                ("LV_DEBUG", t.LV_DEBUG, "BG", t.BG, 3.0),
                ("SYN_TIME", t.SYN_TIME, "BG", t.BG, 4.5),
                ("SYN_KEY", t.SYN_KEY, "BG", t.BG, 4.5),
                ("SYN_NUMBER", t.SYN_NUMBER, "BG", t.BG, 4.5),
                ("SYN_STRING", t.SYN_STRING, "BG", t.BG, 4.5),
                ("SYN_IDENT", t.SYN_IDENT, "BG", t.BG, 4.5),
                ("SYN_MODULE", t.SYN_MODULE, "BG", t.BG, 4.5),
                ("SYN_STACK", t.SYN_STACK, "BG", t.BG, 3.0),
                ("SOURCE", t.SOURCE, "BG", t.BG, 4.5),
                ("PLACEHOLDER", t.PLACEHOLDER, "BG", t.BG, 4.5),
            ];
            for &(a, x, b, y, min) in pairs {
                let c = contrast_ratio(x, y);
                if c < min {
                    bad.push(format!("{}: {a} #{x:06X} on {b} #{y:06X} = {c:.2} < {min}", e.name));
                }
            }
        }
        assert!(bad.is_empty(), "{} pairs read badly:\n{}", bad.len(), bad.join("\n"));
    }

    /// A state that shows on one ground and vanishes on another is the Files bug again (a selected row
    /// lighter than the gray dock around it): every theme keeps its state grounds apart from the grounds.
    #[test]
    fn states_show_on_every_ground_in_every_theme() {
        let mut bad = Vec::new();
        for e in Catalog::load(None).themes {
            let t = &e.tokens;
            let all = [("BG", t.BG), ("DOCK", t.DOCK), ("CHROME", t.CHROME), ("WELL", t.WELL)];
            for (g, c) in all {
                for (name, v, min) in [("ACCENT_SOFT", t.ACCENT_SOFT, SOFT_APART), ("ACCENT_ROW", t.ACCENT_ROW, ROW_APART)] {
                    let d = apart(v, c);
                    if d < min - 0.5 {
                        bad.push(format!("{}: {name} #{v:06X} on {g} #{c:06X} is {d:.1} apart < {min}", e.name));
                    }
                }
            }
            for (name, v, min) in [("SELECTED", t.SELECTED, SELECTED_APART), ("ROW_HOVER", t.ROW_HOVER, ROW_HOVER_APART)] {
                let d = apart(v, t.BG);
                if d < min - 0.5 {
                    bad.push(format!("{}: {name} #{v:06X} on BG #{:06X} is {d:.1} apart < {min}", e.name, t.BG));
                }
            }
        }
        assert!(bad.is_empty(), "{} states vanish:\n{}", bad.len(), bad.join("\n"));
    }

    #[test]
    fn colors_parse_with_and_without_alpha() {
        assert_eq!(parse_color("#5c78e2ff"), Some((0x5C78E2, 0xFF)));
        assert_eq!(parse_color("#5c79e266"), Some((0x5C79E2, 0x66)));
        assert_eq!(parse_color("#b4b4bb"), Some((0xB4B4BB, 0xFF)));
        assert_eq!(parse_color("#fff"), Some((0xFFFFFF, 0xFF)));
        assert_eq!(parse_color("red"), None);
        assert_eq!(parse_color("#12345"), None);
    }

    #[test]
    fn every_bundled_theme_reads() {
        let c = Catalog::load(None);
        let names: Vec<&str> = c.themes.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names[0], DEFAULT_THEME);
        for n in ["One Light", "One Dark", "Ayu Light", "Ayu Dark", "Ayu Mirage", "Gruvbox Light", "Gruvbox Light Hard", "Gruvbox Light Soft", "Gruvbox Dark", "Gruvbox Dark Hard", "Gruvbox Dark Soft"] {
            assert!(names.contains(&n), "{n} missing");
        }
        assert_eq!(c.themes.len(), 12);
        assert!(c.find("One Dark").unwrap().dark && !c.find("One Light").unwrap().dark);
        assert!(BUNDLED_LICENSES.contains("Gruvbox"));
    }

    #[test]
    fn info_is_plain_text_and_key_is_not_red_in_one_light() {
        let t = map(&zed("One Light"), &LOG_NSH_LIGHT);
        // One Light's `info` is the accent blue; INFO stays the text color.
        assert_ne!(t.LV_INFO, 0x5C78E2);
        assert_eq!(t.LV_INFO, t.FG2);
        // `syntax.property` is red there; the Key keeps off red.
        assert!(!hue_near(t.SYN_KEY, t.ERROR, 25.0));
        assert_ne!(t.SYN_KEY, 0xD3604F);
        // Its red is darkened to read as text, keeping its hue.
        assert!(hue_near(t.ERROR, 0xD36151, 10.0) && contrast_ratio(t.ERROR, t.BG) >= 4.5, "{:06X}", t.ERROR);
        assert_eq!(t.BG, 0xFAFAFA);
    }

    #[test]
    fn syntax_colors_keep_off_error_warning_hues() {
        for e in Catalog::load(None).themes.iter().skip(1) {
            let t = &e.tokens;
            for (what, c) in [("number", t.SYN_NUMBER), ("string", t.SYN_STRING), ("ident", t.SYN_IDENT), ("key", t.SYN_KEY)] {
                assert!(!hue_near(c, t.ERROR, 25.0) && !hue_near(c, t.WARN, 25.0), "{}: {what} {c:06X} near error/warning", e.name);
            }
        }
    }

    #[test]
    fn a_theme_with_three_keys_takes_the_rest_from_one_dark() {
        let json = r##"{"name":"Tiny","themes":[{"name":"Tiny Dark","appearance":"dark","style":{
            "background":"#101010ff","text":"#eeeeeeff","text.accent":"#44aaffff","border":null,"some.new.key":"#123456"}}]}"##;
        let t = &parse_file(json).unwrap()[0];
        let k = map(t, base_for(true));
        let one_dark = base_for(true);
        assert_eq!((k.BG, k.FG, k.ACCENT), (0x101010, 0xEEEEEE, 0x44AAFF));
        assert_eq!(k.LINE, one_dark.LINE);
        assert_eq!(k.ERROR, one_dark.ERROR);
        // Worked out from the theme's own accent, not One Dark's.
        assert_eq!(k.ACCENT_HOVER, mix(0x44AAFF, 0xEEEEEE, 0.8));
        assert!(k.dark);
    }

    #[test]
    fn bad_files_are_reported_and_builtin_names_win() {
        let dir = std::env::temp_dir().join(format!("zed-theme-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("broken.json"), "{ not json").unwrap();
        std::fs::write(dir.join("empty.json"), r#"{"name":"x","themes":[]}"#).unwrap();
        std::fs::write(
            dir.join("mine.json"),
            r##"{"name":"Mine","themes":[{"name":"Mine Light","appearance":"light","style":{"text":"#111111"}},
                {"name":"One Dark","appearance":"dark","style":{}}]}"##,
        )
        .unwrap();
        std::fs::write(dir.join("notes.txt"), "ignored").unwrap();
        let c = Catalog::load(Some(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
        let files: Vec<&str> = c.errors.iter().map(|(f, _)| f.as_str()).collect();
        assert_eq!(files, ["broken.json", "empty.json"]);
        let mine = c.find("Mine Light").unwrap();
        assert_eq!(mine.tokens.FG, 0x111111);
        assert_eq!(mine.tokens.BG, LOG_NSH_LIGHT.BG);
        assert!(matches!(mine.source, ThemeSource::File(_)));
        assert_eq!(c.shadowed, [("One Dark".to_string(), "mine.json".to_string())]);
        assert_eq!(c.find("One Dark").unwrap().source, ThemeSource::BuiltIn);
    }
}
