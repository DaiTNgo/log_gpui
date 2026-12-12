//! The design's palette, icons and the small builders every part of the workspace uses.

use crate::file::{DEFAULT_COLOR, spans_of};
use nsh_core::element::{ImageSrc, svg};
use nsh_core::prelude::*;
use std::rc::Rc;

/// The workspace palette (the light look of the redesign canvas).
pub(crate) mod pal {
    pub const BG: u32 = 0xFFFFFF;
    pub const CHROME: u32 = 0xEEF0F4;
    pub const DOCK: u32 = 0xF7F8FA;
    pub const LINE: u32 = 0xDFE3EA;
    pub const LINE_SOFT: u32 = 0xEBEEF2;
    pub const CELL_LINE: u32 = 0xE6E9EE;
    pub const SEP: u32 = 0xD5D9E0;
    pub const FG: u32 = 0x1F2430;
    pub const FG2: u32 = 0x3A4250;
    pub const MUTED: u32 = 0x5B6474;
    pub const HINT: u32 = 0x6E7787;
    pub const FAINT: u32 = 0x8A93A1;
    pub const GHOST: u32 = 0xA3ABB8;
    pub const ACCENT: u32 = 0x1D5BD6;
    pub const ACCENT_SOFT: u32 = 0xDCE5F6;
    pub const ACCENT_BORDER: u32 = 0xC9D3E4;
    pub const HOVER: u32 = 0xE8EBF0;
    pub const ROW_HOVER: u32 = 0xF5F7FA;
    pub const SELECTED: u32 = 0xEEF3FC;
    pub const RULER: u32 = 0xFAFBFC;
    pub const ERROR: u32 = 0xC2362F;
    pub const WARN: u32 = 0xE09A3A;
    pub const WARN_DOT: u32 = 0xD98A1E;
    pub const TRACK_OFF: u32 = 0xC9D0DB;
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
