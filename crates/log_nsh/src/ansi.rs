//! What a program prints on a Device, in the palette's colors.
//!
//! Two places show it: the Device tab's Shell (nsh's `Terminal`, whose
//! emulator `Lit` wraps so that its colors are ours) and the lines of the
//! Log Space's Terminal and of a command's result (`parse`, on `vte`).
//! Both read the 16 ANSI colors from `pal::ANSI` (made for a light page:
//! "white" and "yellow" text stay readable), 256 and 24-bit colors as given,
//! and every text color is darkened until it reads on its ground (4.5:1).

use crate::kit::pal;
use nsh_core::color::rgb;
use nsh_base::{TerminalColor, TerminalCursor, TerminalEmulator, TerminalEmulatorEvent, TerminalLine, TerminalModes, TerminalSize, VtEmulator};
use std::ops::Range;

// ----- colors ----------------------------------------------------------------

/// A color a program asked for: an index of the 256 or a 24-bit one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Col {
    Idx(u8),
    Rgb(u32),
}

impl From<TerminalColor> for Col {
    fn from(c: TerminalColor) -> Self {
        match c {
            TerminalColor::Indexed(n) => Col::Idx(n),
            TerminalColor::Rgb(r, g, b) => Col::Rgb((r as u32) << 16 | (g as u32) << 8 | b as u32),
        }
    }
}

/// The 256-color palette past the 16: a 6×6×6 cube, then 24 grays.
fn indexed(n: u8) -> u32 {
    match n {
        0..=15 => pal::ANSI[n as usize].get(),
        16..=231 => {
            let n = n - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + v as u32 * 40 };
            level(n / 36) << 16 | level(n / 6 % 6) << 8 | level(n % 6)
        }
        _ => {
            let v = 8 + (n - 232) as u32 * 10;
            v << 16 | v << 8 | v
        }
    }
}

/// `c` as text.
pub fn fg_rgb(c: Col) -> u32 {
    match c {
        Col::Idx(n) => indexed(n),
        Col::Rgb(v) => v,
    }
}

/// `c` as the ground of cells: the 16 a light tint of their hue (black and
/// grey stay dark: a program that asks for them puts light text on them).
pub fn bg_rgb(c: Col) -> u32 {
    match c {
        Col::Idx(n @ 0..=15) => pal::ANSI_BG[n as usize].get(),
        other => fg_rgb(other),
    }
}

/// WCAG contrast ratio of two colors, `1` to `21`.
pub fn contrast(a: u32, b: u32) -> f32 {
    rgb(a).to_hsla().contrast_ratio(rgb(b).to_hsla())
}

/// `fg`, moved toward dark (or light, on a dark ground) only as far as it
/// takes to read on `bg` at 4.5:1: its hue kept where it can be.
pub fn readable(fg: u32, bg: u32) -> u32 {
    if contrast(fg, bg) >= 4.5 {
        return fg;
    }
    let to = if contrast(pal::FG.get(), bg) >= contrast(pal::BG.get(), bg) { pal::FG.get() } else { pal::BG.get() };
    (1..=10).map(|i| pal::blend(fg, to, i as f32 / 10.0)).find(|&c| contrast(c, bg) >= 4.5).unwrap_or(to)
}

// ----- how a stretch is drawn ------------------------------------------------

/// The SGR state: what the program asked for, before it is resolved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sgr {
    pub fg: Option<Col>,
    pub bg: Option<Col>,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub inverse: bool,
}

