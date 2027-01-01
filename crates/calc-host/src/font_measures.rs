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

/// The widths of the characters from space to `~` in Carlito, in thousandths of its size. Calibri has the same, and
/// Aptos Narrow, the font of new charts, is 3% narrower (Excel's label boxes, dc-zjsg.6).
pub const CALIBRI_WIDTHS: [u16; 95] = [
    226, 326, 401, 498, 507, 715, 682, 221, 303, 303, 498, 498, 250, 306, 252, 386, 507, 507, 507, 507,
    507, 507, 507, 507, 507, 507, 268, 268, 498, 498, 498, 463, 894, 579, 544, 533, 615, 488, 459, 631,
    623, 252, 319, 520, 420, 855, 646, 662, 517, 673, 543, 459, 487, 642, 567, 890, 519, 487, 468, 307,
    386, 307, 498, 498, 291, 479, 525, 423, 525, 498, 305, 471, 525, 229, 239, 455, 229, 799, 525, 527,
    525, 525, 349, 391, 335, 525, 452, 715, 433, 453, 395, 314, 460, 314, 498,
];

/// How wide a text is in a font beside Calibri, and in its bold letters: the sum of the widths of a sample of English
/// words in the fonts themselves. Aptos Narrow is 4% narrower, but Calibri or Carlito stands in for it.
#[rustfmt::skip]
const SHARES: [(&str, f64, f64); 28] = [
    ("Aptos", 1.045, 1.1), ("Aptos Display", 1.045, 1.1), ("Arial", 1.093, 1.174), ("Helvetica", 1.093, 1.174),
    ("Arial Narrow", 0.896, 0.963), ("Arial Black", 1.35, 1.35), ("Times New Roman", 1.004, 1.064), ("Verdana", 1.258, 1.398),
    ("Tahoma", 1.099, 1.244), ("Trebuchet MS", 1.112, 1.163), ("Georgia", 1.092, 1.267), ("Cambria", 1.051, 1.126),
    ("Candara", 1.036, 1.051), ("Constantia", 1.073, 1.161), ("Corbel", 1.009, 1.055), ("Garamond", 0.971, 1.052),
    ("Century", 1.144, 1.144), ("Century Schoolbook", 1.144, 1.279), ("Century Gothic", 1.184, 1.187), ("Gill Sans MT", 1.016, 1.161),
    ("Palatino Linotype", 1.099, 1.129), ("Meiryo", 1.22, 1.323), ("Yu Gothic", 1.137, 1.199), ("Yu Gothic Medium", 1.135, 1.199),
    ("Yu Gothic Light", 1.056, 1.199), ("Aptos Light", 1.018, 1.073), ("Aptos SemiBold", 1.073, 1.122), ("Aptos ExtraBold", 1.122, 1.149),
];

/// About how wide a character is in a font, in shares of its size.
pub(crate) fn advance(name: &str, bold: bool, c: char) -> f64 {
    let own = match (c as u32).checked_sub(32).and_then(|at| CALIBRI_WIDTHS.get(at as usize)) {
        Some(width) => f64::from(*width) / 1000.,
        None if c.is_control() => 0.,
        None if (c as u32) < 0x1100 => 0.53,
        None => return 1.,
    };
    let is = |known: &str| name.eq_ignore_ascii_case(known);
    if own > 0. && (is("Courier New") || is("Courier")) {
        return 0.6;
    }
    if own > 0. && is("Consolas") {
        return 0.55;
    }
    let share = SHARES.iter().find(|(known, ..)| is(known)).map_or((1., 1.022), |&(_, plain, bold)| (plain, bold));
    own * if bold { share.1 } else { share.0 }
}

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
