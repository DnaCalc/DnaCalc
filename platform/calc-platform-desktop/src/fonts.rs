//! The font files of this computer.

/// Set, it leaves out the computer's fonts, so that a page is drawn the same everywhere (`cargo xtask systems values`).
const OWN_FONTS: &str = "DNACALC_OWN_FONTS";

/// The fonts of this computer, with those of `spare` where it has no `family`.
pub fn system(family: &str, spare: &[&[u8]]) -> fontdb::Database {
    let mut fonts = fontdb::Database::new();
    if std::env::var_os(OWN_FONTS).is_none() {
        fonts.load_system_fonts();
    }
    if !fonts.faces().any(|face| face.families.iter().any(|(name, _)| name == family)) {
        for font in spare {
            fonts.load_font_data(font.to_vec());
        }
    }
    fonts
}