impl Sgr {
    /// Applies the parameters of one `ESC [ … m`, each a slice of its
    /// sub-parameters (`38:5:n` one slice, `38;5;n` three).
    fn apply(&mut self, params: &[Vec<u16>]) {
        if params.is_empty() {
            *self = Sgr::default();
            return;
        }
        let first = |p: Option<&Vec<u16>>| p.and_then(|p| p.first()).copied();
        let rgb = |r: u16, g: u16, b: u16| Col::Rgb((r.min(255) as u32) << 16 | (g.min(255) as u32) << 8 | b.min(255) as u32);
        let mut k = 0;
        while k < params.len() {
            let p = &params[k];
            match p.first().copied().unwrap_or(0) {
                0 => *self = Sgr::default(),
                1 => self.bold = true,
                2 => self.dim = true,
                3 => self.italic = true,
                4 => self.underline = true,
                7 => self.inverse = true,
                21 | 22 => {
                    self.bold = false;
                    self.dim = false;
                }
                23 => self.italic = false,
                24 => self.underline = false,
                27 => self.inverse = false,
                c @ 30..=37 => self.fg = Some(Col::Idx((c - 30) as u8)),
                c @ 90..=97 => self.fg = Some(Col::Idx((c - 90 + 8) as u8)),
                39 => self.fg = None,
                c @ 40..=47 => self.bg = Some(Col::Idx((c - 40) as u8)),
                c @ 100..=107 => self.bg = Some(Col::Idx((c - 100 + 8) as u8)),
                49 => self.bg = None,
                code @ (38 | 48) => {
                    let col = if p.len() > 1 {
                        // Colon form: 38:5:n, 38:2:r:g:b or 38:2::r:g:b (an empty colorspace).
                        let a = &p[1..];
                        match a.first() {
                            Some(5) => a.get(1).map(|&n| Col::Idx(n.min(255) as u8)),
                            Some(2) if a.len() >= 5 => Some(rgb(a[2], a[3], a[4])),
                            Some(2) if a.len() == 4 => Some(rgb(a[1], a[2], a[3])),
                            _ => None,
                        }
                    } else {
                        // Semicolon form: the next parameters are its arguments.
                        let at = |i: usize| first(params.get(k + i));
                        match at(1) {
                            Some(5) => {
                                let c = at(2).map(|n| Col::Idx(n.min(255) as u8));
                                k += 2;
                                c
                            }
                            Some(2) => {
                                let c = match (at(2), at(3), at(4)) {
                                    (Some(r), Some(g), Some(b)) => Some(rgb(r, g, b)),
                                    _ => None,
                                };
                                k += 4;
                                c
                            }
                            _ => None,
                        }
                    };
                    if col.is_some() {
                        if code == 38 { self.fg = col } else { self.bg = col }
                    }
                }
                _ => {}
            }
            k += 1;
        }
    }

    /// The same state as escapes: put before a line, it starts that line
    /// in the colors the line before ended in.
    pub fn escapes(&self) -> String {
        if *self == Sgr::default() {
            return String::new();
        }
        let col = |c: Col, base: u16| match c {
            Col::Idx(n) if n < 8 => format!("{}", base + n as u16),
            Col::Idx(n) if n < 16 => format!("{}", base + 60 + n as u16 - 8),
            Col::Idx(n) => format!("{};5;{n}", base + 8),
            Col::Rgb(v) => format!("{};2;{};{};{}", base + 8, v >> 16, (v >> 8) & 0xFF, v & 0xFF),
        };
        let mut p: Vec<String> = Vec::new();
        for (on, code) in [(self.bold, "1"), (self.dim, "2"), (self.italic, "3"), (self.underline, "4"), (self.inverse, "7")] {
            if on {
                p.push(code.into());
            }
        }
        if let Some(c) = self.fg {
            p.push(col(c, 30));
        }
        if let Some(c) = self.bg {
            p.push(col(c, 40));
        }
        format!("\x1b[{}m", p.join(";"))
    }

    /// Text color and ground, resolved on a page whose text is `base`:
    /// inverse swapped, the text readable on what is under it.
    pub fn resolve(&self, base: u32, page: u32) -> (u32, Option<u32>) {
        let mut fg = self.fg.map(fg_rgb).unwrap_or(base);
        let mut bg = self.bg.map(bg_rgb);
        if self.inverse {
            let under = bg.unwrap_or(page);
            bg = Some(fg);
            fg = under;
        }
        if self.dim {
            fg = pal::blend(fg, bg.unwrap_or(page), crate::kit::alpha::FAINT);
        }
        (readable(fg, bg.unwrap_or(page)), bg)
    }

