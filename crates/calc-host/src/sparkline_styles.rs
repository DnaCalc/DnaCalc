//! The 36 styles of Excel's Sparkline Style gallery (dc-zjsg.7), as Excel 16.0.20625 writes them. A style is the
//! eight colors of a group and nothing else.

use calc_doc_model::{SparklineGroup, StyleColor};

/// The colors of a group as the file names them, in the order of [`SparklineStyle::colors`].
pub const SPARKLINE_COLORS: [&str; 8] =
    ["colorSeries", "colorNegative", "colorAxis", "colorMarkers", "colorFirst", "colorLast", "colorHigh", "colorLow"];

/// One style of the gallery.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SparklineStyle {
    /// Its name without the word for its color, which depends on the theme.
    pub name: String,
    /// The colors that [`SPARKLINE_COLORS`] names.
    pub colors: [StyleColor; 8],
}

const HALF: &str = "0.499984740745262";
const QUARTER: &str = "0.249977111117893";
const THIRD: &str = "0.34998626667073579";
const TWO_FIFTHS: &str = "0.39997558519241921";
const FOUR_FIFTHS: &str = "0.79998168889431442";

fn theme(index: usize, darker: bool, tint: &str) -> StyleColor {
    let sign = if darker { "-" } else { "" };
    StyleColor { theme: Some(index.to_string()), tint: (!tint.is_empty()).then(|| format!("{sign}{tint}")), ..StyleColor::default() }
}

fn rgb(digits: &str) -> StyleColor {
    StyleColor { rgb: Some(format!("FF{digits}")), ..StyleColor::default() }
}

/// The styles in the gallery's order, six to a row.
#[must_use]
pub fn sparkline_styles() -> Vec<SparklineStyle> {
    let plain = |index| theme(index, false, "");
    let dark = |index, tint| theme(index, true, tint);
    let light = |index, tint| theme(index, false, tint);
    // Series, negative, markers, first, last, high, low: the axis is black in every style.
    let style = |name: String, [series, negative, markers, first, last, high, low]: [StyleColor; 7]| SparklineStyle {
        name, colors: [series, negative, rgb("000000"), markers, first, last, high, low],
    };
    let mut styles = Vec::with_capacity(36);
    for row in 0..4 {
        for accent in 1..=6 {
            let own = accent + 3;
            let next = accent % 6 + 4;
            let (look, colors) = match row {
                0 => ("Darker 50%", [dark(own, HALF), plain(next), dark(own, HALF), light(own, TWO_FIFTHS), light(own, TWO_FIFTHS), plain(own), plain(own)]),
                1 => {
                    let point = || dark(next, QUARTER);
                    ("Darker 25%", [dark(own, QUARTER), plain(next), point(), point(), point(), point(), point()])
                }
                2 => {
                    let point = || dark(own, QUARTER);
                    ("(no dark or light)", [plain(own), plain(next), point(), point(), point(), point(), point()])
                }
                _ => ("Lighter 40%", [
                    light(own, TWO_FIFTHS), dark(0, HALF), light(own, FOUR_FIFTHS), dark(own, QUARTER), dark(own, QUARTER),
                    dark(own, HALF), dark(own, HALF),
                ]),
            };
            styles.push(style(format!("Accent {accent}, {look}"), colors));
        }
    }
    let two = |series: StyleColor, points: StyleColor| [
        series, points.clone(), points.clone(), points.clone(), points.clone(), points.clone(), points,
    ];
    let dark_row = [
        two(light(3, HALF), light(1, QUARTER)),
        two(light(3, THIRD), dark(0, QUARTER)),
        two(rgb("323232"), rgb("D00000")),
        two(rgb("000000"), rgb("0070C0")),
        two(rgb("376092"), rgb("D00000")),
        two(rgb("0070C0"), rgb("000000")),
    ];
    let colorful_row = [
        ["5F5F5F", "FFB620", "D70077", "5687C2", "359CEB", "56BE79", "FF5055"].map(rgb),
        ["5687C2", "FFB620", "D70077", "777777", "359CEB", "56BE79", "FF5055"].map(rgb),
        ["C6EFCE", "FFC7CE", "8CADD6", "FFDC47", "FFEB9C", "60D276", "FF5367"].map(rgb),
        ["00B050", "FF0000", "0070C0", "FFC000", "FFC000", "00B050", "FF0000"].map(rgb),
        [3, 9, 8, 4, 5, 6, 7].map(plain),
        [3, 4, 9, 5, 6, 7, 8].map(plain),
    ];
    for (row, name) in [(dark_row, "Dark"), (colorful_row, "Colorful")] {
        styles.extend(row.into_iter().enumerate().map(|(place, colors)| style(format!("{name} #{}", place + 1), colors)));
    }
    styles
}

/// The place in the gallery, from 1, of the style whose colors the group has.
#[must_use]
pub fn sparkline_style_of(group: &SparklineGroup) -> Option<usize> {
    sparkline_styles().iter()
        .position(|style| SPARKLINE_COLORS.iter().zip(&style.colors).all(|(name, color)| group.colour(name) == Some(color)))
        .map(|place| place + 1)
}
