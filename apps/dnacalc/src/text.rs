//! `dnacalc text`: a workbook as lines of text, which `git diff` compares (dc-oknmw.2).
//!
//! It shows what the file holds: nothing is calculated and no macro runs, so the same file always gives the same lines.

use crate::session::{self, a1, provenance};
use crate::{Cli, Failure, fail};
use calc_host::SheetVisibility;
use calc_host::value::{CalcValue, CoreValue};
use serde_json::{Value, json};

pub(crate) fn lines(cli: &Cli) -> Result<(Value, u8), Failure> {
    if !cli.positional.is_empty() {
        return Err(fail(crate::USAGE));
    }
    let session = session::open_session(cli)?;
    let host = session.host();
    let name = |id| host.sheets().iter().find(|sheet| sheet.id() == id).map(|sheet| sheet.name().text().to_string_lossy());
    let mut lines = Vec::new();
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
        for cell in session::project(&session, host.input_cells(sheet.id())) {
            let formula = match cell.input() {
                Some(calc_host::CellInput::Formula(formula)) => Some(formula.text().to_string_lossy()),
                _ => None,
            };
            let value = provenance(cell.value()).1.map(|value| shown(&value)).unwrap_or_default();
            let at = a1(&session, cell.at());
            match formula {
                Some(formula) => lines.push(format!("{at} ={}\t{value}", one_line(&formula))),
                None if !value.is_empty() => lines.push(format!("{at} {value}")),
                None => {}
            }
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

/// Line breaks and tabs would break the one line of a cell.
fn one_line(text: &str) -> String {
    text.replace('\r', "").replace('\n', "\\n").replace('\t', "\\t")
}

/// Text stands in quotes, so that the text 12 is not the number 12.
fn shown(value: &CalcValue) -> String {
    match value.core() {
        CoreValue::Number(number) => number.to_string(),
        CoreValue::Text(text) => format!("\"{}\"", one_line(&text.to_string_lossy())),
        CoreValue::Logical(logical) => if *logical { "TRUE" } else { "FALSE" }.to_owned(),
        CoreValue::Error(code) => code.excel_spelling().to_owned(),
        _ => String::new(),
    }
}