    /// How a stretch in this state is drawn: [`Sgr::resolve`] and its styles.
    fn look(&self, base: u32, page: u32) -> Look {
        #[cfg(test)]
        LOOKS.with(|n| n.set(n.get() + 1));
        let (fg, bg) = self.resolve(base, page);
        Look { fg, bg, bold: self.bold, italic: self.italic, underline: self.underline }
    }
}

/// How a stretch of a line is drawn, resolved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub fg: u32,
    pub bg: Option<u32>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

// ----- a line of output ------------------------------------------------------

struct Line {
    sgr: Sgr,
    /// The text so far and the state of each char, kept apart so that `\r`
    /// and backspace can write over it.
    cells: Vec<(char, Sgr)>,
    col: usize,
}

impl Line {
    fn put(&mut self, c: char) {
        if self.col < self.cells.len() {
            self.cells[self.col] = (c, self.sgr);
        } else {
            self.cells.push((c, self.sgr));
        }
        self.col += 1;
    }
}

impl vte::Perform for Line {
    fn print(&mut self, c: char) {
        self.put(c);
    }

    fn execute(&mut self, byte: u8) {
        match byte {
            b'\r' => self.col = 0,
            0x08 => self.col = self.col.saturating_sub(1),
            b'\t' => {
                let to = (self.col / 8 + 1) * 8;
                while self.col < to {
                    self.put(' ');
                }
            }
            _ => {}
        }
    }

    fn csi_dispatch(&mut self, params: &vte::Params, _: &[u8], _: bool, action: char) {
        let ps: Vec<Vec<u16>> = params.iter().map(|p| p.to_vec()).collect();
        let n = ps.first().and_then(|p| p.first()).copied().unwrap_or(0) as usize;
        match action {
            'm' => {
                // `ESC [ m` arrives as one parameter 0.
                if ps.len() == 1 && ps[0] == [0] { self.sgr = Sgr::default() } else { self.sgr.apply(&ps) }
            }
            // Erase in line: from the cursor (0), to it (1), all (2).
            'K' => match n {
                0 => self.cells.truncate(self.col),
                1 => self.cells.iter_mut().take(self.col).for_each(|c| *c = (' ', Sgr::default())),
                _ => self.cells.clear(),
            },
            // Cursor to a column, back, forward.
            'G' => self.col = n.saturating_sub(1),
            'D' => self.col = self.col.saturating_sub(n.max(1)),
            'C' => self.col += n.max(1),
            _ => {}
        }
    }
}

/// One line as a command printed it: its text with no escape, the
/// stretches (bytes of that text) and how each is drawn on a page whose
/// text is `base`, and the SGR state the line ends in (for the next line).
pub fn parse_from(raw: &str, start: Sgr, base: u32, page: u32) -> (String, Vec<(Range<usize>, Look)>, Sgr) {
    let mut line = Line { sgr: start, cells: Vec::new(), col: 0 };
    let mut parser = vte::Parser::new();
    parser.advance(&mut line, raw.as_bytes());
    let mut text = String::with_capacity(line.cells.len());
    let mut spans: Vec<(Range<usize>, Look)> = Vec::new();
    // The colors are resolved once per run of chars in the same SGR state
    // (the contrast math is far dearer than a char), not once per char.
    let mut last: Option<(Sgr, Look)> = None;
    for (c, s) in &line.cells {
        let at = text.len();
        text.push(*c);
        if *s == Sgr::default() {
            continue;
        }
        let look = match last {
            Some((was, look)) if was == *s => look,
            _ => {
                let look = s.look(base, page);
                last = Some((*s, look));
                look
            }
        };
        match spans.last_mut() {
            Some((r, l)) if r.end == at && *l == look => r.end = text.len(),
            _ => spans.push((at..text.len(), look)),
        }
    }
    (text, spans, line.sgr)
}

