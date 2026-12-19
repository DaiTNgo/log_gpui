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

    /// A fully clear ground (`0x00000000`), so callers never write `rgba(0)`.
    pub fn clear() -> nsh_core::color::Rgba {
        nsh_core::color::rgba(0)
    }

    /// `color` at `alpha` laid over whatever ground is behind it. Unlike a solid HOVER, it differs from every
    /// ground (BG, DOCK, CHROME, WELL, a selected row) by the same step, so a hover never vanishes into one.
    pub fn overlay(color: u32, alpha: f32) -> nsh_core::color::Rgba {
        nsh_core::color::rgba((color << 8) | (alpha * 255.0).round() as u32)
    }

    /// The ground under the pointer on anything that can be pressed (`HoverBg`).
    pub fn hover_overlay() -> nsh_core::color::Rgba {
        overlay(FG.get(), super::alpha::HOVER_OVERLAY)
    }

    /// The softer one, for the rows of a dense list (`HoverSoft`).
    pub fn soft_hover_overlay() -> nsh_core::color::Rgba {
        overlay(FG.get(), super::alpha::SOFT_HOVER_OVERLAY)
    }

    /// A row's ground under the pointer: its own ground a little darker
    /// (lighter on a dark Theme), so a chosen or painted row keeps its color.
    pub fn hovered(ground: u32) -> u32 {
        blend(ground, FG.get(), super::alpha::ROW_HOVER_BLEND)
    }

    /// A button's ground under the pointer when it sits on a row or tab
    /// that already shows HOVER: HOVER a step darker (lighter on a dark
    /// Theme), so the button stands out from the row around it.
    pub fn hover_in_hover() -> u32 {
        blend(HOVER.get(), FG.get(), super::alpha::HOVER_STRONG)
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
    /// Two panes side by side (Compare).
    pub const COMPARE: &str = "M2 3h5v10H2z M9 3h5v10H9z";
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
    /// A monitor: this computer (no platform's logo).
    pub const COMPUTER: &str = "M2.5 3h11v7.5h-11z M6 13.5h4 M8 10.5v3";
    pub const UP: &str = "M8 13V3 M4 7l4-4 4 4";
    pub const BACK: &str = "M13 8H3 M7 4L3 8l4 4";
    pub const CHECK: &str = "M3.5 8.5l3 3 6-7";
    /// A clock with an arrow going back round it (Search History).
    pub const HISTORY: &str = "M2.8 8a5.2 5.2 0 1 0 1.6-3.8 M2.6 2.4v2.4H5 M8 5.2v3l2 1.3";
    /// A four-point spark: made by an agent.
    pub const AGENT: &str = "M8 2l1.4 4.6L14 8l-4.6 1.4L8 14l-1.4-4.6L2 8l4.6-1.4z";
    /// An eye: Watch (a tab that reads on while another shows).
    /// A prompt: a Terminal.
    pub const TERMINAL: &str = "M3 4.5l3 3.5-3 3.5 M8 11.5h5";
    /// Corners pointing outwards: the larger size.
    pub const EXPAND: &str = "M9.5 2.5h4v4 M6.5 13.5h-4v-4 M13.5 2.5L9 7 M2.5 13.5L7 9";
    pub const EYE: &str = "M1.5 8s2.4-4.5 6.5-4.5S14.5 8 14.5 8s-2.4 4.5-6.5 4.5S1.5 8 1.5 8z M8 6a2 2 0 1 1 0 4a2 2 0 0 1 0-4z";
}

/// The data font: IBM Plex Mono, built in (`fonts`). The rest only shows if
/// registering it failed; `font::MONO_CHAR_W` is Plex Mono's advance.
pub(crate) const MONO: &str = "IBM Plex Mono, Menlo, Consolas, monospace";
/// The UI font: IBM Plex Sans, built in (`fonts`).
pub(crate) const SANS: &str = "IBM Plex Sans, system-ui";

/// The data font the user chose (Settings › Appearance › Data Font and Data
/// Font Size): the family of the log rows and of every monospace text, and
/// the size of the log rows. Process-wide, like [`pal`]: it is set when the
/// setting changes (`settings::apply`), and the windows build their content
/// again to show it.
pub(crate) mod data_font {
    use nsh_core::prelude::SharedString;
    use std::sync::RwLock;
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

    /// The size the log rows have unless the user sets one (pt).
    pub const DEFAULT_SIZE: f32 = super::font::MONO;
    /// The family the app brings (the first of [`super::MONO`]).
    pub const BUILT_IN: &str = "IBM Plex Mono";

    static SIZE: AtomicU32 = AtomicU32::new(DEFAULT_SIZE.to_bits());
    static FAMILY: RwLock<String> = RwLock::new(String::new());

    /// Use `family` (empty: the built-in one) and `size` (pt) from now on.
    pub fn apply(family: &str, size: f32) {
        SIZE.store(size.to_bits(), Relaxed);
        *FAMILY.write().unwrap_or_else(|e| e.into_inner()) = family.trim().to_string();
    }

    /// The size of the log rows, in pt.
    pub fn size() -> f32 {
        f32::from_bits(SIZE.load(Relaxed))
    }

    /// The family list monospace text is drawn with: the one the user chose,
    /// then the built-in stack, so a name that is not installed falls back.
    pub fn family() -> SharedString {
        stack(&FAMILY.read().unwrap_or_else(|e| e.into_inner()))
    }

