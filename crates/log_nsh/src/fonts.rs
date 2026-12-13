//! The app's own fonts: IBM Plex Mono and IBM Plex Sans, built into the
//! binary and registered when the window starts, so text looks the same on
//! every machine whether or not Plex is installed (on the Windows Cloud PC
//! it is not, nor is Menlo). `kit::MONO` and `kit::SANS` name them.
//!
//! The files are in `assets/fonts`, under the SIL Open Font License
//! (`assets/fonts/OFL.txt`). Mono comes from google/fonts `ofl/ibmplexmono`,
//! Sans from Google Fonts' IBM Plex Sans download (`static/`). Only the
//! weights the UI sets are here: regular, medium, semibold and bold
//! (`kit::font::weight`).

use nsh_core::prelude::register_font;

/// Each face's file, as `include_bytes!` reads it.
const FACES: &[&[u8]] = &[
    include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf"),
    include_bytes!("../assets/fonts/IBMPlexMono-Medium.ttf"),
    include_bytes!("../assets/fonts/IBMPlexMono-SemiBold.ttf"),
    include_bytes!("../assets/fonts/IBMPlexMono-Bold.ttf"),
    include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf"),
    include_bytes!("../assets/fonts/IBMPlexSans-Medium.ttf"),
    include_bytes!("../assets/fonts/IBMPlexSans-SemiBold.ttf"),
    include_bytes!("../assets/fonts/IBMPlexSans-Bold.ttf"),
];

/// Registers every face with the text engine. Text measured before is
/// measured again once a face is in, so calling this first thing in `App` is
/// enough. A text engine without custom fonts (the headless one of tests)
/// refuses them, and text then falls back along `kit::MONO` / `kit::SANS`.
pub(crate) fn register() {
    for face in FACES {
        // The answer (the family name, or why not) is not needed.
        let _ = register_font(*face);
    }
}

#[cfg(test)]
mod tests {
    use super::FACES;

    /// Each file is the family `kit::MONO` / `kit::SANS` names first, so
    /// registering it is what makes the UI use it.
    #[test]
    fn every_face_registers_under_the_family_kit_names() {
        let first = |list: &str| list.split(',').next().unwrap().trim().to_owned();
        let (mono, sans) = (first(crate::kit::MONO), first(crate::kit::SANS));
        for (i, face) in FACES.iter().enumerate() {
            let family = nsh_core::font_family(face).unwrap();
            let want = if i < 4 { &mono } else { &sans };
            assert_eq!(&family, want, "face {i}");
        }
    }
}
