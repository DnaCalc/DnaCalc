//! `dnacalc text`: a workbook as lines of text, which `git diff` compares (dc-oknmw.2).
//!
//! It shows what the file holds: nothing is calculated and no macro runs, so the same file always gives the same lines.

use crate::session::{self, a1, provenance};
use crate::{Cli, Failure, fail};
use calc_host::value::{CalcValue, CellKey, CoreValue, GridArea, SheetId};
use calc_host::{ArrayKind, Axis, FilterCriteria, HostSession, HostState, SheetVisibility, Validation};
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub(crate) fn lines(cli: &Cli) -> Result<(Value, u8), Failure> {
    if !cli.positional.is_empty() {
        return Err(fail(crate::USAGE));
    }
    let session = session::open_session(cli)?;
    let host = session.host();
    let name = |id| host.sheets().iter().find(|sheet| sheet.id() == id).map(|sheet| sheet.name().text().to_string_lossy());
    let definitions = host.model().definitions();
    let mut lines = Vec::new();
    if host.declared_date1904() {
        lines.push("dates count from 1904".to_owned());
    }
    for defined in host.defined_names() {
        let scope = match &defined.scope {
            calc_host::value::NameScope::Workbook => String::new(),
            calc_host::value::NameScope::Sheet(id) => format!("{}!", session::quote_sheet(&name(*id).unwrap_or_default())),
        };
        lines.push(format!("name {scope}{} ={}", defined.name, one_line(&defined.formula)));
    }
    for sheet in host.sheets() {
        let hidden = if sheet.visibility() == SheetVisibility::Visible { "" } else { " (hidden)" };
        lines.push(format!("sheet {}{hidden}", sheet.name().text().to_string_lossy()));
        lines.extend(hidden_bands(&session, sheet.id()));
        let filters = definitions.auto_filter(sheet.id()).into_iter();
        let of_tables = definitions.tables().iter().filter(|table| table.sheet == sheet.id()).filter_map(|table| table.filter.as_ref());
        for filter in filters.chain(of_tables) {
            lines.push(format!("filter {}", area_text(&session, filter.area)));
            lines.extend(filter.columns.iter().map(|(column, criteria)| format!("  column {} {}", column_letters(*column), filter_text(criteria))));
        }
        for cell in session::project(&session, held_cells(host, sheet.id())) {
            let value = provenance(cell.value()).1.map(|value| shown(&value)).unwrap_or_default();
            let at = a1(&session, cell.at());
            let array = host.model().array_containing(cell.at());
            let anchor = array.map(|array| array.area().first()).filter(|first| *first != cell.at());
            if let Some(anchor) = anchor.filter(|_| cell.input().is_none()) {
                lines.push(format!("{at} (from {}) {value}", local(anchor)));
                continue;
            }
            match host.shown_formula(cell.at()) {
                Some(formula) if array.is_some_and(|array| array.kind() == ArrayKind::Legacy) => {
                    lines.push(format!("{at} {{{}}}\t{value}", one_line(&formula)));
                }
                Some(formula) => lines.push(format!("{at} {}\t{value}", one_line(&formula))),
                None if !value.is_empty() => lines.push(format!("{at} {value}")),
                None => {}
            }
        }
        lines.extend(definitions.validations(sheet.id()).iter().map(|rule| validation_text(&session, sheet.id(), rule)));
        for link in definitions.review_links(sheet.id()) {
            let place = link.location.as_deref().map(|location| format!("#{location}")).unwrap_or_default();
            lines.push(format!("link {} {}", area_text(&session, link.area), one_line(&format!("{}{place}", link.target.as_deref().unwrap_or_default()))));
        }
        for scenario in definitions.scenarios(sheet.id()).into_iter().flat_map(|held| &held.entries) {
            let inputs = scenario.inputs.iter().filter(|input| !input.deleted);
            let inputs: Vec<String> = inputs.map(|input| format!("{}={}", local(input.at), one_line(&input.value.to_string_lossy()))).collect();
            lines.push(format!("scenario {} {}", quoted(&scenario.name), inputs.join(" ")));
        }
    }
    // A locked project keeps its code to itself; the names and cells still compare.
    let modules = calc_host_vba::file_module_sources(host).unwrap_or_else(|error| {
        lines.push(format!("macros not shown: {error}"));
        Vec::new()
    });
    for (module, source) in modules.iter().filter(|(_, source)| !source.trim().is_empty()) {
        lines.push(format!("module {module}"));
        lines.extend(source.lines().map(|line| format!("  {}", line.trim_end())));
    }
    Ok((json!({"command": "text", "book": cli.book, "lines": lines}), 0))
}