    /// [`family`] for the name `chosen`.
    fn stack(chosen: &str) -> SharedString {
        if chosen.is_empty() || chosen.eq_ignore_ascii_case(BUILT_IN) {
            SharedString::from(super::MONO)
        } else {
            SharedString::from(format!("{chosen}, {}", super::MONO))
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_chosen_family_comes_first_and_the_built_in_stack_stays_behind_it() {
            assert_eq!(stack("").as_str(), crate::kit::MONO);
            assert_eq!(stack("ibm plex mono").as_str(), crate::kit::MONO);
            assert_eq!(stack("JetBrains Mono").as_str(), format!("JetBrains Mono, {}", crate::kit::MONO));
        }

        #[test]
        fn rows_keep_their_height_at_the_default_size_and_grow_above_it() {
            assert_eq!(row_scale(DEFAULT_SIZE), 1.0);
            assert_eq!(row_scale(8.0), 1.0);
            assert_eq!(row_scale(24.0), 2.0);
        }
    }

    /// About the width of one character of a log row, from its size: Plex
    /// Mono's advance, which other monospace fonts come near (the `+ 1`
    /// character a width leaves covers the difference).
    pub fn char_w() -> f32 {
        size() * (super::font::MONO_CHAR_W / super::font::MONO)
    }

    /// `size` as a multiple of the default one, never below 1: what the rows'
    /// height grows by, so a larger font keeps its room.
    pub fn row_scale(size: f32) -> f32 {
        (size / DEFAULT_SIZE).max(1.0)
    }
}

/// The family monospace text is drawn with now ([`data_font::family`]).
pub(crate) fn mono_family() -> SharedString {
    data_font::family()
}

// ----- length & alpha tokens -------------------------------------------------
// Every length, font weight and opacity of the UI comes from these, as every
// color comes from `pal`: `sp` for gaps and padding, `radius` for corners,
// `size` for the boxes of controls and shared bar/row heights, `font` (and
// `font::weight`) for text and derived glyph metrics, `alpha` for opacities and
// blend ratios. All lengths are in points.
//
// Scale fold decisions (ticket 01):
// - Corner radii: off-scale 4 and 6 fold to 5.0 (`radius::MD`: one button and
//   chip radius); 8.0 is `radius::XL` for dialogs, cards and floating menus;
//   `radius::FULL` (`999.0`) is for pills, circular badges and switch tracks.
// - Gaps and padding: off-scale 5 folds to 4.0 or 6.0 (`sp::XS` or `sp::SM`)
//   and 7 folds to 6.0 or 8.0 (`sp::SM` or `sp::MD`), chosen case by case per
//   part rather than adding off-scale steps; `sp::HAIR` (`1.0`) and `sp::TINY`
//   (`3.0`) cover tight badge/scrollbar insets, while `sp::XL2` (`14.0`),
//   `sp::XXL` (`16.0`), `sp::XXXL` (`20.0`) and `sp::SECTION` (`24.0`) cover
//   card, dialog and page padding.
// - Text sizes: off-scale 7, 10, 13.5, 15 and 20 fold to the nearest `font`
//   step unless a part documents a one-of-a-kind constant with its reason.

/// The spacing scale: gaps between things and padding inside them. The
/// whole scale is kept, steps not yet used too.
#[allow(dead_code)]
pub(crate) mod sp {
    /// 1 pt hairline inset or gap.
    pub const HAIR: f32 = 1.0;
    pub const XXS: f32 = 2.0;
    /// Tight badge or scrollbar track inset.
    pub const TINY: f32 = 3.0;
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 6.0;
    pub const MD: f32 = 8.0;
    pub const LG: f32 = 10.0;
    pub const XL: f32 = 12.0;
    /// Dialog bar inset and footer hint gap.
    pub const XL2: f32 = 14.0;
    /// Card and dialog padding.
    pub const XXL: f32 = 16.0;
    /// Alias of [`XXL`] for large container padding.
    pub const PAD_LG: f32 = XXL;
    /// Wide form row gap and hero padding.
    pub const XXXL: f32 = 20.0;
    /// Section and page padding.
    pub const SECTION: f32 = 24.0;
    /// Alias of [`SECTION`] for large section spacing.
    pub const HUGE: f32 = SECTION;
}

/// Corner radii.
#[allow(dead_code)]
pub(crate) mod radius {
    /// Tiny pips, ruler marks and inline phrase highlights.
    pub const XS: f32 = 2.0;
    /// Key caps, checkboxes, ruler scrollbar thumb.
    pub const SM: f32 = 3.0;
    /// Buttons, chips, list rows, tooltips (off-scale 4 and 6 fold here).
    pub const MD: f32 = 5.0;
    /// Text fields.
    pub const LG: f32 = 7.0;
    /// Dialogs, cards and floating menus.
    pub const XL: f32 = 8.0;
    /// Pills, circular badges, dots and switch tracks.
    pub const FULL: f32 = 999.0;
}

/// The boxes of controls and shared bar/row heights that must agree across parts.
#[allow(dead_code)]
pub(crate) mod size {
    /// Status and tab indicator dot.
    pub const DOT: f32 = 7.0;
    /// Compact chevrons and close glyphs.
    pub const ICON_XS: f32 = 10.0;
    /// Small inline icons.
    pub const ICON_SM: f32 = 12.0;
    /// An icon's square.
    pub const ICON: f32 = 14.0;
    /// Header and empty-state icons.
    pub const ICON_LG: f32 = 16.0;
    /// The empty edge inside an `ICON` box before its stroke begins (the
    /// 16-unit paths start about 2.5 units in, less half the stroke). Taken
    /// off where an icon must line up with text or a box edge.
    pub const ICON_BEARING: f32 = 1.5;
    /// Scrollbar track thickness (and horizontal scrollbar room under rows).
    pub const SCROLL_TRACK: f32 = 12.0;
    /// Overview ruler width.
    pub const RULER_W: f32 = 14.0;
    /// Height of a vertical bar separator (`vsep`).
    pub const SEP_H: f32 = 14.0;
    /// Switch track width, height and thumb diameter (`switch`).
    pub const SWITCH_W: f32 = 24.0;
    pub const SWITCH_H: f32 = 14.0;
    pub const SWITCH_THUMB: f32 = 10.0;
    /// Compact pill badge and status chip height.
    pub const BADGE_H: f32 = 18.0;
    /// Compact inline icon or toggle slot.
    pub const BTN_XS: f32 = 20.0;
    /// A button inside a field, and the slot of a field's leading icon.
    pub const BTN_SM: f32 = 22.0;
    /// A button standing alone (`icon_btn`, `bar_btn`, `action_btn`).
    pub const BTN: f32 = 24.0;
    /// A list row across docks, menus and rule lists.
    pub const ROW_H: f32 = 26.0;
    /// The Column Header and the top band over the overview ruler.
    pub const COL_HEADER_H: f32 = 26.0;
    /// Status bar, dock headers and footers, target/break strips (`STATUS_H`).
    pub const SMALL_BAR_H: f32 = 28.0;
    /// A text field's height.
    pub const FIELD_H: f32 = 30.0;
    /// The inset of a field: its border to its first and last button, the
    /// same on every side (the field's height less its 1 pt borders and a
    /// `BTN_SM`, halved), so both ends of a field look alike.
    pub const FIELD_INSET: f32 = (FIELD_H - 2.0 - BTN_SM) / 2.0;
    /// The workspace tab bar.
    pub const TAB_BAR_H: f32 = 32.0;
    /// The window title bar (and Device files top alignment).
    pub const TITLE_BAR_H: f32 = 34.0;
    /// The Bottom View's tab row and each tab inside a group.
    pub const BOTTOM_ROW_H: f32 = 36.0;
    pub const BOTTOM_TAB_H: f32 = 29.0;
    /// A bar's height (the view bar).
    pub const BAR_H: f32 = 44.0;
}

/// Text sizes, weights and font-derived cell metrics.
#[allow(dead_code)]
pub(crate) mod font {
    /// Key caps and compact badges.
    pub const XS: f32 = 10.5;
    /// Section captions and column headers (`cap`).
    pub const CAP: f32 = 11.0;
    /// Counts, tooltips and secondary hints.
    pub const SM: f32 = 11.5;
    /// Monospace log rows, code and status counts (`mono`).
    pub const MONO: f32 = 12.0;
    /// UI text (`ui`).
    pub const MD: f32 = 12.5;
    /// Text typed into a Search field and prominent labels.
    pub const LG: f32 = 13.0;
    /// Dialog and panel titles.
    pub const TITLE: f32 = 14.0;
    /// Start page and major page headings.
    pub const HERO: f32 = 18.0;

