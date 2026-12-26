//! What Excel's AutoFit gives a column or row, measured in the fonts a program has, without a page (dc-igr0p).
//!
//! Excel measures on its screen, where every character is a whole number of pixels wide. The readings in
//! `calc-host/tests/fixtures/autofit` (Excel 16.0.20625, 96 DPI) say which: 64 of the 66 columns in Calibri and Aptos
//! Narrow come out the same to the pixel, and so does every row.

use crate::borders;
use crate::fonts::{Fonts, Style};
use calc_skin::{AutoFitContents, AutoFitSample, CellFace};
use skrifa::{MetadataProvider, instance::{LocationRef, Size}};
use std::collections::BTreeMap;

/// The pixels beside the text of a fitted column.
const BESIDE: f64 = 7.;

impl Fonts {
    /// The size each row (in points) or column (in characters of a digit `digit` pixels wide) of `contents` needs.
    pub fn fit(&self, contents: &AutoFitContents, rows: bool, digit: f64) -> Vec<(u32, f64)> {
        let normal = contents.normal_face.clone().unwrap_or(CellFace { name: "Calibri".into(), size: 11. });
        let mut extents = BTreeMap::<u32, f64>::new();
        for sample in &contents.samples {
            let face = sample.face.as_deref().unwrap_or(&normal);
            let pixels = if rows { self.height(face, sample) } else { self.width_on_screen(face, sample, digit) };
            extents.entry(sample.band).and_modify(|held| *held = held.max(pixels)).or_insert(pixels);
        }
        extents.into_iter().map(|(band, pixels)| (band, if rows {
            (pixels * 0.75).max(contents.default_row_height).min(409.)
        } else {
            ((pixels - 5.) / digit).clamp(1., 255.)
        })).collect()
    }

    fn height(&self, face: &CellFace, sample: &AutoFitSample) -> f64 {
        let style = Style { face, size: face.pixels(1.), bold: sample.font.bold, italic: sample.font.italic };
        let lines = match sample.wrap_width {
            Some(width) => crate::text::wrap(self, style, &sample.text, (width - BESIDE).max(1.)).len(),
            None => 1,
        };
        // A double or thick line makes the row a pixel higher on either edge, a medium one only on the lower.
        let edges = [(sample.borders.top, 3.), (sample.borders.bottom, 2.)].into_iter()
            .filter(|&(border, least)| border.is_some_and(|border| borders::width(borders::line(border).0) >= least))
            .count();
        lines as f64 * face.line() + edges as f64
    }

    fn width_on_screen(&self, face: &CellFace, sample: &AutoFitSample, digit: f64) -> f64 {
        let Some(width) = sample.wrap_width else { return self.line_on_screen(face, sample, &sample.text, digit) };
        let style = Style { face, size: face.pixels(1.), bold: sample.font.bold, italic: sample.font.italic };
        let text = &sample.text;
        crate::text::breaks(text, (width - BESIDE).max(1.), &|from, to| self.width(style, &text[from..to])).into_iter()
            .map(|(from, to, _)| self.line_on_screen(face, sample, text[from..to].trim_end(), digit)).fold(0., f64::max).min(width)
    }

    fn line_on_screen(&self, face: &CellFace, sample: &AutoFitSample, text: &str, digit: f64) -> f64 {
        let ink: f64 = text.chars().map(|character| self.advance(face, sample, digit, character)).sum();
        // A long text gets a pixel more for every four digits' width after the second: 1 at 84 pixels, 19 at 600
        // (5 to 100 times x in Aptos Narrow 11, Excel 16.0.20625).
        ink + BESIDE + ((ink / (4. * digit)).floor() - 2.).max(0.)
            // The icon of a conditional format has its own width beside the number: 16 pixels in 11 point.
            + if sample.icon { (face.size * 16. / 11.).round() } else { 0. }
            + f64::from(sample.arrow.unwrap_or(0))
    }

