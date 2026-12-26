//! What the Normal fonts of workbooks measure (dc-3zb90).

/// The sizes measured, in points.
const SIZES: [f64; 7] = [8., 9., 10., 11., 12., 14., 16.];

/// For each typeface and size the widest digit in pixels at 96 DPI, and the height of a row in points, as Excel 16.0.20729
/// gave them after the font of the style Normal was set. Calibri, Aptos Narrow and Yu Gothic at 11 points agree with the
/// earlier measures of builds 20527 and 20625.
#[rustfmt::skip]
const MEASURES: [(&str, [(u8, f32); 7]); 35] = [
    ("Aptos Narrow", [(6, 11.25), (6, 12.), (7, 13.5), (7, 15.), (8, 15.75), (10, 18.75), (11, 21.)]),
    ("Aptos", [(6, 11.25), (6, 12.), (7, 13.5), (8, 15.), (9, 15.75), (10, 18.75), (11, 21.)]),
    ("Aptos Display", [(6, 11.25), (6, 12.), (7, 13.5), (8, 15.), (8, 15.75), (10, 18.75), (11, 21.)]),
    ("Calibri", [(6, 11.25), (6, 12.), (7, 12.75), (7, 15.), (8, 15.75), (10, 18.75), (11, 21.)]),
    ("Calibri Light", [(6, 11.25), (6, 12.), (7, 12.75), (8, 15.), (8, 15.75), (10, 18.75), (11, 21.)]),
    ("Arial", [(6, 11.25), (7, 12.), (7, 12.75), (8, 14.25), (9, 15.), (11, 18.), (12, 20.25)]),
    ("Arial Narrow", [(5, 12.75), (5, 13.5), (6, 12.75), (7, 16.5), (7, 15.75), (9, 18.), (10, 20.25)]),
    ("Arial Unicode MS", [(6, 11.25), (7, 12.), (7, 12.75), (8, 14.25), (9, 15.), (11, 18.), (12, 20.25)]),
    ("Tahoma", [(6, 10.5), (7, 11.25), (7, 12.75), (8, 14.25), (9, 15.), (10, 18.), (11, 19.5)]),
    ("Verdana", [(7, 10.5), (8, 11.25), (8, 12.75), (10, 14.25), (10, 15.), (12, 18.), (13, 19.5)]),
    ("Times New Roman", [(6, 11.25), (6, 12.), (6, 12.75), (7, 15.), (8, 15.75), (9, 18.75), (11, 20.25)]),
    ("Segoe UI", [(6, 10.5), (6, 12.), (7, 14.25), (8, 16.5), (9, 17.25), (10, 20.25), (11, 25.5)]),
    ("Cambria", [(6, 10.5), (7, 12.), (7, 12.75), (8, 14.25), (9, 15.75), (11, 18.), (12, 20.25)]),
    ("Candara", [(6, 11.25), (7, 12.), (7, 12.75), (8, 15.), (9, 15.75), (10, 18.75), (12, 21.)]),
    ("Century Gothic", [(6, 13.5), (7, 14.25), (7, 13.5), (8, 16.5), (9, 17.25), (11, 18.), (12, 19.5)]),
    ("Consolas", [(6, 11.25), (7, 12.), (7, 12.75), (8, 15.), (9, 15.75), (10, 18.75), (12, 20.25)]),
    ("Courier New", [(7, 11.25), (7, 12.), (8, 13.5), (9, 15.), (10, 15.75), (11, 18.75), (13, 21.)]),
    ("Garamond", [(5, 11.25), (6, 12.), (6, 12.75), (7, 15.), (8, 15.75), (9, 18.75), (10, 21.)]),
    ("Georgia", [(8, 11.25), (8, 12.), (9, 12.75), (9, 14.25), (10, 15.), (12, 18.), (13, 20.25)]),
    ("Helvetica", [(6, 11.25), (7, 12.), (7, 12.75), (8, 14.25), (9, 15.), (11, 18.), (12, 20.25)]),
    ("MS Sans Serif", [(6, 10.5), (6, 10.5), (7, 12.75), (7, 12.75), (9, 15.75), (10, 19.5), (11, 19.5)]),
    ("Microsoft Sans Serif", [(6, 10.5), (7, 12.75), (7, 12.75), (8, 14.25), (9, 15.75), (10, 18.75), (12, 20.25)]),
    ("Trebuchet MS", [(6, 13.5), (6, 15.), (7, 15.), (8, 16.5), (8, 18.), (10, 18.75), (11, 21.)]),
    ("Book Antiqua", [(6, 12.75), (6, 13.5), (7, 13.5), (8, 16.5), (8, 15.75), (10, 18.75), (11, 21.)]),
    ("Franklin Gothic Book", [(6, 12.75), (7, 12.75), (8, 13.5), (9, 15.75), (9, 16.5), (11, 19.5), (12, 21.)]),
    ("Gill Sans MT", [(6, 13.5), (6, 15.75), (7, 15.), (8, 17.25), (8, 19.5), (10, 21.75), (11, 24.75)]),
    ("Palatino Linotype", [(6, 13.5), (6, 14.25), (7, 15.), (8, 16.5), (8, 18.), (10, 21.), (11, 22.5)]),
    ("Yu Gothic", [(6, 12.75), (7, 15.75), (7, 16.5), (8, 18.75), (9, 19.5), (11, 24.), (12, 25.5)]),
    ("MS PGothic", [(6, 10.5), (6, 11.25), (7, 12.), (8, 13.5), (8, 14.25), (10, 17.25), (11, 18.75)]),
    ("Meiryo", [(7, 14.25), (7, 15.), (8, 16.5), (9, 18.75), (10, 19.5), (12, 22.5), (13, 24.75)]),
    ("SimSun", [(6, 10.5), (6, 11.25), (7, 12.), (8, 13.5), (8, 14.25), (10, 18.75), (11, 20.25)]),
    ("Microsoft YaHei", [(6, 13.5), (7, 14.25), (8, 16.5), (9, 16.5), (9, 17.25), (11, 20.25), (12, 22.5)]),
    ("PMingLiU", [(5, 10.5), (6, 11.25), (6, 12.75), (7, 14.25), (8, 15.), (9, 18.), (10, 19.5)]),
    ("Malgun Gothic", [(6, 11.25), (7, 12.), (7, 13.5), (8, 16.5), (9, 17.25), (10, 20.25), (12, 26.25)]),
    ("Gulim", [(6, 10.5), (6, 11.25), (7, 12.), (8, 13.5), (9, 14.25), (10, 17.25), (11, 18.75)]),
];

