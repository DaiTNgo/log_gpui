//! Color math on `0xRRGGBB`, in one place: HSL to RGB, WCAG luminance and
//! contrast, mixing two colors, and the hue of a color. The Highlight
//! Palette, the Phrase colors and the Value Colors all use these.

/// `0xRRGGBB` of an HSL color: `hue` in degrees (any value, negative ones
/// wrap around), saturation and lightness in `0..=1`.
pub fn hsl_to_rgb(hue: f32, s: f32, l: f32) -> u32 {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let h = hue.rem_euclid(360.0) / 60.0;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let byte = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u32;
    (byte(r) << 16) | (byte(g) << 8) | byte(b)
}

/// WCAG relative luminance, `0` black to `1` white.
pub(crate) fn relative_luminance(rgb: u32) -> f32 {
    let channel = |shift: u32| {
        let c = ((rgb >> shift) & 0xFF) as f32 / 255.0;
        if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

/// WCAG contrast ratio between two colors, `1` to `21`.
pub fn contrast_ratio(a: u32, b: u32) -> f32 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// `base` laid over `page`, keeping `keep` (`0..=1`) of `base`.
pub(crate) fn mix(base: u32, page: u32, keep: f32) -> u32 {
    let ch = |shift: u32| {
        let b = ((base >> shift) & 0xFF) as f32;
        let p = ((page >> shift) & 0xFF) as f32;
        (b * keep + p * (1.0 - keep)).round() as u32
    };
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

/// The hue of a color, in degrees (`0` for a grey).
pub fn hue_of(rgb: u32) -> f32 {
    let ch = |shift: u32| ((rgb >> shift) & 0xFF) as f32 / 255.0;
    let (r, g, b) = (ch(16), ch(8), ch(0));
    let max = r.max(g).max(b);
    let d = max - r.min(g).min(b);
    if d <= f32::EPSILON {
        return 0.0;
    }
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    h * 60.0
}