    /// The whole pixels a character takes on Excel's screen.
    fn advance(&self, face: &CellFace, sample: &AutoFitSample, digit: f64, character: char) -> f64 {
        let pixels = face.pixels(1.);
        if character.is_ascii_digit() {
            return if sample.face.is_none() { digit } else { face.digit(pixels).unwrap_or(digit) };
        }
        let plain = !sample.font.bold && !sample.font.italic;
        let calibri = ["calibri", "aptos narrow"].iter().any(|name| face.name.eq_ignore_ascii_case(name));
        if calibri && pixels == 15. {
            let known = u8::try_from(character).ok().filter(|_| plain && face.name.eq_ignore_ascii_case("aptos narrow"));
            if let Some(known) = known.and_then(calc_skin::normal_label_advance) {
                return f64::from(known);
            }
            // The hinted letters that are wider than their outlines.
            match character {
                'i' | 'l' => return 4.,
                'e' => return 8.,
                _ => {}
            }
        }
        let outline = |face: &crate::list::Face| {
            let font = skrifa::FontRef::from_index(&face.data, face.index).ok()?;
            let glyph = font.charmap().map(character)?;
            let units = font.glyph_metrics(Size::unscaled(), LocationRef::default()).advance_width(glyph)?;
            Some(f64::from(units / face.units_per_em))
        };
        let share = self.face(face, sample.font.bold, sample.font.italic).and_then(|own| outline(&own))
            .or_else(|| self.spare(character).and_then(|other| outline(&other)));
        // A character that no font here has is drawn as a square.
        (share.unwrap_or(1.) * pixels).round()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use resvg::usvg::fontdb;

    /// The fields of a line of the readings; a text with a comma is in quotes.
    fn fields(line: &str) -> Vec<String> {
        let mut quoted = false;
        line.split(|character| {
            quoted ^= character == '"';
            character == ',' && !quoted
        }).map(|field| field.trim_matches('"').replace("\\n", "\n")).collect()
    }

    /// Excel's columns and rows for texts in Calibri 11 and Aptos Narrow 11, regular and bold.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn columns_and_rows_are_as_excel_fits_them() {
        let mut db = fontdb::Database::new();
        for font in [
            include_bytes!("../../calc-chart-render/fonts/Carlito-Regular.ttf").as_slice(),
            include_bytes!("../../calc-chart-render/fonts/Carlito-Bold.ttf"),
        ] {
            db.load_font_data(font.to_vec());
        }
        let fonts = Fonts::new(db).unwrap();
        let readings = include_str!("../../calc-host/tests/fixtures/autofit/excel-20625-96dpi.csv");
        let (mut columns, mut rows) = (Vec::new(), Vec::new());
        for line in readings.lines().skip(1) {
            let line = fields(line);
            let number = |at: usize| line[at].parse::<f64>().unwrap();
            let fitted_row = line[0].starts_with("row_explicit") || line[0].starts_with("row_soft");
            // No font here has the Japanese and the emoji texts.
            if line[3] != "Calibri" || !["Calibri", "Aptos Narrow"].contains(&line[5].as_str())
                || !(fitted_row || line[0].starts_with("column")) || !line[2].is_ascii()
            {
                continue;
            }
            let face = CellFace { name: line[5].clone(), size: number(6) };
            let contents = AutoFitContents {
                default_row_height: number(13),
                normal_face: Some(CellFace { name: line[3].clone(), size: number(4) }),
                samples: vec![AutoFitSample {
                    band: 1,
                    text: line[2].clone(),
                    font: calc_skin::CellFontEffects { bold: line[7] == "True", ..Default::default() },
                    face: (line[5] != line[3]).then(|| Box::new(face)),
                    borders: Default::default(),
                    wrap_width: fitted_row.then(|| number(11) / 0.75),
                    icon: false,
                    arrow: None,
                }],
            };
            let size = fonts.fit(&contents, fitted_row, 7.)[0].1;
            let (found, excel) = if fitted_row { (size / 0.75, number(12) / 0.75) } else { (size * 7. + 5., number(11) / 0.75) };
            let differ = (found - excel).round() as i32;
            if fitted_row { &mut rows } else { &mut columns }.push((line[2].clone(), line[5].clone(), line[7].clone(), differ));
        }
        rows.retain(|row| row.3 != 0);
        assert_eq!((columns.len(), rows), (66, Vec::new()));
        columns.retain(|column| column.3 != 0);
        let texts: Vec<_> = columns.iter().map(|(text, face, bold, pixels)| (text.as_str(), face.as_str(), bold == "True", *pixels)).collect();
        const LONG: &str = "0123456789 abcdefghijklmnopqrstuvwxyz !?";
        assert_eq!(texts, [
            (LONG, "Calibri", false, -1),
            ("TRUE", "Calibri", false, 1),
        ]);
    }
}
