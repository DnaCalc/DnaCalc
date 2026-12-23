//! Formatting commands that take a value or step one: what a menu, a toolbar box or a ribbon group runs.
//! No view has its own. The value travels as the command's argument.

use calc_skin::grid::Sheet;
use calc_skin::{
    CellFormatFacts, CellFormatting, ConditionalLook, ConditionalTest, BarFill, COLOR_SCALES, DATA_BARS, ScaleValue, FormatColor, HorizontalAlignment, ICON_SETS, ModelChange,
    NewConditionalRule, Operation, TextOrientation, UnderlineStyle, VerticalAlignment,
};
use dna_kit::commands::{Args, StateBinding};
use dna_kit::dialogs::{colors, format_cells};
use dna_kit::dialogs::number_format::{self, Choices};
use dna_kit::{Live, Session, ViewCommand};
use serde_json::{Value, json};

use super::{change_cell_format, format_batch, model_batch, selected_areas};

/// The most decimals Format Cells offers.
const MAX_DECIMALS: usize = 30;
/// Windows' limit on a font's name, which Excel's Font box keeps.
const MAX_FONT_NAME: usize = 31;
/// The sizes of the Font Size box. Increase and Decrease Font Size go from one to the next.
const FONT_SIZES: [f64; 16] = [8., 9., 10., 11., 12., 14., 16., 18., 20., 22., 24., 26., 28., 36., 48., 72.];
const LARGEST_FONT: f64 = 409.;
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
    // A step from what the cells have now.
    let step = |id, label: &'static str, next: fn(&CellFormatting, &CellFormatFacts) -> Option<CellFormatting>| {
        edits(ViewCommand::new(view, id, label, &[], move |_| change_cell_format(session, label, next)))
    };
    // The host steps each cell from its own level.
    let indent = |id, label: &'static str, more| {
        edits(ViewCommand::new(view, id, label, &[], move |_| {
            let areas = selected_areas(session);
            let stamp = session.stamp().filter(|_| !areas.is_empty()).ok_or("Select worksheet cells to format.")?;
            session.submit(model_batch(stamp, label, ModelChange::StepIndent { areas, more }));
            Ok(())
        }))
    };
    let align = |id, label, to: HorizontalAlignment| {
        edits(ViewCommand::new(view, id, label, &[], move |_| {
            change_cell_format(session, label, move |now, _| Some(aligned(now, to)))
        }))
        .state(StateBinding::Horizontal(to))
    };
    let vertical = |id, label, to: VerticalAlignment| {
        edits(ViewCommand::new(view, id, label, &[], move |_| {
            change_cell_format(session, label, move |now, _| {
                // A second press gives the cells Excel's default again.
                let to = if now.vertical == Some(to) { VerticalAlignment::Bottom } else { to };
                Some(CellFormatting { vertical: Some(to), ..Default::default() })
            })
        }))
        .state(StateBinding::Vertical(to))
    };
    let turn = |id, label, to: TextOrientation| {
        edits(ViewCommand::new(view, id, label, &[], move |_| {
            change_cell_format(session, label, move |now, _| {
                let to = if now.orientation == Some(to) { TextOrientation::Degrees(0) } else { to };
                Some(CellFormatting { orientation: Some(to), ..Default::default() })
            })
        }))
        .state(StateBinding::Orientation(to))
    };
    let code = |id, label: &'static str, code: &'static str| {
        edits(ViewCommand::new(view, id, label, &[], move |_| {
            let areas = selected_areas(session);
            let stamp = session.stamp().filter(|_| !areas.is_empty()).ok_or("Select worksheet cells to format.")?;
            let format = CellFormatting { number_format: Some(code.into()), ..Default::default() };
            session.submit(format_batch(stamp, label, areas, format));
            Ok(())
        }))
        .state(StateBinding::NumberFormat(Some(code.into())))
    };
    vec![
        typed("grid.font-name", "Font", json!({ "type": "string" }), font_name).state(StateBinding::FontName),
        typed("grid.font-size", "Font Size", json!({ "type": ["string", "number"] }), font_size)
            .state(StateBinding::FontSize),
        step("grid.increase-font-size", "Increase Font Size", |_, facts| stepped_size(facts, true)),
        step("grid.decrease-font-size", "Decrease Font Size", |_, facts| stepped_size(facts, false)),
        step("grid.double-underline", "Double Underline", |now, _| {
            let on = now.underline? == UnderlineStyle::Double;
            Some(CellFormatting { underline: Some(if on { UnderlineStyle::None } else { UnderlineStyle::Double }), ..Default::default() })
        }),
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
        step("grid.lock-cell", "Lock Cell", |now, _| {
            Some(CellFormatting { locked: Some(!now.locked?), ..Default::default() })
        })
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
        indent("grid.increase-indent", "Increase Indent", true),
        indent("grid.decrease-indent", "Decrease Indent", false),
        step("grid.increase-decimal", "Increase Decimal", |_, facts| decimals(facts, true)),
        step("grid.decrease-decimal", "Decrease Decimal", |_, facts| decimals(facts, false)),
        code("grid.currency-style", "Currency Style", number_format::CURRENCY_STYLE),
        code("grid.comma-style", "Comma Style", number_format::COMMA_STYLE),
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
    let next = stepped(code, &facts.sample_text, more);
    Some(CellFormatting { number_format: (next != code).then_some(next), ..Default::default() })
}

