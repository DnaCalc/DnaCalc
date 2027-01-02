//! The pictures of what a menu's entries offer: a color, a line, a shape, a style. Each is an SVG file.

use crate::ribbon_form::PICTURE;
use crate::{shapes, style_gallery, view_pictures};
use calc_skin::BorderLine;
use dna_skin_runtime::nodes::CommandNode;

/// One picture, with a word for its kind and its size in points.
pub(crate) struct Sample {
    pub word: &'static str,
    pub size: (f64, f64),
    pub svg: String,
}

/// The picture that says what an entry offers without its caption.
pub(crate) fn of(node: &CommandNode) -> Option<Sample> {
    let icon = node.icon.as_deref()?;
    if let Some((word, svg)) = style_gallery::picture(node) {
        return Some(Sample { word, size: style_gallery::size(word), svg });
    }
    if is_color(icon) {
        return Some(Sample { word: "color", size: (12., 12.), svg: swatch(&format!(r#"fill="{icon}""#), "") });
    }
    if let Some(line) = icon.strip_prefix("line-").and_then(BorderLine::named) {
        return Some(Sample { word: "line", size: (80., 9.), svg: line_sample(line) });
    }
    if let Some(svg) = view_pictures::of(icon) {
        return Some(Sample { word: "view", size: view_pictures::SIZE, svg });
    }
    let shape = shapes::picture(icon)?;
    Some(Sample { word: "shape", size: (15., 15.), svg: format!("{PICTURE}>{shape}</svg>") })
}

/// The picture of an icon that is a blend of colors, from left to right, `#RRGGBB>#RRGGBB`, or from the top down,
/// `#RRGGBB/#RRGGBB`. Its entry has a caption too.
pub(crate) fn blend(icon: &str) -> Option<String> {
    ['>', '/'].into_iter().zip([r#"x2="1" y2="0""#, r#"x2="0" y2="1""#]).find_map(|(mark, way)| {
        let colors: Vec<_> = icon.split(mark).collect();
        if colors.len() < 2 || !colors.iter().all(|color| is_color(color)) {
            return None;
        }
        let stops: String = colors.iter().enumerate().map(|(at, color)| {
            format!(r#"<stop offset="{}" stop-color="{color}"/>"#, at as f64 / (colors.len() - 1) as f64)
        }).collect();
        let blend = format!(r#"<defs><linearGradient id="b" x1="0" y1="0" {way}>{stops}</linearGradient></defs>"#);
        Some(swatch(r##"fill="url(#b)""##, &blend))
    })
}

fn swatch(fill: &str, defined: &str) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 16 16">{defined}<rect x=".5" y=".5" width="15" height="15" {fill} stroke="#808080" stroke-opacity=".6"/></svg>"##
    )
}

/// The line as Line Style shows it, in the proportions the sheet draws it in.
fn line_sample(line: BorderLine) -> String {
    use BorderLine as L;
    let dashes = match line {
        L::Hair => "1 1",
        L::Dotted => "2 2",
        L::Dashed => "3 1",
        L::MediumDashed => "9 3",
        L::DashDot | L::MediumDashDot => "9 3 3 3",
        L::DashDotDot | L::MediumDashDotDot => "9 3 3 3 3 3",
        L::SlantDashDot => "11 1 5 1",
        L::None | L::Thin | L::Medium | L::Thick | L::Double => "none",
    };
    let (width, path) = match line {
        L::None => (0, "M0 0"),
        L::Double => (1, "M0 3.5h80M0 5.5h80"),
        L::Thick => (3, "M0 4.5h80"),
        L::Medium | L::MediumDashed | L::MediumDashDot | L::MediumDashDotDot | L::SlantDashDot => (2, "M0 5h80"),
        _ => (1, "M0 4.5h80"),
    };
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="160" height="18" viewBox="0 0 80 9"><path d="{path}" fill="none" stroke="currentColor" stroke-width="{width}" stroke-dasharray="{dashes}"/></svg>"#
    )
}

pub(crate) fn is_color(text: &str) -> bool {
    text.strip_prefix('#').is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use dna_skin_runtime::nodes::NodeKind;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__an_entry_that_offers_a_color_a_line_or_a_shape_is_its_picture() {
        let entry = |icon: &str| CommandNode { icon: Some(icon.into()), ..CommandNode::of("n", NodeKind::Button, "Entry") };
        let word = |icon: &str| of(&entry(icon)).map(|sample| sample.word);
        assert_eq!(["#C00000", "line-thin", "shape:rect", "cut"].map(word), [Some("color"), Some("line"), Some("shape"), None]);
        assert!(blend("#FFFFFF>#C00000").unwrap().contains(r##"<stop offset="1" stop-color="#C00000"/>"##));
        assert!(blend("#C00000").is_none() && blend("cut").is_none());
    }
}