    /// Approximate advance of one cell in [`MONO`] (`7.3` pt at `12.0` pt), for `grid::CHAR_W`.
    pub const MONO_CHAR_W: f32 = MONO * (7.3 / 12.0);
    /// Approximate advance of one uppercase header cell in [`CAP`] (`7.2` pt at `11.0` pt), for `grid.rs`.
    pub const CAP_CHAR_W: f32 = CAP * (7.2 / 11.0);
    /// One tree / JSON Pretty indent step: two `0.6 em` cells of [`MD`] UI text (`15.0` pt at `12.5` pt).
    pub const TREE_INDENT: f32 = 2.0 * MD * 0.6;

    /// Named font weights and `FontWeight` constructors, so callers never write `FontWeight(<number>)`.
    #[allow(dead_code)]
    pub(crate) mod weight {
        use nsh_core::prelude::FontWeight;

        pub const NORMAL: u16 = 400;
        pub const MEDIUM: u16 = 500;
        pub const SEMIBOLD: u16 = 600;
        pub const BOLD: u16 = 700;

        pub const fn regular() -> FontWeight {
            FontWeight(NORMAL)
        }
        pub const fn normal() -> FontWeight {
            FontWeight(NORMAL)
        }
        pub const fn medium() -> FontWeight {
            FontWeight(MEDIUM)
        }
        pub const fn semibold() -> FontWeight {
            FontWeight(SEMIBOLD)
        }
        pub const fn bold() -> FontWeight {
            FontWeight(BOLD)
        }
    }
}

#[allow(unused_imports)]
pub(crate) use font::weight;

/// Opacity, tint/blend ratios and scrollbar thumb percentage tokens.
#[allow(dead_code)]
pub(crate) mod alpha {
    /// Blend ratio of `FG` over a row's own ground under the pointer (`pal::hovered`).
    pub const ROW_HOVER_BLEND: f32 = 0.045;
    /// `FG` laid over the ground under the pointer (`pal::hover_overlay`): about what the solid HOVER was on BG.
    pub const HOVER_OVERLAY: f32 = 0.11;
    /// The same for a dense list's rows (`pal::soft_hover_overlay`).
    pub const SOFT_HOVER_OVERLAY: f32 = 0.055;
    /// Stronger hover blend over colored tabs or chips.
    pub const HOVER_STRONG: f32 = 0.12;
    /// Highlight Rule row tint on a dark Theme.
    pub const ROW_PAINT_DARK: f32 = 0.20;
    /// Subtle idle affordance (e.g. shortcut rebind icon before row hover, ANSI dim).
    pub const FAINT: f32 = 0.35;
    /// Muted control opacity when clean/unchanged.
    pub const MUTED: f32 = 0.40;
    /// Search match highlight tint (`pal::tint`).
    pub const MATCH: f32 = 0.40;
    /// Dimmed Secondary/Unavailable item opacity.
    pub const DIM: f32 = 0.45;
    /// Highlight Rule row tint on a light Theme.
    pub const ROW_PAINT: f32 = 0.45;
    /// Disabled control or stale preview opacity.
    pub const DISABLED: f32 = 0.55;
    /// Current Search match highlight tint (`pal::tint`).
    pub const MATCH_CURRENT: f32 = 0.55;
    /// Switched-off rule or invalid-submit button opacity.
    pub const INACTIVE: f32 = 0.60;

