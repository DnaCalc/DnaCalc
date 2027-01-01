//! The faces a page is drawn in, from the fonts the caller has.

use crate::list::{Face, Glyph};
use calc_skin::CellFace;
use resvg::usvg::{self, fontdb};
use skrifa::{MetadataProvider, instance::{LocationRef, Size}};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;

/// The fonts of the machine, or those the caller brings. A page is drawn in the workbook's own face where it is
/// here, else in the one that stands in for it on the screen too.
pub struct Fonts {
    db: Arc<fontdb::Database>,
    faces: RefCell<BTreeMap<fontdb::ID, Arc<Face>>>,
    known: RefCell<BTreeMap<(String, bool, bool), fontdb::ID>>,
    /// The face that has a character the cell's own lacks.
    spare: RefCell<BTreeMap<char, Option<fontdb::ID>>>,
}

/// How one stretch of text looks.
#[derive(Clone, Copy)]
pub(crate) struct Style<'a> {
    pub face: &'a CellFace,
    /// The height of an em in device pixels.
    pub size: f64,
    pub bold: bool,
    pub italic: bool,
}

/// One line of text, not yet placed.
#[derive(Clone, Default)]
pub(crate) struct Line {
    pub runs: Vec<Run>,
    pub width: f64,
}

#[derive(Clone)]
pub(crate) struct Run {
    pub face: Arc<Face>,
    pub size: f64,
    /// From the start of the line.
    pub x: f64,
    pub text: String,
    pub glyphs: Vec<Glyph>,
}

fn families(name: &str, stand_in: &str) -> Vec<String> {
    let mut out = vec![name.to_owned()];
    for family in stand_in.split(',').map(|family| family.trim().trim_matches('\'')) {
        match family {
            // The last of each is what a Mac has: only Office itself sees the fonts that come with it there.
            "sans-serif" => out.push("Arial".into()),
            "serif" => out.extend(["Cambria", "Caladea", "Liberation Serif", "Times New Roman"].map(str::to_owned)),
            "monospace" => out.extend(["Consolas", "Liberation Mono", "DejaVu Sans Mono", "Menlo"].map(str::to_owned)),
            family => out.push(family.to_owned()),
        }
    }
    out.extend(["Calibri", "Carlito"].map(str::to_owned));
    out
}

fn find(db: &fontdb::Database, families: &[String], bold: bool, italic: bool) -> Option<fontdb::ID> {
    let query = |family: &str| db.query(&fontdb::Query {
        families: &[fontdb::Family::Name(family)],
        weight: if bold { fontdb::Weight::BOLD } else { fontdb::Weight::NORMAL },
        stretch: fontdb::Stretch::Normal,
        style: if italic { fontdb::Style::Italic } else { fontdb::Style::Normal },
    });
    families.iter().find_map(|family| query(family)).or_else(|| db.faces().next().map(|face| face.id))
}

impl Fonts {
    /// Refuses a database without a single face: nothing could be written.
    pub fn new(db: fontdb::Database) -> Result<Self, String> {
        if db.is_empty() {
            return Err("There is no font to print with.".into());
        }
        Ok(Self { db: Arc::new(db), faces: RefCell::default(), known: RefCell::default(), spare: RefCell::default() })
    }

    fn load(&self, id: fontdb::ID) -> Option<Arc<Face>> {
        if let Some(face) = self.faces.borrow().get(&id) {
            return Some(face.clone());
        }
        let (data, index) = self.db.with_face_data(id, |data, index| (Arc::new(data.to_vec()), index))?;
        let units_per_em = f32::from(skrifa::FontRef::from_index(&data, index).ok()?.metrics(Size::unscaled(), LocationRef::default()).units_per_em);
        let face = Arc::new(Face { data, index, units_per_em });
        self.faces.borrow_mut().insert(id, face.clone());
        Some(face)
    }

