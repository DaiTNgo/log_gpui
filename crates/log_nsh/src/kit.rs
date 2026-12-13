//! The design's palette, icons and the small builders every part of the workspace uses.

use crate::file::spans_of;
use nsh_core::element::{ImageSrc, svg};
use nsh_core::prelude::*;
use std::rc::Rc;

/// The workspace palette. Every color of the UI comes from here, named for
/// what it means; the values come from the Theme in use
/// (`log_core::zed_theme`), set by [`pal::apply`]. Colors carry meaning:
/// red is for errors only, amber for warnings only, the accent blue for
/// what can be pressed or is chosen; everything else is neutral or a hue
/// that means none of those. Read a token with `pal::X`.
pub(crate) mod pal {
    use log_core::zed_theme::{LOG_NSH_LIGHT, Tokens};
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

    /// One color token: `0xRRGGBB` (`BACKDROP*`: `0xRRGGBBAA`) of the Theme in use.
    pub struct Token(AtomicU32);

    impl Token {
        pub const fn new(v: u32) -> Token {
            Token(AtomicU32::new(v))
        }
        pub fn get(&self) -> u32 {
            self.0.load(Relaxed)
        }
        fn set(&self, v: u32) {
            self.0.store(v, Relaxed)
        }
    }

    const fn tokens<const N: usize>(v: [u32; N]) -> [Token; N] {
        let mut out = [const { Token::new(0) }; N];
        let mut i = 0;
        while i < N {
            out[i] = Token::new(v[i]);
            i += 1;
        }
        out
    }

    macro_rules! def_pal {
        ($($name:ident = $v:expr),* $(,)?) => {
            $(pub static $name: Token = Token::new(LOG_NSH_LIGHT.$name);)*
            fn set_all(t: &Tokens) {
                $($name.set(t.$name);)*
            }
        };
    }
    log_core::for_each_color_token!(def_pal);

    /// The 16 ANSI colors of the Terminal (black, red, green, yellow, blue,
    /// magenta, cyan, white, then the bright ones).
    pub static ANSI: [Token; 16] = tokens(LOG_NSH_LIGHT.ANSI);
    /// The same 16 as the ground of cells.
    pub static ANSI_BG: [Token; 16] = tokens(LOG_NSH_LIGHT.ANSI_BG);
    /// The ground and the text of each field of the Log Format editor, in template order.
    pub static FIELD_BG: [Token; 7] = tokens(LOG_NSH_LIGHT.FIELD_BG);
    pub static FIELD_FG: [Token; 7] = tokens(LOG_NSH_LIGHT.FIELD_FG);

    static DARK: AtomicBool = AtomicBool::new(false);

    /// Use `t` from now on. The caller builds the windows again (`theme_ui`).
    pub fn apply(t: &Tokens) {
        set_all(t);
        for (tok, v) in ANSI.iter().zip(t.ANSI).chain(ANSI_BG.iter().zip(t.ANSI_BG)) {
            tok.set(v);
        }
        for (tok, v) in FIELD_BG.iter().zip(t.FIELD_BG).chain(FIELD_FG.iter().zip(t.FIELD_FG)) {
            tok.set(v);
        }
        DARK.store(t.dark, Relaxed);
    }

    /// The Theme in use is a dark one.
    pub fn is_dark() -> bool {
        DARK.load(Relaxed)
    }

    /// The Highlight Palette's tone for the Theme in use.
    pub fn tone() -> log_core::palette::Tone {
        if is_dark() { log_core::palette::Tone::Dark } else { log_core::palette::Tone::Light }
    }

    /// `ACCENT` at `alpha` (0..=255), for a ground laid over others.
    pub fn accent_a(alpha: u32) -> u32 {
        (ACCENT.get() << 8) | (alpha & 0xFF)
    }

    /// A row's ground under the pointer: its own ground a little darker
    /// (lighter on a dark Theme), so a chosen or painted row keeps its color.
    pub fn hovered(ground: u32) -> u32 {
        blend(ground, FG.get(), 0.045)
    }

