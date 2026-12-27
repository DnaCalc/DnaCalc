//! The formats that commands give the selected cells.

use super::{Edit, Given, Made, Make, Step, TO_FORMAT};
use crate::colors::format_color;
use crate::number_format::{self, COMMA_STYLE, CURRENCY_STYLE};
use calc_skin::{
    BarFill, COLOR_SCALES, CellFormatFacts, CellFormatting, ConditionalLook, ConditionalTest, DATA_BARS, FormatColor,
    HorizontalAlignment, ICON_SETS, ModelChange, NewConditionalRule, NumberFormatShortcut, ScaleValue, TextOrientation,
    UnderlineStyle, VerticalAlignment,
};
use serde_json::Value;

/// Windows' limit on a font's name, which Excel's Font box keeps.
const MAX_FONT_NAME: usize = 31;
/// The entry of the Number Format box that opens Format Cells.
const MORE_FORMATS: &str = "more";
/// The sizes of the Font Size box. Increase and Decrease Font Size go from one to the next.
const FONT_SIZES: [f64; 16] = [8., 9., 10., 11., 12., 14., 16., 18., 20., 22., 24., 26., 28., 36., 48., 72.];
const LARGEST_FONT: f64 = 409.;

pub(super) fn make(command: &str) -> Option<Make> {
    Some(match command {
        "grid.font-name" => |given| give(given, font_name(given.args)?),
        "grid.font-size" => |given| give(given, font_size(given.args)?),
        "grid.font-color" => |given| give(given, CellFormatting { font_color: Some(color(given.args)?), ..Default::default() }),
        "grid.fill-color" => |given| give(given, CellFormatting { fill_color: Some(color(given.args)?), ..Default::default() }),
        "grid.number-format" => |given| match given.args.as_str().unwrap_or_default() {
            MORE_FORMATS => Ok(Edit::Ask("classic.format-cells-number")),
            code => give(given, number_format_code(code)?),
        },
        "grid.cell-style" => |given| {
            let style = given.args.as_str().ok_or(CHOOSE)?.to_owned();
            Ok(Edit::Change(ModelChange::ApplyCellStyle { areas: given.some(TO_FORMAT)?, style }))
        },
        "grid.data-bar" => |given| rule(given, data_bars()),
        "grid.color-scale" => |given| rule(given, color_scales()),
        "grid.icon-set" => |given| rule(given, icon_sets()),
        _ => return None,
    })
}

/// The names that a gallery's command takes. `None` for a command without a fixed list.
pub fn choices(command: &str) -> Option<Vec<String>> {
    let gallery = match command {
        "grid.data-bar" => data_bars(),
        "grid.color-scale" => color_scales(),
        "grid.icon-set" => icon_sets(),
        _ => return None,
    };
    Some(gallery.into_iter().map(|(name, _)| name).collect())
}

pub(super) fn format(command: &str) -> Option<CellFormatting> {
    let (code, number_shortcut) = match command {
        "grid.format-general" => (number_format::GENERAL, None),
        "grid.format-number" => ("#,##0.00", None),
        "grid.format-percentage" => ("0%", None),
        "grid.format-scientific" => ("0.00E+00", None),
        // The host puts its regional code in place of a shortcut's.
        "grid.format-currency" => ("$#,##0.00_);($#,##0.00)", Some(NumberFormatShortcut::Currency)),
        "grid.format-date" => ("d-mmm-yy", Some(NumberFormatShortcut::Date)),
        "grid.format-time" => ("h:mm AM/PM", Some(NumberFormatShortcut::Time)),
        "grid.currency-style" => (CURRENCY_STYLE, None),
        "grid.comma-style" => (COMMA_STYLE, None),
        _ => return None,
    };
    Some(CellFormatting { number_format: Some(code.into()), number_shortcut, ..Default::default() })
}

