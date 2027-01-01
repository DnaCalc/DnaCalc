//! How the view changes the workbook. A case is a scenario of Excel's Scenario Manager, one on each worksheet that it
//! changes; entering a case puts its values in the cells. Each is one step that Undo takes back.

use crate::asking::Values;
use crate::reading::{Case, Reading, address, same_name};
use crate::state::State;
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{Change, ModelChange, RawValue, ScenarioChange, ScenarioRef};
use dna_kit::Session;
use dna_kit::changes::{enter, submit};
use leptos::prelude::{WithUntracked, untrack};

pub(crate) fn writable(session: Session) -> bool {
    !untrack(|| session.summary()).is_some_and(|summary| summary.capabilities.read_only)
}

fn by_sheet(values: &Values) -> Vec<(Sheet, Values)> {
    let mut sheets: Vec<(Sheet, Values)> = Vec::new();
    for (at, value) in values {
        let sheet = Sheet(at.0, at.1);
        match sheets.iter_mut().find(|(own, _)| *own == sheet) {
            Some((_, own)) => own.push((*at, value.clone())),
            None => sheets.push((sheet, vec![(*at, value.clone())])),
        }
    }
    sheets
}

/// Keeps these values as a case. A name that a case has already gets the new values.
pub(crate) fn keep(session: Session, state: State, name: &str, values: &Values, cases: &[Case]) -> Result<(), String> {
    let name = name.trim().to_owned();
    if name.is_empty() {
        return Err("Type a name for the case.".into());
    }
    let held = cases.iter().find(|case| same_name(&case.name, &name));
    if held.is_some_and(|case| case.fixed) {
        return Err(format!("The worksheet is protected against changes of the case {name}."));
    }
    let name = held.map_or(name, |case| case.name.clone());
    let values = by_sheet(values);
    // Where the case has no value any more, the cells have their own again.
    let gone: Vec<_> = held.iter().flat_map(|case| &case.sheets).filter(|sheet| !values.iter().any(|(own, _)| own == *sheet))
        .map(|sheet| Change::Model(ModelChange::EditScenario {
            scenario: ScenarioRef { sheet: *sheet, name: name.clone() }, change: ScenarioChange::Remove,
        })).collect();
    let changes = values.into_iter().map(|(sheet, values)| {
        let scenario = ScenarioRef { sheet, name: name.clone() };
        Change::Model(if held.is_some_and(|case| case.sheets.contains(&sheet)) {
            ModelChange::EditScenario { scenario, change: ScenarioChange::Values { values } }
        } else {
            ModelChange::SaveScenarioValues { scenario, values }
        })
    }).chain(gone).collect();
    let label = format!("Keep the case {name}");
    submit(session, &label, changes, move || state.go(Some(name)))
}

pub(crate) fn remove(session: Session, state: State, case: &Case) -> Result<(), String> {
    let changes = case.sheets.iter().map(|sheet| Change::Model(ModelChange::EditScenario {
        scenario: ScenarioRef { sheet: *sheet, name: case.name.clone() }, change: ScenarioChange::Remove,
    })).collect();
    submit(session, &format!("Delete the case {}", case.name), changes, move || state.go(None))
}

/// Puts the values in their cells, so that the worksheet is this case from now on.
pub(crate) fn enter_case(session: Session, state: State, reading: Reading, name: &str, values: &Values) -> Result<(), String> {
    let formulas = reading.formulas.with_untracked(|formulas| values.iter().map(|(at, _)| *at).filter(|at| formulas.contains(at)).map(address).collect::<Vec<_>>());
    if !formulas.is_empty() {
        let (holds, it) = if formulas.len() == 1 { ("holds a formula", "it") } else { ("hold formulas", "them") };
        return Err(format!("{} {holds} now, and these values would take the place of {it}. Nothing was entered. The Scenario Manager can change which cells a case has.", formulas.join(", ")));
    }
    let changes = values.iter().map(|(at, value)| value_in(*at, value)).collect();
    submit(session, &format!("Enter {name}"), changes, move || state.go(None))
}

fn value_in(at: Key, value: &RawValue) -> Change {
    match value {
        RawValue::Blank => enter(at, ""),
        value => Change::Model(ModelChange::EnterLiteral { at, areas: vec![Area(at, at)], value: value.clone() }),
    }
}
