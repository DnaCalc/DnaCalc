//! What the picture is drawn from. The engine tells where the calculation begins and ends, then what the results show
//! with each input low and high, and then every curve. The view chooses the values to try and draws the answers.

use crate::calls;
use crate::asking::{self, Ask, BUDGET, Told, Values, number};
use crate::model::{self, Curve, Input, Scale, Shown};
use crate::ranges::{self, Ranges};
use crate::state::State;
use crate::sure::{self, Runs, Sure};
use calc_skin::grid::{Key, Sheet};
use calc_skin::{Driver, InventoryItem, InventoryKind, RawValue, SourceRef, query};
use dna_kit::{Live, Session};
use leptos::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// How many inputs are tried for the first picture, and how many of them it shows before the person asks for all.
const TRIED: usize = 40;
pub(crate) const SHOWN: usize = 8;
/// How many results are looked at for the first picture, and the most that stand beside each other.
const LOOKED: usize = 60;
pub(crate) const RESULTS: usize = 3;

/// A cell with what a person calls it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Called {
    pub at: Key,
    pub label: String,
}

/// A saved case: the scenarios of one name, from every worksheet that has one.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Case {
    pub name: String,
    pub values: Values,
    pub sheets: Vec<Sheet>,
    /// Its worksheet is protected against changes of it.
    pub fixed: bool,
}

/// Everything the workbook offers: its inputs and results in the order of the engine, and what they show now.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Offer {
    pub inputs: Vec<Input>,
    pub results: Vec<Called>,
    pub named: Vec<bool>,
    pub more_inputs: u64,
}

/// The inputs and results that the picture has, the widest first.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Plan {
    pub inputs: Vec<Input>,
    pub results: Vec<Called>,
    /// How far each input takes the results, on their scales.
    pub weights: Vec<f64>,
    /// How many inputs were tried and are not shown.
    pub left: usize,
    /// The values tried for each input.
    pub case: Values,
}

/// What a picture was asked for: first the worksheet as it is, then the cases, then the state the curves go through,
/// then each input over its values, then the map of two inputs.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct About {
    pub inputs: Vec<Input>,
    pub results: Vec<Called>,
    pub cases: Vec<Case>,
    pub case: Option<String>,
    pub trial: BTreeMap<Key, f64>,
    pub sweeps: Vec<Vec<f64>>,
    pub pair: Option<(usize, usize)>,
    pub targets: Vec<Option<f64>>,
}

/// A line of the cases: what it is called, and what its results show.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    pub name: Option<String>,
    /// The inputs it changes, as each shows its value.
    pub changes: Vec<(String, String)>,
    /// What each cell of `Drawn::cells` shows.
    pub cells: Vec<Shown>,
    pub results: Vec<Shown>,
}

/// The map of two inputs: rows from the lowest value of the second.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Field {
    pub across: usize,
    pub up: usize,
    /// For each result.
    pub heights: Vec<Vec<Vec<Shown>>>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Drawn {
    pub about: Arc<About>,
    /// The inputs of the picture, and the other cells that a case or a trial changes.
    pub cells: Vec<Called>,
    pub now: Line,
    pub cases: Vec<Line>,
    /// The state that the curves go through, when it is not the worksheet or a case as saved.
    pub trial: Option<Line>,
    /// What the inputs show there.
    pub at: Vec<Shown>,
    pub here: Vec<Shown>,
    pub scales: Vec<Option<Scale>>,
    /// The lowest and the highest result of each scale, as the worksheet would show them.
    pub ends: Vec<(String, String)>,
    /// For each input, a curve for each result.
    pub curves: Vec<Vec<Curve>>,
    pub field: Option<Field>,
    /// How sure the results are, for these results.
    pub sure: Option<Arc<Sure>>,
}

#[derive(Clone, Copy)]
pub(crate) struct Reading {
    /// None until the workbook was looked through.
    pub offer: Memo<Option<Offer>>,
    pub plan: Memo<Option<Plan>>,
    pub cases: Memo<Vec<Case>>,
    pub drawn: Memo<Option<Drawn>>,
    /// The table of inputs that are not sure.
    pub ranges: Memo<Option<Ranges>>,
    /// An input has a range that can be used.
    pub ranged: Memo<bool>,
    pub runs: Runs,
    pub refused: Memo<Option<String>>,
    /// How many inputs were tried and move no result.
    pub idle: Memo<Option<usize>>,
    /// Which cells of a range, a choice, a case or a trial hold a formula by now: an entry there would lose it.
    pub formulas: Memo<BTreeSet<Key>>,
    /// Every input that was tried with the results of the draft, while a model is set up.
    pub proposed: Memo<Option<Plan>>,
}

