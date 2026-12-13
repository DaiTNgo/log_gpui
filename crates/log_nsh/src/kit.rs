//! The design's palette, icons and the small builders every part of the workspace uses.

use crate::file::{DEFAULT_COLOR, spans_of};
use nsh_core::element::{ImageSrc, svg};
use nsh_core::prelude::*;
use std::rc::Rc;

/// The workspace palette (light). Every color of the UI comes from here,
/// named for what it means, so that a dark look only has to give each
/// token another value. Colors carry meaning: red is for errors only,
/// amber for warnings only, the accent blue for what can be pressed or is
/// chosen; everything else is neutral or a hue that means none of those.
pub(crate) mod pal {
    // ----- grounds and lines
    pub const BG: u32 = 0xFFFFFF;
    pub const CHROME: u32 = 0xEEF0F4;
    pub const DOCK: u32 = 0xF7F8FA;
    /// A sunken panel (Settings' page list, the ruler, a sample block).
    pub const SUNK: u32 = 0xFAFBFC;
    /// The console of the Terminal and of a command's result.
    pub const CONSOLE: u32 = 0xFCFCFD;
    pub const LINE: u32 = 0xDFE3EA;
    pub const LINE_SOFT: u32 = 0xEBEEF2;
    /// The faintest rule: between list rows, at the gutter's edge.
    pub const LINE_FAINT: u32 = 0xEEF0F3;
    pub const CELL_LINE: u32 = 0xE6E9EE;
    pub const SEP: u32 = 0xD5D9E0;
    /// The border of an unticked box or an idle radio.
    pub const CONTROL_EDGE: u32 = 0xB4BECC;
    pub const TRACK_OFF: u32 = 0xC9D0DB;
    /// The dimmed page under a dialog.
    pub const BACKDROP: u32 = 0x1F24301A;
    /// Under the Open picker, which covers more of the window.
    pub const BACKDROP_STRONG: u32 = 0x1F243033;
    /// A scroll bar's thumb: this grey at a low alpha, darker under the
    /// pointer and while dragged (`kit::bars`).
    pub const SCROLL_THUMB: u32 = 0x4B5563;

    // ----- text, darkest to faintest (all but GHOST read at 4.5:1 on BG)
    pub const FG: u32 = 0x1F2430;
    pub const FG2: u32 = 0x3A4250;
    pub const MUTED: u32 = 0x5B6474;
    pub const HINT: u32 = 0x6E7787;
    pub const FAINT: u32 = 0x6B7484;
    /// Decoration and disabled things only, never text to be read.
    pub const GHOST: u32 = 0xA3ABB8;

    // ----- the accent: what can be pressed or is chosen
    pub const ACCENT: u32 = 0x1D5BD6;
    pub const ACCENT_HOVER: u32 = 0x174BB0;
    /// A filled accent card under the pointer, and its edge.
    pub const ACCENT_LIFT: u32 = 0x2F6BE0;
    pub const ACCENT_LIFT_EDGE: u32 = 0x4A7FE6;
    /// Accent as text on a tinted ground (a chosen page, a name to press).
    pub const ACCENT_TEXT: u32 = 0x1D4FB0;
    pub const ACCENT_SOFT: u32 = 0xDCE5F6;
    pub const ACCENT_BORDER: u32 = 0xC9D3E4;
    /// The ring of a field that has focus or holds a value.
    pub const ACCENT_RING: u32 = 0x9DB8F0;
    /// A chosen row of a list.
    pub const ACCENT_ROW: u32 = 0xE1EAFB;
    /// A note or form on the accent's faintest tint.
    pub const ACCENT_WASH: u32 = 0xF3F7FE;
    pub const ACCENT_WASH_EDGE: u32 = 0xC9D7F2;
    /// An accent button that cannot be pressed yet.
    pub const ACCENT_OFF: u32 = 0xA9BCE3;
    /// `ACCENT` at `alpha` (0..=255), for a ground laid over others.
    pub const fn accent_a(alpha: u32) -> u32 {
        (ACCENT << 8) | (alpha & 0xFF)
    }
    /// A Match of Focus Find, and the one Find is on.
    pub const FIND: u32 = 0xFFE27A;
    pub const FIND_CURRENT: u32 = 0xFFC233;
    /// A placeholder like `{x}` or `<args>` in a command: neither the accent nor a level.
    pub const PLACEHOLDER: u32 = 0x7A4FD6;
    /// The bar of a line in a Bookmark.
    pub const KEPT: u32 = 0x6F95E6;
    pub const HOVER: u32 = 0xE8EBF0;
    /// A row under the pointer, on BG (`hovered` gives it on any ground).
    pub const ROW_HOVER: u32 = 0xF5F7FA;
    pub const SELECTED: u32 = 0xEEF3FC;
    pub const RULER: u32 = SUNK;
    /// A Match of Search on the ruler: apart from the red and amber of the levels.
    pub const RULER_MATCH: u32 = ACCENT;