    /// Standard scrollbar thumb opacity percentages (idle / hover / dragged).
    pub const THUMB_IDLE_PCT: u8 = 30;
    pub const THUMB_HOVER_PCT: u8 = 50;
    pub const THUMB_ACTIVE_PCT: u8 = 65;

    /// Overview-ruler scrollbar thumb opacity percentages (idle / border / hover / dragged).
    pub const RULER_IDLE_PCT: u8 = 20;
    pub const RULER_BORDER_PCT: u8 = 25;
    pub const RULER_HOVER_PCT: u8 = 35;
    pub const RULER_ACTIVE_PCT: u8 = 50;
}

// ----- grounds --------------------------------------------------------------

/// A fully clear ground (`rgba(0)`), for controls that paint no fill while idle or off.
pub(crate) fn no_ground() -> Rgba {
    pal::clear()
}

/// [`pal::ACCENT_SOFT`] when `on`, and [`no_ground`] when off.
pub(crate) fn soft_ground(on: bool) -> Rgba {
    if on { rgb(pal::ACCENT_SOFT.get()) } else { no_ground() }
}

// ----- small builders -------------------------------------------------------

/// A stroked icon of the design, in the element's text color.
pub(crate) fn icon(path: &'static str, size: f32) -> nsh_core::element::Svg {
    let markup = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path d="{path}" stroke="currentColor" fill="none" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"/></svg>"#
    );
    svg(ImageSrc::svg_markup(&markup)).w(px(size)).h(px(size)).flex_none()
}

/// The "more" mark (⋯): three filled dots, `size` points square, larger and
/// clearer than a stroked path would draw them.
pub(crate) fn more_dots(size: f32) -> nsh_core::element::Svg {
    const MARKUP: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><g fill="currentColor"><circle cx="3" cy="8" r="1.5"/><circle cx="8" cy="8" r="1.5"/><circle cx="13" cy="8" r="1.5"/></g></svg>"#;
    svg(ImageSrc::svg_markup(MARKUP)).w(px(size)).h(px(size)).flex_none()
}

pub(crate) fn mono(s: impl IntoReactive<SharedString>) -> Text {
    text(s).font_family(mono_family()).text_size(px(data_font::size())).whitespace_nowrap()
}

pub(crate) fn ui(s: impl IntoReactive<SharedString>) -> Text {
    text(s).font_family(SANS).text_size(px(font::MD)).whitespace_nowrap()
}

/// A small caps-like caption (column headers, section headings).
pub(crate) fn cap(s: impl IntoReactive<SharedString>) -> Text {
    text(s)
        .font_family(SANS)
        .text_size(px(font::CAP))
        .font_weight(font::weight::semibold())
        .text_color(rgb(pal::MUTED.get()))
        .whitespace_nowrap()
}

/// A section caption (`font::CAP`, `weight::semibold()`, `pal::MUTED`).
#[allow(dead_code)]
pub(crate) fn section_cap(title: impl IntoReactive<SharedString>) -> Text {
    cap(title)
}

/// A 1 px vertical separator of the bars.
pub(crate) fn vsep() -> View {
    view().w(px(1.0)).h(px(size::SEP_H)).mx(px(sp::SM)).bg(rgb(pal::SEP.get()))
}

pub(crate) fn spacer() -> View {
    view().flex_1()
}

pub(crate) fn dot(color: u32, size: f32) -> View {
    view().w(px(size)).h(px(size)).rounded(px(radius::FULL)).bg(rgb(color)).flex_none()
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
        .bg(move || soft_ground(on_bg()))
        .hover_bg()
        .label(label)
        .test_id(id)
        .on_press(press)
        .child(icon(path, size::ICON).text_color(move || rgb(if on_fg() { pal::ACCENT.get() } else { pal::MUTED.get() })))
}

/// A toggle of the status bar and the dock footers: no ground while on, only
/// the icon turns accent (off it is muted); a ground shows on hover only.
pub(crate) fn bar_btn(path: &'static str, label: impl IntoReactive<SharedString>, id: &'static str, on: impl Fn() -> bool + 'static, press: impl Fn() + 'static) -> View {
    view()
        .w(px(size::BTN))
        .h(px(size::BTN))
        .rounded(px(radius::MD))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover_bg()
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
        .rounded(px(radius::SM))
        .border_1()
        .border_color(rgb(if ticked { color } else { pal::CONTROL_EDGE.get() }))
        .bg(rgb(if ticked { color } else { pal::BG.get() }))
        .items_center()
        .justify_center()
        .child(icon(mark, (size - sp::XS).max(0.0)).text_color(rgb(pal::BG.get())).opacity(if ticked { 1.0 } else { 0.0 }))
}