pub(super) fn step(command: &str) -> Option<Step> {
    Some(match command {
        "grid.bold" => |now, _| Some(CellFormatting { bold: Some(!now.bold?), ..Default::default() }),
        "grid.italic" => |now, _| Some(CellFormatting { italic: Some(!now.italic?), ..Default::default() }),
        "grid.strikethrough" => |now, _| Some(CellFormatting { strikethrough: Some(!now.strikethrough?), ..Default::default() }),
        "grid.wrap-text" => |now, _| Some(CellFormatting { wrap: Some(!now.wrap?), ..Default::default() }),
        "grid.lock-cell" => |now, _| Some(CellFormatting { locked: Some(!now.locked?), ..Default::default() }),
        "grid.underline" => |now, _| underlined(match now.underline? {
            UnderlineStyle::None => UnderlineStyle::Single,
            _ => UnderlineStyle::None,
        }),
        "grid.double-underline" => |now, _| underlined(match now.underline? {
            UnderlineStyle::Double => UnderlineStyle::None,
            _ => UnderlineStyle::Double,
        }),
        "grid.increase-font-size" => |_, facts| stepped_size(facts, true),
        "grid.decrease-font-size" => |_, facts| stepped_size(facts, false),
        "grid.align-left" => |now, _| Some(aligned(now, HorizontalAlignment::Left)),
        "grid.align-center" => |now, _| Some(aligned(now, HorizontalAlignment::Center)),
        "grid.align-right" => |now, _| Some(aligned(now, HorizontalAlignment::Right)),
        "grid.center-across-selection" => |now, _| Some(aligned(now, HorizontalAlignment::CenterAcrossSelection)),
        "grid.align-top" => |now, _| Some(upright(now, VerticalAlignment::Top)),
        "grid.align-middle" => |now, _| Some(upright(now, VerticalAlignment::Center)),
        "grid.align-bottom" => |now, _| Some(upright(now, VerticalAlignment::Bottom)),
        "grid.angle-counterclockwise" => |now, _| Some(turned(now, TextOrientation::Degrees(45))),
        "grid.angle-clockwise" => |now, _| Some(turned(now, TextOrientation::Degrees(-45))),
        "grid.vertical-text" => |now, _| Some(turned(now, TextOrientation::Stacked)),
        "grid.rotate-text-up" => |now, _| Some(turned(now, TextOrientation::Degrees(90))),
        "grid.rotate-text-down" => |now, _| Some(turned(now, TextOrientation::Degrees(-90))),
        "grid.increase-decimal" => |_, facts| decimals(facts, true),
        "grid.decrease-decimal" => |_, facts| decimals(facts, false),
        _ => return None,
    })
}

pub(super) const NO_COLOR: &str = "Give a color as #RRGGBB, or automatic.";
const CHOOSE: &str = "Choose one of the list.";

fn give(given: &Given, format: CellFormatting) -> Made {
    Ok(Edit::Change(ModelChange::FormatCells { areas: given.some(TO_FORMAT)?, format: Box::new(format) }))
}

type Gallery = Vec<(String, ConditionalTest)>;

/// A rule of one of Excel's galleries, by its name.
fn rule(given: &Given, gallery: Gallery) -> Made {
    let wanted = given.args.as_str().unwrap_or_default();
    let test = gallery.into_iter().find(|(name, _)| name == wanted).ok_or(CHOOSE)?.1;
    let (areas, sheet) = (given.some(TO_FORMAT)?, given.worksheet(TO_FORMAT)?);
    let rule = NewConditionalRule { areas, test, fill_rgb: None, look: ConditionalLook::default(), stop_if_true: false };
    Ok(Edit::Change(ModelChange::AddConditionalRule { sheet, rule: Box::new(rule) }))
}

fn data_bars() -> Gallery {
    DATA_BARS.iter().flat_map(|(name, rgb)| {
        [("gradient", BarFill::Gradient), ("solid", BarFill::Solid)].map(|(kind, fill)| {
            (format!("{}-{kind}", choice(name)), ConditionalTest::DataBar {
                low: ScaleValue::Automatic, high: ScaleValue::Automatic, rgb: *rgb, bar_only: false, fill: Some(fill),
            })
        })
    }).collect()
}

