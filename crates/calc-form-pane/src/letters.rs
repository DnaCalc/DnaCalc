//! The fonts of Windows, for measuring and for drawing.

use ab_glyph::FontArc;
use calcforms_pal::scene::{FontFace, FontId, Scene, TextKey, TextRun, TextShaper};
use calcforms_pal_win::{AbGlyphShaper, FontTable, load_ui_font};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

/// The faces that forms have used so far.
#[derive(Clone, Default)]
pub struct Letters(Arc<Mutex<BTreeMap<u64, Option<FontArc>>>>);

impl std::fmt::Debug for Letters {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Letters")
    }
}

/// The file of a face in the folder of fonts, without a lookup in the registry: the forms use one family.
fn load(id: FontId) -> Option<FontArc> {
    let face = FontFace::of(id);
    let file = match (face.name.to_ascii_lowercase().as_str(), face.bold, face.italic) {
        ("segoe ui", false, false) => "segoeui.ttf",
        ("segoe ui", true, false) => "segoeuib.ttf",
        ("segoe ui", false, true) => "segoeuii.ttf",
        ("segoe ui", true, true) => "segoeuiz.ttf",
        (_, true, _) => "tahomabd.ttf",
        _ => "tahoma.ttf",
    };
    let folder = std::path::PathBuf::from(std::env::var_os("WINDIR")?).join("Fonts");
    let bytes = std::fs::read(folder.join(file)).ok()?;
    FontArc::try_from_vec(bytes).ok().or_else(|| load_ui_font().ok())
}

impl Letters {
    fn face(&self, id: FontId) -> Option<FontArc> {
        let mut faces = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        faces.entry(id.0).or_insert_with(|| load(id).or_else(|| load_ui_font().ok())).clone()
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