    pub(crate) fn face(&self, face: &CellFace, bold: bool, italic: bool) -> Option<Arc<Face>> {
        let key = (face.name.to_lowercase(), bold, italic);
        let known = self.known.borrow().get(&key).copied();
        let id = known.or_else(|| find(&self.db, &families(&face.name, face.stand_in()), bold, italic))?;
        self.known.borrow_mut().insert(key, id);
        self.load(id)
    }

    pub(crate) fn spare(&self, character: char) -> Option<Arc<Face>> {
        let known = self.spare.borrow().get(&character).copied();
        let id = known.unwrap_or_else(|| {
            let upright = |face: &&fontdb::FaceInfo| face.style == fontdb::Style::Normal && face.weight == fontdb::Weight::NORMAL;
            let has = |face: &fontdb::FaceInfo| self.db.with_face_data(face.id, |data, index| {
                skrifa::FontRef::from_index(data, index).is_ok_and(|font| font.charmap().map(character).is_some())
            }).unwrap_or(false);
            let id = self.db.faces().filter(upright).find(|face| has(face)).map(|face| face.id);
            self.spare.borrow_mut().insert(character, id);
            id
        })?;
        self.load(id)
    }

    fn has(&self, family: &str) -> bool {
        self.db.faces().any(|face| face.families.iter().any(|(name, _)| name.eq_ignore_ascii_case(family)))
    }

    /// The height in whole pixels at which `drawn` stands in for `face` on a screen: its digits get about the width
    /// that they have in `face`, as in print ([`fitted`]) and on the page (`font-size-adjust`).
    pub(crate) fn drawn_pixels(&self, face: &CellFace, drawn: &Face, pixels: f64) -> f64 {
        let digit = || {
            let font = skrifa::FontRef::from_index(&drawn.data, drawn.index).ok()?;
            let digit = font.glyph_metrics(Size::new(1.), LocationRef::default()).advance_width(font.charmap().map('0')?)?;
            Some(f64::from(digit)).filter(|&digit| digit > 0.)
        };
        let Some(share) = face.digit_share().zip(digit()).map(|(wanted, own)| wanted / own) else { return pixels };
        if (share - 1.).abs() < 0.01 || self.has(&face.name) { pixels } else { (pixels * share).round().max(1.) }
    }

    /// Characters for a worksheet on a screen ([`calc_glyphs`]), from the face that the same cell is printed in.
    pub fn characters(&self, wanted: &calc_glyphs::Wanted) -> Option<calc_glyphs::Set> {
        let wanted_face = CellFace { name: wanted.family.clone(), size: 11. };
        let face = self.face(&wanted_face, wanted.bold, wanted.italic)?;
        let pixels = self.drawn_pixels(&wanted_face, &face, f64::from(wanted.pixels));
        let mut set = calc_glyphs::outline::draw(&face.data, face.index, &calc_glyphs::Wanted { pixels: pixels as u16, ..wanted.clone() }).ok()?;
        for &character in wanted.characters.iter().filter(|c| !set.glyphs.contains_key(c)).collect::<Vec<_>>() {
            let one = calc_glyphs::Wanted { characters: vec![character], ..wanted.clone() };
            if let Some(other) = self.spare(character)
                && let Ok(found) = calc_glyphs::outline::draw(&other.data, other.index, &one)
            {
                set.glyphs.extend(found.glyphs);
            }
        }
        // A face that stands in for the cell's own has wider digits at some sizes, and a number has to fit as in Excel.
        if let Some(digit) = wanted_face.digit(f64::from(wanted.pixels)).filter(|_| !self.has(&wanted.family)) {
            for (_, glyph) in set.glyphs.iter_mut().filter(|(c, _)| c.is_ascii_digit()) {
                glyph.advance = digit as i16;
            }
        }
        Some(set)
    }

