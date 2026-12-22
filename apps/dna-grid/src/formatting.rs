//! Formatting commands that take a value or step one: what a menu, a toolbar box or a ribbon group runs.
//! No view has its own. The value travels as the command's argument.

use calc_skin::grid::Sheet;
use calc_skin::{CellFormatFacts, CellFormatting, FormatColor, HorizontalAlignment, Operation};
use dna_kit::commands::{Args, StateBinding};
use dna_kit::dialogs::number_format::{self, Choices};
use dna_kit::{Session, ViewCommand};
use serde_json::{Value, json};

use super::{change_cell_format, format_batch, selected_areas};

/// The most decimals Format Cells offers.
const MAX_DECIMALS: usize = 30;
const MAX_INDENT: u16 = 250;
/// Windows' limit on a font's name, which Excel's Font box keeps.
const MAX_FONT_NAME: usize = 31;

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
    // A step from what the cells have now.
    let step = |id, label: &'static str, next: fn(&CellFormatting, &CellFormatFacts) -> Option<CellFormatting>| {
        edits(ViewCommand::new(view, id, label, &[], move |_| change_cell_format(session, label, next)))
    };
    let align = |id, label, to: HorizontalAlignment| {
        edits(ViewCommand::new(view, id, label, &[], move |_| {
            change_cell_format(session, label, move |now, _| Some(aligned(now, to)))
        }))
        .state(StateBinding::Horizontal(to))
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
        typed("grid.font-color", "Font Color", json!({ "type": "string" }), |args| {
            Ok(CellFormatting { font_color: Some(color(args)?), ..Default::default() })
        }),
        typed("grid.fill-color", "Fill Color", json!({ "type": "string" }), |args| {
            Ok(CellFormatting { fill_color: Some(color(args)?), ..Default::default() })
        }),
        align("grid.align-left", "Align Left", HorizontalAlignment::Left),
        align("grid.align-center", "Center", HorizontalAlignment::Center),
        align("grid.align-right", "Align Right", HorizontalAlignment::Right),
        step("grid.increase-indent", "Increase Indent", |now, _| indented(now, true)),
        step("grid.decrease-indent", "Decrease Indent", |now, _| indented(now, false)),
        step("grid.increase-decimal", "Increase Decimal", |now, facts| decimals(now, facts, true)),
        step("grid.decrease-decimal", "Decrease Decimal", |now, facts| decimals(now, facts, false)),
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
    ]
}

/// A number, or the text of one as a person types it.
fn number(args: &Value) -> Option<f64> {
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

fn color(args: &Value) -> Result<FormatColor, String> {
    let text = args.as_str().unwrap_or_default();
    if text == "automatic" {
        return Ok(FormatColor::Automatic);
    }
    text.strip_prefix('#')
        .filter(|hex| hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .and_then(|hex| u32::from_str_radix(hex, 16).ok())
        .map(|rgb| FormatColor::Rgb([(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8]))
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

fn indented(now: &CellFormatting, more: bool) -> Option<CellFormatting> {
    use HorizontalAlignment::{Distributed, Left, Right};
    let (horizontal, indent) = (now.horizontal?, now.indent?);
    let next = if more { (indent + 1).min(MAX_INDENT) } else { indent.saturating_sub(1) };
    // Only these three have an indent. More of it makes any other Left; less of it leaves it alone.
    let horizontal = match horizontal {
        Left | Right | Distributed => horizontal,
        _ if more => Left,
        other => other,
    };
    Some(CellFormatting { horizontal: Some(horizontal), indent: Some(next), ..Default::default() })
}

fn decimals(now: &CellFormatting, facts: &CellFormatFacts, more: bool) -> Option<CellFormatting> {
    let code = stepped(now.number_format.as_deref()?, &facts.sample_text, more);
    Some(CellFormatting { number_format: Some(code), ..Default::default() })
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
    fn dc_ellhu__alignment_and_indent_step_from_what_the_cells_have() {
        use HorizontalAlignment::{Center, General, Left, Right};
        let now = |horizontal, indent| CellFormatting { horizontal: Some(horizontal), indent: Some(indent), ..Default::default() };
        let is = |format: Option<CellFormatting>| format.map(|format| (format.horizontal.unwrap(), format.indent));
        assert_eq!(is(Some(aligned(&now(General, 0), Left))), Some((Left, None)));
        assert_eq!(is(Some(aligned(&now(Left, 2), Left))), Some((General, Some(0))));
        assert_eq!(is(Some(aligned(&now(Left, 2), Center))), Some((Center, Some(0))));
        assert_eq!(is(indented(&now(General, 0), true)), Some((Left, Some(1))));
        assert_eq!(is(indented(&now(Right, 1), true)), Some((Right, Some(2))));
        assert_eq!(is(indented(&now(Center, 0), false)), Some((Center, Some(0))));
        assert_eq!(is(indented(&now(Left, MAX_INDENT), true)), Some((Left, Some(MAX_INDENT))));
        assert_eq!(indented(&CellFormatting::default(), true), None);
    }
}
