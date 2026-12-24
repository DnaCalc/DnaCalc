//! Formatting commands that take a value or step one: what a menu, a toolbar box or a ribbon group runs.
//! No view has its own. The value travels as the command's argument.

use calc_skin::grid::Sheet;
use calc_skin::{
    CellFormatting, ConditionalLook, ConditionalTest, BarFill, COLOR_SCALES, DATA_BARS, ScaleValue, FormatColor, HorizontalAlignment, ICON_SETS, ModelChange,
    NewConditionalRule, Operation, TextOrientation, VerticalAlignment,
};
use dna_kit::commands::{Args, StateBinding};
use dna_kit::dialogs::{colors, format_cells};
use dna_kit::dialogs::number_format;
use dna_kit::{Live, Session, ViewCommand};
use serde_json::{Value, json};

use super::{edit_command, format_batch, model_batch, number_format_of, selected_areas};

/// Windows' limit on a font's name, which Excel's Font box keeps.
const MAX_FONT_NAME: usize = 31;
/// The entry of the Number Format box that opens Format Cells.
const MORE_FORMATS: &str = "more";

pub(super) fn commands(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> Vec<ViewCommand> {
    let edits = |command: ViewCommand| command.when("mode:ready && writable");
    // One typed value for every selected cell.
    let typed = |id, label: &'static str, takes: Value, read: fn(&Value) -> Result<CellFormatting, String>| {
        edits(ViewCommand::new(view, id, label, &[], move |invocation| {
            let format = read(&invocation.args)?;
            let areas = selected_areas(session);
            let stamp = session.stamp().filter(|_| !areas.is_empty()).ok_or("Select worksheet cells to format.")?;
            session.submit(format_batch(stamp, label, areas, format));
            Ok(())
        }))
        .args(Args::Schema(takes))
    };
    // A rule of one of Excel's galleries on the selected cells, by its name in the command's arguments.
    let visual = |id, label: &'static str, choices: Vec<(String, ConditionalTest)>| {
        let names: Vec<_> = choices.iter().map(|(name, _)| name.clone()).collect();
        edits(ViewCommand::new(view, id, label, &[], move |invocation| {
            let wanted = invocation.args.as_str().unwrap_or_default();
            let test = choices.iter().find(|(name, _)| name == wanted).map(|(_, test)| test.clone()).ok_or("Choose one of the list.")?;
            let areas = selected_areas(session);
            let (stamp, at) = session.stamp().zip(session.active()).filter(|_| !areas.is_empty())
                .ok_or("Select worksheet cells to format.")?;
            let rule = NewConditionalRule { areas, test, fill_rgb: None, look: ConditionalLook::default(), stop_if_true: false };
            let change = ModelChange::AddConditionalRule { sheet: Sheet(at.0, at.1), rule: Box::new(rule) };
            session.submit(model_batch(stamp, label, change));
            Ok(())
        }))
        .args(Args::Schema(json!({ "type": "string", "enum": names })))
    };
    let edit = |id, label| edit_command(view, session, id, label, &[]);
    let align = |id, label, to: HorizontalAlignment| edit(id, label).state(StateBinding::Horizontal(to));
    let vertical = |id, label, to: VerticalAlignment| edit(id, label).state(StateBinding::Vertical(to));
    let turn = |id, label, to: TextOrientation| edit(id, label).state(StateBinding::Orientation(to));
    let code = |id, label| edit(id, label).state(StateBinding::NumberFormat(number_format_of(id).number_format.map(Into::into)));
    vec![
        typed("grid.font-name", "Font", json!({ "type": "string" }), font_name).state(StateBinding::FontName),
        typed("grid.font-size", "Font Size", json!({ "type": ["string", "number"] }), font_size)
            .state(StateBinding::FontSize),
        edit("grid.increase-font-size", "Increase Font Size"),
        edit("grid.decrease-font-size", "Decrease Font Size"),
        edit("grid.double-underline", "Double Underline"),
        typed("grid.font-color", "Font Color", json!({ "type": "string" }), |args| {
            Ok(CellFormatting { font_color: Some(color(args)?), ..Default::default() })
        }),
        typed("grid.fill-color", "Fill Color", json!({ "type": "string" }), |args| {
            Ok(CellFormatting { fill_color: Some(color(args)?), ..Default::default() })
        }),
        align("grid.align-left", "Align Left", HorizontalAlignment::Left),
        align("grid.align-center", "Center", HorizontalAlignment::Center),
        align("grid.align-right", "Align Right", HorizontalAlignment::Right),
        align("grid.center-across-selection", "Center Across Selection", HorizontalAlignment::CenterAcrossSelection),
        vertical("grid.align-top", "Top Align", VerticalAlignment::Top),
        vertical("grid.align-middle", "Middle Align", VerticalAlignment::Center),
        vertical("grid.align-bottom", "Bottom Align", VerticalAlignment::Bottom),
        turn("grid.angle-counterclockwise", "Angle Counterclockwise", TextOrientation::Degrees(45)),
        turn("grid.angle-clockwise", "Angle Clockwise", TextOrientation::Degrees(-45)),
        turn("grid.vertical-text", "Vertical Text", TextOrientation::Stacked),
        turn("grid.rotate-text-up", "Rotate Text Up", TextOrientation::Degrees(90)),
        turn("grid.rotate-text-down", "Rotate Text Down", TextOrientation::Degrees(-90)),
        edit("grid.lock-cell", "Lock Cell")
        .state(StateBinding::Locked),
        edits(ViewCommand::new(view, "grid.number-format", "Number Format", &[], move |invocation| {
            let wanted = invocation.args.as_str().unwrap_or_default();
            if wanted == MORE_FORMATS {
                return session.command(format_cells::OPEN_NUMBER).map_err(|error| format!("{error:?}"));
            }
            let format = number_format_code(wanted)?;
            let areas = selected_areas(session);
            let stamp = session.stamp().filter(|_| !areas.is_empty()).ok_or("Select worksheet cells to format.")?;
            session.submit(format_batch(stamp, "Number Format", areas, format));
            Ok(())
        }))
        .args(Args::Schema(json!({ "type": "string" })))
        .state(StateBinding::NumberFormat(None)),
        visual("grid.data-bar", "Data Bars", DATA_BARS.iter().flat_map(|(name, rgb)| {
            [("gradient", BarFill::Gradient), ("solid", BarFill::Solid)].map(|(kind, fill)| {
                (format!("{}-{kind}", choice(name)), ConditionalTest::DataBar {
                    low: ScaleValue::Automatic, high: ScaleValue::Automatic, rgb: *rgb, bar_only: false, fill: Some(fill),
                })
            })
        }).collect()),
        visual("grid.color-scale", "Color Scales", COLOR_SCALES.iter().map(|(name, colors)| {
            let ends = [ScaleValue::Lowest, ScaleValue::Highest];
            let at = if colors.len() == 3 { vec![ends[0], ScaleValue::Percentile(50.0), ends[1]] } else { ends.to_vec() };
            (choice(name), ConditionalTest::ColorScale { points: at.into_iter().zip(colors.iter().copied()).collect() })
        }).collect()),
        visual("grid.icon-set", "Icon Sets", ICON_SETS.iter().map(|(name, _)| {
            ((*name).to_owned(), ConditionalTest::IconSet { set: (*name).into(), reverse: false, icon_only: false })
        }).collect()),
        edit("grid.increase-indent", "Increase Indent"),
        edit("grid.decrease-indent", "Decrease Indent"),
        edit("grid.increase-decimal", "Increase Decimal"),
        edit("grid.decrease-decimal", "Decrease Decimal"),
        code("grid.currency-style", "Currency Style"),
        code("grid.comma-style", "Comma Style"),
        edits(ViewCommand::new(view, "grid.zoom", "Zoom", &[], move |invocation| {
            let percent = percent(&invocation.args)?;
            let (Some(at), Some(stamp)) = (session.active(), session.stamp()) else {
                return Err("No worksheet is selected.".into());
            };
            session.operate(
                Operation::SetWorksheetZoom { workbook: stamp.workbook, sheet: Sheet(at.0, at.1), percent },
                None,
            );
            Ok(())
        }))
        .args(Args::Schema(json!({ "type": ["string", "number"] })))
        .state(StateBinding::Zoom),
        edits(ViewCommand::new(view, "grid.zoom-to-selection", "Zoom to Selection", &[], move |_| {
            let (Some(at), Some(stamp)) = (session.active(), session.stamp()) else {
                return Err("No worksheet is selected.".into());
            };
            let Live::Ready(geometry) = session.worksheet_geometry() else {
                return Err("The worksheet is still being read.".into());
            };
            let area = *selected_areas(session).first().ok_or("Select the cells to fit in the window.")?;
            let fit = super::paging::room_for(session, area).ok_or("The worksheet is still being read.")?;
            let percent = (f64::from(geometry.body.zoom) * fit).floor().clamp(10.0, 400.0) as u16;
            session.operate(
                Operation::SetWorksheetZoom { workbook: stamp.workbook, sheet: Sheet(at.0, at.1), percent },
                None,
            );
            super::paging::show_at_zoom(session, area, percent);
            Ok(())
        })),
    ]
}