#[cfg(test)]
thread_local! {
    /// How many times `Sgr::look` resolved colors on this thread (tests).
    static LOOKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A line as it shows on the console (`base` its text color).
pub fn parse(raw: &str, base: u32) -> (String, Vec<(Range<usize>, Look)>) {
    let (t, s, _) = parse_from(raw, Sgr::default(), base, pal::CONSOLE.get());
    (t, s)
}

/// A line parsed: its text with no escape and its stretches ([`parse`]).
pub type Parsed = std::rc::Rc<(String, Vec<(Range<usize>, Look)>)>;

/// How many lines [`parse_cached`] keeps parsed (then it starts again).
const CACHE_MAX: usize = 4096;

thread_local! {
    /// Lines parsed, by the hash of (line, text color, the palette): each
    /// with its line, to tell two lines of one hash apart.
    static CACHE: std::cell::RefCell<std::collections::HashMap<u64, (Box<str>, Parsed)>> = Default::default();
}

/// [`parse`], kept: a row of the Terminal scrolled back into sight (its
/// cell made again) does not parse its line again. Keyed by the palette
/// too, so another Theme parses again.
pub fn parse_cached(raw: &str, base: u32) -> Parsed {
    use std::hash::{Hash, Hasher};
    let page = pal::CONSOLE.get();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (raw, base, page, pal::FG.get(), pal::BG.get()).hash(&mut h);
    for t in pal::ANSI.iter().chain(pal::ANSI_BG.iter()) {
        t.get().hash(&mut h);
    }
    let key = h.finish();
    if let Some(p) = CACHE.with(|c| c.borrow().get(&key).filter(|(l, _)| &**l == raw).map(|(_, p)| p.clone())) {
        return p;
    }
    let (t, s, _) = parse_from(raw, Sgr::default(), base, page);
    let p: Parsed = std::rc::Rc::new((t, s));
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() >= CACHE_MAX {
            c.clear();
        }
        c.insert(key, (raw.into(), p.clone()));
    });
    p
}

/// `s` without its escapes, as it shows.
pub fn strip(s: &str) -> String {
    if !s.contains(['\x1b', '\r', '\x08']) {
        return s.to_string();
    }
    parse(s, pal::FG.get()).0
}

/// The colors a command's output leaves on, kept from one line to the
/// next: `carry` gives each finished line the state it starts in, as
/// escapes in front of it, so that each stored line draws on its own.
#[derive(Default)]
pub struct Carry(Sgr);

impl Carry {
    pub fn carry(&mut self, line: &str) -> String {
        let lead = self.0.escapes();
        self.0 = parse_from(line, self.0, pal::FG.get(), pal::CONSOLE.get()).2;
        if lead.is_empty() { line.to_string() } else { format!("{lead}{line}") }
    }
}

// ----- the Device tab's Shell ------------------------------------------------

/// nsh's own emulator (`vte` too), its colors made the palette's: text it
/// leaves to the theme takes `pal::FG` (the theme's follows a dark
/// appearance, the page here is always light), the 16 and every other
/// color as `pal::ANSI` and `readable` give them.
pub struct Lit(VtEmulator);

impl Lit {
    pub fn new(size: TerminalSize, scrollback: usize) -> Self {
        Self(VtEmulator::new(size, scrollback))
    }
}

