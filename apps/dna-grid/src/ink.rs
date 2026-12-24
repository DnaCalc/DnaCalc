//! The text and border colours of a workbook on a dark worksheet.
//!
//! A workbook's colours are made for white paper. In a light window they stay as they are. In a dark one, text without a fill
//! behind it that would be hard to read takes the nearest lighter shade, and black is the window's own text colour. A cell
//! with a fill keeps its text, and automatic text on it is black, as on paper. The file does not change.

use dna_strand::{Rgb, contrast_ratio, readable};

/// A shade that reads here reads on every darker worksheet. It is lighter than the dark themes that people use.
const LIGHTEST_DARK: Rgb = Rgb { r: 0x2E, g: 0x34, b: 0x40 };
const BLACK: Rgb = Rgb { r: 0, g: 0, b: 0 };
const WHITE: Rgb = Rgb { r: 255, g: 255, b: 255 };

#[derive(Clone, Copy, Debug, PartialEq)]
enum OnDark {
    /// The window's own text colour.
    Ink,
    Rgb([u8; 3]),
}

/// What a cell's text has on a dark worksheet, where that is not what it has on a light one.
fn on_dark(own: Option<[u8; 3]>, filled: bool) -> Option<OnDark> {
    match (own, filled) {
        (None, true) => Some(OnDark::Rgb([0; 3])),
        (None, false) | (Some(_), true) => None,
        (Some([0, 0, 0]), false) => Some(OnDark::Ink),
        (Some(own), false) => {
            let [r, g, b] = own;
            let shade = readable(Rgb { r, g, b }, &[LIGHTEST_DARK], 4.5, true);
            let shade = [shade.r, shade.g, shade.b];
            (shade != own).then_some(OnDark::Rgb(shade))
        }
    }
}

/// The text's colour for the page's stylesheet, which knows whether the worksheet is dark. `None` is the view's.
pub(crate) fn css(own: Option<[u8; 3]>, filled: bool) -> Option<String> {
    let light = own.map(super::rgb_css);
    Some(match on_dark(own, filled) {
        None => return light,
        Some(dark) => format!("light-dark({},{})", light.as_deref().unwrap_or("var(--dna-ink)"), match dark {
            OnDark::Ink => "var(--dna-ink)".to_owned(),
            OnDark::Rgb(rgb) => super::rgb_css(rgb),
        }),
    })
}

/// A border's colour for the page's stylesheet.
pub(crate) const BLACK_LINE: &str = "light-dark(#000000,var(--dna-ink))";

/// Whether white reads better than black on `paper`.
pub(crate) fn is_dark([r, g, b]: [u8; 3]) -> bool {
    let paper = Rgb { r, g, b };
    contrast_ratio(WHITE, paper) > contrast_ratio(BLACK, paper)
}

/// The text's colour in a picture of a worksheet with this `paper` and `ink`. `None` is the view's.
pub(crate) fn painted(own: Option<[u8; 3]>, filled: bool, paper: [u8; 3], ink: [u8; 3]) -> Option<[u8; 3]> {
    if !is_dark(paper) {
        return own;
    }
    match on_dark(own, filled) {
        None => own,
        Some(OnDark::Ink) => Some(ink),
        Some(OnDark::Rgb(rgb)) => Some(rgb),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAPER: [u8; 3] = [0x1A, 0x1B, 0x26];
    const INK: [u8; 3] = [0xC0, 0xCA, 0xF5];

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn text_reads_on_a_dark_worksheet_and_stays_as_it_is_on_a_light_one() {
        let navy = Some([0, 0, 128]);
        for own in [None, Some([0; 3]), navy, Some([255, 0, 0])] {
            assert_eq!(painted(own, false, [255; 3], [0x1B, 0x2A, 0x2F]), own);
        }
        assert_eq!(painted(None, false, PAPER, INK), None);
        assert_eq!(painted(Some([0; 3]), false, PAPER, INK), Some(INK));
        let [r, g, b] = painted(navy, false, PAPER, INK).unwrap();
        assert!(b > r && r == g, "still blue");
        assert!(contrast_ratio(Rgb { r, g, b }, Rgb { r: PAPER[0], g: PAPER[1], b: PAPER[2] }) >= 4.5);
        // On a fill of the workbook's own nothing is changed, and what has no colour is black.
        assert_eq!(painted(navy, true, PAPER, INK), navy);
        assert_eq!(painted(None, true, PAPER, INK), Some([0; 3]));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_stylesheet_gets_a_second_colour_only_where_it_differs() {
        assert_eq!(css(None, false), None);
        assert_eq!(css(Some([255, 255, 0]), false).as_deref(), Some("#ffff00"));
        assert_eq!(css(Some([0; 3]), false).as_deref(), Some("light-dark(#000000,var(--dna-ink))"));
        assert_eq!(css(Some([0; 3]), true).as_deref(), Some("#000000"));
        assert_eq!(css(None, true).as_deref(), Some("light-dark(var(--dna-ink),#000000)"));
    }
}