    /// How the fonts are found for the text of a chart, picture or shape.
    pub(crate) fn svg(&self) -> usvg::Options<'static> {
        usvg::Options {
            fontdb: self.db.clone(),
            font_resolver: usvg::FontResolver {
                select_font: Box::new(|font, db| {
                    let names: Vec<_> = font.families().iter().filter_map(|family| match family {
                        usvg::FontFamily::Named(name) => Some(name.clone()),
                        usvg::FontFamily::Serif => Some("Liberation Serif".into()),
                        usvg::FontFamily::Monospace => Some("Liberation Mono".into()),
                        _ => None,
                    }).collect();
                    let names: Vec<_> = names.into_iter().chain(families("Calibri", "")).collect();
                    find(db, &names, font.weight() >= 600, font.style() != usvg::FontStyle::Normal)
                }),
                select_fallback: usvg::FontResolver::default_fallback_selector(),
            },
            // A picture in a workbook names no files of this computer.
            image_href_resolver: usvg::ImageHrefResolver { resolve_string: Box::new(|_, _| None), ..Default::default() },
            ..usvg::Options::default()
        }
    }

    pub(crate) fn width(&self, style: Style<'_>, text: &str) -> f64 {
        self.line(style, text).width
    }

    /// `text` on one line. Excel neither kerns nor joins letters into ligatures.
    pub(crate) fn line(&self, style: Style<'_>, text: &str) -> Line {
        let Some(own) = self.face(style.face, style.bold, style.italic) else { return Line::default() };
        let bidi = unicode_bidi::BidiInfo::new(text, None);
        let mut line = Line::default();
        for paragraph in &bidi.paragraphs {
            let (levels, runs) = bidi.visual_runs(paragraph, paragraph.range.clone());
            for range in runs {
                let backward = levels[range.start].is_rtl();
                let mut parts = self.split(&own, &text[range]);
                if backward {
                    parts.reverse();
                }
                for (face, part) in parts {
                    let Some(run) = shape(face, style, part, backward, line.width) else { continue };
                    line.width += run.glyphs.iter().map(|glyph| f64::from(glyph.advance)).sum::<f64>();
                    line.runs.push(run);
                }
            }
        }
        line
    }

    /// `text` in stretches that one face can write.
    fn split<'a>(&self, own: &Arc<Face>, text: &'a str) -> Vec<(Arc<Face>, &'a str)> {
        let Ok(font) = skrifa::FontRef::from_index(&own.data, own.index) else { return Vec::new() };
        let map = font.charmap();
        let mut parts: Vec<(Arc<Face>, usize)> = Vec::new();
        for (at, character) in text.char_indices() {
            // A mark stays with the letter before it.
            let joins = matches!(character, '\u{300}'..='\u{36f}' | '\u{200b}'..='\u{200f}' | '\u{fe00}'..='\u{fe0f}');
            if joins && !parts.is_empty() {
                continue;
            }
            let face = if map.map(character).is_some() { own.clone() } else { self.spare(character).unwrap_or_else(|| own.clone()) };
            if parts.last().is_none_or(|(last, _)| !Arc::ptr_eq(last, &face)) {
                parts.push((face, at));
            }
        }
        let ends: Vec<_> = parts.iter().skip(1).map(|&(_, at)| at).chain([text.len()]).collect();
        parts.into_iter().zip(ends).map(|((face, from), to)| (face, &text[from..to])).collect()
    }
}

/// The size at which `font` gives a digit the width it has in the workbook's face.
fn fitted(style: Style<'_>, font: &skrifa::FontRef<'_>) -> f64 {
    let digit = font.charmap().map('0').and_then(|id| font.glyph_metrics(Size::new(1.), LocationRef::default()).advance_width(id));
    match (style.face.digit_share(), digit) {
        (Some(wanted), Some(own)) if own > 0. => style.size * wanted / f64::from(own),
        _ => style.size,
    }
}