fn told(driver: &Driver) -> String {
    match (&driver.name, &driver.label) {
        // A name made for formulas says less than the text beside the cell.
        (_, Some(label)) => label.clone(),
        (Some(name), None) => name.replace('_', " "),
        (None, None) => address(driver.at),
    }
}

pub(crate) fn address(at: Key) -> String {
    format!("{}{}", calc_skin::address::column_letters(at.3), at.2)
}

/// Cells with the same text beside them are told apart by their address, and by the worksheet where they are on several.
fn tell_apart(mut called: Vec<(Key, &mut String)>, sheets: &[(String, calc_skin::grid::Sheet)]) {
    let mut same = BTreeMap::<String, Vec<Key>>::new();
    for (at, label) in &called {
        same.entry((**label).clone()).or_default().push(*at);
    }
    for (at, label) in &mut called {
        let cells = &same[&**label];
        if cells.len() < 2 || **label == address(*at) && cells.iter().all(|cell| (cell.0, cell.1) == (at.0, at.1)) {
            continue;
        }
        let sheet = sheets.iter().find(|(_, sheet)| (sheet.0, sheet.1) == (at.0, at.1)).filter(|_| cells.iter().any(|cell| (cell.0, cell.1) != (at.0, at.1)));
        **label = match sheet {
            Some((name, _)) if **label == address(*at) => format!("{label}, {name}"),
            Some((name, _)) => format!("{label} ({name} {})", address(*at)),
            None => format!("{label} ({})", address(*at)),
        };
    }
}

pub(crate) fn with_values(mut base: Values, over: impl IntoIterator<Item = (Key, RawValue)>) -> Values {
    for (at, value) in over {
        match base.iter_mut().find(|(own, _)| *own == at) {
            Some((_, own)) => *own = value,
            None => base.push((at, value)),
        }
    }
    base
}

fn input(driver: &Driver, shown: &Shown, own: Option<&(f64, f64)>) -> Option<Input> {
    let (now, label) = (shown.number?, told(driver));
    let (low, high) = own.copied().unwrap_or_else(|| model::usual_range(now, &shown.text, &label));
    Some(Input { at: driver.at, label, now, text: shown.text.clone(), low, high, own: own.is_some(), whole: driver.whole })
}

/// Which of these cells hold a formula.
fn formulas(session: Session, cells: Memo<Vec<Key>>) -> Memo<BTreeSet<Key>> {
    let read = session.following_with_budget::<query::Cells>(BUDGET);
    Memo::new(move |before: Option<&BTreeSet<Key>>| {
        let cells = cells.get();
        if cells.is_empty() {
            return BTreeSet::new();
        }
        let interest = calc_skin::Interest::Areas(cells.into_iter().map(|at| calc_skin::grid::Area(at, at)).collect());
        match read.at(Some(query::Cells { interest })) {
            Live::Ready(answer) => answer.body.cells.iter().filter(|cell| cell.input.starts_with('=')).map(|cell| cell.at).collect(),
            _ => before.cloned().unwrap_or_default(),
        }
    })
}