    // ----- errors (red) and warnings (amber): nothing else uses these hues
    pub const ERROR: u32 = 0xC2362F;
    pub const ERROR_SOFT: u32 = 0xFBEAEA;
    pub const ERROR_EDGE: u32 = 0xE7B4AF;
    /// Amber as text (a WARN level, a caution sentence).
    pub const WARN_TEXT: u32 = 0x9A5B00;
    /// Amber as a mark (a ruler tick, a dot): not for text.
    pub const WARN: u32 = 0xE09A3A;
    pub const WARN_DOT: u32 = 0xD98A1E;
    pub const WARN_SOFT: u32 = 0xFFF6E5;
    pub const WARN_EDGE: u32 = 0xF1D9A8;
    /// Dark amber text on WARN_SOFT.
    pub const WARN_INK: u32 = 0x5C3A00;

    // ----- success / on (green)
    pub const OK_TEXT: u32 = 0x1F7A4D;
    pub const OK_DOT: u32 = 0x1F9D5C;
    pub const OK_SOFT: u32 = 0xE6F4EC;
    pub const OK_SOFT_HOVER: u32 = 0xD3ECDD;
    pub const OK_EDGE: u32 = 0x9FD0B4;

    // ----- the 16 ANSI colors, for a light page: each reads at 4.5:1 on BG
    // ("white" and "bright white" are greys, "yellow" the amber of WARN).
    pub const ANSI: [u32; 16] = [
        FG, ERROR, OK_TEXT, WARN_TEXT, ACCENT, 0x9C2F8F, 0x0E7490, MUTED, //
        FAINT, 0xD12F2F, 0x15803D, 0xA16207, 0x2563EB, 0xA21CAF, 0x0F766E, FG2,
    ];
    /// The same 16 as the ground of cells: a light tint of each hue; black
    /// and grey stay dark (a program puts light text on them).
    pub const ANSI_BG: [u32; 16] = [
        FG, 0xF6DEDC, 0xDAEBE2, 0xF1E6D4, 0xDCE5F6, 0xF0DCEC, 0xD6E9EE, 0xE8EBF0, //
        MUTED, 0xF8DCDC, 0xD8EDDF, 0xF3E9D6, 0xDEE8FC, 0xF2DAF5, 0xD6EAE8, 0xF5F7FA,
    ];

    // ----- log levels: only the two that need looking at are colored
    pub const LV_ERROR: u32 = ERROR;
    pub const LV_WARN: u32 = WARN_TEXT;
    pub const LV_INFO: u32 = FG2;
    pub const LV_DEBUG: u32 = HINT;

    // ----- Syntax Color: no token is red or amber but a "Caused by"
    pub const SYN_TEXT: u32 = FG;
    pub const SYN_TIME: u32 = MUTED;
    pub const SYN_KEY: u32 = 0x55657A;
    pub const SYN_NUMBER: u32 = 0x0E7490;
    pub const SYN_STRING: u32 = 0x1F7A4D;
    pub const SYN_IDENT: u32 = 0x7A3EB1;
    pub const SYN_MODULE: u32 = ACCENT_TEXT;
    pub const SYN_STACK: u32 = HINT;
    pub const SYN_CAUSED: u32 = ERROR;
    /// SOURCE without Value Colors.
    pub const SOURCE: u32 = SYN_IDENT;