fn shape(face: Arc<Face>, style: Style<'_>, text: &str, backward: bool, x: f64) -> Option<Run> {
    let font = skrifa::FontRef::from_index(&face.data, face.index).ok()?;
    let size = fitted(style, &font);
    let plain = !backward && text.chars().all(|c| matches!(c, ' '..='\u{24f}' | '\u{2010}'..='\u{2027}' | '\u{20a0}'..='\u{20bf}'));
    let mut glyphs = Vec::new();
    if plain {
        let (map, metrics) = (font.charmap(), font.glyph_metrics(Size::new(size as f32), LocationRef::default()));
        let mut at = 0.;
        for (from, character) in text.char_indices() {
            let id = map.map(character).unwrap_or_default();
            let advance = metrics.advance_width(id).unwrap_or(0.);
            glyphs.push(Glyph { id: id.to_u32(), x: at, y: 0., advance, from, to: from + character.len_utf8() });
            at += advance;
        }
    } else {
        use harfrust::{Buffer, Direction, Feature, ShapeOptions, ShaperFont, Tag};
        let data: Arc<dyn AsRef<[u8]> + Send + Sync> = face.data.clone();
        let shaped = harfrust::Font::new(data, face.index)?;
        let mut buffer = Buffer::new();
        buffer.push_str(text);
        buffer.set_direction(if backward { Direction::RightToLeft } else { Direction::LeftToRight });
        buffer.guess_segment_properties();
        let features = [b"kern", b"liga", b"clig"].map(|tag| Feature::new(Tag::new(tag), 0, ..));
        harfrust::shape(&ShaperFont::new(&shaped), &mut buffer, ShapeOptions::new().features(&features)).ok()?;
        let unit = size as f32 / face.units_per_em;
        let infos = buffer.glyph_infos();
        let mut starts: Vec<_> = infos.iter().map(|info| info.cluster as usize).collect();
        starts.sort_unstable();
        let mut at = 0.;
        for (info, place) in infos.iter().zip(buffer.glyph_positions()) {
            let from = info.cluster as usize;
            let to = starts.iter().copied().find(|&start| start > from).unwrap_or(text.len());
            let advance = place.x_advance as f32 * unit;
            glyphs.push(Glyph { id: info.glyph_id, x: at + place.x_offset as f32 * unit, y: -(place.y_offset as f32) * unit, advance, from, to });
            at += advance;
        }
    }
    drop(font);
    Some(Run { face, size, x, text: text.to_owned(), glyphs })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_stand_in_is_as_large_on_a_screen_as_its_digits_ask_for() {
        let mut db = fontdb::Database::new();
        db.load_font_data(include_bytes!("../../calc-chart-render/fonts/Carlito-Regular.ttf").to_vec());
        let fonts = Fonts::new(db).unwrap();
        let height = |name: &str| {
            let face = CellFace { name: name.into(), size: 11. };
            fonts.drawn_pixels(&face, &fonts.face(&face, false, false).unwrap(), 15.)
        };
        // Carlito's digits are as wide as Calibri's, narrower than those of Consolas, and Cambria's are not known.
        assert_eq!(["Calibri", "Carlito", "Consolas", "Cambria"].map(height), [15., 15., 16., 15.]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_mac_has_a_face_of_each_kind() {
        let last = |name: &str| {
            let face = CellFace { name: name.into(), size: 11. };
            let names = families(name, face.stand_in());
            names[names.len() - 3].clone()
        };
        assert_eq!(["Cambria", "Consolas", "Segoe UI"].map(last), ["Times New Roman", "Menlo", "Arial"]);
    }

    /// Hebrew runs from right to left, and the numbers in it from left to right.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_hebrew_word_starts_at_the_right() {
        let mut db = fontdb::Database::new();
        db.load_font_data(include_bytes!("../../calc-chart-render/fonts/Carlito-Regular.ttf").to_vec());
        let fonts = Fonts::new(db).unwrap();
        let face = CellFace { name: "Calibri".into(), size: 11. };
        let line = fonts.line(Style { face: &face, bold: false, italic: false, size: 15. }, "שכר 12");
        let shown: Vec<_> = line.runs.iter()
            .flat_map(|run| run.glyphs.iter().map(|glyph| run.text[glyph.from..glyph.to].to_owned())).collect();
        assert_eq!(shown, ["1", "2", " ", "ר", "כ", "ש"]);
    }
}