/// A switch of the Columns and Settings panels.
pub(crate) fn switch(on: bool) -> View {
    let thumb_on_x = size::SWITCH_W - size::SWITCH_THUMB - sp::XXS;
    view()
        .w(px(size::SWITCH_W))
        .h(px(size::SWITCH_H))
        .rounded(px(radius::FULL))
        .bg(rgb(if on { pal::ACCENT.get() } else { pal::TRACK_OFF.get() }))
        .relative()
        .child(
            view()
                .absolute()
                .top(px(sp::XXS))
                .left(px(if on { thumb_on_x } else { sp::XXS }))
                .w(px(size::SWITCH_THUMB))
                .h(px(size::SWITCH_THUMB))
                .rounded(px(radius::FULL))
                .bg(rgb(pal::BG.get())),
        )
}

/// A color as `#rrggbb` (an `0xRRGGBB` color; any bits above them are dropped).
pub(crate) fn css_hex(color: u32) -> String {
    format!("#{:06x}", color & 0x00ff_ffff)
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
    use super::{alpha, pal, radius, size, sp};
    use nsh_base::{ScrollbarEntrance, ScrollbarLook, ScrollbarMode, ScrollbarMotion, ScrollbarTheme};
    use nsh_core::prelude::*;

    /// The shortest a thumb gets, so it stays easy to grab.
    pub(crate) const MIN_THUMB: f32 = 32.0;
    /// Shown while scrolling, not on hover: a hidden `hover` bar would take the
    /// clicks of the 12 pt along every list's edge (a row's buttons there).
    pub(crate) const MODE: ScrollbarMode = ScrollbarMode::Scrolling;
    /// The Main View's bars (`grid::bar`) also show while the pointer is on
    /// their edge strip, so the thumb can be grabbed without scrolling first.
    /// The cost: the hidden strip takes the pointer (the ruler, and the rows'
    /// bottom 12 pt), which is why the other lists stay on `MODE`.
    pub(crate) const MAIN_MODE: ScrollbarMode = ScrollbarMode::Hover;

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
        let (idle, hover, active) = (alpha::THUMB_IDLE_PCT, alpha::THUMB_HOVER_PCT, alpha::THUMB_ACTIVE_PCT);
        format!("w-full h-full rounded-full bg-[{c}]/{idle} hover:bg-[{c}]/{hover} active:bg-[{c}]/{active} transition-colors duration-150")
    }

    /// The vertical scrollbar thumb laid over the overview ruler (`grid::bar`):
    /// see-through so the error, warning and match marks stay visible beneath it.
    #[allow(dead_code)]
    pub(crate) fn ruler_thumb_class() -> String {
        let c = format!("#{:06X}", pal::SCROLL_THUMB.get());
        let r = radius::SM as u32;
        let (idle, border, hover, active) = (
            alpha::RULER_IDLE_PCT,
            alpha::RULER_BORDER_PCT,
            alpha::RULER_HOVER_PCT,
            alpha::RULER_ACTIVE_PCT,
        );
        format!("w-full h-full rounded-[{r}px] bg-[{c}]/{idle} border border-[{c}]/{border} hover:bg-[{c}]/{hover} active:bg-[{c}]/{active} transition-colors duration-150")
    }

    /// The track, along the right edge (vertical) or the bottom (horizontal):
    /// a `size::SCROLL_TRACK` strip whose thumb thickens under the pointer.
    pub(crate) fn track_class(vertical: bool) -> String {
        let track = size::SCROLL_TRACK as u32;
        let inset = sp::TINY as u32;
        let hover_inset = sp::XXS as u32;
        if vertical {
            format!("absolute inset-y-0 right-0 w-[{track}px] p-[{inset}px] hover:px-[{hover_inset}px] transition-all duration-150")
        } else {
            format!("absolute inset-x-0 bottom-0 h-[{track}px] p-[{inset}px] hover:py-[{hover_inset}px] transition-all duration-150")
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
        self.hover(|s| s.bg(pal::hover_overlay()))
    }
}

impl<T: Interactive> HoverBg for T {}

/// The softer ground under the pointer, for the rows of a dense list.
pub(crate) trait HoverSoft: Interactive {
    fn hover_soft(self) -> Self {
        self.hover(|s| s.bg(pal::soft_hover_overlay()))
    }
}

impl<T: Interactive> HoverSoft for T {}

/// A row that may be selected, under the pointer: the selected ground one step
/// darker when it is (a selection keeps its tint), else HOVER.
pub(crate) fn row_hover_ground(selected: bool, selected_ground: u32) -> u32 {
    if selected { pal::hovered(selected_ground) } else { pal::HOVER.get() }
}

/// The hover ground of a row that may be `on` (selected, painted `selected_ground`):
/// use it in place of `hover_bg()` on such a row, or the pointer turns the selection gray.
pub(crate) trait HoverRow: Interactive {
    fn hover_row(self, on: bool, selected_ground: u32) -> Self {
        self.hover(move |s| s.bg(rgb(row_hover_ground(on, selected_ground))))
    }
}

impl<T: Interactive> HoverRow for T {}

/// The stronger ground under the pointer, for a button inside a row or tab
/// that already shows HOVER (`pal::hover_in_hover`).
pub(crate) trait HoverInHoverBg: Interactive {
    fn hover_in_hover_bg(self) -> Self {
        self.hover(|s| s.bg(rgb(pal::hover_in_hover())))
    }
}

impl<T: Interactive> HoverInHoverBg for T {}

/// A `w`×`h` button inside a row or tab: the pointer cursor, and the
/// stronger hover ground, so it shows over the row's own HOVER.
pub(crate) fn inner_box_btn(w: f32, h: f32, radius: f32) -> View {
    view().cursor_pointer().hover_in_hover_bg().w(px(w)).h(px(h)).rounded(px(radius)).items_center().justify_center()
}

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