    /// `color` laid over BG at `alpha` (0..1): a lighter ground of the same hue.
    pub fn tint(color: u32, alpha: f32) -> u32 {
        blend(BG.get(), color, alpha)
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

// ----- length tokens ----------------------------------------------------------
// Every length of the UI comes from these, as every color comes from `pal`:
// `sp` for gaps and padding, `radius` for corners, `size` for the boxes of
// controls, `font` for text. All in points.

/// The spacing scale: gaps between things and padding inside them. The
/// whole scale is kept, steps not yet used too.
#[allow(dead_code)]
pub(crate) mod sp {
    pub const XXS: f32 = 2.0;
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 6.0;
    pub const MD: f32 = 8.0;
    pub const LG: f32 = 10.0;
    pub const XL: f32 = 12.0;
}

/// Corner radii.
pub(crate) mod radius {
    /// Key caps, small chips.
    pub const SM: f32 = 3.0;
    /// Buttons, tooltips.
    pub const MD: f32 = 5.0;
    /// Fields.
    pub const LG: f32 = 7.0;
}

/// The boxes of controls.
pub(crate) mod size {
    /// An icon's square.
    pub const ICON: f32 = 14.0;
    /// A button standing alone (`icon_btn`, `bar_btn`).
    pub const BTN: f32 = 24.0;
    /// The empty edge inside an `ICON` box before its stroke begins (the
    /// 16-unit paths start about 2.5 units in, less half the stroke). Taken
    /// off where an icon must line up with text or a box edge.
    pub const ICON_BEARING: f32 = 1.5;
    /// A button inside a field, and the slot of a field's leading icon.
    pub const BTN_SM: f32 = 22.0;
    /// A text field's height.
    pub const FIELD_H: f32 = 30.0;
    /// The inset of a field: its border to its first and last button, the
    /// same on every side (the field's height less its 1 pt borders and a
    /// `BTN_SM`, halved), so both ends of a field look alike.
    pub const FIELD_INSET: f32 = (FIELD_H - 2.0 - BTN_SM) / 2.0;
    /// A bar's height (the view bar).
    pub const BAR_H: f32 = 44.0;
}

/// Text sizes.
pub(crate) mod font {
    /// Key caps.
    pub const XS: f32 = 10.5;
    /// Counts, tooltips.
    pub const SM: f32 = 11.5;
    /// UI text (`ui`).
    pub const MD: f32 = 12.5;
    /// Text typed into a Search field.
    pub const LG: f32 = 13.0;
}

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
    text(s).font_family(SANS).text_size(px(11.0)).font_weight(FontWeight(600)).text_color(rgb(pal::MUTED.get())).whitespace_nowrap()
}

/// A 1 px vertical separator of the bars.
pub(crate) fn vsep() -> View {
    view().w(px(1.0)).h(px(14.0)).mx(px(6.0)).bg(rgb(pal::SEP.get()))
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
        .w(px(size::BTN))
        .h(px(size::BTN))
        .rounded(px(radius::MD))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .bg(move || if on_bg() { rgb(pal::ACCENT_SOFT.get()) } else { rgba(0) })
        .hover(|s| s.bg(rgb(pal::HOVER.get())))
        .label(label)
        .test_id(id)
        .on_press(press)
        .child(icon(path, size::ICON).text_color(move || rgb(if on_fg() { pal::ACCENT.get() } else { pal::MUTED.get() })))
}

/// A toggle of the status bar and the dock footers: no ground while on, only
/// the icon turns accent (off it is muted); a ground shows on hover only.
pub(crate) fn bar_btn(path: &'static str, label: &'static str, id: &'static str, on: impl Fn() -> bool + 'static, press: impl Fn() + 'static) -> View {
    view()
        .w(px(size::BTN))
        .h(px(size::BTN))
        .rounded(px(radius::MD))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(rgb(pal::HOVER.get())))
        .label(label)
        .test_id(id)
        .on_press(press)
        .child(icon(path, size::ICON).text_color(move || rgb(if on() { pal::ACCENT.get() } else { pal::MUTED.get() })))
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
        .border_color(rgb(if ticked { color } else { pal::CONTROL_EDGE.get() }))
        .bg(rgb(if ticked { color } else { pal::BG.get() }))
        .items_center()
        .justify_center()
        .child(icon(mark, size - 4.0).text_color(rgb(pal::BG.get())).opacity(if ticked { 1.0 } else { 0.0 }))
}

/// A switch of the Columns panel.
pub(crate) fn switch(on: bool) -> View {
    view()
        .w(px(24.0))
        .h(px(14.0))
        .rounded(px(7.0))
        .bg(rgb(if on { pal::ACCENT.get() } else { pal::TRACK_OFF.get() }))
        .relative()
        .child(view().absolute().top(px(2.0)).left(px(if on { 12.0 } else { 2.0 })).w(px(10.0)).h(px(10.0)).rounded(px(5.0)).bg(rgb(pal::BG.get())))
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
    let mut out = mono("").text_size(px(size)).text_color(rgb(pal::SYN_TEXT.get()));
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
        let c = format!("#{:06X}", pal::SCROLL_THUMB.get());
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

// ----- buttons --------------------------------------------------------------

/// The HOVER ground under the pointer, on anything that can be pressed.
pub(crate) trait HoverBg: Interactive {
    fn hover_bg(self) -> Self {
        self.hover(|s| s.bg(rgb(pal::HOVER.get())))
    }
}

impl<T: Interactive> HoverBg for T {}

/// Something to press: the pointer cursor, and the HOVER ground under it.
pub(crate) fn pressable() -> View {
    view().cursor_pointer().hover_bg()
}

/// A `w`×`h` button with its icon or glyph in the middle, corners of `radius`.
pub(crate) fn box_btn(w: f32, h: f32, radius: f32) -> View {
    pressable().w(px(w)).h(px(h)).rounded(px(radius)).items_center().justify_center()
}

/// A row to press (a menu item, a list row): its children side by side, centered across.
pub(crate) fn row_btn() -> View {
    pressable().flex_row().items_center()
}

/// A small accent text button ("↑ More above", "+ Add lines").
pub(crate) fn text_btn(label: impl IntoReactive<SharedString>, id: String, press: impl Fn() + 'static) -> View {
    pressable().px(px(6.0)).py(px(1.0)).rounded(px(4.0)).test_id(&id).on_press(press).child(ui(label).text_size(px(11.5)).text_color(rgb(pal::ACCENT.get())))
}