impl TerminalEmulator for Lit {
    fn feed(&mut self, bytes: &[u8]) {
        self.0.feed(bytes)
    }
    fn resize(&mut self, size: TerminalSize) {
        self.0.resize(size)
    }
    fn line_count(&self) -> usize {
        self.0.line_count()
    }
    fn line(&self, index: usize) -> TerminalLine {
        let mut line = self.0.line(index);
        for run in &mut line.runs {
            let s = &mut run.style;
            let sgr = Sgr { fg: s.fg.map(Col::from), bg: s.bg.map(Col::from), bold: s.bold, dim: s.dim, italic: s.italic, underline: s.underline, inverse: s.inverse };
            let (fg, bg) = sgr.resolve(pal::FG.get(), pal::BG.get());
            s.fg = Some(TerminalColor::Rgb((fg >> 16) as u8, (fg >> 8) as u8, fg as u8));
            s.bg = bg.map(|b| TerminalColor::Rgb((b >> 16) as u8, (b >> 8) as u8, b as u8));
            // Resolved here: inverse and faint are in the colors already.
            s.inverse = false;
            s.dim = false;
        }
        line
    }
    fn cursor(&self) -> Option<TerminalCursor> {
        self.0.cursor()
    }
    fn cursor_position(&self) -> TerminalCursor {
        self.0.cursor_position()
    }
    fn take_events(&mut self) -> Vec<TerminalEmulatorEvent> {
        self.0.take_events()
    }
    fn modes(&self) -> TerminalModes {
        self.0.modes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pins of what the colors resolve to, kept when the color math moved
    /// to nsh-core: readable text on a few grounds, a hovered row, a tint.
    #[test]
    fn colors_keep_their_values() {
        let fgs = [0xFFFFFF, 0xFFFF00, 0x00FFFF, 0x777777, 0xFF0000, 0x0000FF, 0x00FF00, 0xFF00FF];
        let on = |bg: u32| fgs.iter().map(|&f| readable(f, bg)).collect::<Vec<_>>();
        assert_eq!(on(pal::BG.get()), [0x62666E, 0x626622, 0x137C83, 0x6E6F70, 0xE90405, 0x0000FF, 0x137C1D, 0xBC0BC1]);
        assert_eq!(on(0x1E1E1E), [0xFFFFFF, 0xFFFF00, 0x00FFFF, 0x858585, 0xFF3333, 0x8080FF, 0x00FF00, 0xFF00FF]);
        let ansi_on = |bg: u32| pal::ANSI.iter().map(|f| f.get()).map(|f| readable(f, bg)).collect::<Vec<_>>();
        assert_eq!(ansi_on(pal::BG.get()), pal::ANSI.iter().map(|f| f.get()).collect::<Vec<_>>());
        #[rustfmt::skip]
        assert_eq!(ansi_on(0x1E1E1E), [
            0x8F9298, 0xD4726D, 0x4C9571, 0xAE7C33, 0x618CE2, 0xBA6DB1, 0x3E90A6, 0x8C939E,
            0x89909D, 0xDF6D6D, 0x449964, 0xB48139, 0x5182EF, 0xBE60C7, 0x579F9A, 0x898E96,
        ]);
        #[rustfmt::skip]
        assert_eq!(ansi_on(pal::ANSI_BG[1].get()), [
            0x1F2430, 0xB2342F, 0x1F714A, 0x8E5605, 0x1D5BD6, 0x9C2F8F, 0x106C86, 0x5B6474,
            0x5C6473, 0xAD2D2F, 0x176E3A, 0x87560F, 0x245DD8, 0xA21CAF, 0x116E68, 0x3A4250,
        ]);
        let hovered: Vec<u32> = [pal::BG.get(), 0x000000, pal::ANSI_BG[1].get(), 0x3366CC, 0xFFFF00, 0x808080].iter().map(|&g| pal::hovered(g)).collect();
        assert_eq!(hovered, [0xF5F5F6, 0x010202, 0xECD6D4, 0x3263C5, 0xF5F502, 0x7C7C7C]);
        let tints: Vec<u32> = [0.0, 0.3, 0.4, 0.55, 0.7, 1.0].iter().map(|&a| pal::tint(0x3366CC, a)).collect();
        assert_eq!(tints, [0xFFFFFF, 0xC2D1F0, 0xADC2EB, 0x8FABE3, 0x7094DB, 0x3366CC]);
        assert_eq!(pal::tint(0xFF0000, 0.4), 0xFF9999);
        assert_eq!(pal::tint(0x00FF7F, 0.55), 0x73FFB9);
        assert!((contrast(0x3366CC, 0xFFFFFF) - 5.3664).abs() < 1e-3);
        assert!((contrast(pal::FG.get(), pal::BG.get()) - 15.5177).abs() < 1e-3);
    }

    fn look(fg: u32) -> Look {
        Look { fg, bg: None, bold: false, italic: false, underline: false }
    }

    #[test]
    fn plain_text_is_kept() {
        assert_eq!(parse("a b", pal::FG.get()), ("a b".to_string(), vec![]));
    }

    #[test]
    fn the_16_colors_are_the_palettes() {
        let (t, s) = parse("\x1b[01;31mERR\x1b[0m ok \x1b[32mgood\x1b[m", pal::FG.get());
        assert_eq!(t, "ERR ok good");
        assert_eq!(s, vec![(0..3, Look { bold: true, ..look(pal::ANSI[1].get()) }), (7..11, look(pal::ANSI[2].get()))]);
    }

    #[test]
    fn white_and_yellow_text_read_on_the_light_page() {
        for code in ["37", "33", "93", "97", "38;5;255", "38;2;250;250;250"] {
            let (_, s) = parse(&format!("\x1b[{code}mx"), pal::FG.get());
            assert!(contrast(s[0].1.fg, pal::CONSOLE.get()) >= 4.5, "{code}: {:06X}", s[0].1.fg);
        }
    }

    #[test]
    fn text_on_a_dark_ground_turns_light() {
        for code in ["30;40", "7", "37;47", "97;100"] {
            let (_, s) = parse(&format!("\x1b[{code}mx"), pal::FG.get());
            assert!(contrast(s[0].1.fg, s[0].1.bg.unwrap()) >= 4.5, "{code}");
        }
    }

    #[test]
    fn colon_and_semicolon_forms() {
        let a = parse("\x1b[38;5;196mx", pal::FG.get()).1;
        let b = parse("\x1b[38:5:196mx", pal::FG.get()).1;
        assert_eq!(a, b);
        let c = parse("\x1b[38;2;0;100;0mx", pal::FG.get()).1;
        assert_eq!(c[0].1.fg, 0x006400);
    }

    #[test]
    fn other_escapes_are_dropped_and_cr_writes_over() {
        assert_eq!(strip("\x1b[2K\x1b[1Gdone\x1b]0;title\x07!"), "done!");
        assert_eq!(strip(" 10%\r 55%\r100%"), "100%");
        assert_eq!(strip("ab\x08c"), "ac");
        assert_eq!(strip("tail\x1b["), "tail");
    }

    fn looks() -> usize {
        LOOKS.with(|n| n.replace(0))
    }

    #[test]
    fn colors_are_resolved_once_per_sgr_run_not_per_char() {
        looks();
        // Three runs (red, plain, green+bold, red again): 3 resolves for 3 colored runs, however long.
        let long = "x".repeat(500);
        let (t, s) = parse(&format!("\x1b[31m{long}\x1b[0m {long} \x1b[1;32m{long}\x1b[31m{long}"), pal::FG.get());
        assert_eq!(t.len(), 4 * 500 + 2);
        assert_eq!(s.len(), 3, "{s:?}");
        assert_eq!(looks(), 3);
        // The same as resolving each char: the stretches match a per-char resolve.
        assert_eq!(s[0], (0..500, look(pal::ANSI[1].get())));
        assert_eq!(s[2].0, 1502..2002);
        // A plain line resolves nothing.
        parse(&long, pal::FG.get());
        assert_eq!(looks(), 0);
    }

    #[test]
    fn a_line_parsed_again_comes_from_the_cache() {
        let raw = "\x1b[33mcached line\x1b[0m";
        let a = parse_cached(raw, pal::FG.get());
        looks();
        let b = parse_cached(raw, pal::FG.get());
        assert!(std::rc::Rc::ptr_eq(&a, &b));
        assert_eq!(looks(), 0, "not parsed again");
        assert_eq!(*a, parse(raw, pal::FG.get()));
        // Another text color is another entry.
        let c = parse_cached(raw, pal::MUTED.get());
        assert!(!std::rc::Rc::ptr_eq(&a, &c));
    }

    #[test]
    fn a_color_carries_to_the_next_lines() {
        let mut c = Carry::default();
        let lines: Vec<String> = ["\x1b[34mone", "two", "three\x1b[0m", "four"].iter().map(|l| c.carry(l)).collect();
        let fg = |l: &str| parse(l, pal::FG.get()).1.first().map(|s| s.1.fg);
        assert_eq!(fg(&lines[1]), Some(pal::ANSI[4].get()));
        assert_eq!(fg(&lines[2]), Some(pal::ANSI[4].get()));
        assert_eq!(fg(&lines[3]), None);
        assert_eq!(strip(&lines[1]), "two");
    }
}