/// A small inline accent text button ("↑ More above", "+ Add lines").
pub(crate) fn text_btn(label: impl IntoReactive<SharedString>, id: impl AsRef<str>, press: impl Fn() + 'static) -> View {
    pressable()
        .px(px(sp::SM))
        .py(px(1.0))
        .rounded(px(radius::MD))
        .test_id(id.as_ref())
        .on_press(press)
        .child(ui(label).text_size(px(font::SM)).text_color(rgb(pal::ACCENT.get())))
}

// ----- repeated controls (tickets 03, 04, 25) --------------------------------

fn soft_toggle_base(id: impl AsRef<str>, on: Rc<dyn Fn() -> bool>, press: impl Fn() + 'static) -> View {
    let (on_bg, on_hover) = (on.clone(), on);
    view()
        .h(px(size::BTN_SM))
        .flex_none()
        .flex_row()
        .items_center()
        .justify_center()
        .rounded(px(radius::MD))
        .cursor_pointer()
        .bg(move || soft_ground(on_bg()))
        .hover(move |s| {
            s.bg(rgb(if on_hover() {
                pal::hovered(pal::ACCENT_SOFT.get())
            } else {
                pal::HOVER.get()
            }))
        })
        .test_id(id.as_ref())
        .on_press(press)
}

/// An unlabelled soft-accent toggle container (`BTN_SM`×`BTN_SM` by default;
/// callers may chain `.w`/`.h`/`.px` and `.child(...)`), painting [`soft_ground`]
/// when `on` and keeping its exact box in both states.
#[allow(dead_code)]
pub(crate) fn soft_toggle_box(id: impl AsRef<str>, on: impl Fn() -> bool + 'static, press: impl Fn() + 'static) -> View {
    soft_toggle_base(id, Rc::new(on), press).w(px(size::BTN_SM))
}

/// A text toggle chip/button that paints [`pal::ACCENT_SOFT`] ground and
/// [`pal::ACCENT`] text when `on`, [`no_ground`] and [`pal::MUTED`] text when
/// off, with fixed dimensions and a single font weight in both states.
#[allow(dead_code)]
pub(crate) fn soft_toggle(
    label: impl IntoReactive<SharedString>,
    id: impl AsRef<str>,
    on: impl Fn() -> bool + 'static,
    press: impl Fn() + 'static,
) -> View {
    let on: Rc<dyn Fn() -> bool> = Rc::new(on);
    let on_fg = on.clone();
    soft_toggle_base(id, on, press)
        .px(px(sp::SM))
        .child(
            ui(label)
                .text_size(px(font::SM))
                .text_color(move || rgb(if on_fg() { pal::ACCENT.get() } else { pal::MUTED.get() })),
        )
}

/// A 28 pt small bar (status bar, dock header or footer, target or break strip),
/// with a 1 pt top (`top_border == true`) or bottom (`false`) line in [`pal::LINE`].
#[allow(dead_code)]
pub(crate) fn small_bar(top_border: bool) -> View {
    let v = view()
        .h(px(size::SMALL_BAR_H))
        .flex_none()
        .flex_row()
        .items_center()
        .px(px(sp::MD))
        .bg(rgb(pal::DOCK.get()));
    let v = if top_border { v.border_t(px(1.0)) } else { v.border_b(px(1.0)) };
    v.border_color(rgb(pal::LINE.get()))
}

/// A 26 pt list row across docks, menus and rule lists: [`pal::ACCENT_SOFT`]
/// ground when `selected`, [`no_ground`] otherwise, and a hover ground that
/// preserves selection tint. Never varies font weight by `selected` (ticket 25).
#[allow(dead_code)]
pub(crate) fn list_row(selected: bool) -> View {
    let hover = if selected { pal::hovered(pal::ACCENT_SOFT.get()) } else { pal::HOVER.get() };
    view()
        .h(px(size::ROW_H))
        .flex_none()
        .flex_row()
        .items_center()
        .px(px(sp::MD))
        .gap(px(sp::SM))
        .cursor_pointer()
        .bg(soft_ground(selected))
        .hover(move |s| s.bg(rgb(hover)))
}

/// Reactive variant of [`list_row`] driven by a signal/closure `selected`.
#[allow(dead_code)]
pub(crate) fn list_row_on(selected: impl Fn() -> bool + 'static) -> View {
    let selected = Rc::new(selected);
    let (sel_bg, sel_hover) = (selected.clone(), selected);
    view()
        .h(px(size::ROW_H))
        .flex_none()
        .flex_row()
        .items_center()
        .px(px(sp::MD))
        .gap(px(sp::SM))
        .cursor_pointer()
        .bg(move || soft_ground(sel_bg()))
        .hover(move |s| {
            s.bg(rgb(if sel_hover() {
                pal::hovered(pal::ACCENT_SOFT.get())
            } else {
                pal::HOVER.get()
            }))
        })
}

