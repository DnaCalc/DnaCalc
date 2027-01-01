//! What reads the cells beside formulas: a data bar, a chart and a validation list show what the cells show, out of
//! date or not. The same is asked of a twin, a new workbook that holds the shown values as constants.

use super::always::Found;
use super::case::{Case, Sheet};
use super::run::{State, Way, start};
use crate::scenario::{At, DnaSheet, Drive, cell_name, key_at, send, sheet_id};
use calc_doc_model::{ConditionalRuleSource, Validation};
use calc_host::value::GridArea;
use calc_host::{CellEdit, HostSession, SkinIntent, WorkbookCommand};
use serde_json::{Value, json};

/// The rows of a column that a display reads, and the cell with the list, out of the way of every case.
const ROWS: u32 = 8;
const LIST: At = (70, 20);

const BAR: &str = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><conditionalFormatting sqref="A1"><cfRule type="dataBar" priority="1"><dataBar><cfvo type="min"/><cfvo type="max"/><color rgb="FF637BC6"/></dataBar></cfRule></conditionalFormatting></worksheet>"#;

/// The shown values of a column's first cells as constants, or `None` where a constant cannot say one, or fewer than
/// two are numbers.
fn constants(sheet: &DnaSheet, column: u32) -> Option<Vec<(At, Value)>> {
    let mut out = Vec::new();
    let mut numbers = 0;
    for row in 1..=ROWS {
        let Some(shown) = (sheet.cells.get(&(row, column))).and_then(|cell| cell.value.as_deref())
        else {
            continue;
        };
        let (class, rest) = shown.split_once(':')?;
        let value = match class {
            "n" => {
                // A subnormal number is entered as 0, and JSON has no number for a result past the largest one.
                let number = f64::from_bits(u64::from_str_radix(rest, 16).ok()?);
                if number != 0.0 && !number.is_normal() {
                    return None;
                }
                numbers += 1;
                json!(number)
            }
            "b" => json!(rest == "1"),
            "s" if rest.starts_with(|c: char| c.is_ascii_alphabetic()) => json!(rest),
            _ => return None,
        };
        out.push(((row, column), value));
    }
    (numbers > 1).then_some(out)
}

/// What the displays show for the column: the length of each bar, the points of the chart, the list.
#[derive(Debug, PartialEq)]
struct Shown {
    bars: Vec<Option<f64>>,
    points: Vec<Option<f64>>,
    list: Vec<Option<f64>>,
}

/// Puts the displays on the column and reads them. `None` when one is refused.
fn shown(session: &mut HostSession, sheet: &str, column: u32) -> Option<Shown> {
    let id = sheet_id(session.host(), sheet).ok()?;
    let area = GridArea::new(
        key_at(id, (1, column)).ok()?,
        key_at(id, (ROWS, column)).ok()?,
    )
    .ok()?;
    let mut drive = Drive::default();
    let rule = ConditionalRuleSource {
        serial: Default::default(),
        source: BAR.as_bytes().into(),
        areas: vec![area],
        priority: 1,
        stop: false,
        formulas: Vec::new(),
        threshold_formulas: Vec::new(),
        authored: true,
    };
    let list = Validation {
        authored_copy: false,
        source: None,
        areas: vec![(LIST.0, LIST.1, LIST.0, LIST.1)],
        kind: "list".to_owned(),
        operator: "between".to_owned(),
        allow_blank: true,
        show_input: true,
        show_error: true,
        in_cell_dropdown: true,
        error_style: "stop".to_owned(),
        error_title: None,
        ime_mode: None,
        error: None,
        prompt_title: None,
        prompt: None,
        formula1: Some({
            let name = cell_name((1, column));
            let letters = name.trim_end_matches('1');
            format!("${letters}$1:${letters}${ROWS}")
        }),
        formula2: None,
    };
    let edits = vec![
        CellEdit::ConditionalRules {
            sheet: id,
            rules: vec![rule],
        },
        CellEdit::Validations {
            sheet: id,
            rules: vec![list],
        },
    ];
    send(session, SkinIntent::Edit { edits }, &mut drive).ok()?;
    let chart = WorkbookCommand::ChartCreate {
        revision: session.host().revision().get(),
        area,
        kind: "column".into(),
        rows: false,
        headers: false,
        categories: false,
    };
    send(session, SkinIntent::Command(chart), &mut drive).ok()?;
    let host = session.host();
    let rules = host.conditional_formats(id);
    let bars = (1..=ROWS)
        .map(|row| {
            let look = rules.look(host, key_at(id, (row, column)).ok()?)?;
            Some(look.bar?.fraction)
        })
        .collect();
    let (charts, _) = host.charts(id);
    let points = charts.last()?.plots.first()?.series.first()?.values.clone();
    let list = (host.validation_list(key_at(id, LIST).ok()?)?.iter())
        .map(|value| value.as_number())
        .collect();
    Some(Shown { bars, points, list })
}