pub(crate) fn render(report: &Value) -> String {
    let lines: Vec<&str> = report["lines"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    lines.join("\n")
}

/// The cells with an input, and those that an array formula or a data table filled when the file was saved.
fn held_cells(host: &HostState, sheet: SheetId) -> Vec<CellKey> {
    let definitions = host.model().definitions();
    let arrays = definitions.arrays().map(|array| array.area());
    let areas = arrays.chain(definitions.data_tables().iter().map(|table| table.area()));
    let mut cells: BTreeSet<(u32, u32)> = host.input_cells(sheet).iter().map(|at| (at.row(), at.column())).collect();
    for area in areas.filter(|area| area.first().sheet() == sheet) {
        for row in area.first().row()..=area.last().row() {
            cells.extend((area.first().column()..=area.last().column()).map(|column| (row, column)));
        }
    }
    cells.into_iter().filter_map(|(row, column)| CellKey::new(sheet, row, column).ok()).collect()
}

/// The hidden rows and columns, neighbours together.
fn hidden_bands(session: &HostSession, sheet: SheetId) -> Vec<String> {
    let layouts = session.host().model().definitions().axis_layouts();
    let runs = |axis| {
        let mut runs: Vec<(u32, u32)> = Vec::new();
        for (index, _) in layouts.bands(sheet, axis).filter(|(_, format)| format.hidden()) {
            match runs.last_mut() {
                Some((_, last)) if *last + 1 == index => *last = index,
                _ => runs.push((index, index)),
            }
        }
        runs
    };
    let line = |what: &str, runs: Vec<(u32, u32)>, name: &dyn Fn(u32) -> String| {
        let runs: Vec<String> = runs.into_iter().map(|(first, last)| format!("{}:{}", name(first), name(last))).collect();
        (!runs.is_empty()).then(|| format!("hidden {what} {}", runs.join(" ")))
    };
    let rows = line("rows", runs(Axis::Rows), &|row| row.to_string());
    let others = layouts.rows_hidden_by_default(sheet).then(|| "hidden rows: every row without a height of its own".to_owned());
    rows.into_iter().chain(others).chain(line("columns", runs(Axis::Columns), &column_letters)).collect()
}

fn filter_text(criteria: &FilterCriteria) -> String {
    let texts = |values: &[String], blank: bool| {
        let shown = values.iter().map(|value| quoted(value)).chain(blank.then(|| "blank".to_owned()));
        shown.collect::<Vec<_>>().join(" ")
    };
    match criteria {
        FilterCriteria::Values { values, blank } => texts(values, *blank),
        FilterCriteria::Dates { groups, values, blank } => {
            let dates = groups.iter().map(|group| group.iter().map(u16::to_string).collect::<Vec<_>>().join("-"));
            format!("{} {}", dates.collect::<Vec<_>>().join(" "), texts(values, *blank)).trim_end().to_owned()
        }
        FilterCriteria::Top { top, percent, value } => {
            format!("{} {value}{}", if *top { "top" } else { "bottom" }, if *percent { "%" } else { "" })
        }
        FilterCriteria::Color { cell_color, .. } => if *cell_color { "by cell color" } else { "by font color" }.to_owned(),
        FilterCriteria::Icon { set, index } => format!("by icon {set} {}", index.map_or("none".to_owned(), |index| index.to_string())),
        FilterCriteria::Average { above, .. } => if *above { "above average" } else { "below average" }.to_owned(),
        FilterCriteria::Calendar { period, .. } => period.clone(),
        FilterCriteria::Custom { and, predicates } => {
            let parts = predicates.iter().map(|part| format!("{}{}", part.operator.symbol(), quoted(&part.value)));
            parts.collect::<Vec<_>>().join(if *and { " and " } else { " or " })
        }
    }
}

/// What the rule allows, what happens to another entry, and the message's words.
fn validation_text(session: &HostSession, sheet: SheetId, rule: &Validation) -> String {
    let areas = rule.areas.iter().filter_map(|&(top, left, bottom, right)| {
        GridArea::new(CellKey::new(sheet, top, left).ok()?, CellKey::new(sheet, bottom, right).ok()?).ok()
    });
    let areas: Vec<String> = areas.map(|area| area_text(session, area)).collect();
    let mut line = format!("validation {} {}", areas.join(" "), rule.kind);
    let compares = matches!(rule.kind.as_str(), "whole" | "decimal" | "date" | "time" | "textLength");
    if compares {
        line += &format!(" {}", if rule.operator.is_empty() { "between" } else { &rule.operator });
    }
    let second = rule.formula2.iter().filter(|_| compares && matches!(rule.operator.as_str(), "" | "between" | "notBetween"));
    for formula in rule.formula1.iter().chain(second) {
        line += &format!(" ={}", one_line(formula));
    }
    if !rule.allow_blank {
        line += ", no blank";
    }
    line += match (rule.show_error, rule.error_style.as_str()) {
        (false, _) => ", other entries accepted",
        (true, "warning") => ", other entries after a warning",
        (true, "information") => ", other entries after a message",
        _ => "",
    };
    let words = [("error", &rule.error_title), ("error", &rule.error), ("prompt", &rule.prompt_title), ("prompt", &rule.prompt)];
    for (what, text) in words {
        if let Some(text) = text {
            line += &format!(", {what} {}", quoted(text));
        }
    }
    line
}

fn column_letters(column: u32) -> String {
    let mut letters = Vec::new();
    let mut rest = column;
    while rest > 0 {
        letters.insert(0, char::from(b'A' + ((rest - 1) % 26) as u8));
        rest = (rest - 1) / 26;
    }
    letters.into_iter().collect()
}

fn local(at: CellKey) -> String {
    format!("{}{}", column_letters(at.column()), at.row())
}

fn area_text(session: &HostSession, area: GridArea) -> String {
    let first = a1(session, area.first());
    if area.first() == area.last() { first } else { format!("{first}:{}", local(area.last())) }
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", one_line(text))
}

/// Line breaks and tabs would break the one line of a cell, and other control characters would not be seen. A backslash
/// is doubled, so that no two texts give one line.
fn one_line(text: &str) -> String {
    let mut line = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '\\' => line.push_str("\\\\"),
            '\n' => line.push_str("\\n"),
            '\r' => line.push_str("\\r"),
            '\t' => line.push_str("\\t"),
            other if other.is_control() || matches!(other, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{feff}') => {
                line.push_str(&format!("\\u{{{:x}}}", u32::from(other)));
            }
            other => line.push(other),
        }
    }
    line
}

/// Text stands in quotes, so that the text 12 is not the number 12.
fn shown(value: &CalcValue) -> String {
    match value.core() {
        CoreValue::Number(number) => number.to_string(),
        CoreValue::Text(text) => quoted(&text.to_string_lossy()),
        CoreValue::Logical(logical) => if *logical { "TRUE" } else { "FALSE" }.to_owned(),
        CoreValue::Error(code) => code.excel_spelling().to_owned(),
        _ => String::new(),
    }
}