/// A 24 pt primary or secondary action button with an enabled flag: both
/// variants carry `.border_1()` so primary, secondary, hover and disabled states
/// share the exact same outer box and never shift by 2 pt.
#[allow(dead_code)]
pub(crate) fn action_btn_state(
    label: impl Into<SharedString>,
    id: impl AsRef<str>,
    primary: bool,
    enabled: bool,
    press: impl Fn() + 'static,
) -> View {
    let (bg_c, border_c, fg_c, hover_bg, hover_border) = if primary {
        (
            pal::ACCENT.get(),
            pal::ACCENT.get(),
            pal::BG.get(),
            pal::ACCENT_HOVER.get(),
            pal::ACCENT_HOVER.get(),
        )
    } else {
        (
            pal::BG.get(),
            pal::CONTROL_EDGE.get(),
            pal::FG.get(),
            pal::HOVER.get(),
            pal::CONTROL_EDGE.get(),
        )
    };
    let v = view()
        .h(px(size::BTN))
        .flex_none()
        .flex_row()
        .items_center()
        .justify_center()
        .px(px(sp::LG))
        .rounded(px(radius::MD))
        .border_1()
        .border_color(rgb(border_c))
        .bg(rgb(bg_c))
        .test_id(id.as_ref())
        .child(ui(label.into()).text_color(rgb(fg_c)).font_weight(font::weight::medium()));
    if enabled {
        v.cursor_pointer()
            .hover(move |s| s.bg(rgb(hover_bg)).border_color(rgb(hover_border)))
            .on_press(press)
    } else {
        v.opacity(alpha::DISABLED)
    }
}

/// Alias of [`action_btn_state`] for primary/secondary text action buttons with `enabled` state.
#[allow(dead_code)]
pub(crate) fn text_btn_state(
    label: impl Into<SharedString>,
    id: impl AsRef<str>,
    primary: bool,
    enabled: bool,
    press: impl Fn() + 'static,
) -> View {
    action_btn_state(label, id, primary, enabled, press)
}

/// Enabled 24 pt primary (`primary == true`) or secondary (`false`) action button.
#[allow(dead_code)]
pub(crate) fn action_btn(
    label: impl Into<SharedString>,
    id: impl AsRef<str>,
    primary: bool,
    press: impl Fn() + 'static,
) -> View {
    action_btn_state(label, id, primary, true, press)
}

/// A 30 pt text field container matching `view_bar.rs`: `radius::LG`, 1 pt
/// border ([`pal::ACCENT_RING`] when `focused`, [`pal::LINE`] when idle) on [`pal::BG`].
#[allow(dead_code)]
pub(crate) fn field_box(focused: bool) -> View {
    view()
        .h(px(size::FIELD_H))
        .flex_row()
        .items_center()
        .gap(px(sp::XS))
        .px(px(sp::MD))
        .rounded(px(radius::LG))
        .border_1()
        .border_color(rgb(if focused { pal::ACCENT_RING.get() } else { pal::LINE.get() }))
        .bg(rgb(pal::BG.get()))
}

/// Reactive variant of [`field_box`], updating border color without rebuilding child inputs.
#[allow(dead_code)]
pub(crate) fn field_box_on(focused: impl Fn() -> bool + 'static) -> View {
    view()
        .h(px(size::FIELD_H))
        .flex_row()
        .items_center()
        .gap(px(sp::XS))
        .px(px(sp::MD))
        .rounded(px(radius::LG))
        .border_1()
        .border_color(move || rgb(if focused() { pal::ACCENT_RING.get() } else { pal::LINE.get() }))
        .bg(rgb(pal::BG.get()))
}

/// A compact rounded-full pill count badge (`radius::FULL`, `px(sp::SM)`, `font::XS`).
#[allow(dead_code)]
pub(crate) fn pill_badge(text_: impl IntoReactive<SharedString>) -> View {
    view()
        .h(px(size::BADGE_H))
        .flex_none()
        .flex_row()
        .items_center()
        .justify_center()
        .px(px(sp::SM))
        .rounded(px(radius::FULL))
        .bg(rgb(pal::CHROME.get()))
        .child(mono(text_).text_size(px(font::XS)).text_color(rgb(pal::MUTED.get())))
}

/// A compact status or tag chip (`radius::MD`, `px(sp::SM)`, `font::XS`) in `fg` on `bg`.
#[allow(dead_code)]
pub(crate) fn chip(text_: impl IntoReactive<SharedString>, fg: u32, bg: u32) -> View {
    view()
        .h(px(size::BADGE_H))
        .flex_none()
        .flex_row()
        .items_center()
        .justify_center()
        .px(px(sp::SM))
        .rounded(px(radius::MD))
        .bg(rgb(bg))
        .child(ui(text_).text_size(px(font::XS)).text_color(rgb(fg)))
}

/// A keyboard shortcut cap (`⌃G`, `⌘⌥1`): `font::XS` monospace in a 1 pt
/// [`pal::LINE`] bordered `radius::SM` box on [`pal::DOCK`].
#[allow(dead_code)]
pub(crate) fn key_cap(keys: impl IntoReactive<SharedString>) -> View {
    view()
        .flex_none()
        .flex_row()
        .items_center()
        .px(px(sp::XS))
        .py(px(1.0))
        .rounded(px(radius::SM))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::DOCK.get()))
        .child(mono(keys).text_size(px(font::XS)).text_color(rgb(pal::MUTED.get())))
}

/// A modal dialog, card or floating menu surface (`radius::XL`, 1 pt [`pal::SEP`] border on [`pal::BG`]).
#[allow(dead_code)]
pub(crate) fn dialog_surface(width: f32) -> View {
    view()
        .w(px(width))
        .rounded(px(radius::XL))
        .border_1()
        .border_color(rgb(pal::SEP.get()))
        .bg(rgb(pal::BG.get()))
}

/// A segmented choice holder (`pal::CHROME` track with `sp::XXS` padding and gap).
#[allow(dead_code)]
pub(crate) fn segment_bar() -> View {
    view()
        .flex_row()
        .p(px(sp::XXS))
        .gap(px(sp::XXS))
        .rounded(px(radius::MD))
        .bg(rgb(pal::CHROME.get()))
}

