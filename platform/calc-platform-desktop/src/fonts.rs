//! The font files of this computer.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Set, it leaves out the computer's fonts, so that a page is drawn the same everywhere (`cargo xtask systems values`).
const OWN_FONTS: &str = "DNACALC_OWN_FONTS";

/// The files of fonts that a program brings, by the family that says whether the computer has them already.
pub type Brought = [(&'static str, &'static [&'static [u8]])];

/// The fonts of this computer, with those that Office downloaded for itself, and with `brought` where it has them not.
pub fn system(brought: &Brought) -> fontdb::Database {
    let mut fonts = fontdb::Database::new();
    if std::env::var_os(OWN_FONTS).is_none() {
        fonts.load_system_fonts();
        for folder in office_folders() {
            for (family, files) in newest_by_family(&folder) {
                if !has(&fonts, &family) {
                    for file in files {
                        let _ = fonts.load_font_file(file);
                    }
                }
            }
        }
    }
    for (family, files) in brought {
        if !has(&fonts, family) {
            for file in *files {
                bring(&mut fonts, family, file);
            }
        }
    }
    fonts
}

/// Adds a file under `family` alone. Morrow Sans Display calls itself Morrow Sans too, and would be found only as that.
fn bring(fonts: &mut fontdb::Database, family: &str, file: &[u8]) {
    for id in fonts.load_font_source(fontdb::Source::Binary(std::sync::Arc::new(file.to_vec()))) {
        let Some(mut face) = fonts.face(id).cloned() else { continue };
        fonts.remove_face(id);
        face.families = vec![(family.into(), fontdb::Language::English_UnitedStates)];
        fonts.push_face_info(face);
    }
}

fn has(fonts: &fontdb::Database, family: &str) -> bool {
    fonts.faces().any(|face| face.families.iter().any(|(name, _)| name.eq_ignore_ascii_case(family)))
}

/// The font files of `family` that Office downloaded: Aptos is not installed in Windows, so no other program sees it there.
pub fn office(family: &str) -> Vec<PathBuf> {
    // A workbook names the family.
    if family.is_empty() || family.contains(['/', '\\', ':', '.']) {
        return Vec::new();
    }
    let folders = office_folders().into_iter().map(|folder| folder.join(family));
    folders.flat_map(|folder| newest(&folder)).filter(|(name, _)| name.eq_ignore_ascii_case(family)).flat_map(|(_, files)| files).collect()
}

/// The path beside the page of a font that Office downloaded, for the page of this computer's own window only: nothing may
/// hand the font on to another one. The query names it as [`calc_glyphs::Wanted`] does.
pub const OFFICE_FONT: &str = "office-font.ttf";

/// The answer to [`OFFICE_FONT`]: the file with that style.
pub fn office_font(wanted: &calc_glyphs::Wanted) -> Option<Vec<u8>> {
    let file = office(&wanted.family).into_iter().find(|file| {
        let mut one = fontdb::Database::new();
        one.load_font_file(file).is_ok() && one.faces().any(|face| style(face) == (wanted.bold, wanted.italic))
    })?;
    std::fs::read(file).ok()
}

fn style(face: &fontdb::FaceInfo) -> (bool, bool) {
    (face.weight >= fontdb::Weight::SEMIBOLD, face.style != fontdb::Style::Normal)
}

#[cfg(windows)]
fn office_folders() -> Vec<PathBuf> {
    let Some(local) = std::env::var_os("LOCALAPPDATA") else { return Vec::new() };
    let versions = std::fs::read_dir(Path::new(&local).join("Microsoft\\FontCache")).into_iter().flatten().flatten();
    versions.map(|version| version.path().join("CloudFonts")).filter(|folder| folder.is_dir()).collect()
}

/// Office for a Mac keeps its fonts inside itself, and nothing in there is ours to read.
#[cfg(not(windows))]
fn office_folders() -> Vec<PathBuf> {
    Vec::new()
}

fn newest_by_family(folder: &Path) -> BTreeMap<String, Vec<PathBuf>> {
    let folders = std::fs::read_dir(folder).into_iter().flatten().flatten();
    folders.flat_map(|folder| newest(&folder.path())).collect()
}

/// The font files in a folder by their family, each style once: Office leaves the older versions beside the newest.
fn newest(folder: &Path) -> BTreeMap<String, Vec<PathBuf>> {
    let mut found: BTreeMap<(String, u16, bool), (u32, PathBuf)> = BTreeMap::new();
    for file in std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()) {
        let mut one = fontdb::Database::new();
        if one.load_font_file(&file).is_err() {
            continue;
        }
        let Some(face) = one.faces().next() else { continue };
        let Some((family, _)) = face.families.first() else { continue };
        let version = one.with_face_data(face.id, |data, index| fontdb_revision(data, index)).flatten().unwrap_or(0);
        let key = (family.clone(), face.weight.0, face.style != fontdb::Style::Normal);
        if found.get(&key).is_none_or(|(before, _)| *before < version) {
            found.insert(key, (version, file));
        }
    }
    let mut families: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    for ((family, ..), (_, file)) in found {
        families.entry(family).or_default().push(file);
    }
    families
}

/// The version that a font's `head` table gives, as 16.16 bits.
fn fontdb_revision(data: &[u8], index: u32) -> Option<u32> {
    let four = |at: usize| Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?));
    let start = if data.starts_with(b"ttcf") { four(12 + 4 * index as usize)? as usize } else { 0 };
    let tables = usize::from(u16::from_be_bytes(data.get(start + 4..start + 6)?.try_into().ok()?));
    let head = (0..tables).map(|table| start + 12 + 16 * table).find(|&at| data.get(at..at + 4) == Some(b"head"))?;
    four(four(head + 8)? as usize + 4)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: reads files.
    #[test]
    fn dc_wzvrp_the_newest_version_of_each_style_is_taken() {
        let font = include_bytes!("../../../crates/calc-chart-render/fonts/MorrowSansNarrow-Regular.ttf");
        let bold = include_bytes!("../../../crates/calc-chart-render/fonts/MorrowSansNarrow-Bold.ttf");
        let folder = std::env::temp_dir().join(format!("dnacalc-fonts-{}", std::process::id()));
        let family = folder.join("Morrow Sans Narrow");
        std::fs::create_dir_all(&family).unwrap();
        // The same font as an older version.
        let mut old = font.to_vec();
        let head = (0..usize::from(u16::from_be_bytes([old[4], old[5]]))).map(|table| 12 + 16 * table).find(|&at| old[at..at + 4] == *b"head").unwrap();
        let at = u32::from_be_bytes(old[head + 8..head + 12].try_into().unwrap()) as usize + 4;
        assert!(fontdb_revision(font, 0).unwrap() > 0x10000);
        old[at..at + 4].copy_from_slice(&0x8000u32.to_be_bytes());
        for (name, bytes) in [("9.ttf", &old[..]), ("1.ttf", font), ("2.ttf", bold), ("3.ttf", b"no font")] {
            std::fs::write(family.join(name), bytes).unwrap();
        }
        let found = newest_by_family(&folder);
        std::fs::remove_dir_all(&folder).unwrap();
        let mut names: Vec<_> = found["Morrow Sans Narrow"].iter().map(|file| file.file_name().unwrap().to_owned()).collect();
        names.sort();
        assert_eq!(names, ["1.ttf", "2.ttf"]);
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn dc_wzvrp_a_brought_font_is_found_under_its_own_name() {
        let mut fonts = fontdb::Database::new();
        bring(&mut fonts, "Morrow Sans", include_bytes!("../../../crates/calc-chart-render/fonts/MorrowSans-Regular.ttf"));
        bring(&mut fonts, "Morrow Sans Display", include_bytes!("../../../crates/calc-chart-render/fonts/MorrowSansDisplay-Regular.ttf"));
        for (family, file) in [("Morrow Sans", "MorrowSans"), ("Morrow Sans Display", "MorrowSansDisplay")] {
            let found = fonts.query(&fontdb::Query { families: &[fontdb::Family::Name(family)], ..Default::default() }).unwrap();
            assert_eq!(fonts.face(found).unwrap().post_script_name, file);
        }
    }

    #[test]
    fn dc_wzvrp_a_workbook_cannot_name_another_folder() {
        assert!(["", "..", "../x", "C:\\Fonts", "a/b"].iter().all(|family| office(family).is_empty()));
    }
}
