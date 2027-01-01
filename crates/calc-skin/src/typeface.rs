//! A cell's typeface: how a view sizes and spaces it so that text takes the room it takes in Excel.
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// A typeface and its size in points, as the workbook stores them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CellFace {
    pub name: String,
    pub size: f64,
}

/// What a view needs to know of a typeface it may not have: a digit's advance and a line's height, in ems,
/// and the faces that stand in for it.
struct Shape {
    digit: Option<f64>,
    line: f64,
    /// How far the face reaches above and below its baseline.
    ascent: f64,
    descent: f64,
    stand_in: &'static str,
}

/// The heights in points Excel gives a row of one line of Calibri at 96 DPI, by the font's size in points.
const CALIBRI_ROWS: [(f64, f64); 16] = [
    (8., 11.25), (9., 12.), (10., 12.75), (11., 15.), (12., 15.75), (14., 18.75), (16., 21.), (18., 23.25),
    (20., 26.25), (22., 28.5), (24., 31.5), (26., 33.75), (28., 36.), (36., 46.5), (48., 61.5), (72., 93.75),
];

impl CellFace {
    fn shape(&self) -> Shape {
        let shape = |digit, line, (ascent, descent), stand_in| Shape { digit, line, ascent, descent, stand_in };
        const CALIBRI: (f64, f64) = (0.952, 0.269);
        match self.name.to_ascii_lowercase().as_str() {
            "calibri" | "calibri light" | "carlito" => shape(Some(0.507), 1.2207, CALIBRI, "Calibri,Carlito,'Segoe UI',sans-serif"),
            // Only Office has Aptos, and most computers don't. Morrow Sans, which comes with DNA Calc, is as wide.
            "aptos narrow" | "morrow sans narrow" => shape(Some(0.507), 1.2207, CALIBRI, "'Morrow Sans Narrow',Calibri,Carlito,'Segoe UI',sans-serif"),
            "aptos" | "morrow sans" => shape(Some(0.534), 1.2207, CALIBRI, "'Morrow Sans',Calibri,Carlito,'Segoe UI',sans-serif"),
            "aptos display" | "morrow sans display" => shape(Some(0.523), 1.2207, CALIBRI, "'Morrow Sans Display',Calibri,Carlito,'Segoe UI',sans-serif"),
            "arial" | "helvetica" => shape(Some(0.556), 1.149, (0.905, 0.212), "Arial,'Liberation Sans',Helvetica,sans-serif"),
            "times new roman" | "times" => shape(Some(0.5), 1.149, (0.891, 0.216), "'Times New Roman','Liberation Serif',serif"),
            "courier new" | "courier" => shape(Some(0.6), 1.133, (0.833, 0.300), "'Courier New','Liberation Mono',monospace"),
            "consolas" => shape(Some(0.55), 1.171, (0.914, 0.257), "monospace"),
            "cambria" | "georgia" | "garamond" | "book antiqua" => shape(None, 1.2, (0.950, 0.222), "serif"),
            "verdana" => shape(Some(0.636), 1.215, (1.005, 0.210), "sans-serif"),
            "tahoma" => shape(Some(0.546), 1.207, (1.000, 0.207), "sans-serif"),
            "segoe ui" => shape(Some(0.539), 1.33, (1.079, 0.251), "sans-serif"),
            _ => shape(None, 1.2207, CALIBRI, "Calibri,Carlito,'Segoe UI',sans-serif"),
        }
    }

    /// How far the font reaches below its baseline, in whole pixels at `zoom`.
    pub fn descent(&self, zoom: f64) -> f64 {
        (self.shape().descent * self.pixels(zoom)).round()
    }

    /// How far the font reaches above its baseline, in ems.
    pub fn ascent_share(&self) -> f64 {
        self.shape().ascent
    }

    /// How far the font reaches below its baseline, in ems.
    pub fn descent_share(&self) -> f64 {
        self.shape().descent
    }

    /// The width of a digit in ems, where it is known.
    pub fn digit_share(&self) -> Option<f64> {
        self.shape().digit
    }