/// One segment inside [`segment_bar`]: [`pal::BG`] ground and [`pal::FG`] text
/// when `on`, [`no_ground`] and [`pal::MUTED`] when off, with a single font
/// weight in both states so adjacent segments never shift (ticket 25).
#[allow(dead_code)]
pub(crate) fn segment_btn(
    label: impl IntoReactive<SharedString>,
    id: impl AsRef<str>,
    on: impl Fn() -> bool + 'static,
    press: impl Fn() + 'static,
) -> View {
    let on = Rc::new(on);
    let (on_bg, on_fg) = (on.clone(), on);
    view()
        .h(px(size::BTN_SM))
        .flex_none()
        .flex_row()
        .items_center()
        .justify_center()
        .px(px(sp::LG))
        .rounded(px(radius::SM))
        .cursor_pointer()
        .bg(move || if on_bg() { rgb(pal::BG.get()) } else { no_ground() })
        .test_id(id.as_ref())
        .on_press(press)
        .child(
            ui(label)
                .text_size(px(font::MONO))
                .text_color(move || rgb(if on_fg() { pal::FG.get() } else { pal::MUTED.get() })),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spacing_radius_size_and_font_scales_are_strictly_ordered() {
        assert!(sp::HAIR < sp::XXS && sp::XXS < sp::TINY && sp::TINY < sp::XS);
        assert!(sp::XS < sp::SM && sp::SM < sp::MD && sp::MD < sp::LG && sp::LG < sp::XL);
        assert!(sp::XL < sp::XL2 && sp::XL2 < sp::XXL && sp::XXL < sp::XXXL && sp::XXXL < sp::SECTION);
        assert_eq!(sp::PAD_LG, sp::XXL);
        assert_eq!(sp::HUGE, sp::SECTION);

        assert!(radius::XS < radius::SM && radius::SM < radius::MD && radius::MD < radius::LG);
        assert!(radius::LG < radius::XL && radius::XL < radius::FULL);

        assert!(font::XS < font::CAP && font::CAP < font::SM && font::SM < font::MONO);
        assert!(font::MONO < font::MD && font::MD < font::LG && font::LG < font::TITLE && font::TITLE < font::HERO);

        assert!(size::BTN_XS < size::BTN_SM && size::BTN_SM < size::BTN && size::BTN < size::ROW_H);
        assert_eq!(size::ROW_H, size::COL_HEADER_H);
        assert!(size::ROW_H < size::SMALL_BAR_H && size::SMALL_BAR_H < size::FIELD_H);
        assert!(size::FIELD_H < size::TAB_BAR_H && size::TAB_BAR_H < size::TITLE_BAR_H);
        assert!(size::TITLE_BAR_H < size::BOTTOM_ROW_H && size::BOTTOM_ROW_H < size::BAR_H);
        assert!(size::BOTTOM_TAB_H < size::BOTTOM_ROW_H);
    }

    #[test]
    fn derived_text_metrics_and_weights_match_design_values() {
        assert!((font::MONO_CHAR_W - 7.3).abs() < 1e-5);
        assert!((font::CAP_CHAR_W - 7.2).abs() < 1e-5);
        assert!((font::TREE_INDENT - 15.0).abs() < 1e-5);
        assert_eq!(size::FIELD_INSET, 3.0);

        assert_eq!(font::weight::regular(), FontWeight(400));
        assert_eq!(font::weight::normal(), FontWeight(400));
        assert_eq!(font::weight::medium(), FontWeight(500));
        assert_eq!(font::weight::semibold(), FontWeight(600));
        assert_eq!(font::weight::bold(), FontWeight(700));
    }

    #[test]
    fn ground_and_scrollbar_class_helpers_reflect_tokens() {
        assert_eq!(u32::from(no_ground()), 0);
        assert_eq!(soft_ground(false), no_ground());
        assert_eq!(soft_ground(true), rgb(pal::ACCENT_SOFT.get()));

        let thumb = bars::thumb_class();
        assert!(thumb.contains("/30") && thumb.contains("hover:") && thumb.contains("/50") && thumb.contains("/65"));

        let ruler = bars::ruler_thumb_class();
        assert!(ruler.contains("rounded-[3px]") && ruler.contains("/20") && ruler.contains("/25") && ruler.contains("/35") && ruler.contains("/50"));

        assert_eq!(
            bars::track_class(true),
            "absolute inset-y-0 right-0 w-[12px] p-[3px] hover:px-[2px] transition-all duration-150"
        );
        assert_eq!(
            bars::track_class(false),
            "absolute inset-x-0 bottom-0 h-[12px] p-[3px] hover:py-[2px] transition-all duration-150"
        );
    }

    #[test]
    fn repeated_control_builders_construct_without_panicking() {
        let _ = small_bar(true);
        let _ = small_bar(false);
        let _ = list_row(false);
        let _ = list_row(true);
        let _ = list_row_on(|| true);
        let _ = soft_toggle("Pretty", "pretty", || true, || {});
        let _ = action_btn("Save", "save", true, || {});
        let _ = action_btn("Cancel", "cancel", false, || {});
        let _ = text_btn_state("Apply", "apply", true, false, || {});
        let _ = text_btn("↑ More above", "more-above", || {});
        let _ = field_box(false);
        let _ = field_box(true);
        let _ = field_box_on(|| false);
        let _ = pill_badge("42");
        let _ = chip("On", pal::OK_TEXT.get(), pal::OK_SOFT.get());
        let _ = key_cap("⌃G");
        let _ = dialog_surface(400.0);
        let _ = section_cap("COLUMNS");
        let _ = segment_bar().child(segment_btn("SSH", "seg-ssh", || true, || {}));
    }
}