pub(crate) fn follow(session: Session, state: State) -> Reading {
    let drivers = session.following_with_budget::<query::DriversOf>(BUDGET);
    let found = Memo::new(move |before: Option<&Option<calc_skin::Drivers>>| {
        match drivers.at(session.stamp().map(|_| query::DriversOf { scope: SourceRef::Workbook })) {
            Live::Ready(answer) => Some(answer.body),
            _ => before.cloned().flatten(),
        }
    });
    let table = ranges::follow(session);
    // A number can become a formula after it was chosen as an input.
    let chosen = Memo::new(move |_| {
        let mut all: Vec<Key> = table.with(|table| table.iter().flat_map(|table| table.rows.iter().map(|row| row.at)).collect());
        state.setting.with(|setting| all.extend(setting.inputs.iter().flatten().chain(setting.ranges.keys())));
        state.draft.with(|draft| all.extend(draft.inputs.iter().flatten()));
        all.sort_unstable();
        all.dedup();
        all
    });
    let calculated = formulas(session, chosen);
    let ranges = Memo::new(move |_| table.get().map(|table| calculated.with(|formulas| table.beside(formulas))));
    // What the person chose stands before what the engine found, also when it is neither a first nor a last cell.
    let wanted = Memo::new(move |_| {
        let mut found = found.get()?;
        let setting = state.setting.get();
        // One that comes after the first ones has a label all the same.
        let every = (found.inputs.clone(), found.results.clone());
        found.inputs.truncate(TRIED);
        found.results.truncate(LOOKED);
        let add = |list: &mut Vec<Driver>, chosen: &Option<Vec<Key>>| for at in chosen.iter().flatten() {
            if !list.iter().any(|driver| driver.at == *at) {
                let known = every.0.iter().chain(&every.1).find(|driver| driver.at == *at).cloned();
                list.push(known.unwrap_or(Driver { at: *at, name: None, label: None, links: 0, whole: false }));
            }
        };
        add(&mut found.inputs, &setting.inputs);
        add(&mut found.inputs, &ranges.with(|ranges| ranges.as_ref().map(|ranges| ranges.sound().map(|row| row.at).collect())));
        add(&mut found.results, &setting.results);
        // A cell that the person types on the page where a model is set up.
        let draft = state.draft.get();
        add(&mut found.inputs, &draft.inputs);
        add(&mut found.results, &draft.results);
        calculated.with(|formulas| found.inputs.retain(|driver| !formulas.contains(&driver.at)));
        Some(found)
    });
    let now = asking::follow(session, Memo::new(move |_| {
        let found = wanted.get()?;
        let results = found.inputs.iter().chain(&found.results).map(|driver| driver.at).collect();
        Some(Ask { about: found, states: vec![vec![]], results })
    }));
    let offer = Memo::new(move |_| {
        let told = now.told.get()?;
        let shown = |at| told.shown(0, at).cloned().unwrap_or_default();
        // The workbook's own table says more than this view's document.
        let mut own = state.setting.with(|setting| setting.ranges.clone());
        ranges.with(|ranges| own.extend(ranges.iter().flat_map(|ranges| ranges.sound().map(|row| (row.at, (row.low, row.high))))));
        let mut inputs: Vec<Input> = told.about.inputs.iter().filter_map(|driver| input(driver, &shown(driver.at), own.get(&driver.at))).collect();
        let mut results: Vec<Called> = told.about.results.iter().map(|driver| Called { at: driver.at, label: self::told(driver) }).collect();
        tell_apart(inputs.iter_mut().map(|input| (input.at, &mut input.label)).chain(results.iter_mut().map(|result| (result.at, &mut result.label))).collect(), &ranges::sheets(session));
        Some(Offer {
            inputs,
            results,
            named: told.about.results.iter().map(|driver| driver.name.is_some()).collect(),
            more_inputs: told.about.more_inputs,
        })
    });
    let (cases, unread) = cases(session);
    let written = Memo::new(move |_| {
        let mut all: Vec<Key> = cases.with(|cases| cases.iter().flat_map(|case| case.values.iter().map(|(at, _)| *at)).collect());
        all.extend(state.trial.with(|trial| trial.keys().copied().collect::<Vec<_>>()));
        all.sort_unstable();
        all.dedup();
        all
    });
    let formulas = formulas(session, written);
    // A value is tried for an input, not for a place. When rows or columns move, or a formula comes there, it goes.
    Effect::new(move |_| {
        let (tried, formulas) = (state.trial.get(), formulas.get());
        let Some(labels) = offer.with(|offer| offer.as_ref().map(|offer| offer.inputs.iter().map(|input| (input.at, input.label.clone())).collect::<BTreeMap<_, _>>())) else { return };
        let mut lost = Vec::new();
        state.called.update_value(|called| {
            called.retain(|at, _| tried.contains_key(at));
            for at in tried.keys() {
                match (called.get(at), labels.get(at)) {
                    (own, _) if formulas.contains(at) => lost.push((*at, own.cloned().unwrap_or_else(|| address(*at)))),
                    (Some(own), Some(now)) if own != now => lost.push((*at, own.clone())),
                    (None, Some(now)) => { called.insert(*at, now.clone()); }
                    _ => {}
                }
            }
        });
        if !lost.is_empty() {
            state.trial.update(|trial| trial.retain(|at, _| !lost.iter().any(|(own, _)| own == at)));
            let names: Vec<String> = lost.into_iter().map(|(_, name)| name).collect();
            dna_kit::changes::told(session, Err(format!("The value you tried for {} was let go, because another cell stands there now.", names.join(", "))));
        }
    });
    let way = session.following_with_budget::<query::FastCalcOf>(BUDGET);
    Effect::new(move |_| {
        // While the functions are called anyway, there is nothing to compare.
        let calls = state.calling.get() == calls::Calling::On && !state.anyway.get() && state.calls.with(|calls| !calls.is_empty());
        let asked = offer.with(|offer| offer.as_ref().map(|offer| query::FastCalcOf {
            calls,
            inputs: offer.inputs.iter().map(|input| input.at).collect(), results: offer.results.iter().map(|result| result.at).collect(),
        }));
        if let Live::Ready(answer) = way.at(asked) {
            let names = calls::names(&answer.body);
            if state.calls.with_untracked(|own| *own != names) {
                state.calls.set(names);
            }
            let unlike = answer.body.remarks.iter().find(|note| note.code == "UnlikeTheSheet").map(|note| note.text.clone());
            if calls && state.unlike.with_untracked(|own| *own != unlike) {
                state.unlike.set(unlike);
            }
        }
    });
    // Each input low and high, to see which move what.
    let screened = asking::follow(session, Memo::new(move |_| {
        let offer = offer.get()?;
        // The worksheet's own value is tried too: a result can go up and come down again between the two.
        let states = offer.inputs.iter().flat_map(|input| [input.low, input.high].map(|value| vec![(input.at, number(value))]));
        let states = std::iter::once(vec![]).chain(states).collect();
        let results = offer.results.iter().map(|result| result.at).collect();
        Some(Ask { about: offer, states, results })
    }));
    let plan = Memo::new(move |_| {
        let told = screened.told.get()?;
        let setting = state.setting.get();
        plan(&told, &setting, state.every.get(), state.calls_wait())
    });
    // The page where a model is set up shows what each input does to the results that are ticked there.
    let proposed = Memo::new(move |_| {
        if state.setting.with(|setting| setting.begun) && !state.planning.get() {
            return None;
        }
        let told = screened.told.get()?;
        let results = state.draft.with(|draft| draft.results.clone()).or_else(|| state.setting.with(|setting| setting.results.clone()));
        self::plan(&told, &crate::state::Setting { results, ..Default::default() }, true, state.calls_wait())
    });
    // Values tried besides the even ones: where a curve turns or bends. They belong to one picture.
    let finer = RwSignal::new((None::<Plan>, BTreeMap::<Key, Vec<f64>>::new(), 0_u8));
    let want = Memo::new(move |_| {
        let plan = plan.get()?;
        let (setting, trial, pair) = (state.setting.get(), state.trial.get(), state.pair.get());
        let (cases, chosen) = (cases.get(), state.case.get());
        let case = chosen.as_ref().and_then(|name| cases.iter().find(|case| case.name == *name));
        let base = with_values(case.map(|case| case.values.clone()).unwrap_or_default(), trial.iter().map(|(at, value)| (*at, number(*value))));
        let has = |input: &Input| match base.iter().find(|(at, _)| *at == input.at) {
            Some((_, RawValue::Number { bits })) => f64::from_bits(*bits),
            _ => input.now,
        };
        // While a mark is dragged the even values are enough.
        let more = |at: &Key| if state.dragging.get() { vec![] } else {
            finer.with(|(own, more, _)| if own.as_ref() == Some(&key(&plan, &base)) { more.get(at).cloned().unwrap_or_default() } else { vec![] })
        };
        // A case may put an input outside its range; then the curve goes that far.
        let inputs: Vec<Input> = plan.inputs.iter().map(|input| {
            let of_case = case.and_then(|case| case.values.iter().find(|(at, _)| *at == input.at)).and_then(|(_, value)| match value {
                RawValue::Number { bits } => Some(f64::from_bits(*bits)),
                _ => None,
            }).unwrap_or(input.now);
            Input { low: input.low.min(of_case), high: input.high.max(of_case), ..input.clone() }
        }).collect();
        let sweeps: Vec<Vec<f64>> = inputs.iter().map(|input| model::points(input, has(input), &more(&input.at))).collect();
        let place = |at: Key| plan.inputs.iter().position(|input| input.at == at);
        let pair = match pair.as_slice() { [across, up] => place(*across).zip(place(*up)), _ => None };
        let mut states = vec![vec![]];
        states.extend(cases.iter().map(|case| case.values.clone()));
        states.push(base.clone());
        for (input, values) in inputs.iter().zip(&sweeps) {
            states.extend(values.iter().map(|value| with_values(base.clone(), [(input.at, number(*value))])));
        }
        if let Some((across, up)) = pair {
            let (across, up) = (&inputs[across], &inputs[up]);
            for down in field_values(up) {
                states.extend(field_values(across).map(|value| with_values(base.clone(), [(across.at, number(value)), (up.at, number(down))])));
            }
        }
        let mut results: Vec<Key> = plan.inputs.iter().map(|input| input.at).chain(plan.results.iter().map(|result| result.at)).collect();
        // What a case changes is told with its value, also where the picture has no curve for it.
        for (at, _) in cases.iter().flat_map(|case| &case.values).chain(&base) {
            if !results.contains(at) {
                results.push(*at);
            }
        }
        let targets = plan.results.iter().map(|result| setting.targets.get(&result.at).copied()).collect();
        let about = About { inputs, results: plan.results, cases, case: chosen, trial, sweeps, pair, targets };
        Some(Ask { about, states, results })
    });
    let pictured = asking::follow(session, want);
    let labels = Memo::new(move |_| offer.get().map(|offer| {
        let mut labels: BTreeMap<Key, String> = offer.inputs.into_iter().map(|input| (input.at, input.label)).collect();
        // A case can change cells that are not offered, on any worksheet.
        cases.with(|cases| for (at, _) in cases.iter().flat_map(|case| &case.values) {
            labels.entry(*at).or_insert_with(|| address(*at));
        });
        tell_apart(labels.iter_mut().map(|(at, label)| (*at, label)).collect(), &ranges::sheets(session));
        labels
    }).unwrap_or_default());
    let whole = Memo::new(move |_| offer.with(|offer| offer.iter().flat_map(|offer| &offer.inputs).filter(|input| input.whole).map(|input| input.at).collect::<BTreeSet<_>>()));
    let runs = sure::follow(session, state, ranges, plan, cases, whole);
    let drawn = Memo::new(move |_| Some(draw(&*pictured.told.get()?, &labels.get(), runs.sure.get())));
    Effect::new(move |_| {
        let Some(drawn) = drawn.get() else { return };
        if state.dragging.get() {
            return;
        }
        let Some(plan) = plan.get_untracked() else { return };
        let about = &drawn.about;
        let base = pictured.told.with_untracked(|_| want.with_untracked(|want| want.as_ref().map(|want| want.states[1 + about.cases.len()].clone())));
        let Some(base) = base else { return };
        // The picture is not the newest: its own answer comes yet.
        if want.with_untracked(|want| want.as_ref().is_none_or(|want| want.about != **about)) {
            return;
        }
        let own = key(&plan, &base);
        let (mut more, turn) = finer.with_untracked(|(held, more, turn)| if held.as_ref() == Some(&own) { (more.clone(), *turn) } else { (BTreeMap::new(), 0) });
        if turn >= 5 {
            return;
        }
        let mut found = false;
        for (input, curves) in about.inputs.iter().zip(&drawn.curves) {
            for ((curve, scale), target) in curves.iter().zip(&drawn.scales).zip(&about.targets) {
                let Some(scale) = scale else { continue };
                let values = curve.unsure(*target, scale.high - scale.low, model::steps_whole(input));
                found |= !values.is_empty();
                more.entry(input.at).or_default().extend(values.into_iter().take(12));
            }
        }
        if found {
            finer.set((Some(own), more, turn + 1));
        }
    });
    let refused = Memo::new(move |_| unread.get().or_else(|| now.refused.get()).or_else(|| screened.refused.get()).or_else(|| pictured.refused.get()));
    let idle = Memo::new(move |_| screened.told.with(|told| told.as_ref().map(|told| told.about.inputs.len())).filter(|_| plan.with(|plan| plan.as_ref().is_none_or(|plan| plan.inputs.is_empty()))));
    let ranged = Memo::new(move |_| ranges.with(|ranges| ranges.as_ref().is_some_and(|ranges| ranges.sound().next().is_some())));
    Reading { offer, plan, cases, drawn, ranges, ranged, runs, refused, idle, formulas, proposed }
}