    /// A row's ground under the pointer: its own ground a little darker,
    /// so a chosen or painted row keeps its color.
    pub fn hovered(ground: u32) -> u32 {
        blend(ground, FG, 0.045)
    }

    /// `color` laid over BG at `alpha` (0..1): a lighter ground of the same hue.
    pub fn tint(color: u32, alpha: f32) -> u32 {
        blend(BG, color, alpha)
    }

    /// `over` laid on `base` at `alpha` (0..1), mixed in sRGB.
    pub fn blend(base: u32, over: u32, alpha: f32) -> u32 {
        use nsh_core::color::rgb;
        u32::from(rgb(base).blend(rgb(over).alpha(alpha))) >> 8
    }
}

/// Icon paths of the design (16×16 viewBox, stroked).
pub(crate) mod ic {
    pub const SPACES: &str = "M2 4.5h4.2l1.5 1.6H14v6.4H2z";
    pub const DEVICES: &str = "M2.5 2.5h11v4.5h-11z M2.5 9h11v4.5h-11z M5 4.75h1 M5 11.25h1";
    /// The Commands dock: three sliders.
    pub const COMMANDS: &str = "M2.5 4h11 M2.5 8h11 M2.5 12h11 M5 2.5v3 M10.5 6.5v3 M7 10.5v3";
    pub const PIN: &str = "M10 2l4 4-2.5 1L9 9.5 9.5 13 3 6.5 6.5 7 9 4.5z M5.5 10.5L2 14";
    pub const PEN: &str = "M10.5 2.5l3 3L6 13H3v-3z";
    pub const DOTS: &str = "M3.5 8h.01 M8 8h.01 M12.5 8h.01";
    pub const PLAY: &str = "M4 2.5l9 5.5-9 5.5z";
    pub const GEAR: &str = "M8 5.7a2.3 2.3 0 1 1 0 4.6a2.3 2.3 0 0 1 0-4.6z M8 1.5v2M8 12.5v2M1.5 8h2M12.5 8h2M3.4 3.4l1.4 1.4M11.2 11.2l1.4 1.4M3.4 12.6l1.4-1.4M11.2 4.8l1.4-1.4";
    pub const SEARCH: &str = "M7 2.5a4.5 4.5 0 1 1 0 9a4.5 4.5 0 0 1 0-9z M10.3 10.3L14 14";
    pub const CLOCK: &str = "M8 2.5a5.5 5.5 0 1 1 0 11a5.5 5.5 0 0 1 0-11z M8 5v3.2l2.2 1.4";
    pub const STATIC: &str = "M2.5 3h11v3h-11z M3.5 6v7h9V6 M6.5 8.5h3";
    pub const FILE: &str = "M4 1.8h5.2L12 4.6v9.6H4z M9 1.8v3h3";
    pub const FILTER: &str = "M2 3h12l-4.5 5.5V13l-3-1.5V8.5z";
    pub const HIGHLIGHTS: &str = "M3 13h10 M5 10.5l5.5-7 2 1.5-5.5 7H5z";
    pub const COLUMNS: &str = "M2 3h12v10H2z M6 3v10 M10 3v10";
    pub const RIGHT_DOCK: &str = "M2 3h12v10H2z M10 3v10";
    pub const PLUS: &str = "M8 3v10 M3 8h10";
    pub const CLOSE: &str = "M3.5 3.5l9 9 M12.5 3.5l-9 9";
    pub const COPY: &str = "M5.5 5.5h7v8h-7z M3.5 10.5v-8h7";
    pub const GRIP: &str = "M6 4h.01 M10 4h.01 M6 8h.01 M10 8h.01 M6 12h.01 M10 12h.01";
    pub const CHEV_DOWN: &str = "M4 6l4 4 4-4";
    pub const CHEV_RIGHT: &str = "M6 4l4 4-4 4";
    pub const FOLDER: &str = "M2 4.5h4.2l1.5 1.6H14v6.4H2z";
    pub const MAC: &str = "M2.5 3h11v7.5h-11z M6 13.5h4 M8 10.5v3";
    pub const UP: &str = "M8 13V3 M4 7l4-4 4 4";
    pub const BACK: &str = "M13 8H3 M7 4L3 8l4 4";
    pub const CHECK: &str = "M3.5 8.5l3 3 6-7";
    /// A clock with an arrow going back round it (Search History).
    pub const HISTORY: &str = "M2.8 8a5.2 5.2 0 1 0 1.6-3.8 M2.6 2.4v2.4H5 M8 5.2v3l2 1.3";
}