/// The heights of a row in points for larger letters of 18, 20 and 24 points (Excel 16.0.20729).
const LARGER: [(&str, [f32; 3]); 10] = [
    ("Aptos Narrow", [24., 26.25, 31.5]),
    ("Calibri", [23.25, 26.25, 31.5]),
    ("Arial", [23.25, 25.5, 30.]),
    ("Times New Roman", [23.25, 26.25, 30.75]),
    ("Courier New", [24., 26.25, 31.5]),
    ("Verdana", [22.5, 24.75, 29.25]),
    ("Tahoma", [22.5, 25.5, 30.]),
    ("Segoe UI", [26.25, 30.75, 37.5]),
    ("Cambria", [22.5, 25.5, 30.]),
    ("Consolas", [23.25, 26.25, 30.75]),
];

/// The height in points of a row with one line in the font, where Excel was asked for it.
pub fn row_points(name: &str, size: f64) -> Option<f64> {
    // Beside a smaller Normal font, letters of 12 points take 21 pixels in every font, also where that font as the Normal
    // one gives rows of 20.
    measured(name, size).map(|(_, height)| if size == 12. { height.max(15.75) } else { height }).or_else(|| {
        let at = [18., 20., 24.].iter().position(|held| *held == size)?;
        LARGER.iter().find(|(held, _)| held.eq_ignore_ascii_case(name)).map(|(_, heights)| f64::from(heights[at]))
    })
}

/// The widest digit in pixels at 96 DPI and the height of a row in points, where Excel was asked for the font.
pub(crate) fn measured(name: &str, size: f64) -> Option<(f64, f64)> {
    let name = if name == "游ゴシック" { "Yu Gothic" } else { name };
    let at = SIZES.iter().position(|held| *held == size)?;
    let (_, sizes) = MEASURES.iter().find(|(held, _)| held.eq_ignore_ascii_case(name))?;
    Some((f64::from(sizes[at].0), f64::from(sizes[at].1)))
}