/// What the finer values were found for.
fn key(plan: &Plan, base: &Values) -> Plan {
    Plan { case: base.clone(), ..plan.clone() }
}

pub(crate) fn field_values(input: &Input) -> impl Iterator<Item = f64> + use<> {
    let (low, span) = (input.low, input.high - input.low);
    (0..model::FIELD).map(move |at| model::tidy(low + span * at as f64 / (model::FIELD - 1) as f64))
}

/// With `waits` a result without a value may follow from every input: its functions aren't called yet.
fn plan(told: &Told<Offer>, setting: &crate::state::Setting, every: bool, waits: bool) -> Option<Plan> {
    let offer = &told.about;
    let curve = |input: usize, result: usize| {
        let own = &offer.inputs[input];
        let mut values = vec![(own.low, 1 + 2 * input), (own.high, 2 + 2 * input)];
        if own.low < own.now && own.now < own.high {
            values.insert(1, (own.now, 0));
        }
        Curve(values.into_iter().map(|(value, state)| (value, Shown::default(), told.states[state][result].clone())).collect())
    };
    let may_move = |curve: &Curve| curve.moves() || waits && curve.0.iter().any(|(_, _, shown)| shown.why.is_some());
    let results: Vec<usize> = match &setting.results {
        Some(chosen) => chosen.iter().filter_map(|at| told.place(*at)).take(RESULTS).collect(),
        None => {
            let moved: Vec<_> = (0..offer.results.len())
                .map(|result| ((0..offer.inputs.len()).filter(|input| may_move(&curve(*input, result))).count(), offer.named[result])).collect();
            let mut chosen = model::chosen_results(&moved, RESULTS);
            // As they stand in the workbook.
            chosen.sort_by_key(|result| offer.results[*result].at);
            chosen
        }
    };
    if results.is_empty() {
        return None;
    }
    let curves: Vec<Vec<Curve>> = (0..offer.inputs.len()).map(|input| results.iter().map(|result| curve(input, *result)).collect()).collect();
    let scales: Vec<_> = (0..results.len()).map(|result| {
        Scale::over(curves.iter().filter_map(|own| own[result].reach()).flat_map(|(low, high)| [low, high]))
    }).collect();
    let mut order: Vec<(usize, f64)> = curves.iter().enumerate().map(|(input, own)| (input, model::swing(own, &scales))).collect();
    let tried = order.len();
    match &setting.inputs {
        Some(chosen) => order.retain(|(input, _)| chosen.contains(&offer.inputs[*input].at)),
        None if !every => order.retain(|(input, _)| curves[*input].iter().any(may_move)),
        None => {}
    }
    order.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    if setting.inputs.is_none() && !every {
        order.truncate(SHOWN);
    }
    Some(Plan {
        left: tried - order.len(),
        weights: order.iter().map(|(_, weight)| *weight).collect(),
        inputs: order.into_iter().map(|(input, _)| offer.inputs[input].clone()).collect(),
        results: results.into_iter().map(|result| offer.results[result].clone()).collect(),
        case: Vec::new(),
    })
}