    /// The faces that stand in for it, first choice first, as a CSS list.
    pub fn stand_in(&self) -> &'static str {
        self.shape().stand_in
    }

    /// The width in whole pixels of a digit in a font `pixels` high. Calibri's hinted digits are narrower than their
    /// outline at two sizes (Excel's pictures at 75, 100 and 150%, dc-a5pyx).
    pub fn digit(&self, pixels: f64) -> Option<f64> {
        let shape = self.shape();
        let digit = shape.digit? * pixels;
        Some(if shape.line != 1.2207 {
            (digit + 0.35).floor()
        } else if shape.digit == Some(0.507) && (pixels == 13. || pixels == 15.) {
            digit.floor()
        } else {
            digit.round()
        })
    }

    /// The families to draw it in where it isn't installed, first choice first, each with the height in whole pixels at
    /// which its digits are about as wide as this face's are at `pixels`.
    pub fn stand_ins(&self, pixels: u16) -> Vec<(String, u16)> {
        let mut families: Vec<&str> = Vec::new();
        for family in self.stand_in().split(',').map(|family| family.trim().trim_matches('\'')) {
            match family {
                // The last of each is what a Mac has: only Office itself sees the fonts that come with it there.
                "sans-serif" => families.push("Arial"),
                "serif" => families.extend(["Cambria", "Caladea", "Liberation Serif", "Times New Roman"]),
                "monospace" => families.extend(["Consolas", "Liberation Mono", "DejaVu Sans Mono", "Menlo"]),
                family => families.push(family),
            }
        }
        families.extend(["Calibri", "Carlito"]);
        families.into_iter().map(|family| {
            let other = Self { name: family.into(), size: self.size };
            let share = self.digit_share().zip(other.digit_share()).map_or(1., |(own, other)| own / other);
            let fitted = if (share - 1.).abs() < 0.01 { pixels } else { (f64::from(pixels) * share).round().max(1.) as u16 };
            (family.to_owned(), fitted)
        }).collect()
    }

    /// The whole pixels that Excel moves on after `character` in this face, `pixels` high, where that is known: a face that
    /// stands in for it keeps to them, so that a text ends where it does in Excel.
    pub fn known_advance(&self, character: char, pixels: f64, plain: bool) -> Option<f64> {
        if character.is_ascii_digit() {
            return self.digit(pixels);
        }
        let measured = plain && pixels == 15. && self.name.eq_ignore_ascii_case("aptos narrow");
        u8::try_from(character).ok().filter(|_| measured).and_then(crate::normal_label_advance).map(f64::from)
    }

    /// The font's height in pixels at 96 DPI and `zoom` (1 is 100%): Excel draws whole pixels.
    pub fn pixels(&self, zoom: f64) -> f64 {
        let pixels = (self.size * 96. / 72. * zoom).round();
        if pixels.is_finite() { pixels.clamp(1., 2_000.) } else { 15. }
    }

    /// The whole pixels a character takes on Excel's screen at 100%, where a column is fitted. `normal_digit` is the
    /// column's digit for a cell in the workbook's Normal font. `outline` gives the width of the letter that is drawn,
    /// which is asked for only where no measure of Excel's is known.
    pub fn screen_advance(&self, character: char, plain: bool, normal_digit: Option<f64>, outline: impl FnOnce() -> Option<f64>) -> f64 {
        let pixels = self.pixels(1.);
        if character.is_ascii_digit()
            && let Some(digit) = normal_digit.or_else(|| self.digit(pixels))
        {
            return digit;
        }
        let aptos = self.name.eq_ignore_ascii_case("aptos narrow");
        if (aptos || self.name.eq_ignore_ascii_case("calibri")) && pixels == 15. {
            if let Some(known) = self.known_advance(character, pixels, plain) {
                return known;
            }
            // The hinted letters that are wider than their outlines.
            match character {
                'i' | 'l' => return 4.,
                'e' => return 8.,
                _ => {}
            }
        }
        // A character that no font here has is drawn as a square.
        outline().unwrap_or(pixels).round()
    }

    /// The height in pixels at 100% of a row that holds one line of it, and the step between wrapped lines.
    pub fn line(&self) -> f64 {
        let shape = self.shape();
        if shape.line == 1.2207
            && let Some(&(_, points)) = CALIBRI_ROWS.iter().find(|&&(size, _)| size == self.size)
        {
            return points / 0.75;
        }
        let pixels = self.pixels(1.);
        (pixels * shape.line).ceil() + (pixels / 15.).round().max(1.)
    }

    /// The custom properties the worksheet's stylesheet draws a cell in this face with. `normal_digit` is the
    /// digit the columns are measured in, for the workbook's Normal face.
    pub fn css(&self, zoom: f64, normal_digit: Option<f64>) -> String {
        let shape = self.shape();
        let pixels = self.pixels(zoom);
        let mut out = String::from("--dna-cell-family:");
        if !self.name.is_empty() && !self.name.chars().any(char::is_control) {
            out.push('\'');
            // As CSS escapes, so that a name from a file cannot leave its quotes.
            for c in self.name.chars() {
                let _ = write!(out, "\\{:x} ", c as u32);
            }
            out.push_str("',");
        }
        let _ = write!(out, "{};--dna-cell-size:{pixels}px;--dna-cell-line:{}px", shape.stand_in, self.line() * zoom);
        // From 150% on Excel leaves room between a bottom-aligned line and the grid line.
        let _ = write!(out, ";--dna-cell-gap:{}px", (zoom.round() - 1.).max(0.));
        // The space beside the text grows with the font, and one line of text fills its box from the font's highest
        // to its lowest point (measured in Excel's pictures at 75, 100 and 150%, dc-a5pyx).
        let _ = write!(out, ";--dna-cell-pad:{}px;--dna-cell-text:{}px",
            (0.15 * pixels).round().max(1.), (shape.ascent * pixels).round() + self.descent(zoom));
        // Excel spaces digits by whole pixels: 7 for Calibri 11 at 100%, 11 at 150%.
        let advance = normal_digit.filter(|_| zoom == 1.).or_else(|| self.digit(pixels))
            .or(normal_digit.map(|digit| (digit * zoom).round()));
        let digit = shape.digit.or(normal_digit.map(|digit| digit * zoom / pixels));
        if let Some(digit) = digit {
            let _ = write!(out, ";--dna-cell-adjust:ch-width {digit:.4}");
        } else {
            out.push_str(";--dna-cell-adjust:none");
        }
        match (advance, digit) {
            (Some(advance), Some(digit)) => {
                let _ = write!(out, ";--dna-cell-digit:{:.3}px", advance - digit * pixels);
            }
            _ => out.push_str(";--dna-cell-digit:0px"),
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(name: &str, size: f64) -> CellFace {
        CellFace { name: name.into(), size }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn calibri_takes_excels_pixels_digits_and_row_heights() {
        let normal = face("Calibri", 11.);
        assert_eq!((normal.pixels(1.), normal.pixels(1.5), normal.line()), (15., 22., 20.));
        assert_eq!((face("Calibri", 20.).pixels(1.), face("Calibri", 20.).line()), (27., 35.));
        assert_eq!(face("Arial", 10.).line(), 16.);
        let css = normal.css(1., Some(7.));
        assert!(css.contains("--dna-cell-adjust:ch-width 0.5070;--dna-cell-digit:-0.605px"), "{css}");
        assert!(css.contains("--dna-cell-pad:2px;--dna-cell-text:18px"), "{css}");
        // Digits are 6 and 11 pixels wide at 75 and 150%, not 5.25 and 10.5.
        assert!(normal.css(0.75, Some(7.)).ends_with("--dna-cell-pad:2px;--dna-cell-text:13px;--dna-cell-adjust:ch-width 0.5070;--dna-cell-digit:0.423px"));
        assert!(normal.css(1.5, Some(7.)).ends_with("--dna-cell-pad:3px;--dna-cell-text:27px;--dna-cell-adjust:ch-width 0.5070;--dna-cell-digit:-0.154px"));
        assert_eq!([0.75, 1., 1.5].map(|zoom| normal.descent(zoom)), [3., 4., 6.]);
        assert!(css.contains("--dna-cell-size:15px;--dna-cell-line:20px;"), "{css}");
        // A face with no known digit keeps the pitch the columns were measured in.
        let css = face("Yu Gothic", 11.).css(1., Some(8.));
        assert!(css.contains("--dna-cell-adjust:ch-width 0.5333;--dna-cell-digit:0.000px"), "{css}");
        assert!(face("Wingdings", 11.).css(1., None).ends_with("--dna-cell-adjust:none;--dna-cell-digit:0px"));
    }

    /// Excel 16.0.20729's widest digits in these faces, by the size in points (calc-host's font_measures.rs).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_wzvrp_aptos_has_a_stand_in_as_wide_and_excels_digits() {
        let digits = |name: &str| [8., 9., 10., 11., 12., 14., 16.].map(|size| { let face = face(name, size); face.digit(face.pixels(1.)).unwrap() });
        assert_eq!(digits("Aptos"), [6., 6., 7., 8., 9., 10., 11.]);
        assert_eq!(digits("Aptos Display"), [6., 6., 7., 8., 8., 10., 11.]);
        assert_eq!(face("Aptos Narrow", 11.).stand_ins(15)[..2], [("Morrow Sans Narrow".into(), 15), ("Calibri".into(), 15)]);
        assert_eq!(face("Aptos", 11.).stand_ins(15)[..2], [("Morrow Sans".into(), 15), ("Calibri".into(), 16)]);
        let last = |name: &str| { let all = face(name, 11.).stand_ins(15); all[all.len() - 3].0.clone() };
        assert_eq!(["Cambria", "Consolas", "Segoe UI"].map(last), ["Times New Roman", "Menlo", "Arial"]);
        let width = |text: &str| text.chars().map(|c| face("Aptos Narrow", 11.).known_advance(c, 15., true).unwrap()).sum::<f64>();
        // In a column of 64 pixels with 5 beside the text (Excel 16.0.20625).
        assert_eq!(width("2/29/2024"), 59.);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_name_cannot_leave_its_quotes() {
        let css = face("x';}</style>", 11.).css(1., None);
        assert!(css.starts_with("--dna-cell-family:'\\78 \\27 \\3b "), "{css}");
        assert!(!css.contains('<') && !css.contains('}'));
        assert_eq!(face("Calibri", f64::NAN).pixels(1.), 15.);
    }
}
