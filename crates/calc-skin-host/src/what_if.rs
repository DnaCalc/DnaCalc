//! What the What-if view asks: where a calculation begins and ends, what results would show if inputs held other
//! values, and the scenarios with the values they hold.

use crate::query::{self, QueryWork, checked_sheet, source_areas};
use crate::{State, cell};
use calc_doc_model::{CellInput, SheetKind, SheetVisibility};
use calc_host::value::{CalcValue, CellKey, GridArea, WorksheetErrorCode};
use calc_host::{HostState, Prerequisite};
use calc_skin::grid::{Key, Sheet};
use calc_skin::{Driver, Drivers, FastCalcAnswer, FastCalcNote, GoalSeekAnswer, GoalSeekEnd, MOST_DRIVERS, MOST_TRIALS, RawValue, Refusal, ScenarioCase, ScenarioInfo, SourceRef, TrialAnswer};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

/// The cells of a longer range are a list of data, not numbers that a person would try others for.
const LONGEST_RANGE: u64 = 100;

/// From how many of the first results the inputs are followed, so that those come first which reach one.
const FOLLOWED: usize = 20;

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
    // What a model is for comes at the end of a long calculation, so the longest one makes the first result, and of
    // equals the lowest on the worksheet.
    // Of one formula filled along a row of years, or down a list, only the last cell comes early.
    let ends: BTreeSet<CellKey> = results.iter().map(|(at, _)| *at).collect();
    let repeats = |at: CellKey| {
        [(0, 1), (1, 0)].into_iter()
            .filter_map(|(down, right)| CellKey::new(at.sheet(), at.row() + down, at.column() + right).ok())
            .any(|next| ends.contains(&next) && host.formula_r1c1(next) == host.formula_r1c1(at))
    };
    let mut steps = BTreeMap::new();
    let mut ranked = Vec::with_capacity(results.len());
    for (at, reads) in results {
        let length = length(host, at, &mut steps, meter)?;
        // A name says that somebody looks at the cell, but names also stand on switches and on places in lists.
        ranked.push((repeats(at), Reverse(if named.contains_key(&at) { 2 * length } else { length }), Reverse(reads), Reverse(at)));
    }
    ranked.sort();
    let mut reached = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut open: Vec<CellKey> = ranked.iter().take(FOLLOWED).map(|found| found.3.0).collect();
    while let Some(at) = open.pop() {
        if !seen.insert(at) {
            continue;
        }
        meter.work(1, 0, 0)?;
        for area in read(host, at) {
            if area.cell_count() <= LONGEST_RANGE {
                reached.extend(inputs.range(area.first()..=area.last()).map(|(at, _)| *at).filter(|at| area.contains(*at)));
            }
            open.extend(host.dependency_anchors(area).take(LONGEST_RANGE as usize));
        }
    }
    let mut found: Vec<_> = inputs.into_iter()
        .map(|(at, links)| (!reached.contains(&at), !named.contains_key(&at), Reverse(links), at)).collect();
    found.sort();
    let driver = |at: CellKey, links| Driver { at: Key::of(at), name: named.get(&at).cloned(), label: label(host, at), links, whole: host.validation(at).is_some_and(|rule| rule.kind == "whole" && rule.show_error) };
    let more = |all: usize| all.saturating_sub(MOST_DRIVERS) as u64;
    let (more_inputs, more_results) = (more(found.len()), more(ranked.len()));
    let inputs = found.into_iter().take(MOST_DRIVERS).map(|(_, _, links, at)| driver(at, links.0)).collect();
    let results = ranked.into_iter().take(MOST_DRIVERS).map(|(_, _, reads, at)| driver(at.0, reads.0)).collect();
    let drivers = Drivers { inputs, results, more_inputs, more_results };
    meter.charge_bytes(&drivers)?;
    Ok(drivers)
}

