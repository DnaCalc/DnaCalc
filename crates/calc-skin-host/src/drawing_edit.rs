//! New drawing objects and changes of selected ones, from the page's words into the host's.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use calc_doc_model::ShapeColour;
use calc_host::{DrawingChange, NewObject, ShapeFontChange, ShapeOrder};
use calc_skin::{BlendStyle, ColorBlend, DrawingEdit, FormatColor, HorizontalAlignment, LineDash, NewDrawing, Refusal, ShadowPlace, TextLook, VerticalAlignment};

/// The largest picture file taken, in bytes.
const LARGEST: usize = 32 << 20;


fn excel(reason: &str) -> Refusal {
    Refusal::Excel { reason: reason.into() }
}

pub(crate) fn object(drawing: &NewDrawing) -> Result<NewObject, Refusal> {
    Ok(match drawing {
        NewDrawing::Shape { geometry, caption } => NewObject::Shape { outline: geometry.clone(), caption: caption.clone() },
        NewDrawing::TextBox => NewObject::TextBox,
        NewDrawing::Line { start_arrow, end_arrow, flip_horizontal, flip_vertical } => {
            NewObject::Line { arrows: (*start_arrow, *end_arrow), flips: (*flip_horizontal, *flip_vertical) }
        }
        NewDrawing::Picture { data_url, description } => {
            let (content_type, data) = data_url.strip_prefix("data:").and_then(|rest| rest.split_once(";base64,"))
                .ok_or_else(|| excel("The file is not a picture."))?;
            if data.len() / 4 * 3 > LARGEST {
                return Err(excel("The picture is larger than 32 MB."));
            }
            let bytes = STANDARD.decode(data).map_err(|_| excel("The file is not a picture."))?;
            NewObject::Picture { content_type: content_type.into(), bytes: bytes.into(), description: description.clone() }
        }
    })
}

/// A color of the workbook's theme by its DrawingML name. A lighter or darker one is stated as Excel's palette does,
/// by its luminance.
pub(crate) fn color(color: FormatColor) -> Result<ShapeColour, Refusal> {
    const NAMES: [&str; 12] = ["bg1", "tx1", "bg2", "tx2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink"];
    Ok(match color {
        FormatColor::Automatic => return Err(excel("Choose a color.")),
        FormatColor::Rgb([red, green, blue]) => ShapeColour::Rgb(u32::from_be_bytes([0, red, green, blue])),
        FormatColor::Theme { index, tint } => {
            let base = ShapeColour::Scheme((*NAMES.get(usize::from(index)).ok_or_else(|| excel("Choose a color."))?).into());
            // Whole percents, as the palette has them.
            let tint = (f64::from(tint) * 100.0 / 32_767.0).round() as i64 * 1_000;
            match tint {
                0 => base,
                1.. => ShapeColour::Modified(Box::new(base), vec![("lumMod".into(), 100_000 - tint), ("lumOff".into(), tint)]),
                _ => ShapeColour::Modified(Box::new(base), vec![("lumMod".into(), 100_000 + tint)]),
            }
        }
    })
}

/// The number Excel gives a style of [`calc_skin::ColorBlend`].
pub(crate) fn blend_style(style: BlendStyle) -> u8 {
    match style {
        BlendStyle::Horizontal => 1,
        BlendStyle::Vertical => 2,
        BlendStyle::DiagonalUp => 3,
        BlendStyle::DiagonalDown => 4,
        BlendStyle::FromCorner => 5,
        BlendStyle::FromCenter => 7,
    }
}

pub(crate) fn blend(blend: &ColorBlend) -> Result<calc_doc_model::ShapeGradient, Refusal> {
    calc_host::drawn_blend(blend_style(blend.style), blend.variant, color(blend.first)?, color(blend.second)?)
        .ok_or_else(|| excel("Choose a variant from 1 to 4."))
}

pub(crate) const DASHES: [LineDash; 8] = [
    LineDash::Solid, LineDash::SysDot, LineDash::SysDash, LineDash::Dash, LineDash::DashDot, LineDash::LgDash, LineDash::LgDashDot, LineDash::LgDashDotDot,
];

/// The name DrawingML gives a preset dash.
pub(crate) fn dash_name(dash: LineDash) -> &'static str {
    match dash {
        LineDash::Solid => "solid",
        LineDash::SysDot => "sysDot",
        LineDash::SysDash => "sysDash",
        LineDash::Dash => "dash",
        LineDash::DashDot => "dashDot",
        LineDash::LgDash => "lgDash",
        LineDash::LgDashDot => "lgDashDot",
        LineDash::LgDashDotDot => "lgDashDotDot",
    }
}

