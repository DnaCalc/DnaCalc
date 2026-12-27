//! What a shape looks like beyond a stated colour (dc-3zb90): theme colours with their brightness, a fill's second colour,
//! gradients and patterns, the shadow, what a picture shows of its image, and the objects of a group.
use super::chart_parts::one;
use super::drawing_facts::{transparency, tri, truth, with_transparency};
use super::report::{report, text_arg};
use super::report_draw::number;
use super::*;
use crate::ShapeChange;
use InvokeKind::{Get, Method, Put};
use calc_doc_model::{LineEnd, Shape, ShapeColour, ShapeFill, ShapeGradient, ShapeKind, ShapePattern, ShapeShadow};
use calc_object_model::{Handler, ReportItem, ShapeLook};

const LOOKS: &str = "dc-3zb90";
const EMU: f64 = 12_700.0;

/// `MsoThemeColorIndex` and the scheme's names. A drawing's text and background colours are the dark and light ones.
pub(super) const THEME: [(i64, &str); 16] = [
    (1, "dk1"), (2, "lt1"), (3, "dk2"), (4, "lt2"), (5, "accent1"), (6, "accent2"), (7, "accent3"), (8, "accent4"), (9, "accent5"),
    (10, "accent6"), (11, "hlink"), (12, "folHlink"), (13, "tx1"), (14, "bg1"), (15, "tx2"), (16, "bg2"),
];

/// `MsoBlackWhiteMode` and the file's words.
const BLACK_WHITE: [(i32, &str); 10] = [
    (1, "auto"), (2, "gray"), (3, "ltGray"), (4, "invGray"), (5, "grayWhite"), (6, "blackGray"), (7, "blackWhite"), (8, "black"),
    (9, "white"), (10, "hidden"),
];

/// `MsoPatternType` from 1 on.
const PATTERNS: [&str; 54] = [
    "pct5", "pct10", "pct20", "pct25", "pct30", "pct40", "pct50", "pct60", "pct70", "pct75", "pct80", "pct90", "dkHorz", "dkVert",
    "dkDnDiag", "dkUpDiag", "smCheck", "trellis", "ltHorz", "ltVert", "ltDnDiag", "ltUpDiag", "smGrid", "dotDmnd", "wdDnDiag",
    "wdUpDiag", "dashUpDiag", "dashDnDiag", "narVert", "narHorz", "dashVert", "dashHorz", "lgConfetti", "lgGrid", "horzBrick",
    "lgCheck", "smConfetti", "zigZag", "solidDmnd", "diagBrick", "openDmnd", "plaid", "sphere", "weave", "dotGrid", "divot",
    "shingle", "wave", "horz", "vert", "cross", "dnDiag", "upDiag", "diagCross",
];

/// The angles of `msoGradientHorizontal`, `Vertical`, `DiagonalUp` and `DiagonalDown`, in 60,000ths of a degree.
const ANGLES: [(i64, i64); 4] = [(1, 5_400_000), (2, 0), (3, 2_700_000), (4, 8_100_000)];

fn no_args(call: &Call<'_>) -> Result<(), AutoError> {
    if call.args.is_empty() { Ok(()) } else { Err(geometry::bad_count()) }
}

fn out_of_range() -> AutoError {
    AutoError::excel(-2147024809, "The specified value is out of range.")
}

fn scheme(name: &str) -> ShapeColour {
    ShapeColour::Scheme(name.to_owned())
}

/// The fill a shape has from its style.
pub(super) fn style_fill(shape: &Shape) -> ShapeColour {
    match &shape.style {
        Some(style) if style.fill.index != 0 => style.fill.colour.clone().unwrap_or_else(|| scheme("lt1")),
        None if !matches!(shape.kind, ShapeKind::TextBox | ShapeKind::Picture | ShapeKind::Group) => scheme("accent1"),
        _ => scheme("lt1"),
    }
}

/// Whether the shape is filled at all.
pub(super) fn filled(shape: &Shape) -> bool {
    match &shape.fill {
        ShapeFill::None => false,
        ShapeFill::Style => shape.kind != ShapeKind::Connector && shape.style.as_ref().is_none_or(|style| style.fill.index != 0),
        _ => true,
    }
}

/// The outline a shape has from its style.
fn style_line(shape: &Shape) -> ShapeColour {
    match (&shape.style, shape.kind) {
        (Some(style), _) if style.line.index != 0 => style.line.colour.clone().unwrap_or_else(|| scheme("dk1")),
        (None, ShapeKind::Connector) => scheme("accent1"),
        (None, ShapeKind::TextBox) => ShapeColour::Modified(Box::new(scheme("lt1")), vec![("shade".into(), 50_000)]),
        (None, ShapeKind::Shape) => ShapeColour::Modified(Box::new(scheme("accent1")), vec![("shade".into(), 15_000)]),
        _ => scheme("dk1"),
    }
}

/// The colour of a shape's text.
pub(super) fn text_colour(shape: &Shape) -> ShapeColour {
    let style = || shape.style.as_ref().and_then(|style| style.font.clone());
    shape.body.colour.clone().or_else(style)
        .unwrap_or_else(|| scheme(if shape.style.is_none() && shape.kind == ShapeKind::Shape { "lt1" } else { "dk1" }))
}

pub(super) fn base(colour: &ShapeColour) -> &ShapeColour {
    match colour {
        ShapeColour::Modified(held, _) => base(held),
        plain => plain,
    }
}

/// How much lighter (up to 1) or darker (down to -1) than its base the colour is: Excel writes it as `lumMod` and `lumOff`.
pub(super) fn brightness(colour: &ShapeColour) -> f64 {
    let ShapeColour::Modified(_, modifiers) = colour else { return 0.0 };
    let value = |wanted: &str| modifiers.iter().find(|(name, _)| name == wanted).map(|(_, value)| *value as f64 / 100_000.0);
    // Other changes to the color, and more than all of its light, are no brightness to a macro (Excel 16.0.20729).
    let others = modifiers.iter().any(|(name, _)| !matches!(name.as_str(), "lumMod" | "lumOff" | "alpha"));
    match (value("lumMod"), value("lumOff")) {
        _ if others => 0.0,
        (Some(share), None) if share > 1.0 => 0.0,
        (_, Some(lighter)) => lighter,
        (Some(share), None) => share - 1.0,
        (None, None) => 0.0,
    }
}

pub(super) fn with_brightness(colour: &ShapeColour, by: f64) -> ShapeColour {
    let clear = transparency(colour);
    let share = |value: f64| (value * 100_000.0).round() as i64;
    let modifiers = match by {
        0.0 => Vec::new(),
        by if by < 0.0 => vec![("lumMod".to_owned(), share(1.0 + by))],
        by => vec![("lumMod".to_owned(), share(1.0 - by)), ("lumOff".to_owned(), share(by))],
    };
    let plain = base(colour).clone();
    let colour = if modifiers.is_empty() { plain } else { ShapeColour::Modified(Box::new(plain), modifiers) };
    with_transparency(colour, clear)
}

/// The shadow Excel gives a shape that had none: 2.08 points to the right and down.
fn new_shadow() -> ShapeShadow {
    ShapeShadow {
        blur: 63_500, distance: 37_357, direction: 2_700_000, scale: (100_000, 100_000), align: Some("ctr".into()), rotate_with_shape: false,
        colour: ShapeColour::Rgb(0),
    }
}