/// Whether two scenarios have one name: capitals make no other name, in any language.
pub(crate) fn same_name(one: &str, other: &str) -> bool {
    one.to_lowercase() == other.to_lowercase()
}

/// The scenarios of every worksheet that has some, and why they could not be read. One name on several worksheets is
/// one case. A case is known whole or not at all: entering, keeping or deleting a part of it would break the rest.
fn cases(session: Session) -> (Memo<Vec<Case>>, RwSignal<Option<String>>) {
    let found = RwSignal::new((None, Vec::new()));
    let unread = RwSignal::new(None);
    let newest = StoredValue::new(0_u64);
    let cut = Memo::new(move |_| session.stamp().map(|stamp| (stamp.workbook, stamp.model)));
    Effect::new(move |_| {
        // Every change of the workbook can change a scenario.
        let Some(workbook) = cut.get().map(|(workbook, _)| workbook) else { return };
        newest.update_value(|newest| *newest += 1);
        let turn = newest.get_value();
        if found.with_untracked(|(own, _)| *own != Some(workbook)) {
            found.set((Some(workbook), Vec::new()));
        }
        let wanted = move || newest.try_get_value() == Some(turn);
        session.ask_once_with_budget(query::Inventory { kinds: vec![InventoryKind::Scenarios] }, BUDGET, move |answer| {
            if !wanted() {
                return;
            }
            let listed = match answer {
                Ok(answer) => answer.body,
                Err(reason) => return unread.set(Some(dna_kit::refusal_text(reason))),
            };
            // The scenarios of a worksheet stand together.
            let mut sheets: Vec<Sheet> = listed.into_iter().rev().filter_map(|item| match item {
                InventoryItem::Scenario(scenario) => Some(scenario.sheet),
                _ => None,
            }).collect();
            sheets.dedup();
            next_cases(session, sheets, Vec::new(), wanted, move |answer| match answer {
                Ok(cases) => { unread.set(None); found.set((Some(workbook), cases)); }
                Err(reason) => unread.set(Some(reason)),
            });
        });
    });
    (Memo::new(move |_| found.with(|(_, cases)| cases.clone())), unread)
}