pub(crate) const MONO: &str = "IBM Plex Mono, Menlo";
pub(crate) const SANS: &str = "IBM Plex Sans";

// ----- small builders -------------------------------------------------------

/// A stroked icon of the design, in the element's text color.
pub(crate) fn icon(path: &'static str, size: f32) -> nsh_core::element::Svg {
    let markup = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path d="{path}" stroke="currentColor" fill="none" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"/></svg>"#
    );
    svg(ImageSrc::svg_markup(&markup)).w(px(size)).h(px(size)).flex_none()
}

pub(crate) fn mono(s: impl IntoReactive<SharedString>) -> Text {
    text(s).font_family(MONO).text_size(px(12.0)).whitespace_nowrap()
}

pub(crate) fn ui(s: impl IntoReactive<SharedString>) -> Text {
    text(s).font_family(SANS).text_size(px(12.5)).whitespace_nowrap()
}

/// A small caps-like caption (column headers).
pub(crate) fn cap(s: impl IntoReactive<SharedString>) -> Text {
    text(s).font_family(SANS).text_size(px(11.0)).font_weight(FontWeight(600)).text_color(rgb(pal::MUTED)).whitespace_nowrap()
}

/// A 1 px vertical separator of the bars.
pub(crate) fn vsep() -> View {
    view().w(px(1.0)).h(px(14.0)).mx(px(6.0)).bg(rgb(pal::SEP))
}

pub(crate) fn spacer() -> View {
    view().flex_1()
}

pub(crate) fn dot(color: u32, size: f32) -> View {
    view().w(px(size)).h(px(size)).rounded(px(size / 2.0)).bg(rgb(color)).flex_none()
}

/// The design's 24×24 icon button (`.ib`): pressed paints it accent on a soft accent ground.
pub(crate) fn icon_btn(path: &'static str, label: &'static str, id: &'static str, on: impl Fn() -> bool + 'static, press: impl Fn() + 'static) -> View {
    let on = Rc::new(on);
    let (on_bg, on_fg) = (on.clone(), on);
    view()
        .w(px(24.0))
        .h(px(24.0))
        .rounded(px(5.0))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .bg(move || if on_bg() { rgb(pal::ACCENT_SOFT) } else { rgba(0) })
        .hover(|s| s.bg(rgb(pal::HOVER)))
        .label(label)
        .test_id(id)
        .on_press(press)
        .child(icon(path, 14.0).text_color(move || rgb(if on_fg() { pal::ACCENT } else { pal::MUTED })))
}

/// A `size`-point square checkbox: ticked, it is filled with `color` and
/// shows `mark` (an icon path) in the ground color; unticked, an empty box.
pub(crate) fn checkbox(ticked: bool, size: f32, color: u32, mark: &'static str) -> View {
    view()
        .w(px(size))
        .h(px(size))
        .flex_none()
        .rounded(px(3.0))
        .border_1()
        .border_color(rgb(if ticked { color } else { pal::CONTROL_EDGE }))
        .bg(rgb(if ticked { color } else { pal::BG }))
        .items_center()
        .justify_center()
        .child(icon(mark, size - 4.0).text_color(rgb(pal::BG)).opacity(if ticked { 1.0 } else { 0.0 }))
}

/// A switch of the Columns panel.
pub(crate) fn switch(on: bool) -> View {
    view()
        .w(px(24.0))
        .h(px(14.0))
        .rounded(px(7.0))
        .bg(rgb(if on { pal::ACCENT } else { pal::TRACK_OFF }))
        .relative()
        .child(view().absolute().top(px(2.0)).left(px(if on { 12.0 } else { 2.0 })).w(px(10.0)).h(px(10.0)).rounded(px(5.0)).bg(rgb(pal::BG)))
}

