//! Two colors that run into each other, as Fill Effects makes them for cells, shapes and the parts of a chart.
//!
//! A style is one of `MsoGradientStyle`: 1 horizontal, 2 vertical, 3 and 4 the diagonals up and down, 5 from a corner,
//! 7 from the center.

use calc_doc_model::{GradientFill, GradientStop, ShapeColour, ShapeGradient, StyleColor};

/// The angles of the straight styles in cells.
const ANGLES: [(u8, u16); 4] = [(1, 90), (2, 0), (3, 45), (4, 135)];

/// The blend in a cell. `None` for a style or a variant that there is not.
pub fn cell_blend(style: u8, variant: u8, first: StyleColor, second: StyleColor) -> Option<GradientFill> {
    if !(1..=4).contains(&variant) {
        return None;
    }
    let stops = |places: &[(&str, &StyleColor)]| {
        places.iter().map(|(place, color)| GradientStop { position: Some((*place).into()), color: Some((*color).clone()) }).collect::<Vec<_>>()
    };
    let ordered = stops(&[("0", &first), ("1", &second)]);
    // Where a file leaves a number out, it is zero.
    let around = |x: &str, y: &str| [x, x, y, y].map(|side| (side != "0").then(|| side.to_owned()));
    let path = |rectangle, stops| GradientFill { kind: Some("path".into()), rectangle, stops, ..Default::default() };
    match style {
        5 => {
            let at = |right: bool| if right { "1" } else { "0" };
            Some(path(around(at(variant % 2 == 0), at(variant > 2)), ordered))
        }
        7 => Some(path(around("0.5", "0.5"), match variant {
            1 => ordered,
            2 => stops(&[("0", &second), ("1", &first)]),
            3 => stops(&[("0", &first), ("0.5", &second), ("1", &first)]),
            _ => stops(&[("0", &second), ("0.5", &first), ("1", &second)]),
        })),
        _ => {
            let angle = ANGLES.iter().find(|(own, _)| *own == style)?.1 + if variant == 2 { 180 } else { 0 };
            let stops = match variant {
                1 | 2 => ordered,
                3 => stops(&[("0", &first), ("0.5", &second), ("1", &first)]),
                _ => stops(&[("0", &second), ("0.5", &first), ("1", &second)]),
            };
            Some(GradientFill { degree: (angle != 0).then(|| angle.to_string()), stops, ..Default::default() })
        }
    }
}

/// The style, the variant and the two colors of a cell's gradient, where Fill Effects could have made it.
pub fn blend_of_cell(gradient: &GradientFill) -> Option<(u8, u8, StyleColor, StyleColor)> {
    let number = |text: Option<&String>| text.map_or(Some(0.), |text| text.trim().parse::<f64>().ok());
    let same = |own: &GradientFill| {
        let numbers = |of: &GradientFill| {
            let sides = of.rectangle.iter().map(|side| number(side.as_ref()));
            sides.chain([number(of.degree.as_ref())]).chain(of.stops.iter().map(|stop| number(stop.position.as_ref()))).collect::<Vec<_>>()
        };
        (own.kind.as_deref() == Some("path")) == (gradient.kind.as_deref() == Some("path"))
            && numbers(own) == numbers(gradient)
            && own.stops.iter().zip(&gradient.stops).all(|(a, b)| a.color == b.color)
    };
    let [first, second, ..] = gradient.stops.as_slice() else { return None };
    let (first, second) = (first.color.clone()?, second.color.clone()?);
    let made = [1, 2, 3, 4, 5, 7].into_iter().flat_map(|style| (1..=4).map(move |variant| (style, variant)));
    made.flat_map(|(style, variant)| [(style, variant, first.clone(), second.clone()), (style, variant, second.clone(), first.clone())])
        .find(|(style, variant, first, second)| cell_blend(*style, *variant, first.clone(), second.clone()).is_some_and(|own| same(&own)))
}

/// The same in a shape or a part of a chart, as Excel's `TwoColorGradient` makes it.
pub fn drawn_blend(style: u8, variant: u8, first: ShapeColour, second: ShapeColour) -> Option<ShapeGradient> {
    crate::automation::two_colours(style.into(), variant.into(), first, second)
}