/// `MsoPresetGradientType` from 1 on: the places in 100,000ths and the colours, read from Excel 16.0.20729.
#[rustfmt::skip]
const PRESETS: [&[(i64, u32)]; 24] = [
    &[(0, 0x000082), (30000, 0x66008f), (65000, 0xba0066), (90000, 0xff0000), (100000, 0xff8200)],
    &[(0, 0x000000), (20000, 0x000040), (50000, 0x400040), (75000, 0x8f0040), (90000, 0xf27300), (100000, 0xffbf00)],
    &[(0, 0x000000), (40000, 0x0a128c), (70000, 0x181cc7), (88000, 0x7005d4), (100000, 0x8c3d91)],
    &[(0, 0x5e9eff), (40000, 0x85c2ff), (70000, 0xc4d6eb), (100000, 0xffebfa)],
    &[(0, 0xdcebf5), (8000, 0x83a7c3), (13000, 0x768fb9), (21000, 0x83a7c3), (52000, 0xffffff), (56000, 0x9c6563), (58000, 0x80302d), (71000, 0xc0524e), (94000, 0xebdad4), (100000, 0x55261c)],
    &[(0, 0xfc9fcb), (13000, 0xf8b049), (21000, 0xf8b049), (63000, 0xfee7f2), (67000, 0xf952a0), (69000, 0xc50849), (82000, 0xb43e85), (100000, 0xf8b049)],
    &[(0, 0x03d4a8), (25000, 0x21d6e0), (75000, 0x0087e6), (100000, 0x005cbf)],
    &[(0, 0xccccff), (18000, 0x99ccff), (36000, 0x9966ff), (61000, 0xcc99ff), (82000, 0x99ccff), (100000, 0xccccff)],
    &[(0, 0xfff200), (45000, 0xff7a00), (70000, 0xff0300), (100000, 0x4d0808)],
    &[(0, 0x8488c4), (53000, 0xd4deff), (83000, 0xd4deff), (100000, 0x96ab94)],
    &[(0, 0xddebcf), (50000, 0x9cb86e), (100000, 0x156b13)],
    &[(0, 0x3399ff), (16000, 0x00cccc), (47000, 0x9999ff), (60000, 0x2e6792), (71000, 0x3333cc), (81000, 0x1170ff), (100000, 0x006699)],
    &[(0, 0xfbeac7), (18000, 0xfee7f2), (36000, 0xfac77d), (61000, 0xfba97d), (82000, 0xfbd49c), (100000, 0xfee7f2)],
    &[(0, 0xffefd1), (65000, 0xf0ebd5), (100000, 0xd1c39f)],
    &[(0, 0xd6b19c), (30000, 0xd49e6c), (70000, 0xa65528), (100000, 0x663012)],
    &[(0, 0xa603ab), (21000, 0x0819fb), (35000, 0x1a8d48), (52000, 0xffff00), (73000, 0xee3f17), (88000, 0xe81766), (100000, 0xa603ab)],
    &[(0, 0xff3399), (25000, 0xff6633), (50000, 0xffff00), (75000, 0x01a78f), (100000, 0x3366ff)],
    &[(0, 0xe6dcac), (12000, 0xe6d78a), (30000, 0xc7ac4c), (45000, 0xe6d78a), (77000, 0xc7ac4c), (100000, 0xe6dcac)],
    &[(0, 0xfbe4ae), (13000, 0xbd922a), (21000, 0xbd922a), (63000, 0xfbe4ae), (67000, 0xbd922a), (69000, 0x835e17), (82000, 0xa28949), (100000, 0xfae3b7)],
    &[(0, 0x825600), (13000, 0xffa800), (28000, 0x825600), (43000, 0xffa800), (58000, 0x825600), (72000, 0xffa800), (87000, 0x825600), (100000, 0xffa800)],
    &[(0, 0xffffff), (16000, 0x1f1f1f), (18000, 0xffffff), (42000, 0x636363), (53000, 0xcfcfcf), (66000, 0xcfcfcf), (76000, 0x1f1f1f), (79000, 0xffffff), (100000, 0x7f7f7f)],
    &[(0, 0xcbcbcb), (13000, 0x5f5f5f), (21000, 0x5f5f5f), (63000, 0xffffff), (67000, 0xb2b2b2), (69000, 0x292929), (82000, 0x777777), (100000, 0xeaeaea)],
    &[(0, 0xffffff), (7000, 0xe6e6e6), (32000, 0x7d8496), (47000, 0xe6e6e6), (85000, 0x7d8496), (100000, 0xe6e6e6)],
    &[(0, 0x000082), (13000, 0x0047ff), (28000, 0x000082), (43000, 0x0047ff), (58000, 0x000082), (72000, 0x0047ff), (87000, 0x000082), (100000, 0x0047ff)],
];

/// The gradient that these colours make in `MsoGradientStyle` and a variant; none for a style from the title.
pub(crate) fn two_colours(style: i64, variant: i64, fore: ShapeColour, back: ShapeColour) -> Option<ShapeGradient> {
    styled(style, variant, &[(0, fore), (100_000, back)])
}

fn preset_stops(preset: usize) -> Vec<(i64, ShapeColour)> {
    PRESETS[preset].iter().map(|(place, rgb)| (*place, ShapeColour::Rgb(*rgb))).collect()
}

fn styled(style: i64, variant: i64, colours: &[(i64, ShapeColour)]) -> Option<ShapeGradient> {
    if !(1..=4).contains(&variant) {
        return None;
    }
    let straight = ANGLES.iter().find(|(held, _)| *held == style).map(|(_, angle)| *angle);
    let moved = |by: &dyn Fn(i64) -> i64, from: usize, to: usize| colours[from..to].iter().map(|(place, colour)| (by(*place), colour.clone())).collect::<Vec<_>>();
    let all = colours.len();
    // The colours once for the first pair of variants, and there and back for the second; the later one of a pair is turned
    // round. The order of the places is Excel's too (16.0.20729): the first is the fill's first colour.
    let there_and_back = |variant: i64| match variant {
        3 => [moved(&|at| at / 2, 0, all), moved(&|at| 100_000 - at / 2, 0, all - 1)].concat(),
        _ => [moved(&|at| 50_000 - at / 2, 0, all), moved(&|at| 50_000 + at / 2, 1, all)].concat(),
    };
    let turned = if variant % 2 == 0 { 10_800_000 } else { 0 };
    match (style, straight) {
        (_, Some(angle)) => {
            let stops = if variant < 3 { colours.to_vec() } else { there_and_back(variant) };
            Some(ShapeGradient { stops, angle: Some(angle + turned), scaled: true, ..Default::default() })
        }
        // From a corner: the variants are the four corners.
        (5, _) => {
            let focus = [[0, 0, 100_000, 100_000], [100_000, 0, 0, 100_000], [0, 100_000, 100_000, 0], [100_000, 100_000, 0, 0]][variant as usize - 1];
            Some(ShapeGradient { stops: colours.to_vec(), path: Some("rect".into()), focus: Some(focus), ..Default::default() })
        }
        (7, _) => {
            let stops = match variant {
                1 => colours.to_vec(),
                2 => moved(&|at| 100_000 - at, 0, all),
                _ => there_and_back(variant),
            };
            Some(ShapeGradient { stops, path: Some("rect".into()), focus: Some([50_000; 4]), ..Default::default() })
        }
        _ => None,
    }
}

/// `MsoPresetGradientType` of a gradient whose places are those of a preset as they are.
fn preset_of(held: &ShapeGradient) -> Option<usize> {
    (0..PRESETS.len()).find(|preset| preset_stops(*preset) == held.stops).map(|at| at + 1)
}