/// A size in points as text, in hundredths of a point.
pub(crate) fn hundredths(size: &str) -> Result<u32, Refusal> {
    size.trim().parse::<f64>().ok().filter(|points| (1.0..=409.0).contains(points)).map(|points| (points * 100.0).round() as u32)
        .ok_or_else(|| excel("Font size must be between 1 and 409 points."))
}

/// The color of a text, or none for the one it has without a setting.
pub(crate) fn letters(wanted: FormatColor) -> Result<Option<ShapeColour>, Refusal> {
    (wanted != FormatColor::Automatic).then(|| color(wanted)).transpose()
}

fn font(look: &TextLook) -> Result<ShapeFontChange, Refusal> {
    let across = look.across.map(|across| Ok(match across {
        HorizontalAlignment::Left | HorizontalAlignment::General => "l",
        HorizontalAlignment::Center => "ctr",
        HorizontalAlignment::Right => "r",
        HorizontalAlignment::Justify => "just",
        _ => return Err(excel("The text of an object cannot stand this way.")),
    }));
    let down = look.down.map(|down| Ok(match down {
        VerticalAlignment::Top => "t",
        VerticalAlignment::Center => "ctr",
        VerticalAlignment::Bottom => "b",
        _ => return Err(excel("The text of an object cannot stand this way.")),
    }));
    Ok(ShapeFontChange {
        face: look.face.clone(),
        size: look.size.as_deref().map(hundredths).transpose()?.map(i64::from),
        bold: look.bold,
        italic: look.italic,
        underline: look.underline,
        color: look.color.map(letters).transpose()?,
        across: across.transpose()?,
        down: down.transpose()?,
    })
}

/// Excel's outer shadow of a place, as Excel 16.0.20729 gives its numbered shadows 21 to 29 to a shape.
pub(crate) fn shadow(place: ShadowPlace) -> calc_doc_model::ShapeShadow {
    let (direction, align) = match place {
        ShadowPlace::BottomRight => (45, "tl"),
        ShadowPlace::Bottom => (90, "t"),
        ShadowPlace::BottomLeft => (135, "tr"),
        ShadowPlace::Right => (0, "l"),
        ShadowPlace::Center => (0, "ctr"),
        ShadowPlace::Left => (180, "r"),
        ShadowPlace::TopRight => (315, "bl"),
        ShadowPlace::Top => (270, "b"),
        ShadowPlace::TopLeft => (225, "br"),
    };
    let around = place == ShadowPlace::Center;
    calc_doc_model::ShapeShadow {
        blur: if around { 63_500 } else { 50_800 },
        distance: if around { 0 } else { 38_100 },
        direction: direction * 60_000,
        scale: if around { (102_000, 102_000) } else { (100_000, 100_000) },
        align: Some(align.into()),
        rotate_with_shape: true,
        colour: ShapeColour::Modified(Box::new(ShapeColour::Rgb(0)), vec![("alpha".into(), 40_000)]),
    }
}

pub(crate) fn change(edit: &DrawingEdit) -> Result<DrawingChange, Refusal> {
    let shown = |wanted: &Option<FormatColor>| wanted.map(color).transpose();
    Ok(match edit {
        DrawingEdit::BringForward => DrawingChange::Order(ShapeOrder::Forward),
        DrawingEdit::BringToFront => DrawingChange::Order(ShapeOrder::Front),
        DrawingEdit::SendBackward => DrawingChange::Order(ShapeOrder::Backward),
        DrawingEdit::SendToBack => DrawingChange::Order(ShapeOrder::Back),
        DrawingEdit::Turn(degrees) => DrawingChange::Turn((*degrees).into()),
        DrawingEdit::FlipHorizontal => DrawingChange::Flip { horizontal: true },
        DrawingEdit::FlipVertical => DrawingChange::Flip { horizontal: false },
        DrawingEdit::Group => DrawingChange::Group,
        DrawingEdit::Ungroup => DrawingChange::Ungroup,
        DrawingEdit::Text(text) => DrawingChange::Text(text.clone()),
        DrawingEdit::AltText(text) => DrawingChange::AltText(text.clone()),
        DrawingEdit::Fill(wanted) => DrawingChange::Fill(shown(wanted)?),
        DrawingEdit::Blend(wanted) => DrawingChange::Blend(blend(wanted)?),
        DrawingEdit::Outline(wanted) => DrawingChange::Outline(shown(wanted)?),
        DrawingEdit::OutlineWidth(quarters) => DrawingChange::OutlineWidth(f64::from(*quarters) / 4.0),
        DrawingEdit::OutlineDash(dash) => DrawingChange::OutlineDash(dash_name(*dash)),
        DrawingEdit::Font(look) => DrawingChange::Font(font(look)?),
        DrawingEdit::Shadow(place) => DrawingChange::Shadow(place.map(shadow)),
        DrawingEdit::Arrows { start, end } => DrawingChange::Arrows { start: *start, end: *end },
    })
}
