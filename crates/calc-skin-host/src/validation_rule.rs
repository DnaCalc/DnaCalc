//! The whole Data Validation rule of a selection: what the three-tab dialog reads and commits.

use crate::{invalid, query::checked_sheet, unavailable};
use calc_doc_model::Validation;
use calc_host::value::{GridArea, SheetId};
use calc_host::{CellEdit, HostState};
use calc_skin::grid::Sheet;
use calc_skin::{Refusal, ValidationAlert, ValidationAllow, ValidationOperator, ValidationRule};

const OWNER: &str = "dc-s2xup";

const ALLOW: [(ValidationAllow, &str); 8] = [
    (ValidationAllow::AnyValue, "none"),
    (ValidationAllow::WholeNumber, "whole"),
    (ValidationAllow::Decimal, "decimal"),
    (ValidationAllow::List, "list"),
    (ValidationAllow::Date, "date"),
    (ValidationAllow::Time, "time"),
    (ValidationAllow::TextLength, "textLength"),
    (ValidationAllow::Custom, "custom"),
];

const OPERATOR: [(ValidationOperator, &str); 8] = [
    (ValidationOperator::Between, "between"),
    (ValidationOperator::NotBetween, "notBetween"),
    (ValidationOperator::EqualTo, "equal"),
    (ValidationOperator::NotEqualTo, "notEqual"),
    (ValidationOperator::GreaterThan, "greaterThan"),
    (ValidationOperator::LessThan, "lessThan"),
    (ValidationOperator::GreaterThanOrEqualTo, "greaterThanOrEqual"),
    (ValidationOperator::LessThanOrEqualTo, "lessThanOrEqual"),
];

const ALERT: [(ValidationAlert, &str); 3] = [
    (ValidationAlert::Stop, "stop"),
    (ValidationAlert::Warning, "warning"),
    (ValidationAlert::Information, "information"),
];

fn bounds(area: GridArea) -> (u32, u32, u32, u32) {
    (area.first().row(), area.first().column(), area.last().row(), area.last().column())
}

/// The rule that covers exactly the selection, or none. A rule the selection only partly
/// covers, or shares with other cells, is not edited here.
fn covering(host: &HostState, selected: GridArea, mut work: impl FnMut() -> Result<(), Refusal>) -> Result<Option<usize>, Refusal> {
    let sheet = checked_sheet(host, Sheet::of(selected.sheet()))?;
    let scope @ (top, left, bottom, right) = bounds(selected);
    let mut found = None;
    for (index, rule) in host.model().definitions().validations(sheet).iter().enumerate() {
        for &(rule_top, rule_left, rule_bottom, rule_right) in &rule.areas {
            work()?;
            if rule_bottom < top || bottom < rule_top || rule_right < left || right < rule_left {
                continue;
            }
            if rule.areas.as_slice() != [scope] || found.is_some() {
                return Err(unavailable(OWNER, "Changing mixed or partially selected validation rules"));
            }
            found = Some(index);
        }
    }
    Ok(found)
}

/// A formula of the file as its box shows it: a quoted list without its quotes, a number as it
/// is, anything else as a formula.
fn boxed(formula: Option<&str>, list: bool) -> String {
    let Some(formula) = formula.map(str::trim).filter(|text| !text.is_empty()) else {
        return String::new();
    };
    if list
        && let Some(inner) = formula.strip_prefix('"').and_then(|rest| rest.strip_suffix('"'))
    {
        return inner.replace("\"\"", "\"");
    }
    if formula.parse::<f64>().is_ok() { formula.to_owned() } else { calc_host::validation_formula_shown(formula) }
}

/// What a box holds as the file's formula.
fn filed(host: &HostState, sheet: SheetId, text: &str, list: bool, what: &str) -> Result<Option<String>, Refusal> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    if text.encode_utf16().count() > 255 {
        return Err(invalid(format!("{what} takes at most 255 characters.")));
    }
    if let Some(formula) = text.strip_prefix('=') {
        return Ok(Some(host.validation_formula_filed(sheet, formula)));
    }
    if list {
        return Ok(Some(format!("\"{}\"", text.replace('"', "\"\""))));
    }
    if text.parse::<f64>().is_err() {
        return Err(unavailable(OWNER, "Data Validation limits typed as dates, times or text"));
    }
    Ok(Some(text.to_owned()))
}

pub(crate) fn facts(
    host: &HostState,
    selected: GridArea,
    work: impl FnMut() -> Result<(), Refusal>,
) -> Result<ValidationRule, Refusal> {
    let Some(index) = covering(host, selected, work)? else {
        return Ok(ValidationRule::default());
    };
    let rule = &host.model().definitions().validations(selected.sheet())[index];
    let allow = ALLOW.iter().find(|(_, name)| *name == rule.kind).map(|(allow, _)| *allow)
        .ok_or_else(|| unavailable(OWNER, "Editing this data validation rule"))?;
    let operator = OPERATOR.iter().find(|(_, name)| *name == rule.operator).map_or(ValidationOperator::Between, |(operator, _)| *operator);
    let list = allow == ValidationAllow::List;
    Ok(ValidationRule {
        allow,
        operator,
        first: boxed(rule.formula1.as_deref(), list),
        second: boxed(rule.formula2.as_deref(), false),
        ignore_blank: rule.allow_blank,
        in_cell_dropdown: rule.in_cell_dropdown,
        show_input_message: rule.show_input,
        input_title: rule.prompt_title.clone().unwrap_or_default(),
        input_message: rule.prompt.clone().unwrap_or_default(),
        show_error_alert: rule.show_error,
        error_style: ALERT.iter().find(|(_, name)| *name == rule.error_style).map_or(ValidationAlert::Stop, |(alert, _)| *alert),
        error_title: rule.error_title.clone().unwrap_or_default(),
        error_message: rule.error.clone().unwrap_or_default(),
    })
}