/// The style and variant of a gradient: -2 for one that neither two colours nor a preset make. Of a gradient from the
/// middle Excel tells variant 1 for 2 and 3 for 4.
fn gradient_kind(held: &ShapeGradient) -> (i64, i64) {
    let [(_, fore), (_, back), ..] = held.stops.as_slice() else { return (-2, -2) };
    let (first, second) = (base(fore), base(back));
    let presets = (0..PRESETS.len()).filter(|at| matches!((first, second), (ShapeColour::Rgb(a), ShapeColour::Rgb(b)) if (*a, *b) == (PRESETS[*at][0].1, PRESETS[*at][1].1)));
    let made_of: Vec<_> = std::iter::once(vec![(0, fore.clone()), (100_000, back.clone())]).chain(presets.map(preset_stops)).collect();
    let styles = [1, 2, 3, 4, 5, 7];
    styles.into_iter().flat_map(|style| (1..=4).map(move |variant| (style, variant))).find(|(style, variant)| {
        made_of.iter().filter_map(|colours| styled(*style, *variant, colours))
            .any(|made| made.stops == held.stops && made.path == held.path && made.focus == held.focus && made.angle == held.angle)
    }).map_or((-2, -2), |(style, variant)| (style, if style == 7 { (variant - 1) / 2 * 2 + 1 } else { variant }))
}

/// `colour` made lighter by `by` up to 1, or darker down to -1, as `TintAndShade` says it.
pub(super) fn with_tint(colour: &ShapeColour, by: f64) -> ShapeColour {
    let clear = transparency(colour);
    let share = |value: f64| (value * 100_000.0).round() as i64;
    let plain = base(colour).clone();
    let colour = match by {
        0.0 => plain,
        by if by < 0.0 => ShapeColour::Modified(Box::new(plain), vec![("shade".to_owned(), share(1.0 + by))]),
        by => ShapeColour::Modified(Box::new(plain), vec![("tint".to_owned(), share(1.0 - by))]),
    };
    with_transparency(colour, clear)
}

pub(super) fn tint(colour: &ShapeColour) -> f64 {
    let ShapeColour::Modified(_, held) = colour else { return 0.0 };
    held.iter().find_map(|(name, value)| match name.as_str() {
        // Excel reckons this one in single precision.
        "tint" => Some(f64::from(1.0 - (*value as f64 / 100_000.0) as f32)),
        "shade" => Some(*value as f64 / 100_000.0 - 1.0),
        _ => None,
    }).unwrap_or(0.0)
}

/// How light the second colour of a gradient of one colour is: 0.5 is the colour itself, 0 black and 1 white.
fn degree(held: &ShapeGradient) -> Option<f64> {
    let [(_, fore), (_, back), ..] = held.stops.as_slice() else { return None };
    (base(fore) == base(back) && tint(fore) == 0.0).then(|| (tint(back) + 1.0) / 2.0)
}

/// The size in points a picture's image has by itself.
fn image_size(shape: &Shape) -> Option<[f64; 2]> {
    let image = shape.media.as_ref()?.image.as_ref()?;
    crate::picture_size::picture_facts(&image.bytes)?.size.map(|(width, height)| [width, height])
}

/// Every object in a group, the objects of a group in it by themselves.
fn members(group: &Shape) -> Vec<u32> {
    group.children.iter().flat_map(|child| if child.kind == ShapeKind::Group { members(child) } else { vec![child.id] }).collect()
}

/// The outermost group that holds the object.
fn group_of(shapes: &[Shape], id: u32) -> Option<u32> {
    fn holds(group: &Shape, id: u32) -> bool {
        group.children.iter().any(|child| child.id == id || holds(child, id))
    }
    shapes.iter().find(|shape| holds(shape, id)).map(|shape| shape.id)
}

