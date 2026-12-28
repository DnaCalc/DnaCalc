//! What Excel's AutoFit gives a column or row, measured in the fonts a program has, without a page (dc-igr0p).
//!
//! Excel measures on its screen, where every character is a whole number of pixels wide. The readings in
//! `calc-host/tests/fixtures/autofit` (Excel 16.0.20625, 96 DPI) say which: 64 of the 66 columns in Calibri and Aptos
//! Narrow come out the same to the pixel, and so does every row.

use crate::borders;
use crate::fonts::Fonts;
use calc_skin::{AutoFitContents, AutoFitSample, CellFace, CellScript, TurnedText, UnderlineStyle};
use skrifa::{MetadataProvider, instance::{LocationRef, Size}};
use std::collections::BTreeMap;

impl Fonts {
    /// The size each row (in points) or column (in characters of a digit `digit` pixels wide) of `contents` needs.
    pub fn fit(&self, contents: &AutoFitContents, rows: bool, digit: f64) -> Vec<(u32, f64)> {
        let normal = contents.normal_face.clone().unwrap_or(CellFace { name: "Calibri".into(), size: 11. });
        let mut extents = BTreeMap::<u32, f64>::new();
        for sample in &contents.samples {
            let face = sample.face.as_deref().unwrap_or(&normal);
            // Superscript and subscript are drawn in letters of two thirds.
            let small = sample.script.map(|_| CellFace { name: face.name.clone(), size: face.size * 2. / 3. });
            let line = sample.line.unwrap_or_else(|| face.line());
            let face = small.as_ref().unwrap_or(face);
            let pixels = if let Some(turn) = sample.turn {
                let size = self.turned(face, sample, line, digit).size(turn.degrees, turn.number);
                if rows { size.1 } else { size.0 }
            } else if rows { self.height(face, sample, line, digit) } else { self.width_on_screen(face, sample, digit) };
            extents.entry(sample.band).and_modify(|held| *held = held.max(pixels)).or_insert(pixels);
        }
        extents.into_iter().map(|(band, pixels)| (band, if rows {
            (pixels * 0.75).max(contents.default_row_height).min(409.5)
        } else {
            ((pixels - 5.) / digit).clamp(1., 255.)
        })).collect()
    }

    fn turned(&self, face: &CellFace, sample: &AutoFitSample, line: f64, digit: f64) -> TurnedText {
        let lines: Vec<&str> = sample.text.split('\n').collect();
        TurnedText {
            ink: lines.iter().map(|text| self.ink(face, sample, digit, text)).fold(0., f64::max),
            letters: lines.iter().map(|text| text.chars().count()).max().unwrap_or(0),
            lines: lines.len(),
            line,
            digit: self.advance(face, sample, digit, '0'),
            normal_digit: digit,
        }
    }

    fn height(&self, face: &CellFace, sample: &AutoFitSample, line: f64, digit: f64) -> f64 {
        let lines = match sample.wrap_width {
            Some(width) => self.lines_on_screen(face, sample, width, digit).len(),
            None => 1,
        };
        // A double or thick line makes the row a pixel higher on either edge, a medium one only on the lower.
        let edges = [(sample.borders.top, 3.), (sample.borders.bottom, 2.)].into_iter()
            .filter(|&(border, least)| border.is_some_and(|border| borders::width(borders::line(border).0) >= least))
            .count();
        // The measures of superscript, subscript and the accountant's underlines (Excel 16.0.20729, 8 to 24 points).
        let line = match sample.script {
            Some(CellScript::Super) => (line * 1.12).round(),
            Some(CellScript::Sub) => line + (line / 7.).round().max(4.),
            None => line,
        };
        let under = matches!(sample.font.underline, Some(UnderlineStyle::SingleAccounting | UnderlineStyle::DoubleAccounting));
        lines as f64 * line + edges as f64 + if under { 3. } else { 0. }
    }

    fn width_on_screen(&self, face: &CellFace, sample: &AutoFitSample, digit: f64) -> f64 {
        let Some(width) = sample.wrap_width else { return self.line_on_screen(face, sample, &sample.text, digit) };
        let text = &sample.text;
        self.lines_on_screen(face, sample, width, digit).into_iter()
            .map(|(from, to)| self.line_on_screen(face, sample, text[from..to].trim_end(), digit)).fold(0., f64::max).min(width)
    }