/// The cells that a formula reads.
fn read(host: &HostState, at: CellKey) -> impl Iterator<Item = GridArea> + '_ {
    let (placed, dynamic) = host.dependency_inputs(at).unwrap_or_default();
    placed.iter().chain(dynamic).filter_map(|input| match *input {
        Prerequisite::Cell(at) => Some(GridArea::cell(at)),
        Prerequisite::Area(area) => Some(area),
        Prerequisite::Name(name) => host.stable_name_source(name).map(|(area, _)| area),
        Prerequisite::AxisValue(_) | Prerequisite::SheetSpan(_) => None,
    })
}

/// How many formulas stand one after the other up to this one. Of a long list only the first cells count, and a
/// formula that comes back to itself ends there.
fn length(host: &HostState, at: CellKey, steps: &mut BTreeMap<CellKey, u32>, meter: &mut QueryWork) -> Result<u32, Refusal> {
    let from = |at| read(host, at).flat_map(|area| host.dependency_anchors(area).take(LONGEST_RANGE as usize)).collect::<Vec<_>>();
    let mut open = vec![(at, None)];
    while let Some((at, before)) = open.pop() {
        match before {
            None if steps.contains_key(&at) => {}
            None => {
                meter.work(1, 0, 0)?;
                steps.insert(at, 0);
                let before = from(at);
                let next: Vec<_> = before.iter().filter(|at| !steps.contains_key(at)).map(|at| (*at, None)).collect();
                open.push((at, Some(before)));
                open.extend(next);
            }
            Some(before) => {
                let longest = before.iter().filter_map(|at| steps.get(at)).max().copied().unwrap_or(0);
                steps.insert(at, longest + 1);
            }
        }
    }
    Ok(steps.get(&at).copied().unwrap_or(0))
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

/// Whether macros and add-in functions are called for a trial, and whether as in a search when a person explores.
#[derive(Clone, Copy)]
pub(crate) struct Calls {
    pub made: bool,
    pub anyway: bool,
}

pub(crate) fn trials(
    host: &HostState,
    states: &[Vec<(Key, RawValue)>],
    results: &[Key],
    calls: Calls,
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
    let answers = host.with_fast_calc_of(|fast| {
        let fast = if calls.anyway { fast } else { fast.exploring() };
        let fast = if calls.made { fast } else { fast.without_calls() };
        let mut answers = Vec::new();
        for state in states {
            answers.push(fast.trial(state.into_iter().collect(), &results));
            if meter.check().is_err() {
                break;
            }
        }
        answers
    }).map_err(crate::invalid)?;
    let formats: Vec<_> = results.iter().map(|at| host.number_format(*at).unwrap_or("General")).collect();
    Ok(answers.into_iter().map(|answers| {
        answers.into_iter().zip(&formats).zip(&results).map(|((answer, code), result)| match answer {
            Ok(value) => TrialAnswer::Shows { text: calc_host::sample_text(host, Some(&value), code), value: query::raw(&value) },
            Err(refusal) => TrialAnswer::Withheld { reason: host.obstacle_sentence(&refusal, result.sheet()) },
        }).collect()
    }).collect())
}

fn note(host: &HostState, found: &calc_host::Obstacle, on: calc_host::value::SheetId) -> FastCalcNote {
    FastCalcNote {
        code: found.why.code().into(),
        at: Key::of(found.at),
        function: found.function.clone(),
        text: host.obstacle_sentence(found, on),
        results: found.results.iter().map(|place| *place as u32).collect(),
    }
}

/// Whether trials can answer, and what stands in the way.
pub(crate) fn fast_calc(host: &HostState, inputs: &[Key], results: &[Key], calls: bool, meter: &mut QueryWork) -> Result<FastCalcAnswer, Refusal> {
    if inputs.len() > MOST_DRIVERS || results.len() > MOST_DRIVERS {
        return Err(query::over_budget((inputs.len() + results.len()) as u64, 0));
    }
    let own = |at: &Key| {
        let at = cell(*at)?;
        checked_sheet(host, Sheet::of(at.sheet()))?;
        Ok(at)
    };
    let inputs = inputs.iter().map(own).collect::<Result<Vec<_>, Refusal>>()?;
    let results = results.iter().map(own).collect::<Result<Vec<_>, Refusal>>()?;
    let Some(on) = results.first().map(|at| at.sheet()) else { return Ok(FastCalcAnswer::default()) };
    meter.check()?;
    let note = |found: &calc_host::Obstacle| note(host, found, on);
    let (told, slower) = host.with_fast_calc_of(|fast| {
        let mut told = fast.survey(&inputs, &results);
        let slower = match (&inputs[..], &results[..]) {
            ([_], [result]) => calc_host::slower_goal_seek(&fast, &told, *result),
            _ => None,
        };
        if calls && told.work.calls > 0 {
            told.remarks.extend(fast.exploring().unlike_the_sheet(&inputs, &results));
        }
        (told, slower)
    }).map_err(crate::invalid)?;
    Ok(FastCalcAnswer {
        obstacles: told.obstacles.iter().map(note).collect(),
        more: told.more as u64,
        remarks: told.remarks.iter().map(note).collect(),
        slower_goal_seek: slower.as_ref().map(note),
        formulas: told.work.formulas as u64,
        cells_read: told.work.cells_read,
        calls: told.work.calls as u64,
    })
}

/// For how long one answer of a Goal Seek goes on, in thousandths of a second: a person who presses Pause or Stop
/// waits this long, or for the trial that is running.
const GOAL_SEEK_TURN: u64 = 100;

/// The next trials of a Goal Seek.
pub(crate) fn goal_seek(state: &State, target: Key, goal: &str, changing: Key, gave: &[RawValue], meter: &mut QueryWork) -> Result<GoalSeekAnswer, Refusal> {
    let session = state.session();
    let host = session.host();
    let (target, changing) = (cell(target)?, cell(changing)?);
    for at in [target, changing] {
        checked_sheet(host, Sheet::of(at.sheet()))?;
    }
    crate::batch::rules(&session, changing)?;
    if gave.len() > MOST_TRIALS {
        return Err(query::over_budget(gave.len() as u64, 0));
    }
    if host.has_pending_calculation() {
        return Err(crate::invalid("Wait for calculation before seeking a goal."));
    }
    let before = gave.iter().map(|value| given(value).map(|value| value.as_number())).collect::<Result<Vec<_>, _>>()?;
    meter.check()?;
    let (known, began) = (before.len(), meter.counts.millis);
    let turn = session.goal_seek_turn(target, goal, changing, before, || {
        meter.check().is_ok() && meter.counts.millis - began < GOAL_SEEK_TURN
    }).map_err(|reason| Refusal::Excel { reason })?;
    let _ = meter.check();
    let format = host.number_format(target).unwrap_or("General");
    let made = (turn.gave.len() - known).max(1) as u64;
    Ok(GoalSeekAnswer {
        gave: turn.gave.iter().map(|value| value.map_or(RawValue::Blank, |value| RawValue::Number { bits: value.to_bits() })).collect(),
        best: turn.best.map(|(input, value)| {
            (RawValue::Number { bits: input.to_bits() }, calc_host::sample_text(host, Some(&CalcValue::number(value)), format))
        }),
        millis: (meter.counts.millis - began) / made,
        end: turn.end.map(|end| match end {
            calc_host::TurnEnd::Found => GoalSeekEnd::Found,
            calc_host::TurnEnd::NotFound => GoalSeekEnd::NotFound,
            calc_host::TurnEnd::InTheSheet(found) => GoalSeekEnd::InTheSheet(note(host, &found, target.sheet())),
        }),
    })
}

fn given(value: &RawValue) -> Result<CalcValue, Refusal> {
    Ok(match value {
        RawValue::Number { bits } if f64::from_bits(*bits).is_finite() => CalcValue::number(f64::from_bits(*bits)),
        RawValue::Text(units) => CalcValue::text(calc_host::value::ExcelText::from_utf16_code_units(units.clone())),
        RawValue::Logical(value) => CalcValue::logical(*value),
        RawValue::Blank => CalcValue::empty(),
        RawValue::Error(code) => (WorksheetErrorCode::all().into_iter().find(|error| error.excel_spelling() == code.as_str()))
            .map(CalcValue::error).ok_or_else(|| crate::invalid("No error has this name"))?,
        _ => return Err(crate::invalid("Give an input a number, a text, TRUE, FALSE, an error or nothing")),
    })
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