/// The argument that names a choice of a gallery: `Green - Yellow - Red` is `green-yellow-red`.
fn choice(name: &str) -> String {
    name.to_lowercase().replace(" - ", "-").replace(' ', "-")
}

/// A number, or the text of one as a person types it.
pub(super) fn number(args: &Value) -> Option<f64> {
    match args {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

fn font_name(args: &Value) -> Result<CellFormatting, String> {
    let name = args.as_str().map(str::trim).unwrap_or_default();
    if name.is_empty() || name.chars().count() > MAX_FONT_NAME {
        return Err(format!("A font name has 1 to {MAX_FONT_NAME} characters."));
    }
    Ok(CellFormatting { font_name: Some(name.into()), ..Default::default() })
}

fn font_size(args: &Value) -> Result<CellFormatting, String> {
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

pub(super) fn color(args: &Value) -> Result<FormatColor, String> {
    let text = args.as_str().unwrap_or_default();
    if text == "automatic" {
        return Ok(FormatColor::Automatic);
    }
    colors::format_color(text.strip_prefix('#').unwrap_or(text)).filter(|_| text.starts_with(['#', 't']))
        .ok_or_else(|| "Give a color as #RRGGBB, or automatic.".into())
}

fn percent(args: &Value) -> Result<u16, String> {
    let bare = args.as_str().map(|text| Value::from(text.trim().trim_end_matches('%')));
    number(bare.as_ref().unwrap_or(args))
        .filter(|percent| (10. ..=400.).contains(percent) && percent.fract() == 0.)
        .map(|percent| percent as u16)
        .ok_or_else(|| "Zoom must be between 10% and 400%.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!((percent(&json!("75%")), percent(&json!(400))), (Ok(75), Ok(400)));
        assert!(percent(&json!("5%")).is_err() && percent(&json!("Selection")).is_err());
    }

}