impl WorkbookAutomation {
    pub(super) fn register_shape_looks(handlers: &mut Handlers<Self>) {
        let mut on = |interface: &str, member: &str, kind, handler: Handler<Self>| {
            handlers.on(interface, member, kind, handler);
        };

        // The colours of a fill, an outline, a text, a shadow and the places of a gradient.
        on("ColorFormat", "ObjectThemeColor", Get, |m, t, c| {
            no_args(c)?;
            if m.lacks_colour(t)? {
                return Ok(AutoValue::I4(-2));
            }
            Ok(AutoValue::I4(match base(&m.look_colour(t)?) {
                ShapeColour::Scheme(name) => THEME.iter().find(|(_, held)| held == name).map_or(0, |(number, _)| *number as i32),
                _ => 0,
            }))
        });
        on("ColorFormat", "ObjectThemeColor", Put, |m, t, c| {
            let asked = geometry::integer(one(c)?)?;
            let name = THEME.iter().find(|(number, _)| *number == asked).ok_or_else(out_of_range)?.1;
            m.put_look_colour(t, c, scheme(name))
        });
        on("ColorFormat", "Type", Get, |m, t, c| {
            no_args(c)?;
            if m.lacks_colour(t)? {
                return Ok(AutoValue::I4(-2));
            }
            Ok(AutoValue::I4(if matches!(base(&m.look_colour(t)?), ShapeColour::Scheme(_)) { 2 } else { 1 }))
        });
        // The colours of the workbook's palette, which start at 8.
        on("ColorFormat", "SchemeColor", Put, |m, t, c| {
            let at = u32::try_from(geometry::integer(one(c)?)?).ok().filter(|at| (8..64).contains(at)).ok_or_else(out_of_range)?;
            let hex = m.read_host(t, |session, _, _| Ok(session.host().indexed_color(at)))?;
            let rgb = hex.and_then(|hex| u32::from_str_radix(&hex[hex.len().saturating_sub(6)..], 16).ok()).ok_or_else(out_of_range)?;
            m.put_look_colour(t, c, ShapeColour::Rgb(rgb))
        });
        on("ColorFormat", "Brightness", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::R4(brightness(&m.look_colour(t)?) as f32))
        });
        on("ColorFormat", "Brightness", Put, |m, t, c| {
            let by = number(one(c)?)?;
            if !(-1.0..=1.0).contains(&by) {
                return Err(out_of_range());
            }
            let held = m.look_colour(t)?;
            if (brightness(&held) - by).abs() < 1e-6 {
                return Ok(AutoValue::Empty);
            }
            m.put_look_colour(t, c, with_brightness(&held, by))
        });
        on("ColorFormat", "TintAndShade", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::R4(tint(&m.look_colour(t)?) as f32))
        });
        on("ColorFormat", "TintAndShade", Put, |m, t, c| {
            let by = number(one(c)?)?;
            if !(-1.0..=1.0).contains(&by) {
                return Err(out_of_range());
            }
            let held = m.look_colour(t)?;
            if (tint(&held) - by).abs() < 1e-6 {
                return Ok(AutoValue::Empty);
            }
            m.put_look_colour(t, c, with_tint(&held, by))
        });

        // FillFormat.
        on("FillFormat", "BackColor", Get, |m, t, c| m.look_part(t, c, "ColorFormat", ShapeLook::BackColour));
        on("FillFormat", "Type", Get, |m, t, c| {
            no_args(c)?;
            m.look_read(t, |shape| Ok(AutoValue::I4(match &shape.fill {
                ShapeFill::Gradient(_) => 3,
                ShapeFill::Pattern(_) => 2,
                ShapeFill::Picture(_) => 6,
                ShapeFill::Other => return Err(AutoError::not_modelled("FillFormat.Type of this fill", LOOKS)),
                _ if !filled(shape) => -2,
                _ => 1,
            })))
        });
        on("FillFormat", "UserPicture", Method, |m, t, c| {
            if c.args.len() != 1 {
                return Err(geometry::bad_count());
            }
            let ObjectKey::Report { item: ReportItem::FillFormat(id) | ReportItem::ShapeLook(id, _), .. } = &t.key else {
                return Err(AutoError::not_modelled("FillFormat.UserPicture of a text or a chart", LOOKS));
            };
            let no_shape = m.look_read(t, |shape| Ok(matches!(shape.kind, ShapeKind::Connector)))?;
            if no_shape {
                return Err(AutoError::excel(5, "Invalid procedure call or argument"));
            }
            let (_, bytes, facts) = m.picture_file(t, c).map_err(|why| match why {
                AutoError::Excel { number: 1004, .. } => AutoError::excel(440, "Automation error"),
                why => why,
            })?;
            m.shape_command(t, c, ShapeChange::FillPicture { id: *id, content_type: facts.content_type.into(), bytes })
        });
        on("FillFormat", "TextureType", Get, |m, t, c| {
            no_args(c)?;
            // msoTextureUserDefined for a picture, msoTextureTypeMixed for what has none.
            m.look_read(t, |shape| match &shape.fill {
                ShapeFill::Picture(_) => Ok(AutoValue::I4(2)),
                ShapeFill::Other => Err(AutoError::not_modelled("FillFormat.TextureType of this fill", LOOKS)),
                _ => Ok(AutoValue::I4(-2)),
            })
        });
        on("FillFormat", "TwoColorGradient", Method, |m, t, c| {
            if c.args.len() != 2 {
                return Err(geometry::bad_count());
            }
            let (style, variant) = (geometry::integer(c.arg(0))?, geometry::integer(c.arg(1))?);
            if !(1..=7).contains(&style) || !(1..=4).contains(&variant) {
                return Err(out_of_range());
            }
            let (fore, back) = m.fill_colours(t)?;
            let gradient = two_colours(style, variant, fore, back)
                .ok_or_else(|| AutoError::not_modelled("FillFormat.TwoColorGradient from the title", LOOKS))?;
            m.put_fill(t, c, ShapeFill::Gradient(gradient))
        });
        on("FillFormat", "OneColorGradient", Method, |m, t, c| {
            if c.args.len() != 3 {
                return Err(geometry::bad_count());
            }
            let (style, variant, degree) = (geometry::integer(c.arg(0))?, geometry::integer(c.arg(1))?, number(c.arg(2))?);
            if !(1..=7).contains(&style) || !(1..=4).contains(&variant) || !(0.0..=1.0).contains(&degree) {
                return Err(out_of_range());
            }
            let fore = m.fill_colours(t)?.0;
            let gradient = two_colours(style, variant, fore.clone(), with_tint(&fore, degree * 2.0 - 1.0))
                .ok_or_else(|| AutoError::not_modelled("FillFormat.OneColorGradient from the title", LOOKS))?;
            m.put_fill(t, c, ShapeFill::Gradient(gradient))
        });
        on("FillFormat", "PresetGradient", Method, |m, t, c| {
            if c.args.len() != 3 {
                return Err(geometry::bad_count());
            }
            let (style, variant, preset) = (geometry::integer(c.arg(0))?, geometry::integer(c.arg(1))?, geometry::integer(c.arg(2))?);
            let preset = usize::try_from(preset - 1).ok().filter(|at| *at < PRESETS.len());
            let (Some(preset), 1..=7, 1..=4) = (preset, style, variant) else {
                return Err(AutoError::excel(5, "Invalid procedure call or argument"));
            };
            let gradient = styled(style, variant, &preset_stops(preset)).ok_or_else(out_of_range)?;
            m.put_fill(t, c, ShapeFill::Gradient(gradient))
        });
        on("FillFormat", "PresetGradientType", Get, |m, t, c| {
            no_args(c)?;
            m.look_read(t, |shape| Ok(AutoValue::I4(match &shape.fill {
                ShapeFill::Gradient(held) => preset_of(held).map_or(-2, |at| at as i32),
                _ => -2,
            })))
        });
        on("FillFormat", "GradientDegree", Get, |m, t, c| {
            no_args(c)?;
            m.look_read(t, |shape| degree(gradient(shape)?).map(|degree| AutoValue::R4(degree as f32)).ok_or_else(out_of_range))
        });
        on("FillFormat", "Patterned", Method, |m, t, c| {
            let asked = geometry::integer(one(c)?)?;
            let preset = usize::try_from(asked - 1).ok().and_then(|at| PATTERNS.get(at)).ok_or_else(out_of_range)?;
            let (fore, back) = m.fill_colours(t)?;
            m.put_fill(t, c, ShapeFill::Pattern(ShapePattern { preset: (*preset).to_owned(), foreground: Some(fore), background: Some(back) }))
        });
        on("FillFormat", "Pattern", Get, |m, t, c| {
            no_args(c)?;
            m.look_read(t, |shape| Ok(AutoValue::I4(match &shape.fill {
                ShapeFill::Pattern(held) => PATTERNS.iter().position(|name| *name == held.preset).map_or(-2, |at| at as i32 + 1),
                _ => -2,
            })))
        });
        for member in ["GradientStyle", "GradientVariant", "GradientColorType"] {
            on("FillFormat", member, Get, |m, t, c| {
                no_args(c)?;
                m.look_read(t, |shape| {
                    if c.member.name == "GradientColorType" && !matches!(shape.fill, ShapeFill::Gradient(_)) {
                        return Ok(AutoValue::I4(-2));
                    }
                    let held = gradient(shape)?;
                    let (style, variant) = gradient_kind(held);
                    Ok(AutoValue::I4(match c.member.name.as_str() {
                        "GradientStyle" => style as i32,
                        "GradientVariant" => variant as i32,
                        _ if preset_of(held).is_some() => 3,
                        _ if style != -2 && degree(held).is_some() => 1,
                        // Two colours, once or there and back.
                        _ => if style == -2 || held.stops.len() > 3 { 4 } else { 2 },
                    }))
                })
            });
        }
        on("FillFormat", "GradientAngle", Get, |m, t, c| {
            no_args(c)?;
            m.look_read(t, |shape| gradient(shape)?.angle.map(|angle| AutoValue::R4((angle as f64 / 60_000.0) as f32)).ok_or_else(out_of_range))
        });
        on("FillFormat", "GradientAngle", Put, |m, t, c| {
            let angle = number(one(c)?)?;
            m.change_gradient(t, c, |held| {
                held.angle.as_mut().map(|own| *own = (angle * 60_000.0).round().rem_euclid(21_600_000.0) as i64).ok_or_else(out_of_range)
            })
        });
        on("FillFormat", "GradientStops", Get, |m, t, c| {
            m.look_read(t, |shape| gradient(shape).map(|_| ()))?;
            m.look_part(t, c, "GradientStops", ShapeLook::Stops)
        });
        on("GradientStops", "Count", Get, |m, t, c| {
            no_args(c)?;
            m.look_read(t, |shape| Ok(AutoValue::I4(gradient(shape)?.stops.len() as i32)))
        });
        on("GradientStops", "Item", Get, |m, t, c| {
            let at = geometry::integer(one(c)?)?;
            let count = m.look_read(t, |shape| Ok(gradient(shape)?.stops.len()))?;
            let at = u32::try_from(at).ok().filter(|at| (1..=count as u32).contains(at)).ok_or_else(out_of_range)?;
            m.look_part(t, &c.with(Vec::new()), "GradientStop", ShapeLook::Stop(at))
        });
        for member in ["Insert", "Insert2"] {
            on("GradientStops", member, Method, |m, t, c| {
                let rgb = u32::try_from(geometry::integer(c.arg(0))?).ok().filter(|rgb| *rgb <= 0xff_ffff).ok_or_else(out_of_range)?;
                let place = number(c.arg(1))?;
                let clear = if c.arg(2).is_missing() { 0.0 } else { number(c.arg(2))? };
                let at = if c.arg(3).is_missing() { -1 } else { geometry::integer(c.arg(3))? };
                let by = if c.arg(4).is_missing() { 0.0 } else { number(c.arg(4))? };
                if !(0.0..=1.0).contains(&place) || !(0.0..=1.0).contains(&clear) || !(-1.0..=1.0).contains(&by) {
                    return Err(out_of_range());
                }
                let colour = ShapeColour::Rgb((rgb & 0xff) << 16 | rgb & 0xff00 | rgb >> 16);
                let stop = ((place * 100_000.0).round() as i64, with_transparency(with_brightness(&colour, by), clear));
                m.change_gradient(t, c, |held| {
                    let at = match at {
                        -1 => held.stops.len(),
                        at => usize::try_from(at - 1).ok().filter(|at| *at <= held.stops.len()).ok_or_else(out_of_range)?,
                    };
                    held.stops.insert(at, stop.clone());
                    Ok(())
                })
            });
        }
        on("GradientStops", "Delete", Method, |m, t, c| {
            let at = if c.arg(0).is_missing() { -1 } else { geometry::integer(c.arg(0))? };
            m.change_gradient(t, c, |held| {
                let at = if at == -1 { held.stops.len() as i64 } else { at };
                let at = usize::try_from(at - 1).ok().filter(|at| *at < held.stops.len() && held.stops.len() > 2).ok_or_else(out_of_range)?;
                held.stops.remove(at);
                Ok(())
            })
        });
        on("GradientStop", "Color", Get, |m, t, c| {
            let at = stop_of(t)?;
            m.look_part(t, c, "ColorFormat", ShapeLook::StopColour(at))
        });
        on("GradientStop", "Position", Get, |m, t, c| {
            no_args(c)?;
            let at = stop_of(t)?;
            m.look_read(t, |shape| Ok(AutoValue::R4((stop(shape, at)?.0 as f64 / 100_000.0) as f32)))
        });
        on("GradientStop", "Position", Put, |m, t, c| {
            let (at, place) = (stop_of(t)?, number(one(c)?)?);
            if !(0.0..=1.0).contains(&place) {
                return Err(out_of_range());
            }
            m.change_gradient(t, c, |held| {
                held.stops.get_mut(at as usize - 1).ok_or_else(out_of_range)?.0 = (place * 100_000.0).round() as i64;
                Ok(())
            })
        });
        on("GradientStop", "Transparency", Get, |m, t, c| {
            no_args(c)?;
            let at = stop_of(t)?;
            m.look_read(t, |shape| Ok(AutoValue::R4(transparency(&stop(shape, at)?.1) as f32)))
        });
        on("GradientStop", "Transparency", Put, |m, t, c| {
            let (at, clear) = (stop_of(t)?, number(one(c)?)?);
            if !(0.0..=1.0).contains(&clear) {
                return Err(out_of_range());
            }
            m.change_gradient(t, c, |held| {
                let stop = held.stops.get_mut(at as usize - 1).ok_or_else(out_of_range)?;
                stop.1 = with_transparency(stop.1.clone(), clear);
                Ok(())
            })
        });

        // LineFormat.
        on("LineFormat", "Transparency", Get, |m, t, c| {
            no_args(c)?;
            m.look_read(t, |shape| Ok(AutoValue::R4(shape.line.colour.as_ref().map_or(0.0, transparency) as f32)))
        });
        on("LineFormat", "Transparency", Put, |m, t, c| {
            let clear = number(one(c)?)?;
            if !(0.0..=1.0).contains(&clear) {
                return Err(out_of_range());
            }
            let id = Self::look_id(t)?;
            let mut line = m.look_read(t, |shape| Ok(shape.line.clone()))?;
            if clear == 0.0 && line.colour.is_none() {
                return Ok(AutoValue::Empty);
            }
            let colour = m.look_read(t, |shape| Ok(shape.line.colour.clone().unwrap_or_else(|| style_line(shape))))?;
            line.colour = Some(with_transparency(colour, clear));
            m.shape_command(t, c, ShapeChange::Line { id, line })
        });
        on("LineFormat", "Style", Get, |m, t, c| {
            no_args(c)?;
            m.look_read(t, |_| Ok(AutoValue::I4(1)))
        });
        on("LineFormat", "Style", Put, |m, t, c| match geometry::integer(one(c)?)? {
            1 => m.look_read(t, |_| Ok(AutoValue::Empty)),
            2..=5 => Err(AutoError::not_modelled("LineFormat.Style other than one line", LOOKS)),
            _ => Err(out_of_range()),
        });
        for member in ["BeginArrowheadLength", "BeginArrowheadWidth", "EndArrowheadLength", "EndArrowheadWidth"] {
            on("LineFormat", member, Get, |m, t, c| {
                no_args(c)?;
                m.look_read(t, |shape| {
                    let end = if c.member.name.starts_with("Begin") { &shape.line.head } else { &shape.line.tail };
                    let size = end.as_ref().and_then(|end| if c.member.name.ends_with("Length") { end.length.as_deref() } else { end.width.as_deref() });
                    Ok(AutoValue::I4(match size { Some("sm") => 1, Some("lg") => 3, _ => 2 }))
                })
            });
            on("LineFormat", member, Put, |m, t, c| {
                let size = match geometry::integer(one(c)?)? { 1 => "sm", 2 => "med", 3 => "lg", _ => return Err(out_of_range()) };
                let id = Self::look_id(t)?;
                let mut line = m.look_read(t, |shape| Ok(shape.line.clone()))?;
                let end = if c.member.name.starts_with("Begin") { &mut line.head } else { &mut line.tail };
                let end = end.get_or_insert_with(|| LineEnd { kind: "none".into(), ..Default::default() });
                *(if c.member.name.ends_with("Length") { &mut end.length } else { &mut end.width }) = Some(size.to_owned());
                m.shape_command(t, c, ShapeChange::Line { id, line })
            });
        }

        // ShadowFormat.
        on("Shape", "Shadow", Get, |m, t, c| {
            Self::shape_only(t)?;
            m.look_part(t, c, "ShadowFormat", ShapeLook::Shadow)
        });
        on("ShadowFormat", "ForeColor", Get, |m, t, c| m.look_part(t, c, "ColorFormat", ShapeLook::ShadowColour));
        for member in ["Visible", "OffsetX", "OffsetY", "Blur", "Size", "Transparency", "RotateWithShape", "Obscured", "Style", "Type"] {
            on("ShadowFormat", member, Get, |m, t, c| {
                no_args(c)?;
                m.look_read(t, |shape| {
                    // Its measures are there without a shadow too.
                    let (shown, usual) = (shape.shadow.is_some(), new_shadow());
                    let held = Some(shape.shadow.as_ref().unwrap_or(&usual));
                    let offset = |across: bool| held.map_or(0.0, |shadow| {
                        let angle = (shadow.direction as f64 / 60_000.0).to_radians();
                        shadow.distance as f64 / EMU * if across { angle.cos() } else { angle.sin() }
                    });
                    Ok(match c.member.name.as_str() {
                        "Visible" => tri(shown),
                        // msoShadowMixed: none of the old numbered ones.
                        "Type" => AutoValue::I4(-2),
                        "OffsetX" => AutoValue::R4(offset(true) as f32),
                        "OffsetY" => AutoValue::R4(offset(false) as f32),
                        "Blur" => AutoValue::R4(held.map_or(0.0, |shadow| shadow.blur as f64 / EMU) as f32),
                        "Size" => AutoValue::R4(held.map_or(100.0, |shadow| shadow.scale.0 as f64 / 1000.0) as f32),
                        "Transparency" => AutoValue::R4(shape.shadow.as_ref().map_or(super::shape_styles::UNSET, |shadow| transparency(&shadow.colour) as f32)),
                        "RotateWithShape" => tri(held.is_some_and(|shadow| shadow.rotate_with_shape)),
                        "Obscured" => tri(false),
                        // msoShadowStyleOuterShadow, or mixed without one.
                        _ => AutoValue::I4(if shown { 2 } else { -2 }),
                    })
                })
            });
            on("ShadowFormat", member, Put, |m, t, c| {
                let name = c.member.name.as_str();
                let value = number(&match one(c)? { AutoValue::Bool(on) => AutoValue::I4(if *on { -1 } else { 0 }), other => other.clone() })?;
                let id = Self::look_id(t)?;
                let held = m.look_read(t, |shape| Ok(shape.shadow.clone()))?;
                match (name, value != 0.0) {
                    ("Visible", true) if held.is_some() => return Ok(AutoValue::Empty),
                    ("Visible", false) => return m.shape_command(t, c, ShapeChange::Shadow { id, shadow: None }),
                    ("Obscured", false) => return Ok(AutoValue::Empty),
                    ("Style", _) if value == 2.0 => return Ok(AutoValue::Empty),
                    ("Obscured" | "Style", _) => return Err(AutoError::not_modelled(format!("{} other than the usual", c.label()), LOOKS)),
                    _ => {}
                }
                let mut shadow = held.unwrap_or_else(new_shadow);
                match name {
                    "OffsetX" | "OffsetY" => {
                        let angle = (shadow.direction as f64 / 60_000.0).to_radians();
                        let (mut x, mut y) = (shadow.distance as f64 * angle.cos(), shadow.distance as f64 * angle.sin());
                        *(if name == "OffsetX" { &mut x } else { &mut y }) = value * EMU;
                        shadow.distance = x.hypot(y).round() as i64;
                        shadow.direction = (y.atan2(x).to_degrees() * 60_000.0).round().rem_euclid(21_600_000.0) as i64;
                    }
                    "Blur" if (0.0..=100.0).contains(&value) => shadow.blur = (value * EMU).round() as i64,
                    "Size" if (0.0..=200.0).contains(&value) => shadow.scale = ((value * 1000.0).round() as i64, (value * 1000.0).round() as i64),
                    "Transparency" if (0.0..=1.0).contains(&value) => shadow.colour = with_transparency(shadow.colour, value),
                    "RotateWithShape" => shadow.rotate_with_shape = value != 0.0,
                    "Visible" => {}
                    _ => return Err(out_of_range()),
                }
                m.shape_command(t, c, ShapeChange::Shadow { id, shadow: Some(shadow) })
            });
        }
        for member in ["IncrementOffsetX", "IncrementOffsetY"] {
            on("ShadowFormat", member, Method, |m, t, c| {
                let side = &c.member.name["Increment".len()..];
                let now = number(&m.invoke_named(t, side, Get, &[])?)? + number(one(c)?)?;
                m.invoke_named(t, side, Put, &[AutoValue::R4(now as f32)])
            });
        }

        // PictureFormat.
        on("Shape", "PictureFormat", Get, |m, t, c| {
            Self::shape_only(t)?;
            if m.look_read(t, |shape| Ok(shape.kind))? != ShapeKind::Picture {
                return Err(AutoError::excel(-2147024891, "This member can only be accessed for a picture or an OLE object."));
            }
            m.look_part(t, c, "PictureFormat", ShapeLook::Picture)
        });
        for member in ["CropLeft", "CropTop", "CropRight", "CropBottom"] {
            on("PictureFormat", member, Get, |m, t, c| {
                no_args(c)?;
                let (side, across) = crop_side(&c.member.name);
                m.look_read(t, |shape| {
                    let held = shape.media.as_ref().map_or(0, |media| media.crop[side]);
                    let size = image_size(shape).ok_or_else(|| AutoError::not_modelled(format!("{} of this kind of image", c.label()), LOOKS))?;
                    Ok(AutoValue::R4((held as f64 / 100_000.0 * size[usize::from(!across)]) as f32))
                })
            });
            on("PictureFormat", member, Put, |m, t, c| {
                let points = number(one(c)?)?;
                let (side, across) = crop_side(&c.member.name);
                let id = Self::look_id(t)?;
                let crop = m.look_read(t, |shape| {
                    let mut crop = shape.media.as_ref().map_or([0; 4], |media| media.crop);
                    let size = image_size(shape).ok_or_else(|| AutoError::not_modelled(format!("{} of this kind of image", c.label()), LOOKS))?;
                    crop[side] = (points / size[usize::from(!across)] * 100_000.0).round() as i64;
                    if crop[0] + crop[2] >= 100_000 || crop[1] + crop[3] >= 100_000 {
                        return Err(out_of_range());
                    }
                    Ok(crop)
                })?;
                m.shape_command(t, c, ShapeChange::Crop { id, crop })
            });
        }
        // What the image is changed by: a picture made here has none of it, and a file's is kept as it is.
        for (member, _) in PLAIN_IMAGE {
            on("PictureFormat", member, Get, |m, t, c| {
                no_args(c)?;
                m.plain_image(t, c)?;
                let plain = PLAIN_IMAGE.iter().find(|(name, _)| *name == c.member.name).expect("a registered member").1;
                Ok(if matches!(c.member.name.as_str(), "Brightness" | "Contrast") { AutoValue::R4(plain as f32) } else { AutoValue::I4(plain as i32) })
            });
            on("PictureFormat", member, Put, |m, t, c| {
                m.plain_image(t, c)?;
                let plain = PLAIN_IMAGE.iter().find(|(name, _)| *name == c.member.name).expect("a registered member").1;
                let asked = if let AutoValue::Bool(on) = one(c)? { if *on { -1.0 } else { 0.0 } } else { number(one(c)?)? };
                if (asked - plain).abs() < 1e-6 {
                    return Ok(AutoValue::Empty);
                }
                Err(AutoError::not_modelled(format!("{} other than the image's own", c.label()), LOOKS))
            });
        }

        // Groups.
        on("Shape", "GroupItems", Get, |m, t, c| {
            Self::shape_only(t)?;
            if m.look_read(t, |shape| Ok(shape.kind))? != ShapeKind::Group {
                return Err(AutoError::excel(1004, "This member can only be accessed for a group."));
            }
            m.look_part(t, c, "GroupShapes", ShapeLook::Group)
        });
        on("GroupShapes", "Count", Get, |m, t, c| {
            no_args(c)?;
            m.look_read(t, |shape| Ok(AutoValue::I4(members(shape).len() as i32)))
        });
        for member in ["Item", "_Default"] {
            on("GroupShapes", member, Method, |m, t, c| {
                let (workbook, sheet, _) = Self::report_key(t)?;
                let ids = m.look_read(t, |shape| Ok(members(shape)))?;
                let found = match one(c)? {
                    name @ AutoValue::Text(_) => {
                        let name = text_arg(name)?;
                        m.read_host(t, |session, sheet, _| {
                            Ok(ids.iter().copied().find(|id| Self::shape_of(session, sheet, *id).is_ok_and(|shape| shape.name.eq_ignore_ascii_case(&name))))
                        })?
                    }
                    index => usize::try_from(geometry::integer(index)? - 1).ok().and_then(|at| ids.get(at).copied()),
                };
                let id = found.ok_or_else(|| AutoError::excel(-2147024809, "The index into the specified collection is out of bounds."))?;
                Ok(report(workbook, sheet, "Shape", ReportItem::Shape(id)))
            });
        }
        on("GroupShapes", "Range", Get, |m, t, c| {
            let (workbook, sheet, _) = Self::report_key(t)?;
            let asked: Vec<AutoValue> = match one(c)? {
                AutoValue::Array(array) => array.values.iter().cloned().collect(),
                other => vec![other.clone()],
            };
            let mut items = Vec::new();
            for one in asked {
                let AutoValue::Object(shape) = m.invoke_named(t, "Item", Method, &[one])? else { return Err(geometry::type_mismatch()) };
                items.push(Self::report_key(&shape)?.2);
            }
            Ok(report(workbook, sheet, "ShapeRange", ReportItem::ShapeRange(items)))
        });
        on("Shape", "Child", Get, |m, t, c| {
            no_args(c)?;
            m.read_host(t, |session, sheet, item| {
                Ok(tri(matches!(item, ReportItem::Shape(id) if group_of(&session.host().shapes_beside(sheet, *id), *id).is_some())))
            })
        });
        on("Shape", "ParentGroup", Get, |m, t, c| {
            no_args(c)?;
            let id = Self::shape_only(t)?;
            let (workbook, sheet, _) = Self::report_key(t)?;
            let group = m.read_host(t, |session, sheet, _| Ok(group_of(&session.host().shapes_beside(sheet, id), id)))?;
            let group = group.ok_or_else(|| AutoError::excel(1004, "The specified value is out of range."))?;
            Ok(report(workbook, sheet, "Shape", ReportItem::Shape(group)))
        });
        on("Shape", "Decorative", Get, |m, t, c| {
            no_args(c)?;
            Self::shape_only(t)?;
            m.look_read(t, |shape| Ok(tri(shape.decorative)))
        });
        on("Shape", "Decorative", Put, |m, t, c| {
            let (id, on) = (Self::shape_only(t)?, truth(one(c)?)?);
            m.shape_command(t, c, ShapeChange::Decorative { id, on })
        });
        on("Shape", "BlackWhiteMode", Get, |m, t, c| {
            no_args(c)?;
            Self::shape_only(t)?;
            m.look_read(t, |shape| {
                let mode = shape.black_white.as_deref().unwrap_or("auto");
                BLACK_WHITE.iter().position(|(_, held)| *held == mode).map(|at| AutoValue::I4(BLACK_WHITE[at].0))
                    .ok_or_else(|| AutoError::not_modelled("Shape.BlackWhiteMode of this object", LOOKS))
            })
        });
        on("Shape", "BlackWhiteMode", Put, |m, t, c| {
            let (id, wanted) = (Self::shape_only(t)?, number(one(c)?)?);
            let mode = BLACK_WHITE.iter().find(|(number, _)| f64::from(*number) == wanted)
                .ok_or_else(|| AutoError::excel(5, "Invalid procedure call or argument"))?.1.to_owned();
            m.shape_command(t, c, ShapeChange::BlackWhite { id, mode })
        });
        on("Shape", "Title", Get, |m, t, c| {
            no_args(c)?;
            Self::shape_only(t)?;
            m.look_read(t, |shape| Ok(AutoValue::text(shape.title.as_deref().unwrap_or_default())))
        });
        on("Shape", "Title", Put, |m, t, c| {
            let (id, text) = (Self::shape_only(t)?, text_arg(one(c)?)?);
            m.shape_command(t, c, ShapeChange::Title { id, text: Some(text).filter(|text| !text.is_empty()) })
        });
    }

    /// The shape whose look `target` is; what a chart draws has other handlers.
    pub(super) fn look_id(target: &ObjectRef) -> Result<u32, AutoError> {
        match &target.key {
            ObjectKey::Report { item: ReportItem::ShapeTextColour(id), .. } => Ok(*id),
            _ => Self::shape_id_of(target).map_err(|_| AutoError::not_modelled("This member of the look of a chart", LOOKS)),
        }
    }

    /// Reads the shape as it shows, with what its style takes from the theme.
    pub(super) fn look_read<T>(&self, target: &ObjectRef, read: impl Fn(&Shape) -> Result<T, AutoError>) -> Result<T, AutoError> {
        let id = Self::look_id(target)?;
        self.read_host(target, |session, sheet, _| {
            let mut shape = Self::shape_of(session, sheet, id)?.clone();
            session.host().theme_formats().dress(&mut shape);
            read(&shape)
        })
    }

    pub(super) fn look_part(&self, target: &ObjectRef, call: &Call<'_>, class: &str, part: ShapeLook) -> Reply {
        no_args(call)?;
        let id = Self::look_id(target)?;
        if matches!(target.key, ObjectKey::Report { item: ReportItem::ShapeTextColour(_), .. }) {
            return Err(AutoError::not_modelled(format!("{} of a text", call.label()), LOOKS));
        }
        self.look_read(target, |_| Ok(()))?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        Ok(report(workbook, sheet, class, ReportItem::ShapeLook(id, part)))
    }

    fn put_fill(&self, target: &ObjectRef, call: &Call<'_>, fill: ShapeFill) -> Reply {
        let ObjectKey::Report { item: ReportItem::FillFormat(id) | ReportItem::ShapeLook(id, _), .. } = &target.key else {
            return Err(AutoError::not_modelled(format!("{} of a text or a chart", call.label()), LOOKS));
        };
        self.shape_command(target, call, ShapeChange::Fill { id: *id, fill })
    }

    fn change_gradient(&self, target: &ObjectRef, call: &Call<'_>, change: impl Fn(&mut ShapeGradient) -> Result<(), AutoError>) -> Reply {
        let mut held = self.look_read(target, |shape| gradient(shape).cloned())?;
        change(&mut held)?;
        self.put_fill(target, call, ShapeFill::Gradient(held))
    }

    /// The two colours of a fill.
    fn fill_colours(&self, target: &ObjectRef) -> Result<(ShapeColour, ShapeColour), AutoError> {
        self.look_read(target, |shape| {
            let white = || ShapeColour::Rgb(0xff_ffff);
            Ok(match &shape.fill {
                ShapeFill::Solid(colour) => (colour.clone(), white()),
                ShapeFill::Gradient(held) => {
                    let first = held.stops.first().map_or(ShapeColour::Rgb(0), |stop| stop.1.clone());
                    (first, held.stops.iter().nth(1).map_or(ShapeColour::Rgb(0xff_ffff), |stop| stop.1.clone()))
                }
                ShapeFill::Pattern(held) => {
                    (held.foreground.clone().unwrap_or(ShapeColour::Rgb(0)), held.background.clone().unwrap_or(ShapeColour::Rgb(0xff_ffff)))
                }
                _ if !filled(shape) => (white(), white()),
                _ => (style_fill(shape), white()),
            })
        })
    }

    /// Whether the `ColorFormat` is that of a shadow or glow that the shape doesn't have.
    pub(super) fn lacks_colour(&self, target: &ObjectRef) -> Result<bool, AutoError> {
        match &target.key {
            ObjectKey::Report { item: ReportItem::ShapeLook(_, ShapeLook::ShadowColour), .. } => self.look_read(target, |shape| Ok(shape.shadow.is_none())),
            ObjectKey::Report { item: ReportItem::ShapeLook(_, ShapeLook::GlowColour), .. } => {
                self.look_read(target, |shape| Ok(shape.effects.glow.is_none()))
            }
            _ => Ok(false),
        }
    }

    /// The colour a `ColorFormat` stands for.
    pub(super) fn look_colour(&self, target: &ObjectRef) -> Result<ShapeColour, AutoError> {
        let ObjectKey::Report { item, .. } = &target.key else { return Err(geometry::type_mismatch()) };
        match item {
            ReportItem::ColorFormat(_, true) => self.look_read(target, |shape| {
                if shape.line.hidden && shape.line.colour.is_none() {
                    return Ok(ShapeColour::Rgb(0xff_ffff));
                }
                Ok(shape.line.colour.clone().unwrap_or_else(|| style_line(shape)))
            }),
            ReportItem::ColorFormat(_, false) => Ok(self.fill_colours(target)?.0),
            ReportItem::ShapeLook(_, ShapeLook::BackColour) => Ok(self.fill_colours(target)?.1),
            ReportItem::ShapeLook(_, ShapeLook::ShadowColour) => {
                self.look_read(target, |shape| Ok(shape.shadow.as_ref().map_or_else(|| new_shadow().colour, |shadow| shadow.colour.clone())))
            }
            ReportItem::ShapeLook(_, ShapeLook::GlowColour) => {
                self.look_read(target, |shape| Ok(shape.effects.glow.as_ref().map_or(ShapeColour::Rgb(0), |glow| glow.colour.clone())))
            }
            ReportItem::ShapeLook(_, ShapeLook::StopColour(at)) => self.look_read(target, |shape| Ok(stop(shape, *at)?.1.clone())),
            ReportItem::ShapeTextColour(_) => self.look_read(target, |shape| Ok(text_colour(shape))),
            _ => Err(AutoError::not_modelled("This member of the colour of a chart", LOOKS)),
        }
    }

    pub(super) fn put_look_colour(&self, target: &ObjectRef, call: &Call<'_>, colour: ShapeColour) -> Reply {
        let id = Self::look_id(target)?;
        let ObjectKey::Report { item, .. } = &target.key else { return Err(geometry::type_mismatch()) };
        let shape = self.look_read(target, |shape| Ok(shape.clone()))?;
        // The other colour is as clear as the one before.
        let clear = transparency(&self.look_colour(target)?);
        let colour = if clear > 0.0 && transparency(&colour) == 0.0 { with_transparency(colour, clear) } else { colour };
        let fill = |fill| ShapeChange::Fill { id, fill };
        let change = match item {
            ReportItem::ColorFormat(_, true) => {
                let mut line = shape.line;
                (line.colour, line.hidden) = (Some(colour), false);
                ShapeChange::Line { id, line }
            }
            ReportItem::ColorFormat(_, false) => fill(match shape.fill {
                ShapeFill::Gradient(mut held) if !held.stops.is_empty() => {
                    held.stops[0].1 = colour;
                    ShapeFill::Gradient(held)
                }
                ShapeFill::Pattern(held) => ShapeFill::Pattern(ShapePattern { foreground: Some(colour), ..held }),
                _ => ShapeFill::Solid(colour),
            }),
            ReportItem::ShapeLook(_, ShapeLook::BackColour) => fill(match shape.fill {
                ShapeFill::Gradient(mut held) if held.stops.len() > 1 => {
                    held.stops[1].1 = colour;
                    ShapeFill::Gradient(held)
                }
                ShapeFill::Pattern(held) => ShapeFill::Pattern(ShapePattern { background: Some(colour), ..held }),
                // A fill of one colour stays without it, also when it becomes a gradient (Excel 16.0.20729).
                _ => return Ok(AutoValue::Empty),
            }),
            ReportItem::ShapeLook(_, ShapeLook::GlowColour) => {
                return self.change_effects(target, call, |effects| {
                    let radius = effects.glow.as_ref().map_or(0, |glow| glow.radius);
                    effects.glow = Some(calc_doc_model::ShapeGlow { radius, colour: colour.clone() });
                });
            }
            ReportItem::ShapeLook(_, ShapeLook::ShadowColour) => {
                let shadow = shape.shadow.unwrap_or_else(new_shadow);
                ShapeChange::Shadow { id, shadow: Some(ShapeShadow { colour, ..shadow }) }
            }
            ReportItem::ShapeLook(_, ShapeLook::StopColour(at)) => {
                let mut held = gradient(&shape)?.clone();
                held.stops.get_mut(*at as usize - 1).ok_or_else(out_of_range)?.1 = colour;
                fill(ShapeFill::Gradient(held))
            }
            ReportItem::ShapeTextColour(_) => {
                let mut body = shape.body;
                body.colour = Some(colour);
                body.runs.clear();
                ShapeChange::Body { id, body: Box::new(body) }
            }
            _ => return Err(AutoError::not_modelled("This member of the colour of a chart", LOOKS)),
        };
        self.shape_command(target, call, change)
    }

    /// The weight in EMU of an outline that states none.
    pub(super) fn style_weight(session: &HostSession, shape: &Shape) -> i64 {
        let own = |index| crate::shape_colour::style_line_weight(index, session.host().theme_line_widths());
        shape.style.as_ref().and_then(|style| own(style.line.index))
            .or_else(|| own(if shape.style.is_none() && matches!(shape.kind, ShapeKind::Connector | ShapeKind::Shape) { 2 } else { 0 }))
            .unwrap_or(if matches!(shape.kind, ShapeKind::Connector | ShapeKind::TextBox) { 9_525 } else { 12_700 })
    }

    /// The width and height in points a picture has in its own size, cropped as it is.
    pub(super) fn original_size(&self, target: &ObjectRef) -> Result<[f64; 2], AutoError> {
        self.look_read(target, |shape| {
            if shape.kind != ShapeKind::Picture {
                return Err(out_of_range());
            }
            let size = image_size(shape).ok_or_else(|| AutoError::not_modelled("The own size of this kind of image", LOOKS))?;
            let [l, t, r, b] = shape.media.as_ref().map_or([0; 4], |media| media.crop);
            let share = |a: i64, b: i64| (100_000 - a - b) as f64 / 100_000.0;
            Ok([size[0] * share(l, r), size[1] * share(t, b)])
        })
    }

    fn plain_image(&self, target: &ObjectRef, call: &Call<'_>) -> Result<(), AutoError> {
        self.look_read(target, |shape| match shape.made {
            true => Ok(()),
            false => Err(AutoError::not_modelled(format!("{} of a picture the file came with", call.label()), LOOKS)),
        })
    }
}

