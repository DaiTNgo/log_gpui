//! Highlight Palette: 10 colors × 3 shades shared by Markers and Highlight
//! Rules, plus free colors from the color picker and the Recent row.
//!
//! The palette is a set of tokens with their own values for the light and the
//! dark theme, so the text on a painted background stays readable in both.

pub use crate::color_math::contrast_ratio;
use crate::color_math::{hsl_to_rgb, mix};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Hue {
    Red,
    Orange,
    Amber,
    Lime,
    Green,
    Teal,
    Cyan,
    Blue,
    Purple,
    Pink,
}

impl Hue {
    pub const ALL: [Hue; 10] = [
        Hue::Red,
        Hue::Orange,
        Hue::Amber,
        Hue::Lime,
        Hue::Green,
        Hue::Teal,
        Hue::Cyan,
        Hue::Blue,
        Hue::Purple,
        Hue::Pink,
    ];

    /// Hue angle in degrees.
    fn degrees(self) -> f32 {
        match self {
            Hue::Red => 0.0,
            Hue::Orange => 24.0,
            Hue::Amber => 43.0,
            Hue::Lime => 80.0,
            Hue::Green => 140.0,
            Hue::Teal => 172.0,
            Hue::Cyan => 190.0,
            Hue::Blue => 217.0,
            Hue::Purple => 270.0,
            Hue::Pink => 330.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Shade {
    Light,
    Medium,
    Strong,
}

impl Shade {
    pub const ALL: [Shade; 3] = [Shade::Light, Shade::Medium, Shade::Strong];
}

/// Which theme a color is resolved for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Light,
    Dark,
}

/// A color chosen by the user: a palette token or a free `#RRGGBB`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HighlightColor {
    Palette { hue: Hue, shade: Shade },
    Custom(String),
}

impl HighlightColor {
    pub fn palette(hue: Hue, shade: Shade) -> Self {
        HighlightColor::Palette { hue, shade }
    }

    /// A free color from a `#RRGGBB` text; `None` when the text is no color.
    pub fn custom(hex: &str) -> Option<Self> {
        parse_hex(hex).map(|rgb| HighlightColor::Custom(format_hex(rgb)))
    }

    /// The color as `0xRRGGBB` for `tone`.
    pub fn rgb(&self, tone: Tone) -> u32 {
        match self {
            HighlightColor::Palette { hue, shade } => palette_rgb(*hue, *shade, tone),
            HighlightColor::Custom(hex) => parse_hex(hex).unwrap_or(0x808080),
        }
    }

    /// The same color one step lighter or stronger, for the row and cell
    /// paint of a Highlight Rule. A palette color moves to the given shade of
    /// its hue; a free color is mixed toward the page background.
    pub fn with_weight(&self, weight: Weight, tone: Tone) -> u32 {
        match self {
            HighlightColor::Palette { hue, .. } => {
                let shade = match weight {
                    Weight::Row => Shade::Light,
                    Weight::Cell => Shade::Medium,
                };
                palette_rgb(*hue, shade, tone)
            }
            HighlightColor::Custom(_) => {
                let base = self.rgb(tone);
                let page = match tone {
                    Tone::Light => 0xFFFFFF,
                    Tone::Dark => 0x1E1E1E,
                };
                let keep = match weight {
                    Weight::Row => 0.28,
                    Weight::Cell => 0.55,
                };
                mix(base, page, keep)
            }
        }
    }
}

/// How strongly a Highlight Rule paints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    /// The whole matching row.
    Row,
    /// The cell that meets the condition.
    Cell,
}

/// The color of palette cell `(hue, shade)` for `tone` as `0xRRGGBB`.
///
/// The lightness starts from the shade's value and is moved away from the
/// middle until the text color of the theme reads on it (contrast 4.5), so
/// every cell of every hue keeps its text readable.
pub fn palette_rgb(hue: Hue, shade: Shade, tone: Tone) -> u32 {
    let (s, mut l) = match (tone, shade) {
        (Tone::Light, Shade::Light) => (0.90, 0.89),
        (Tone::Light, Shade::Medium) => (0.85, 0.79),
        (Tone::Light, Shade::Strong) => (0.80, 0.68),
        (Tone::Dark, Shade::Light) => (0.45, 0.20),
        (Tone::Dark, Shade::Medium) => (0.50, 0.27),
        (Tone::Dark, Shade::Strong) => (0.55, 0.36),
    };
    // On the light theme the text is dark, so the paint gets lighter; on the
    // dark theme the text is light, so the paint gets darker.
    let (text, step) = match tone {
        Tone::Light => (text_rgb(Tone::Dark), 0.01),
        Tone::Dark => (text_rgb(Tone::Light), -0.01),
    };
    let mut rgb = hsl_to_rgb(hue.degrees(), s, l);
    while contrast_ratio(rgb, text) < 4.6 && (0.05..=0.97).contains(&(l + step)) {
        l += step;
        rgb = hsl_to_rgb(hue.degrees(), s, l);
    }
    rgb
}

/// Text color for `tone`: the near-white or near-black used on paint.
fn text_rgb(tone: Tone) -> u32 {
    match tone {
        Tone::Light => 0xF5F5F5,
        Tone::Dark => 0x141414,
    }
}

/// The colors used most recently, newest first, at most [`MAX_RECENT`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentColors {
    colors: Vec<HighlightColor>,
}

impl RecentColors {
    pub(crate) fn new() -> Self {
        Self::default()
    }
}

/// `#RRGGBB` (or `RRGGBB`) as `0xRRGGBB`.
fn parse_hex(text: &str) -> Option<u32> {
    let t = text.trim().trim_start_matches('#');
    if t.len() != 6 || !t.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(t, 16).ok()
}

pub fn format_hex(rgb: u32) -> String {
    format!("#{:06X}", rgb & 0xFFFFFF)
}