pub(crate) fn fmt_count(n: usize) -> String {
    if n >= 10_000 {
        format!("{}k", n / 1000)
    } else if n >= 1000 {
        format!("{:.1}k", n as f64 / 1000.0)
    } else {
        n.to_string()
    }
}

/// `1284902` -> `1 284 902`, as the design writes line numbers.
pub(crate) fn spaced(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// Text with Syntax Color: stretches of it in the color of their token.
pub(crate) fn colored(line: &str, size: f32) -> Text {
    let mut out = mono("").text_size(px(size)).text_color(rgb(DEFAULT_COLOR));
    let mut at = 0usize;
    for s in spans_of(line) {
        if s.start > at {
            out = out.child(SharedString::from(line[at..s.start].to_string()));
        }
        out = out.child(text(SharedString::from(line[s.start..s.end].to_string())).text_color(rgb(s.color)));
        at = s.end;
    }
    if at < line.len() {
        out = out.child(SharedString::from(line[at..].to_string()));
    }
    out
}

/// Scroll bars in the manner of Zed's: no track, a thin rounded thumb laid
/// over the content's edge, faint until the pointer is on it. It shows while
/// the view scrolls (and while the pointer is on it), then fades away.
pub(crate) mod bars {
    use super::pal;
    use nsh_base::{ScrollbarEntrance, ScrollbarLook, ScrollbarMode, ScrollbarMotion, ScrollbarTheme};
    use nsh_core::prelude::*;

    /// The shortest a thumb gets, so it stays easy to grab.
    pub(crate) const MIN_THUMB: f32 = 32.0;
    /// Shown while scrolling, not on hover: a hidden `hover` bar would take the
    /// clicks of the 12 pt along every list's edge (a row's buttons there).
    pub(crate) const MODE: ScrollbarMode = ScrollbarMode::Scrolling;

    /// How the bars come and go: a quick fade in, a slower fade out.
    pub(crate) fn motion() -> ScrollbarMotion {
        let mut m = ScrollbarMotion::default();
        m.idle = 1200.0;
        m.enter = 120.0;
        m.exit = 300.0;
        m.entrance = ScrollbarEntrance::Fade;
        m
    }

    /// The thumb: a pill, faint, darker under the pointer and while dragged.
    pub(crate) fn thumb_class() -> String {
        let c = format!("#{:06X}", pal::SCROLL_THUMB);
        format!("w-full h-full rounded-full bg-[{c}]/30 hover:bg-[{c}]/50 active:bg-[{c}]/65 transition-colors duration-150")
    }

    /// The track, along the right edge (vertical) or the bottom (horizontal):
    /// a 12 pt strip whose thumb is 6 pt thick, 8 pt under the pointer.
    pub(crate) fn track_class(vertical: bool) -> &'static str {
        if vertical {
            "absolute inset-y-0 right-0 w-[12px] p-[3px] hover:px-[2px] transition-all duration-150"
        } else {
            "absolute inset-x-0 bottom-0 h-[12px] p-[3px] hover:py-[2px] transition-all duration-150"
        }
    }

    fn look(vertical: bool) -> ScrollbarLook {
        let mut l = ScrollbarLook::default();
        l.class = Some(track_class(vertical).into());
        l.thumb_class = Some(thumb_class().into());
        l
    }

    /// Every scroll view and list of the app draws these bars in place of
    /// the platform's indicator (the Main View draws its own: `grid::bar`).
    pub(crate) fn install() {
        let mut t = ScrollbarTheme::default();
        t.mode = MODE;
        t.motion = motion();
        t.min_thumb_length = px(MIN_THUMB);
        t.vertical = Some(look(true));
        t.horizontal = Some(look(false));
        nsh_base::set_scrollbar_theme(Some(t));
    }
}

/// `n` and `word`, with an `s` unless `n` is 1: "1 file", "3 files".
pub(crate) fn plural<N: std::fmt::Display + PartialEq + From<u8>>(n: N, word: &str) -> String {
    let s = if n == N::from(1) { "" } else { "s" };
    format!("{n} {word}{s}")
}
