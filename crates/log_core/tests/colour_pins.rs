//! Pins a handful of the colors the app paints, so moving the color math
//! (HSL, luminance, contrast, mixing) to one place shifts none of them.

use log_core::palette::{HighlightColor, Hue, Shade, Tone, Weight, contrast_ratio, palette_rgb};
use log_core::search_color::{FIXED_HUES, hsl_to_rgb, phrase_rgb};
use log_core::value_color::{hue_of, text_rgb_for_hue};

const TONES: [Tone; 2] = [Tone::Light, Tone::Dark];

#[test]
fn palette_cells_keep_their_colors() {
    let got: Vec<u32> = TONES
        .iter()
        .flat_map(|&tone| Hue::ALL.iter().flat_map(move |&hue| Shade::ALL.iter().map(move |&shade| palette_rgb(hue, shade, tone))))
        .collect();
    #[rustfmt::skip]
    let want = [
        0xFCCACA, 0xF79C9C, 0xEF6C6C, 0xFCDECA, 0xF7C09C, 0xEFA06C, 0xFCEECA, 0xF7DD9C, 0xEFCA6C, 0xEBFCCA,
        0xD9F79C, 0xC3EF6C, 0xCAFCDB, 0x9CF7BA, 0x6CEF98, 0xCAFCF5, 0x9CF7EB, 0x6CEFDD, 0xCAF4FC, 0x9CE8F7,
        0x6CD9EF, 0xCADDFC, 0x9CBFF7, 0x6C9EEF, 0xE3CAFC, 0xC99CF7, 0xAD6CEF, 0xFCCAE3, 0xF79CC9, 0xEF6CAD,
        0x4A1C1C, 0x672222, 0x8E2929, 0x4A2E1C, 0x673E22, 0x8E5229, 0x4A3D1C, 0x675422, 0x866B27, 0x3B4A1C,
        0x506722, 0x5B7722, 0x1C4A2B, 0x226739, 0x257E43, 0x1C4A44, 0x22675E, 0x247B6F, 0x1C424A, 0x225C67,
        0x277686, 0x1C2E4A, 0x223D67, 0x29508E, 0x331C4A, 0x452267, 0x5C298E, 0x4A1C33, 0x672245, 0x8E295C,
    ];
    assert_eq!(got, want);
}

#[test]
fn custom_colors_mix_toward_the_page() {
    let c = HighlightColor::custom("#3366CC").unwrap();
    let got = [
        c.with_weight(Weight::Row, Tone::Light),
        c.with_weight(Weight::Cell, Tone::Light),
        c.with_weight(Weight::Row, Tone::Dark),
        c.with_weight(Weight::Cell, Tone::Dark),
    ];
    assert_eq!(got, [0xC6D4F1, 0x8FABE3, 0x24324F, 0x2A467E]);
}

#[test]
fn contrast_ratios_stay_the_same() {
    assert!((contrast_ratio(0xFFFFFF, 0x000000) - 21.0).abs() < 1e-4);
    assert!((contrast_ratio(0x3366CC, 0xFFFFFF) - 5.366401).abs() < 1e-4);
    assert!((contrast_ratio(0x1E1E1E, 0xD4D4D4) - 11.247074).abs() < 1e-4);
}

#[test]
fn phrase_colors_keep_their_colors() {
    let hues: Vec<f32> = FIXED_HUES.iter().copied().chain([-30.0, 400.0]).collect();
    let got: Vec<u32> = TONES.iter().flat_map(|&tone| hues.iter().map(move |&h| phrase_rgb(h, tone))).collect();
    #[rustfmt::skip]
    let want = [
        0x5EA6ED, 0xED9A5E, 0x5EED8E, 0xED5EBE, 0xEDE15E, 0x5EEDE1, 0xED5E6A, 0xA65EED, 0xED5EA6, 0xEDBE5E,
        0x2273C3, 0xB25C1F, 0x18863D, 0xC3228E, 0x7E7516, 0x178279, 0xC32230, 0x7322C3, 0xC32273, 0x986E1B,
    ];
    assert_eq!(got, want);
}

#[test]
fn value_colors_keep_their_colors() {
    let hues = [0.0, 60.0, 130.0, 220.0, 300.0, -45.0];
    let got: Vec<u32> = TONES.iter().flat_map(|&tone| hues.iter().map(move |&h| text_rgb_for_hue(h, tone))).collect();
    #[rustfmt::skip]
    let want = [
        0xB62020, 0x797915, 0x178229, 0x2052B6, 0xB620B6, 0xB62091,
        0xE17070, 0xE1E170, 0x70E183, 0x7096E1, 0xE170E1, 0xE170C4,
    ];
    assert_eq!(got, want);
}

#[test]
fn a_negative_hue_wraps_around() {
    assert_eq!(hsl_to_rgb(-30.0, 0.8, 0.5), hsl_to_rgb(330.0, 0.8, 0.5));
    assert_eq!(hsl_to_rgb(-30.0, 0.8, 0.5), 0xE61980);
    assert!((hue_of(0x3366CC) - 220.0).abs() < 0.01);
    assert!((hue_of(0xCC3366) - 340.0).abs() < 0.01);
}