/// A format code with one decimal more or less. `shown` is what General shows of the active cell, from which
/// General counts. A code with no decimals of its own (a date, a fraction, text) stays as it is.
fn stepped(code: &str, shown: &str, more: bool) -> String {
    let fixed = |places: usize| match places {
        0 => "0".to_owned(),
        _ => format!("0.{}", "0".repeat(places)),
    };
    if code.eq_ignore_ascii_case("General") {
        let places = shown
            .split(['E', 'e'])
            .next()
            .and_then(|digits| digits.rsplit_once(['.', ',']))
            .map_or(0, |(_, after)| after.chars().take_while(char::is_ascii_digit).count());
        return fixed(if more { (places + 1).min(MAX_DECIMALS) } else { places.saturating_sub(1) });
    }
    let mut known = Choices::of(code);
    if known.kind.is_none() && known.code().as_deref() == Some(code) && code != "@" {
        known.decimals = if more { (known.decimals + 1).min(MAX_DECIMALS as u8) } else { known.decimals.saturating_sub(1) };
        return known.code().expect("only its decimals changed");
    }
    sections(code).into_iter().map(|section| step_section(section, more)).collect::<Vec<_>>().join(";")
}

/// The characters of a code that are not literal text, spacing or a bracketed condition.
fn active(code: &str) -> Vec<(usize, char)> {
    let mut found = Vec::new();
    let mut letters = code.char_indices();
    while let Some((at, letter)) = letters.next() {
        match letter {
            '"' => drop(letters.by_ref().find(|(_, each)| *each == '"')),
            '[' => drop(letters.by_ref().find(|(_, each)| *each == ']')),
            '\\' | '_' | '*' => drop(letters.next()),
            _ => found.push((at, letter)),
        }
    }
    found
}

fn sections(code: &str) -> Vec<&str> {
    let mut from = 0;
    let mut parts = Vec::new();
    for (at, _) in active(code).into_iter().filter(|(_, letter)| *letter == ';') {
        parts.push(&code[from..at]);
        from = at + 1;
    }
    parts.push(&code[from..]);
    parts
}

fn step_section(section: &str, more: bool) -> String {
    let live = active(section);
    let digit = |letter: &char| matches!(letter, '0' | '#' | '?');
    let mantissa: Vec<(usize, char)> = live.iter().copied().take_while(|(_, letter)| !matches!(letter, 'E' | 'e')).collect();
    let dated = live.iter().any(|(_, letter)| matches!(letter.to_ascii_lowercase(), 'y' | 'm' | 'd' | 'h' | 's' | '/' | '@'));
    let Some(&(last, pad)) = mantissa.iter().rfind(|(_, letter)| digit(letter)).filter(|_| !dated) else {
        return section.to_owned();
    };
    let point = mantissa.iter().find(|(_, letter)| *letter == '.').map(|(at, _)| *at);
    let places = point.map_or(0, |point| mantissa.iter().filter(|(at, letter)| *at > point && digit(letter)).count());
    // The dash of an accounting zero stands as far from the edge as the decimals beside it.
    let padding = mantissa.iter().all(|(_, letter)| *letter == '?');
    let mut text = section.to_owned();
    match (more, point) {
        (true, _) if padding => text.insert(last + 1, '?'),
        (false, _) if padding => drop(text.remove(last)),
        (true, _) if places >= MAX_DECIMALS => {}
        (true, Some(point)) if last > point => text.insert(last + 1, pad),
        (true, Some(point)) => text.insert(point + 1, '0'),
        (true, None) => text.insert_str(last + 1, ".0"),
        (false, Some(point)) if places > 0 => {
            text.remove(last);
            if places == 1 {
                text.remove(point);
            }
        }
        (false, _) => {}
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_ellhu__decimals_step_in_every_section_that_has_them() {
        for (code, more, less) in [
            ("0", "0.0", "0"),
            ("#,##0.00", "#,##0.000", "#,##0.0"),
            ("0.0%", "0.00%", "0%"),
            ("0.00E+00", "0.000E+00", "0.0E+00"),
            ("$#,##0.00_);($#,##0.00)", "$#,##0.000_);($#,##0.000)", "$#,##0.0_);($#,##0.0)"),
            (number_format::COMMA_STYLE,
                r#"_(* #,##0.000_);_(* (#,##0.000);_(* "-"???_);_(@_)"#,
                r#"_(* #,##0.0_);_(* (#,##0.0);_(* "-"?_);_(@_)"#),
            // As a file writes it, and with text and a condition around the digits.
            (r#"_(* \(#,##0.00\);_(* "-"??_)"#, r#"_(* \(#,##0.000\);_(* "-"???_)"#, r#"_(* \(#,##0.0\);_(* "-"?_)"#),
            (r#"[<0.5]"0.0; "0.0" kg";#"#, r#"[<0.5]"0.0; "0.00" kg";#.0"#, r#"[<0.5]"0.0; "0" kg";#"#),
            ("d-mmm-yy", "d-mmm-yy", "d-mmm-yy"),
            ("0.0;[Red]-0.00;0", "0.00;[Red]-0.000;0.0", "0;[Red]-0.0;0"),
            ("mm:ss.0", "mm:ss.0", "mm:ss.0"),
            ("# ?/?", "# ?/?", "# ?/?"),
            ("@", "@", "@"),
        ] {
            assert_eq!(stepped(code, "", true), more, "{code}");
            assert_eq!(stepped(code, "", false), less, "{code}");
        }
        for (shown, more, less) in [("12.345", "0.0000", "0.00"), ("5", "0.0", "0"), ("", "0.0", "0"), ("1.5E+20", "0.00", "0")] {
            assert_eq!((stepped("General", shown, true).as_str(), stepped("General", shown, false).as_str()), (more, less));
        }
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