fn color_scales() -> Gallery {
    COLOR_SCALES.iter().map(|(name, colors)| {
        let ends = [ScaleValue::Lowest, ScaleValue::Highest];
        let at = if colors.len() == 3 { vec![ends[0], ScaleValue::Percentile(50.0), ends[1]] } else { ends.to_vec() };
        (choice(name), ConditionalTest::ColorScale { points: at.into_iter().zip(colors.iter().copied()).collect() })
    }).collect()
}

fn icon_sets() -> Gallery {
    ICON_SETS.iter().map(|(name, _)| {
        ((*name).to_owned(), ConditionalTest::IconSet { set: (*name).into(), reverse: false, icon_only: false })
    }).collect()
}

/// The argument that names a choice of a gallery: `Green - Yellow - Red` is `green-yellow-red`.
fn choice(name: &str) -> String {
    name.to_lowercase().replace(" - ", "-").replace(' ', "-")
}

/// A number, or the text of one as a person types it.
pub fn number(args: &Value) -> Option<f64> {
    match args {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

pub(super) fn font_name(args: &Value) -> Result<CellFormatting, String> {
    let name = args.as_str().map(str::trim).unwrap_or_default();
    if name.is_empty() || name.chars().count() > MAX_FONT_NAME {
        return Err(format!("A font name has 1 to {MAX_FONT_NAME} characters."));
    }
    Ok(CellFormatting { font_name: Some(name.into()), ..Default::default() })
}

pub(super) fn font_size(args: &Value) -> Result<CellFormatting, String> {
    let points = number(args)
        .filter(|points| (1. ..=409.).contains(points) && (points * 2.).fract() == 0.)
        .ok_or("Font size must be between 1 and 409 points, in whole or half points.")?;
    Ok(CellFormatting { font_size: Some(points.to_string()), ..Default::default() })
}

/// The code to apply for what the Number Format box holds: a chosen code, or one a person typed. The box shows
/// a category's name for a code that is not in its list, and such a name is no code.
fn number_format_code(text: &str) -> Result<CellFormatting, String> {
    let text = text.trim();
    let is_name = number_format::CATEGORIES.iter().any(|name| name.eq_ignore_ascii_case(text));
    if text.is_empty() || is_name && !text.eq_ignore_ascii_case(number_format::GENERAL) {
        return Err("Choose a number format from the list, or type a format code.".into());
    }
    Ok(CellFormatting { number_format: Some(text.into()), ..Default::default() })
}

pub fn color(args: &Value) -> Result<FormatColor, String> {
    let text = args.as_str().unwrap_or_default();
    if text == "automatic" {
        return Ok(FormatColor::Automatic);
    }
    format_color(text.strip_prefix('#').unwrap_or(text)).filter(|_| text.starts_with(['#', 't']))
        .ok_or_else(|| NO_COLOR.into())
}

fn underlined(to: UnderlineStyle) -> Option<CellFormatting> {
    Some(CellFormatting { underline: Some(to), ..Default::default() })
}

/// A second press gives the cells Excel's default again.
fn upright(now: &CellFormatting, to: VerticalAlignment) -> CellFormatting {
    let to = if now.vertical == Some(to) { VerticalAlignment::Bottom } else { to };
    CellFormatting { vertical: Some(to), ..Default::default() }
}

fn turned(now: &CellFormatting, to: TextOrientation) -> CellFormatting {
    let to = if now.orientation == Some(to) { TextOrientation::Degrees(0) } else { to };
    CellFormatting { orientation: Some(to), ..Default::default() }
}

/// The button of the alignment the cells already have gives them General again.
fn aligned(now: &CellFormatting, to: HorizontalAlignment) -> CellFormatting {
    let to = if now.horizontal == Some(to) { HorizontalAlignment::General } else { to };
    let keeps_indent = matches!(to, HorizontalAlignment::Left | HorizontalAlignment::Right);
    CellFormatting { horizontal: Some(to), indent: (!keeps_indent).then_some(0), ..Default::default() }
}

/// The active cell's whole format, one decimal more or less, goes to every selected cell. Where it cannot step,
/// as in a date, no cell changes (Excel 16.0.20625, dc-ellhu).
fn decimals(facts: &CellFormatFacts, more: bool) -> Option<CellFormatting> {
    let active = facts.active_format.as_deref().unwrap_or(&facts.common);
    let code = active.number_format.as_deref()?;
    let next = number_format::stepped(code, &facts.sample_text, more);
    Some(CellFormatting { number_format: (next != code).then_some(next), ..Default::default() })
}

/// The active cell's font size, one step on, for every selected cell.
fn stepped_size(facts: &CellFormatFacts, more: bool) -> Option<CellFormatting> {
    let active = facts.active_format.as_deref().unwrap_or(&facts.common);
    let now = active.font_size.as_deref()?.parse().ok()?;
    let next = next_size(now, more);
    Some(CellFormatting { font_size: (next != now).then(|| next.to_string()), ..Default::default() })
}

/// The next size of the Font Size box. Between two of its sizes it is the nearer one on that side, below the
/// smallest it is a point less, and above the largest it goes by tens.
fn next_size(now: f64, more: bool) -> f64 {
    let largest = FONT_SIZES[FONT_SIZES.len() - 1];
    if more {
        FONT_SIZES.iter().copied().find(|size| *size > now).unwrap_or_else(|| ((now / 10.).floor() * 10. + 10.).min(LARGEST_FONT))
    } else if now > largest {
        ((now / 10.).ceil() * 10. - 10.).max(largest)
    } else {
        FONT_SIZES.iter().copied().rfind(|size| *size < now).unwrap_or_else(|| (now.ceil() - 1.).max(1.))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_coi23__the_number_format_box_takes_a_code_and_no_categorys_name() {
        let code = |text| number_format_code(text).map(|format| format.number_format.unwrap());
        assert_eq!(code("0.00").as_deref(), Ok("0.00"));
        assert_eq!(code(" General ").as_deref(), Ok("General"));
        assert!(code("Custom").is_err() && code("date").is_err() && code("").is_err());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_ellhu__a_typed_value_is_read_or_refused_with_its_limits() {
        assert_eq!(font_size(&json!("10.5")).unwrap().font_size.as_deref(), Some("10.5"));
        assert_eq!(font_size(&json!(12)).unwrap().font_size.as_deref(), Some("12"));
        for wrong in [json!("0"), json!("410"), json!("10.3"), json!("big"), json!(null)] {
            assert!(font_size(&wrong).is_err(), "{wrong}");
        }
        assert_eq!(font_name(&json!(" Arial ")).unwrap().font_name.as_deref(), Some("Arial"));
        assert!(font_name(&json!(" ")).is_err() && font_name(&json!("x".repeat(32))).is_err());
        assert_eq!(color(&json!("#FF8000")), Ok(FormatColor::Rgb([255, 128, 0])));
        assert_eq!(color(&json!("automatic")), Ok(FormatColor::Automatic));
        assert!(color(&json!("#+12345")).is_err() && color(&json!("red")).is_err());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_coi23__a_font_size_steps_along_the_boxs_sizes() {
        for (size, more, less) in [
            (11., 12., 10.), (10.5, 11., 10.), (72., 80., 48.), (8., 9., 7.), (85., 90., 80.), (80., 90., 72.), (409., 409., 400.), (1., 8., 1.),
        ] {
            assert_eq!((next_size(size, true), next_size(size, false)), (more, less), "{size}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_ellhu__alignment_turns_on_and_off_and_keeps_an_indent_where_it_can() {
        use HorizontalAlignment::{Center, General, Left};
        let now = |horizontal, indent| CellFormatting { horizontal: Some(horizontal), indent: Some(indent), ..Default::default() };
        let is = |format: Option<CellFormatting>| format.map(|format| (format.horizontal.unwrap(), format.indent));
        assert_eq!(is(Some(aligned(&now(General, 0), Left))), Some((Left, None)));
        assert_eq!(is(Some(aligned(&now(Left, 2), Left))), Some((General, Some(0))));
        assert_eq!(is(Some(aligned(&now(Left, 2), Center))), Some((Center, Some(0))));
    }
}
