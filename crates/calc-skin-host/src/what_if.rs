//! What the What-if view asks: where a calculation begins and ends, what results would show if inputs held other
//! values, and the scenarios with the values they hold.

use crate::query::{self, QueryWork, checked_sheet, source_areas};
use crate::{State, cell};
use calc_doc_model::{CellInput, SheetKind, SheetVisibility};
use calc_host::value::{CalcValue, CellKey, GridArea};
use calc_host::{HostState, Prerequisite};
use calc_skin::grid::{Key, Sheet};
use calc_skin::{Driver, Drivers, MOST_DRIVERS, MOST_TRIALS, RawValue, Refusal, ScenarioCase, ScenarioInfo, SourceRef, TrialAnswer};
use std::cmp::Reverse;
use std::collections::BTreeMap;

/// The cells of a longer range are a list of data, not numbers that a person would try others for.
const LONGEST_RANGE: u64 = 100;

/// How far from a cell its text can stand.
const REACH: u32 = 30;

pub(crate) fn drivers(state: &State, scope: &SourceRef, meter: &mut QueryWork) -> Result<Drivers, Refusal> {
    let areas = source_areas(state, scope)?;
    let held = state.session();
    let host = held.host();
    let model = host.model();
    let definitions = model.definitions();
    let shown = |area: &GridArea| model.sheet_by_id(area.sheet()).is_some_and(|sheet| {
        sheet.kind() == SheetKind::Worksheet && sheet.visibility() == SheetVisibility::Visible
    });
    let names = definitions.name_table();
    let mut named = BTreeMap::new();
    for definition in host.defined_names().iter().filter(|definition| !definition.hidden) {
        meter.work(0, 0, 0)?;
        if let Some((target, _)) = names.lookup(definition.scope, &definition.name)
            .and_then(|node| host.stable_name_source(node.id()))
            && target == GridArea::cell(target.first())
        {
            named.entry(target.first()).or_insert_with(|| definition.name.clone());
        }
    }
    let mut inputs: BTreeMap<CellKey, u64> = BTreeMap::new();
    let mut results = Vec::new();
    for area in areas.into_iter().filter(shown) {
        for at in host.dependency_anchors(area) {
            meter.work(1, 0, 0)?;
            let Some((placed, dynamic)) = host.dependency_inputs(at) else { continue };
            let mut reads = 0;
            for input in placed.iter().chain(dynamic) {
                let read = match *input {
                    Prerequisite::Cell(at) => GridArea::cell(at),
                    Prerequisite::Area(area) => area,
                    Prerequisite::Name(name) => match host.stable_name_source(name) {
                        Some((area, _)) => area,
                        None => continue,
                    },
                    // A whole row or column, or the same cells of several worksheets, is a list as well.
                    Prerequisite::AxisValue(_) | Prerequisite::SheetSpan(_) => { reads += LONGEST_RANGE; continue }
                };
                reads += read.cell_count();
                if read.cell_count() > LONGEST_RANGE || !shown(&read) {
                    continue;
                }
                for (at, input) in model.cells(read).into_iter().flatten() {
                    if matches!(input, CellInput::Number(_)) {
                        *inputs.entry(at).or_default() += 1;
                    }
                }
            }
            let own = host.spill_area(at).unwrap_or_else(|| GridArea::cell(at));
            if reads > 0 && host.shows_number(at) && !host.dependency_readers(own).any(|reader| reader != at && host.shows_number(reader)) {
                results.push((at, reads));
            }
        }
    }
    let list = |mut found: Vec<(CellKey, u64)>| {
        found.sort_by_key(|(at, links)| (!named.contains_key(at), Reverse(*links), *at));
        found.dedup_by_key(|(at, _)| *at);
        let more = found.len().saturating_sub(MOST_DRIVERS) as u64;
        found.truncate(MOST_DRIVERS);
        let list = found.into_iter().map(|(at, links)| {
            Driver { at: Key::of(at), name: named.get(&at).cloned(), label: label(host, at), links }
        }).collect();
        (list, more)
    };
    let (inputs, more_inputs) = list(inputs.into_iter().collect());
    let (results, more_results) = list(results);
    let drivers = Drivers { inputs, results, more_inputs, more_results };
    meter.charge_bytes(&drivers)?;
    Ok(drivers)
}

