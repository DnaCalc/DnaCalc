//! The fonts of Windows, for measuring and for drawing.

use ab_glyph::FontArc;
use calcforms_pal::scene::{FontFace, FontId, Scene, TextKey, TextRun, TextShaper};
use calcforms_pal_win::{AbGlyphShaper, FontTable, load_ui_font};
use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

/// The fonts that forms have used so far, by their files. All panes measure and draw with the same ones.
static FONTS: Mutex<BTreeMap<&str, Option<FontArc>>> = Mutex::new(BTreeMap::new());

/// The faces of forms.
#[derive(Clone, Copy, Debug, Default)]
pub struct Letters;

/// The file of a face in the folder of fonts, without a lookup in the registry: the forms use one family.
fn file(id: FontId) -> &'static str {
    let face = FontFace::of(id);
    match (face.name.to_ascii_lowercase().as_str(), face.bold, face.italic) {
        ("segoe ui", false, false) => "segoeui.ttf",
        ("segoe ui", true, false) => "segoeuib.ttf",
        ("segoe ui", false, true) => "segoeuii.ttf",
        ("segoe ui", true, true) => "segoeuiz.ttf",
        (_, true, _) => "tahomabd.ttf",
        _ => "tahoma.ttf",
    }
}

fn load(file: &str) -> Option<FontArc> {
    let folder = std::path::PathBuf::from(std::env::var_os("WINDIR")?).join("Fonts");
    let bytes = std::fs::read(folder.join(file)).ok()?;
    FontArc::try_from_vec(bytes).ok().or_else(|| load_ui_font().ok())
}

impl Letters {
    fn face(&self, id: FontId) -> Option<FontArc> {
        let mut fonts = FONTS.lock().unwrap_or_else(PoisonError::into_inner);
        let file = file(id);
        fonts.entry(file).or_insert_with(|| load(file).or_else(|| load_ui_font().ok())).clone()
    }

    /// The faces that this drawing needs.
    pub fn table(&self, scene: &Scene) -> FontTable {
        let mut table = FontTable::new();
        for run in scene.text.values() {
            if let Some(font) = self.face(run.key.font) {
                table.add(run.key.font, font);
            }
        }
        table
    }
}

impl TextShaper for Letters {
    fn shape(&self, key: &TextKey, text: &str) -> TextRun {
        match self.face(key.font) {
            Some(font) => AbGlyphShaper::new(key.font, font).shape(key, text),
            None => calcforms_pal::scene::StubShaper.shape(key, text),
        }
    }
}