/// `PictureFormat`'s members about the image itself, with what each is for an image nothing was done to.
const PLAIN_IMAGE: [(&str, f64); 4] = [("Brightness", 0.5), ("Contrast", 0.5), ("ColorType", 1.0), ("TransparentBackground", 0.0)];

/// Which of `a:srcRect`'s sides, and whether it lies across.
fn crop_side(member: &str) -> (usize, bool) {
    match member {
        "CropLeft" => (0, true),
        "CropTop" => (1, false),
        "CropRight" => (2, true),
        _ => (3, false),
    }
}

fn gradient(shape: &Shape) -> Result<&ShapeGradient, AutoError> {
    match &shape.fill {
        ShapeFill::Gradient(held) => Ok(held),
        _ => Err(out_of_range()),
    }
}

fn stop(shape: &Shape, at: u32) -> Result<&(i64, ShapeColour), AutoError> {
    gradient(shape)?.stops.get(at as usize - 1).ok_or_else(out_of_range)
}

fn stop_of(target: &ObjectRef) -> Result<u32, AutoError> {
    match &target.key {
        ObjectKey::Report { item: ReportItem::ShapeLook(_, ShapeLook::Stop(at)), .. } => Ok(*at),
        _ => Err(geometry::type_mismatch()),
    }
}