/// What a person calls the cell: the text to its left, with the heading of its column when other values stand
/// between, or else the heading alone.
fn label(host: &HostState, at: CellKey) -> Option<String> {
    let model = host.model();
    let input = |row, column| CellKey::new(at.sheet(), row, column).ok().and_then(|at| model.cell(at));
    let text = |input: &CellInput| match input {
        CellInput::Text(text) => Some(String::from_utf16_lossy(text.text().utf16_code_units()).trim().trim_end_matches(':').to_owned())
            .filter(|text| !text.is_empty()),
        _ => None,
    };
    let year = |input: &CellInput| match input {
        CellInput::Number(number) if number.get().fract() == 0. && (1900. ..2200.).contains(&number.get()) => Some(number.get().to_string()),
        _ => None,
    };
    let left = at.column().saturating_sub(REACH).max(1)..at.column();
    let beside = left.rev().filter_map(|column| input(at.row(), column)).enumerate()
        .find_map(|(between, input)| Some((between, text(input)?)));
    let above = || (at.row().saturating_sub(REACH).max(1)..at.row()).rev()
        .filter_map(|row| input(row, at.column())).find_map(|input| text(input).or_else(|| year(input)));
    match beside {
        Some((0, text)) => Some(text),
        Some((_, text)) => Some(above().map_or(text.clone(), |heading| format!("{text}, {heading}"))),
        None => above(),
    }
}

pub(crate) fn trials(
    host: &HostState,
    states: &[Vec<(Key, RawValue)>],
    results: &[Key],
    meter: &mut QueryWork,
) -> Result<Vec<Vec<TrialAnswer>>, Refusal> {
    let asked = states.len().saturating_mul(results.len());
    if asked > MOST_TRIALS || states.iter().map(Vec::len).sum::<usize>() > MOST_TRIALS {
        return Err(query::over_budget(asked as u64, 0));
    }
    let own = |at: Key| {
        let at = cell(at)?;
        checked_sheet(host, Sheet::of(at.sheet()))?;
        Ok(at)
    };
    let results = results.iter().map(|at| own(*at)).collect::<Result<Vec<_>, Refusal>>()?;
    let states = states.iter().map(|state| {
        state.iter().map(|(at, value)| Ok((own(*at)?, given(value)?))).collect::<Result<Vec<_>, Refusal>>()
    }).collect::<Result<Vec<_>, _>>()?;
    let answers = host.trials(states, &results, || meter.check().is_ok()).map_err(crate::invalid)?;
    let formats: Vec<_> = results.iter().map(|at| host.number_format(*at).unwrap_or("General")).collect();
    Ok(answers.into_iter().map(|answers| {
        answers.into_iter().zip(&formats).map(|(answer, code)| match answer {
            Ok(value) => TrialAnswer::Shows { text: calc_host::sample_text(host, Some(&value), code), value: query::raw(&value) },
            Err(refusal) => TrialAnswer::Withheld { reason: reason(&refusal) },
        }).collect()
    }).collect())
}

fn given(value: &RawValue) -> Result<CalcValue, Refusal> {
    Ok(match value {
        RawValue::Number { bits } if f64::from_bits(*bits).is_finite() => CalcValue::number(f64::from_bits(*bits)),
        RawValue::Text(units) => CalcValue::text(calc_host::value::ExcelText::from_utf16_code_units(units.clone())),
        RawValue::Logical(value) => CalcValue::logical(*value),
        RawValue::Blank => CalcValue::empty(),
        _ => return Err(crate::invalid("Give an input a number, a text, TRUE, FALSE or nothing")),
    })
}

fn reason(refusal: &calc_host::TrialRefusal) -> String {
    use calc_host::TrialRefusal::{DataTable, NotModeled, Uncalculated};
    match refusal {
        Uncalculated(at) => format!("{}{} is not calculated yet", calc_skin::address::column_letters(at.column()), at.row()),
        DataTable => "It is calculated from a data table, which keeps its values here".into(),
        NotModeled(_) => "One of its formulas can't be tried with other values: it repeats a circular calculation, or calls a macro or an add-in".into(),
    }
}

pub(crate) fn cases(state: &State, sheet: Sheet, meter: &mut QueryWork) -> Result<Vec<ScenarioCase>, Refusal> {
    let held = state.session();
    let host = held.host();
    let id = checked_sheet(host, sheet)?;
    let protected = crate::inventory::scenarios_protected(host, id);
    let mut cases = Vec::new();
    for scenario in crate::inventory::worksheet_scenarios(host, sheet) {
        meter.work(scenario.inputs.len() as u64, 1, 0)?;
        let value = |input: &calc_doc_model::ScenarioInput| {
            let text = String::from_utf16(input.value.utf16_code_units()).ok()?;
            Some((Key::of(input.at), crate::batch::scenario_value(&held, input.at, &text)?))
        };
        cases.push(ScenarioCase {
            scenario: ScenarioInfo { sheet, name: scenario.name.clone(), fixed: protected && scenario.locked },
            comment: scenario.comment.clone(),
            values: scenario.inputs.iter().filter(|input| !input.deleted).filter_map(value).collect(),
        });
    }
    Ok(cases)
}