/// The edit that makes `rule` the selection's rule. A rule that allows any value and carries no
/// message removes the selection's rule, as Clear All followed by OK does.
pub(crate) fn prepare(host: &HostState, selected: GridArea, rule: &ValidationRule) -> Result<Option<CellEdit>, Refusal> {
    let sheet = selected.sheet();
    if host.sheet_contents_protected(sheet) {
        return Err(unavailable(OWNER, "Data Validation on a protected worksheet"));
    }
    let index = covering(host, selected, || Ok(()))?;
    if facts(host, selected, || Ok(()))? == *rule {
        return Ok(None);
    }
    for (text, most, what) in [
        (&rule.input_title, 32, "The input message title"),
        (&rule.error_title, 32, "The error alert title"),
        (&rule.input_message, 255, "The input message"),
        (&rule.error_message, 225, "The error message"),
    ] {
        if text.encode_utf16().count() > most {
            return Err(invalid(format!("{what} takes at most {most} characters.")));
        }
    }
    let list = rule.allow == ValidationAllow::List;
    let two = rule.operator.takes_two()
        && !matches!(rule.allow, ValidationAllow::AnyValue | ValidationAllow::List | ValidationAllow::Custom);
    let formula1 = if rule.allow == ValidationAllow::AnyValue { None } else { filed(host, sheet, &rule.first, list, "The first box")? };
    let formula2 = if two { filed(host, sheet, &rule.second, false, "The second box")? } else { None };
    match rule.allow {
        ValidationAllow::AnyValue => {}
        ValidationAllow::List if formula1.is_none() => return Err(invalid("You must enter a Source.")),
        ValidationAllow::Custom if formula1.is_none() => return Err(invalid("You must enter a Formula.")),
        _ if two && (formula1.is_none() || formula2.is_none()) => {
            return Err(invalid("You must enter both a Maximum and Minimum."));
        }
        _ if formula1.is_none() => return Err(invalid("You must enter a Value.")),
        _ => {}
    }
    let compares = !matches!(rule.allow, ValidationAllow::AnyValue | ValidationAllow::List | ValidationAllow::Custom);
    if compares && [&formula1, &formula2].into_iter().flatten().any(|formula| host.names_several_cells(formula)) {
        return Err(invalid("A reference here must be to one cell. Use a function to get one value from several cells."));
    }
    let text = |value: &str| (!value.is_empty()).then(|| value.to_owned());
    let kind = ALLOW.iter().find(|(allow, _)| *allow == rule.allow).map(|(_, name)| *name).unwrap_or("none");
    let operator = OPERATOR.iter().find(|(operator, _)| *operator == rule.operator).map(|(_, name)| *name).unwrap_or("between");
    let style = ALERT.iter().find(|(alert, _)| *alert == rule.error_style).map(|(_, name)| *name).unwrap_or("stop");
    let mut rules = host.model().definitions().validations(sheet).to_vec();
    let blank = rule.allow == ValidationAllow::AnyValue
        && rule.input_title.is_empty()
        && rule.input_message.is_empty()
        && rule.error_title.is_empty()
        && rule.error_message.is_empty();
    if blank {
        match index {
            Some(index) => {
                rules.remove(index);
            }
            None => return Ok(None),
        }
        return Ok(Some(CellEdit::Validations { sheet, rules }));
    }
    let base = index.map(|index| rules[index].clone());
    let next = Validation {
        // A rule the file gave keeps its source fragment; its edited fields are written over it.
        authored_copy: base.as_ref().is_some_and(|rule| rule.authored_copy),
        source: base.as_ref().and_then(|rule| rule.source.clone()),
        areas: vec![bounds(selected)],
        kind: kind.into(),
        operator: operator.into(),
        allow_blank: rule.ignore_blank,
        show_input: rule.show_input_message,
        show_error: rule.show_error_alert,
        in_cell_dropdown: rule.in_cell_dropdown,
        error_style: style.into(),
        error_title: text(&rule.error_title),
        error: text(&rule.error_message),
        prompt_title: text(&rule.input_title),
        prompt: text(&rule.input_message),
        ime_mode: base.as_ref().and_then(|rule| rule.ime_mode.clone()),
        formula1,
        formula2,
    };
    if base.as_ref().is_some_and(|rule| !calc_host::validation_editable(rule)) {
        return Err(unavailable(OWNER, "Editing this data validation rule"));
    }
    match index {
        Some(index) => rules[index] = next,
        None => rules.push(next),
    }
    Ok(Some(CellEdit::Validations { sheet, rules }))
}