/// Reads the scenarios of one worksheet after the other, from the last of `sheets`, as long as they are `wanted`.
fn next_cases(
    session: Session, mut sheets: Vec<Sheet>, mut cases: Vec<Case>, wanted: impl Fn() -> bool + 'static,
    done: impl FnOnce(Result<Vec<Case>, String>) + 'static,
) {
    let Some(sheet) = sheets.pop() else { return done(Ok(cases)) };
    session.ask_once_with_budget(query::ScenarioCasesOf { sheet }, BUDGET, move |answer| {
        if !wanted() {
            return;
        }
        match answer {
            Ok(answer) => {
                for found in answer.body {
                    let (name, sheet, fixed) = (found.scenario.name, found.scenario.sheet, found.scenario.fixed);
                    match cases.iter_mut().find(|case| same_name(&case.name, &name)) {
                        Some(case) => { case.values.extend(found.values); case.sheets.push(sheet); case.fixed |= fixed; }
                        None => cases.push(Case { name, values: found.values, sheets: vec![sheet], fixed }),
                    }
                }
                next_cases(session, sheets, cases, wanted, done);
            }
            Err(reason) => done(Err(dna_kit::refusal_text(reason))),
        }
    });
}

fn draw(told: &Told<About>, labels: &BTreeMap<Key, String>, sure: Option<Arc<Sure>>) -> Drawn {
    let about = &told.about;
    // Runs of other results or cases are on their way out.
    let sure = sure.filter(|sure| {
        sure.about.results.iter().eq(about.results.iter().map(|result| &result.at)) && sure.about.cases == about.cases
    });
    let mut every_cell: Vec<Called> = about.inputs.iter().map(|input| Called { at: input.at, label: input.label.clone() }).collect();
    for at in about.cases.iter().flat_map(|case| case.values.iter().map(|(at, _)| at)).chain(about.trial.keys()) {
        if !every_cell.iter().any(|cell| cell.at == *at) {
            every_cell.push(Called { at: *at, label: labels.get(at).cloned().unwrap_or_else(|| address(*at)) });
        }
    }
    let results = |state: usize| about.results.iter().map(|result| told.shown(state, result.at).cloned().unwrap_or_default()).collect::<Vec<_>>();
    // Only what differs from the worksheet is told of a case.
    let changes = |state: usize, cells: &[Key]| cells.iter().filter_map(|at| {
        let own = told.shown(state, *at)?;
        (told.shown(0, *at) != Some(own)).then(|| {
            (labels.get(at).cloned().unwrap_or_else(|| address(*at)), if own.text.is_empty() { "nothing".into() } else { model::exact(own) })
        })
    }).collect::<Vec<_>>();
    let cells = |case: &Case| case.values.iter().map(|(at, _)| *at).collect::<Vec<_>>();
    // What a person tries is told with every digit.
    let line = |name: Option<String>, state: usize, cells: &[Key], own: bool| Line {
        name, changes: changes(state, cells), results: results(state),
        cells: every_cell.iter().map(|cell| told.shown(state, cell.at).cloned().unwrap_or_default())
            .map(|shown| if own { Shown { text: model::exact(&shown), ..shown } } else { shown }).collect(),
    };
    let cases: Vec<_> = about.cases.iter().enumerate().map(|(at, case)| line(Some(case.name.clone()), at + 1, &cells(case), false)).collect();
    let base = about.cases.len() + 1;
    let trial = (!about.trial.is_empty()).then(|| {
        let mut own: Vec<Key> = about.cases.iter().filter(|case| Some(&case.name) == about.case.as_ref()).flat_map(cells).collect();
        own.extend(about.trial.keys().filter(|at| !own.contains(at)).copied().collect::<Vec<_>>());
        line(about.case.clone(), base, &own, true)
    });
    let mut state = base + 1;
    let curves: Vec<Vec<Curve>> = about.inputs.iter().zip(&about.sweeps).map(|(input, values)| {
        let own = about.results.iter().map(|result| Curve(values.iter().enumerate().map(|(at, value)| {
            let shown = |cell| told.shown(state + at, cell).cloned().unwrap_or_default();
            (*value, shown(input.at), shown(result.at))
        }).collect())).collect();
        state += values.len();
        own
    }).collect();
    let field = about.pair.map(|(across, up)| Field {
        across, up,
        heights: about.results.iter().map(|result| (0..model::FIELD).map(|row| (0..model::FIELD).map(|column| {
            told.shown(state + row * model::FIELD + column, result.at).cloned().unwrap_or_default()
        }).collect()).collect()).collect(),
    });
    let mut scales = Vec::new();
    let mut ends = Vec::new();
    for at in 0..about.results.len() {
        let every = || (0..=base).map(|state| told.states[state].get(told.place(about.results[at].at).unwrap_or(usize::MAX)))
            .chain(curves.iter().flat_map(|own| own[at].0.iter().map(|(_, _, shown)| Some(shown)))).flatten();
        let dots: Vec<_> = sure.iter().flat_map(|sure| &sure.spreads).filter_map(|line| line.get(at)).filter(|spread| spread.moves()).flat_map(|spread| spread.dots()).collect();
        let scale = Scale::over(every().filter_map(|shown| shown.number).chain(about.targets[at]).chain(dots.iter().map(|dot| dot.0)));
        let text = |value: f64| every().find(|shown| shown.number == Some(value)).map(|shown| shown.text.clone())
            .or_else(|| dots.iter().find(|dot| dot.0 == value).map(|dot| dot.1.clone())).unwrap_or_else(|| value.to_string());
        ends.push(scale.map_or_else(Default::default, |scale| (text(scale.low), text(scale.high))));
        scales.push(scale);
    }
    Drawn {
        now: line(None, 0, &[], false), trial, scales, ends, curves, field,
        at: about.inputs.iter().map(|input| told.shown(base, input.at).cloned().unwrap_or_default()).collect(),
        here: results(base),
        about: Arc::new(about.clone()),
        cells: every_cell.clone(),
        cases, sure,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capitals_make_no_other_case() {
        assert!(same_name("Best", "best") && same_name("ÉTÉ", "Été"));
        assert!(!same_name("Best", "Best 2") && !same_name("Été", "Ete"));
    }

    #[test]
    fn cells_with_the_same_text_are_told_apart() {
        let sheets = [("June".to_owned(), calc_skin::grid::Sheet(0, 1)), ("July".to_owned(), calc_skin::grid::Sheet(0, 2))];
        let mut called = [(Key(0, 1, 3, 2), "Hours"), (Key(0, 1, 4, 2), "Hours"), (Key(0, 1, 5, 2), "Rate"), (Key(0, 2, 5, 2), "Rate"), (Key(0, 1, 6, 2), "Price")].map(|(at, label)| (at, label.to_owned()));
        tell_apart(called.iter_mut().map(|(at, label)| (*at, label)).collect(), &sheets);
        assert_eq!(called.map(|(_, label)| label), ["Hours (B3)", "Hours (B4)", "Rate (June B5)", "Rate (July B5)", "Price"]);
    }
}