/// The first display of `session`, whose cells are in `state`, that shows other values than the cells do. The number
/// of columns compared comes first.
pub(crate) fn astray(
    session: &mut HostSession,
    state: &State,
) -> Result<(usize, Option<Found>), String> {
    let mut judged = 0;
    for (index, sheet) in state.book.sheets.iter().enumerate() {
        // A chart leaves out hidden rows.
        if state.facts.hidden.iter().any(|hidden| hidden.0 == index) {
            continue;
        }
        let Some((column, cells)) =
            (1..=10).find_map(|column| Some((column, constants(sheet, column)?)))
        else {
            continue;
        };
        let twin = Case {
            sheets: vec![Sheet {
                name: sheet.name.clone(),
                cells: cells.into_iter().collect(),
                ..Sheet::default()
            }],
            ..Case::default()
        };
        let mut twin = start(&twin, Way::default())?.session;
        let (Some(one), Some(other)) = (
            shown(session, &sheet.name, column),
            shown(&mut twin, &sheet.name, column),
        ) else {
            continue;
        };
        judged += 1;
        // A length that is no number is as wrong in the twin.
        if let Some(row) = (one.bars.iter()).position(|bar| bar.is_some_and(f64::is_nan)) {
            let detail = format!("{}, column {column}, row {}", sheet.name, row + 1);
            return Ok((
                judged,
                Some(("a data bar has no length".to_owned(), detail)),
            ));
        }
        let what = if one.bars != other.bars {
            "a data bar"
        } else if one.points != other.points {
            "a chart"
        } else if one.list != other.list {
            "a validation list"
        } else {
            continue;
        };
        let detail = format!(
            "{}, column {column}: {one:?}, and over the shown values {other:?}",
            sheet.name
        );
        return Ok((
            judged,
            Some((format!("{what} shows other values than the cells"), detail)),
        ));
    }
    Ok((judged, None))
}

#[cfg(test)]
mod tests {
    use super::super::properties::{Property, check};
    use super::*;

    /// A constant can be no subnormal number, which is entered as 0, and no number past the largest one. A column with such a
    /// value is left out, and its neighbour with ordinary numbers is compared.
    #[test]
    fn a_value_that_no_constant_can_be_is_not_compared() {
        for (formula, compared) in [
            ("=ROUND(7E+307*2,-308)", 1),
            ("=ROUND(8E+307*2,-308)", 0),
            ("=1.5*2^-1021-2^-1021", 1),
            ("=1.5*2^-1022-2^-1022", 0),
            ("=2^-1022-1.5*2^-1022", 0),
        ] {
            let case = json!({"workbook": {"sheets": [{"name": "Grid", "cells": {"A1": formula, "A2": 0}}]}, "steps": []});
            let checked = check(&Case::read(&case).expect("a case"), &[Property::Displays]);
            let failures: Vec<_> = checked.failures.iter().map(|failure| &failure.detail).collect();
            assert_eq!((failures, checked.compared), (vec![], compared), "{formula}");
        }
        let case = json!({"workbook": {"sheets": [{"name": "Grid", "cells": {
            "A1": "=1.5*2^-1022-2^-1022", "A2": 0, "B1": 3, "B2": 4}}]}, "steps": []});
        assert_eq!(check(&Case::read(&case).expect("a case"), &[Property::Displays]).compared, 1);
    }
}