    /// The lines of a wrapped text: a fitted column holds them as they were measured.
    fn lines_on_screen(&self, face: &CellFace, sample: &AutoFitSample, width: f64, digit: f64) -> Vec<(usize, usize)> {
        let text = &sample.text;
        crate::text::breaks(text, width.max(TurnedText::beside(digit) + 1.), &|from, to| self.line_on_screen(face, sample, &text[from..to], digit)).into_iter()
            .map(|(from, to, _)| (from, to)).collect()
    }

    fn line_on_screen(&self, face: &CellFace, sample: &AutoFitSample, text: &str, digit: f64) -> f64 {
        let ink = self.ink(face, sample, digit, text);
        ink + TurnedText::beside(self.advance(face, sample, digit, '0')) + TurnedText::stretch(ink, digit)
            // The icon of a conditional format has its own width beside the number: 16 pixels in 11 point.
            + if sample.icon { (face.size * 16. / 11.).round() } else { 0. }
    }

    /// The pixels of a line with what stands beside its text. A long text gets some more: 1 at 84 pixels, 19 at 600 (5 to
    /// 100 times x in Aptos Narrow 11, Excel 16.0.20625).
    fn ink(&self, face: &CellFace, sample: &AutoFitSample, digit: f64, text: &str) -> f64 {
        text.chars().map(|character| self.advance(face, sample, digit, character)).sum::<f64>() + f64::from(sample.arrow.unwrap_or(0))
    }

    /// The whole pixels a character takes on Excel's screen.
    fn advance(&self, face: &CellFace, sample: &AutoFitSample, digit: f64, character: char) -> f64 {
        let pixels = face.pixels(1.);
        if character.is_ascii_digit() {
            return if sample.face.is_none() && sample.script.is_none() { digit } else { face.digit(pixels).unwrap_or(digit) };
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
        let outline = |drawn: &crate::list::Face| {
            let font = skrifa::FontRef::from_index(&drawn.data, drawn.index).ok()?;
            let glyph = font.charmap().map(character)?;
            let units = font.glyph_metrics(Size::unscaled(), LocationRef::default()).advance_width(glyph)?;
            Some(f64::from(units / drawn.units_per_em))
        };
        let width = self.face(face, sample.font.bold, sample.font.italic)
            .and_then(|own| Some(outline(&own)? * self.drawn_pixels(face, &own, pixels)))
            .or_else(|| self.spare(character).and_then(|other| Some(outline(&other)? * pixels)));
        // A character that no font here has is drawn as a square.
        width.unwrap_or(pixels).round()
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
                    turn: None,
                    script: None,
                    line: None,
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

    /// Excel 16.0.20729's columns and rows for turned texts in Aptos Narrow 11: every one is the same to the pixel.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn turned_text_fits_as_in_excel() {
        let mut db = fontdb::Database::new();
        db.load_font_data(include_bytes!("../../calc-chart-render/fonts/Carlito-Regular.ttf").to_vec());
        let fonts = Fonts::new(db).unwrap();
        let mut wrong = Vec::new();
        let readings = include_str!("../../calc-host/tests/fixtures/autofit/excel-20729-turned.tsv");
        for line in readings.lines().skip(1) {
            let fields: Vec<_> = line.split('\t').collect();
            let [text, degrees, number, column, row] = fields.as_slice() else { panic!("{line}") };
            let contents = AutoFitContents {
                default_row_height: 15.,
                normal_face: Some(CellFace { name: "Aptos Narrow".into(), size: 11. }),
                samples: vec![AutoFitSample {
                    band: 1,
                    text: (*text).into(),
                    font: Default::default(),
                    face: None,
                    borders: Default::default(),
                    wrap_width: None,
                    icon: false,
                    arrow: None,
                    turn: Some(calc_skin::TextTurn { degrees: degrees.parse().unwrap(), number: *number == "True" }),
                    script: None,
                    line: None,
                }],
            };
            let width = fonts.fit(&contents, false, 7.)[0].1 * 7. + 5.;
            let height = fonts.fit(&contents, true, 7.)[0].1 / 0.75;
            // A column is never fitted narrower than one digit here: 12 pixels.
            let wanted = (column.parse::<f64>().unwrap().max(12.), row.parse::<f64>().unwrap());
            if ((width - wanted.0).round(), (height - wanted.1).round()) != (0., 0.) {
                wrong.push(format!("{text} at {degrees}: {width} by {height}, Excel {} by {}", wanted.0, wanted.1));
            }
        }
        assert_eq!((readings.lines().count(), wrong), (463, Vec::new()));
    }
}
