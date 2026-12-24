//! The font files of this computer.

/// The fonts of this computer, with those of `spare` where it has no `family`.
pub fn system(family: &str, spare: &[&[u8]]) -> fontdb::Database {
    let mut fonts = fontdb::Database::new();
    fonts.load_system_fonts();
    if !fonts.faces().any(|face| face.families.iter().any(|(name, _)| name == family)) {
        for font in spare {
            fonts.load_font_data(font.to_vec());
        }
    }
    fonts
}
