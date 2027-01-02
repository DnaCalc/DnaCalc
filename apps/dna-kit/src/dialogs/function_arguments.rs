//! Function Arguments: a box for each argument of one call, with the value of each and of the formula beside them. It
//! opens after a function was chosen, and on a call that stands in a formula already.

use super::insert_function::{WHEN, facts, page_of};
use crate::addin_menus::lasting;
use crate::dialog::piece::{BOX, Piece, known};
use crate::dialog::{self, Commit, Family, Field, FieldId, Kind, Own, Picks, Spec, State, Tab, Target, Value};
use crate::formula_bar::FormulaBar;
use crate::{Live, Session};
use calc_catalogue::named;
use calc_formula_kernel::{TextSpan, assist, display::parse_address, parse_formula};
use calc_skin::{Batch, Coverage, FunctionFacts, FunctionList, InventoryItem, InventoryKind, ModelChange, TableInfo, grid::Key, query};
use dna_skin_runtime::client::{DRAWING_BUDGET, Watch};
use leptos::prelude::*;
use std::collections::BTreeMap;

const ID: &str = "function-arguments";
/// What stands beside a box whose text is no name that the workbook knows.
const NO_NAME: &str = "= #NAME?";
const PART: FieldId = "function-arguments.part";
const HELP: FieldId = "function-arguments.help";
/// Never shown: the function, the formula before and after its call, how many arguments the call came with, the first box
/// on show, and whether the formula was being typed when the dialog opened.
const NAME: FieldId = "function-arguments.name";
/// The bar at the bottom, about calling macros and add-in functions for the values in the dialog.
const CALLS: FieldId = "function-arguments.calls";
const FACTS: FieldId = "function-arguments.facts";
const BEFORE: FieldId = "function-arguments.before";
const AFTER: FieldId = "function-arguments.after";
const GIVEN: FieldId = "function-arguments.given";
const TOP: FieldId = "function-arguments.top";
const TYPED: FieldId = "function-arguments.typed";
/// Never shown either: the names and tables of the workbook, a line for each, or `*` where they are not all known.
const NAMES: FieldId = "function-arguments.names";

/// How many boxes stand under each other. The others come when the last or the first of them is reached.
const ROWS: usize = 6;
const MOST: usize = 255;
const WIDTH: f64 = 370.;

/// One call in the formula of a cell, taken apart.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Call {
    pub name: String,
    pub before: String,
    pub after: String,
    pub arguments: Vec<String>,
    /// Whether the call has its closing bracket. In one without it, an empty argument at the end is still to be typed.
    pub closed: bool,
}

/// The call that the dialog opens on, its cell, and the text that was being typed there.
#[derive(Clone, Copy, Default)]
struct Held(RwSignal<Option<(Key, Call, Option<String>)>>);

#[derive(Clone, Copy, Default)]
struct Asked(RwSignal<Option<Watch<query::FunctionsOf>>>);

#[derive(Clone, Copy, Default)]
struct Named(RwSignal<Option<Watch<query::Inventory>>>);

/// What parts of formulas have come to, or why the workbook gives no value for them.
#[derive(Clone, Copy, Default)]
struct Values(RwSignal<BTreeMap<String, Result<String, String>>>);

/// Whether the person has suspended the calls, for as long as the page is there, and how many parts wait for an answer.
#[derive(Clone, Copy, Default)]
struct Calls {
    suspended: RwSignal<bool>,
    waiting: RwSignal<usize>,
}

pub static FAMILY: Family = Family {
    id: ID,
    command: "classic.function-arguments",
    label: "Function Arguments",
    chords: &[],
    when: WHEN,
    target: |session| {
        let (at, call, typed) = here(session).ok_or("Put the caret in a function, or select a cell with one.")?;
        take(session, at, call, typed)
    },
    spec: |_| Spec {
        id: ID,
        title: "Function Arguments",
        accept: "OK",
        tabs: vec![Tab { id: ID, label: "Function Arguments", fields: fields(&FunctionFacts::default(), 1) }],
    },
    begin: |session, _| {
        session.local::<Values>().0.set(BTreeMap::new());
        let kinds = vec![InventoryKind::Names, InventoryKind::Tables];
        session.local::<Named>().0.set(Some(session.watch(query::Inventory { kinds })));
        let own = session.local::<Held>().0.with_untracked(|held| held.as_ref().is_some_and(|(_, call, _)| named(&call.name).is_none()));
        if own {
            session.local::<Asked>().0.set(Some(session.watch_with_budget(query::FunctionsOf {}, DRAWING_BUDGET)));
        }
    },
    poll: |session, _, state| {
        let names = match session.local::<Named>().0.get_untracked().map(|watch| session.read(watch)) {
            Some(Live::Loading | Live::Idle) => return Live::Loading,
            Some(Live::Ready(answer)) if answer.coverage == Coverage::Complete => {
                let names = answer.body.iter().filter_map(|item| match item {
                    InventoryItem::Name { name, .. } | InventoryItem::Table(TableInfo { name, .. }) => Some(name.as_str()),
                    _ => None,
                });
                names.collect::<Vec<_>>().join("\n")
            }
            _ => "*".into(),
        };
        let own = match session.local::<Asked>().0.get_untracked().map(|watch| session.read(watch)) {
            Some(Live::Loading | Live::Idle) => return Live::Loading,
            Some(Live::Ready(answer)) => answer.body,
            _ => FunctionList::default(),
        };
        if let Some((_, call, typed)) = session.local::<Held>().0.get_untracked() {
            fill(state, &call, typed.is_some(), &own);
            state.set_text(NAMES, names);
        }
        Live::Ready(())
    },
    end: |session| {
        session.local::<Held>().0.set(None);
        session.local::<FormulaBar>().set_building(None);
        if let Some(watch) = session.local::<Named>().0.try_update(Option::take).flatten() {
            session.unwatch(watch);
        }
        if let Some(watch) = session.local::<Asked>().0.try_update(Option::take).flatten() {
            session.unwatch(watch);
        }
    },
    enabled: |state, field| field != HELP || help_page(state).is_some(),
    shown: |state, field| match place(field) {
        Some(at) => (top(state)..top(state) + ROWS).contains(&at),
        None => matches!(field, PART | HELP) || field == CALLS && !functions(&texts(state).whole).is_empty(),
    },
    changed: |state, field| {
        // That there is no such name was said of the text before: of `Rat`, not of `Rate`.
        if let Some(value) = place(field).map(value_id).filter(|value| *value != field && state.text(value) == NO_NAME) {
            state.set_text(value, "");
        }
        // The box after the last one comes when that has something in it.
        let count = count(state);
        if place(field) == Some(count - 1) && !state.text(field).trim().is_empty() {
            let facts = told(state);
            if count < most(&facts) {
                state.spec.tabs[0].fields = fields(&facts, count + 1);
            }
        }
    },
    press: Family::unlinked,
    act: |_, state, field| {
        if field == HELP && let Some(page) = help_page(state) {
            dialog::open_page(&page);
        }
    },
    commit,
    done: Family::no_done,
    modal: true,
};

static OWN: Own = Own { start, ..Own::drawn(draw) };
static BAR: Own = Own {
    hear: |session, event| {
        if let dna_forms::Event::Pressed { .. } = event {
            let calls = session.local::<Calls>();
            calls.suspended.update(|suspended| *suspended = !*suspended);
            if !calls.suspended.get_untracked() {
                // What was asked meanwhile has no value for want of the calls.
                session.local::<Values>().0.update(|values| values.retain(|_, value| value.is_ok()));
            }
        }
    },
    ..Own::drawn(draw_bar)
};

/// Opens the dialog on `call` in the cell `at`. `typed` is what is being typed there: it goes, and Cancel brings it back.
pub(crate) fn open(session: Session, at: Key, call: Call, typed: Option<String>) -> Result<(), String> {
    dialog::open_with_target(session, &FAMILY, || take(session, at, call, typed))
}

fn take(session: Session, at: Key, call: Call, typed: Option<String>) -> Result<Target, String> {
    let target = Target { active: at, ..Target::selection(session)? };
    if typed.is_some() {
        session.drop_draft();
    }
    session.local::<Held>().0.set(Some((at, call, typed)));
    Ok(target)
}

/// What was being typed when the dialog opened, and where.
pub(crate) fn typed(session: Session) -> Option<(Key, String)> {
    session.local::<Held>().0.with_untracked(|held| {
        let (at, _, typed) = held.as_ref()?;
        Some((*at, typed.clone()?))
    })
}

/// The call that the caret is in while a formula is typed, or else the first one of the active cell.
pub(crate) fn here(session: Session) -> Option<(Key, Call, Option<String>)> {
    if let Some(draft) = session.draft_insertion() {
        let (at, text, (caret, _)) = draft.place(session)?;
        return Some((at, call(&text, Some(caret))?, Some(text)));
    }
    let entry = session.active_entry().filter(|entry| entry.formula)?;
    Some((session.active()?, call(&entry.input, None)?, None))
}

/// Whether the function has arguments that a box can hold. LET and LAMBDA name things in theirs.
pub(crate) fn asks(name: &str) -> bool {
    assist::binding_form(name).is_none() && assist::function_named(name).and_then(|function| named(function.spelling())).is_none_or(|function| function.arity().max > 0)
}

/// The innermost call that `caret` is in, in UTF-16 units, or without a caret the first one of the formula.
fn call(text: &str, caret: Option<usize>) -> Option<Call> {
    if !text.starts_with('=') {
        return None;
    }
    let tree = parse_formula(text);
    let site = match caret {
        Some(caret) => assist::call_at(&tree, caret).filter(|site| asks(&site.callee)),
        None => assist::highlight(text).into_iter().filter(|run| run.role == assist::TokenRole::Function)
            .filter_map(|run| assist::call_at(&tree, run.span.end() + 1).filter(|site| site.callee_span == run.span))
            .find(|site| asks(&site.callee)),
    }?;
    let units: Vec<u16> = text.encode_utf16().collect();
    let part = |span: std::ops::Range<usize>| units.get(span).map(String::from_utf16_lossy).unwrap_or_default();
    let end = site.call_span.end();
    Some(Call {
        closed: assist::call_at(&tree, end).is_none_or(|at_end| at_end.call_span != site.call_span),
        name: site.target.map_or(site.callee, |function| function.spelling().to_owned()),
        before: part(0..site.call_span.start),
        after: part(end..units.len()),
        arguments: assist::argument_spans(&tree, site.call_span).into_iter()
            .map(|TextSpan { start, len }| part(start..start + len).trim().to_owned()).collect(),
    })
}

fn argument_id(at: usize) -> FieldId {
    lasting(&format!("{ID}.{at}"))
}

fn value_id(at: usize) -> FieldId {
    lasting(&format!("{ID}.{at}.value"))
}

/// The argument that a box or the value beside it is for.
fn place(field: FieldId) -> Option<usize> {
    let rest = field.strip_prefix(ID)?.strip_prefix('.')?;
    rest.strip_suffix(".value").unwrap_or(rest).parse().ok()
}

/// The name of the argument at `at`, what it is for, and whether it may be left out.
fn argument(facts: &FunctionFacts, at: usize) -> (String, String, bool) {
    if let Some(argument) = facts.arguments.get(at) {
        return (argument.name.clone(), argument.description.clone(), argument.optional);
    }
    let Some(last) = facts.arguments.len().checked_sub(1) else {
        return (format!("Argument {}", at + 1), String::new(), false);
    };
    let base = |name: &str| name.trim_end_matches(|letter: char| letter.is_ascii_digit()).to_owned();
    // `criteria_range1, criteria1` come in turn. Else it is the last argument again.
    let groups = named(&facts.name).and_then(|function| function.groups());
    let (of, number) = match groups.and_then(|groups| Some((groups.parameter(at)?, (at - groups.from) / groups.size + 1))) {
        Some(group) => group,
        None => {
            let name = &facts.arguments[last].name;
            (last, name[base(name).len()..].parse::<usize>().unwrap_or(1) + at - last)
        }
    };
    let of = facts.arguments.get(of).unwrap_or(&facts.arguments[last]);
    (format!("{}{number}", base(&of.name)), of.description.clone(), true)
}

/// How many arguments the function takes at most.
fn most(facts: &FunctionFacts) -> usize {
    let open = facts.arguments.last().is_none_or(|last| last.repeats);
    named(&facts.name).map_or(if open { MOST } else { facts.arguments.len() }, |function| function.arity().max.min(MOST))
}

fn fields(facts: &FunctionFacts, count: usize) -> Vec<Field> {
    let group = lasting(&facts.name);
    let mut fields: Vec<Field> = (0..count).flat_map(|at| {
        let (name, _, optional) = argument(facts, at);
        let label = if optional { format!("[{name}]") } else { name }.replace('&', "&&");
        [
            Field::new(argument_id(at), lasting(&label), Kind::Edit { max_length: 8_192 }).picks(Picks::Argument).in_group(group),
            Field::new(value_id(at), "", Kind::Note).after().in_group(group),
        ]
    }).collect();
    fields.push(Field::new(PART, "", Kind::Own(&OWN)));
    fields.push(Field::new(HELP, "&Help on this function", Kind::Button));
    fields.push(Field::new(CALLS, "", Kind::Own(&BAR)));
    fields.extend([NAME, FACTS, BEFORE, AFTER, GIVEN, TOP, TYPED, NAMES].map(|id| Field::new(id, "", Kind::Edit { max_length: 0 })));
    fields
}

fn fill(state: &mut State, call: &Call, typed: bool, own: &FunctionList) {
    let facts = named(&call.name).map(facts)
        .or_else(|| own.functions.iter().find(|one| one.name.eq_ignore_ascii_case(&call.name)).cloned())
        .unwrap_or_else(|| FunctionFacts { name: call.name.clone(), ..FunctionFacts::default() });
    let repeats = facts.arguments.last().is_none_or(|last| last.repeats);
    let given = call.arguments.len();
    // A call with more arguments than the function takes shows them all.
    let count = facts.arguments.len().max((given + usize::from(repeats)).min(most(&facts))).max(given).max(1);
    state.spec.tabs[0].fields = fields(&facts, count);
    for (at, text) in call.arguments.iter().enumerate() {
        state.set_text(argument_id(at), text);
    }
    state.set_text(NAME, &facts.name);
    state.set_text(FACTS, serde_json::to_string(&facts).unwrap_or_default());
    state.set_text(BEFORE, &call.before);
    state.set_text(AFTER, &call.after);
    state.set_text(GIVEN, &if call.closed { given } else { 0 }.to_string());
    state.set_text(TOP, "0");
    state.set_text(TYPED, if typed { "yes" } else { "" });
}

fn told(state: &State) -> FunctionFacts {
    serde_json::from_str(state.text(FACTS)).unwrap_or_default()
}

fn top(state: &State) -> usize {
    state.text(TOP).parse().unwrap_or(0)
}

fn count(state: &State) -> usize {
    state.spec.tabs[0].fields.iter().filter(|field| field.picks.is_some()).count()
}

fn help_page(state: &State) -> Option<String> {
    page_of(state.text(NAME), &told(state))
}

/// Whether the call stands in a LET or LAMBDA, whose names have no value here.
fn within_names(state: &State) -> bool {
    assist::highlight(state.text(BEFORE)).iter()
        .any(|run| run.role == assist::TokenRole::Function && assist::binding_form(&run.text).is_some())
}

/// What a box holds, as the formula gets it. What the person wrote without its quotes, such as `>5` or `north`, gets
/// them, as in Excel.
fn meant(state: &State, at: usize) -> String {
    let text = state.text(argument_id(at)).trim();
    if !state.changed(argument_id(at)) || text.is_empty() || text.contains(['"', '(', ')', '{', '}', ',']) {
        return text.to_owned();
    }
    let reads = |text: &str| parse_formula(&format!("={text}")).diagnostics().is_empty();
    if let Some(rest) = text.strip_prefix('=').filter(|rest| !rest.is_empty() && reads(rest)) {
        return rest.to_owned();
    }
    let words = text.chars().all(|letter| letter.is_alphanumeric() || " _.-'".contains(letter));
    // A cell or a name can hold #NAME? itself: then `A1-1` and `Birds` are formulas all the same.
    let names = state.text(NAMES);
    let known = |word: &str| parse_address(word).is_some() || names == "*" || names.lines().any(|name| calc_skin::names::defined_names_equal(name, word));
    let unknown = words && state.text(value_id(at)) == NO_NAME && !text.split([' ', '-', '\'']).any(known) && !within_names(state);
    if unknown || text.starts_with(['<', '>', '=', '*', '?', '~']) && !reads(text) { format!("\"{text}\"") } else { text.to_owned() }
}

/// The call with what the boxes hold. The empty ones at the end are left out, except an argument that the call came with
/// empty and that nobody cleared: `AVERAGE(2,)` is not `AVERAGE(2)`.
fn built(state: &State, text: impl Fn(usize) -> String) -> String {
    let mut arguments: Vec<String> = (0..count(state)).map(text).collect();
    let given = state.text(GIVEN).parse().unwrap_or(0);
    while arguments.last().is_some_and(|last| last.is_empty()) && (arguments.len() > given || state.changed(argument_id(arguments.len() - 1))) {
        arguments.pop();
    }
    format!("{}({})", state.text(NAME), arguments.join(","))
}

fn whole(state: &State, call: &str) -> String {
    format!("{}{call}{}", state.text(BEFORE), state.text(AFTER))
}

/// Whether the text is one argument of a call, and a whole one.
fn single(text: &str) -> bool {
    let call = format!("=F({text})");
    let length = call.encode_utf16().count();
    let tree = parse_formula(&call);
    tree.diagnostics().is_empty() && assist::call_at(&tree, 3).is_some_and(|site| {
        site.call_span.start == 1 && site.call_span.end() == length && assist::argument_spans(&tree, site.call_span).len() == 1
    })
}

/// Whether something of the formula is still to be typed.
fn unfinished(formula: &str) -> bool {
    let tree = parse_formula(formula);
    !tree.diagnostics().is_empty() || assist::call_at(&tree, formula.encode_utf16().count()).is_some()
}

fn commit(state: &State, target: &Target) -> Result<Commit, String> {
    for at in 0..count(state) {
        let text = meant(state, at);
        if !text.is_empty() && !single(&text) {
            return Err(format!("Check {}: it needs one value, reference or complete formula.", argument(&told(state), at).0));
        }
    }
    let formula = whole(state, &built(state, |at| meant(state, at)));
    // The rest of a formula that was being typed goes on.
    if !state.text(TYPED).is_empty() && unfinished(&formula) {
        return Ok(Commit::Draft(formula));
    }
    let batch: Batch = target.batch("Function Arguments", ModelChange::Enter { at: target.active, text: formula, over: false });
    Ok(Commit::Edit(batch))
}

/// What the values are worked out for.
#[derive(Clone, PartialEq)]
struct Texts {
    arguments: Vec<String>,
    call: String,
    whole: String,
}

fn texts(state: &State) -> Texts {
    let arguments: Vec<String> = (0..count(state)).map(|at| meant(state, at)).collect();
    let call = built(state, |at| arguments[at].clone());
    Texts { whole: whole(state, &call), call, arguments }
}

/// Follows the boxes while the dialog is open: the formula bar, the values, and which boxes show.
fn start(session: Session) {
    let bar = session.local::<FormulaBar>();
    let values = session.local::<Values>().0;
    let ready = move || dialog::read(session, |state| !state.text(NAME).is_empty()) == Some(true);
    let now = Memo::new(move |_| ready().then(|| dialog::read(session, texts)).flatten());
    Effect::new(move |_| bar.set_building(now.get().map(|now| now.whole)));
    // A value holds for one state of the workbook.
    let stamp = Memo::new(move |_| session.stamp().map(|stamp| (stamp.model, stamp.calc)));
    let suspended = session.local::<Calls>().suspended;
    let turn = StoredValue::new(0_u32);
    Effect::new(move |seen: Option<_>| {
        let at = stamp.get();
        if seen.is_some_and(|seen| seen != at) {
            values.set(BTreeMap::new());
        }
        suspended.track();
        let Some(now) = now.get() else { return at };
        turn.update_value(|turn| *turn += 1);
        let mine = turn.get_value();
        set_timeout(move || if turn.try_get_value() == Some(mine) { evaluate(session, &now) }, std::time::Duration::from_millis(150));
        at
    });
    Effect::new(move |_| {
        let Some(now) = now.get() else { return };
        let focused = dialog::focused(session);
        let held = untrack(|| dialog::state(session)).map(|state| (0..now.arguments.len()).map(|at| state.text(argument_id(at)).trim().to_owned()).collect::<Vec<_>>());
        values.with(|values| for (at, text) in now.arguments.iter().enumerate() {
            let held = held.as_ref().map_or(text, |held| &held[at]);
            if let Some(note) = noted(held, text, values) {
                dialog::note(session, value_id(at), note);
            }
        });
        // A box that the person has left shows its text as the formula has it.
        let Some(state) = dialog::state(session) else { return };
        for at in 0..count(&state) {
            let text = meant(&state, at);
            if focused != Some(argument_id(at)) && state.changed(argument_id(at)) && text != state.text(argument_id(at)).trim() {
                dialog::change(session, argument_id(at), Value::Text(text));
            }
        }
    });
    Effect::new(move |_| {
        let Some(at) = dialog::focused(session).and_then(place) else { return };
        let Some((top, count)) = dialog::read(session, |state| (top(state), count(state))) else { return };
        if at + 1 == top + ROWS && at + 1 < count {
            dialog::note(session, TOP, (top + 1).to_string());
        } else if at == top && top > 0 {
            dialog::note(session, TOP, (top - 1).to_string());
        }
    });
}

/// What stands beside a box that holds `held`, which the formula gets as `text`; `None` while the value isn't known.
/// Beside a word without quotes it stays #NAME?, because that is why the formula gets the word as text (`meant`).
fn noted(held: &str, text: &str, values: &BTreeMap<String, Result<String, String>>) -> Option<String> {
    if text.is_empty() {
        return Some(String::new());
    }
    let unknown = held != text && values.get(held).is_some_and(|value| value.as_deref() == Ok("#NAME?"));
    values.get(if unknown { held } else { text }).map(|value| value.as_ref().map(|value| format!("= {value}")).unwrap_or_default())
}

/// Asks the workbook for what the boxes, the call and the formula come to.
fn evaluate(session: Session, now: &Texts) {
    let values = session.local::<Values>().0;
    let Some((state, target)) = dialog::state(session).filter(|state| state.spec.id == ID).zip(dialog::target(session)) else { return };
    let names = within_names(&state);
    let mut parts: Vec<&str> = if names { Vec::new() } else { now.arguments.iter().map(String::as_str).filter(|text| single(text)).collect() };
    if !names {
        parts.push(&now.call);
    }
    parts.extend(now.whole.strip_prefix('=').filter(|_| !unfinished(&now.whole)));
    parts.sort_unstable();
    parts.dedup();
    let stamp = session.stamp();
    let calling = session.local::<Calls>();
    let calls = !calling.suspended.get_untracked();
    for part in parts {
        if values.with_untracked(|values| values.contains_key(part)) {
            continue;
        }
        let part = part.to_owned();
        let asked = query::EvaluateDraftPart { at: target.active, formula: format!("={part}"), start: 1, len: part.encode_utf16().count(), calls };
        calling.waiting.update(|waiting| *waiting += 1);
        session.ask_once(asked, move |answer| {
            calling.waiting.update(|waiting| *waiting = waiting.saturating_sub(1));
            if untrack(|| session.stamp()) == stamp {
                values.update(|values| { values.insert(part, answer.map(|answer| answer.body.literal).map_err(crate::refusal_text)); });
            }
        });
    }
}

/// The macros and add-in functions that `formula` calls, each once.
fn functions(formula: &str) -> Vec<String> {
    let units: Vec<u16> = formula.encode_utf16().collect();
    let mut names: Vec<String> = Vec::new();
    for run in assist::highlight(formula).into_iter().filter(|run| run.role == assist::TokenRole::Function) {
        let name = units.get(run.span.start..run.span.end()).map(String::from_utf16_lossy).unwrap_or_default();
        if named(&name).is_none() && !names.iter().any(|own| own.eq_ignore_ascii_case(&name)) {
            names.push(name);
        }
    }
    names
}

/// The bar at the bottom: whether macros and add-in functions are called for the values above. A click changes it.
fn draw_bar(session: Session) -> Piece {
    let mut piece = Piece::default();
    let Some(names) = dialog::read(session, |state| functions(&texts(state).whole)) else { return piece };
    let calls = session.local::<Calls>();
    let who = names.join(", ");
    let (doing, tip) = match (calls.suspended.get(), calls.waiting.get()) {
        (true, _) => ("suspended".to_owned(), format!("{who} isn't called for the values here. Click to go on.")),
        (false, 0) => ("ready".to_owned(), format!("DNA Calc calls {who} for the values here. Click to suspend it.")),
        (false, _) => (format!("calculating {who}"), format!("DNA Calc calls {who} for the values here. Click to suspend it.")),
    };
    let control = piece.put("calls", dna_forms::Kind::Button { default: false }, 0., 0., WIDTH, BOX);
    control.caption = format!("Values: {doing}");
    control.tip = tip;
    control.marks = known("function-calls");
    piece
}

/// What the function does, what the argument in hand is for, and the result.
fn draw(session: Session) -> Piece {
    const LINE: f64 = 12.;
    let mut piece = Piece::default();
    let Some((facts, now, top, count)) = dialog::read(session, |state| (told(state), texts(state), top(state), count(state))) else {
        return piece;
    };
    piece.width = WIDTH;
    let mut y = 0.;
    if count > ROWS {
        piece.text("range", &format!("Arguments {} to {}. Go on with Tab for the others.", top + 1, (top + ROWS).min(count)), 0., y, false, WIDTH);
        y += LINE + 4.;
    }
    let about = if facts.description.is_empty() { "Its author has not described this function." } else { &facts.description };
    let high = piece.text("about", about, 0., y, false, WIDTH).place.h;
    y += high.max(2. * LINE) + 4.;
    let at = dialog::focused(session).and_then(place).unwrap_or(0).min(count - 1);
    let (name, about, _) = argument(&facts, at);
    let after = piece.text("argument", &name, 0., y, true, WIDTH / 2.).place.w + 4.;
    let high = piece.text("argument-about", &about, after, y, false, WIDTH - after).place.h;
    y += high.max(3. * LINE) + 4.;
    // Before the last argument that it needs is there, the reason is no news.
    let given = (0..count).all(|at| !now.arguments[at].is_empty() || facts.arguments.get(at).is_none_or(|argument| argument.optional));
    let value = |label: &str, formula: &str| match session.local::<Values>().0.with(|values| values.get(formula).cloned()) {
        Some(Ok(value)) => format!("{label} = {value}"),
        Some(Err(reason)) if given => reason,
        _ => format!("{label} = "),
    };
    let mut result = |id: &str, text: String| {
        // The first of a long array is enough.
        let short: String = text.chars().take(130).collect();
        let text = if short.len() < text.len() { short + "…" } else { text };
        let control = piece.text(id, &text, 0., y, false, WIDTH);
        control.marks = dialog::piece::known(&format!("function-{id}"));
        y += control.place.h.max(LINE) + 2.;
    };
    if now.whole.strip_prefix('=') != Some(now.call.as_str()) {
        result("value", value(&facts.name, &now.call));
    }
    result("result", value("Formula result", now.whole.strip_prefix('=').unwrap_or_default()));
    piece.height = piece.height.max(y);
    piece
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::FunctionArgument;

    fn dialog(text: &str, caret: Option<usize>, own: &FunctionList) -> State {
        let call = call(text, caret).unwrap();
        let mut state = State::new(Spec {
            id: ID, title: "", accept: "OK", tabs: vec![Tab { id: ID, label: "", fields: fields(&FunctionFacts::default(), 1) }],
        }, []);
        fill(&mut state, &call, caret.is_some(), own);
        state.settle();
        state
    }

    fn write(state: &mut State, at: usize, text: &str) {
        state.set_text(argument_id(at), text);
        (FAMILY.changed)(state, argument_id(at));
    }

    fn labels(state: &State) -> Vec<&'static str> {
        state.spec.tabs[0].fields.iter().filter(|field| field.picks.is_some()).map(|field| field.label).collect()
    }

    fn formula(state: &State) -> String {
        texts(state).whole
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__the_call_at_the_caret_or_the_first_one_is_taken_apart() {
        let parts = |text, caret| call(text, caret).map(|call| (call.name, call.before, call.after, call.arguments.join("|")));
        let one = |name: &str, before: &str, after: &str, arguments: &str| Some((name.into(), before.into(), after.into(), arguments.into()));
        assert_eq!(parts("=1+sum(A1:A3, 2)*2", None), one("SUM", "=1+", "*2", "A1:A3|2"));
        assert_eq!(parts("=\"é😀\"&IF(A1,LEFT(\"é\",1),)", Some(18)), one("LEFT", "=\"é😀\"&IF(A1,", ",)", "\"é\"|1"));
        assert_eq!(parts("=IF(A1>0,SUM(", Some(13)), one("SUM", "=IF(A1>0,", "", ""));
        // What has no box to fill is passed over.
        assert_eq!(parts("=LET(x,PI(),ROUND(x,2))", None), one("ROUND", "=LET(x,PI(),", ")", "x|2"));
        assert_eq!([parts("=A1+B1", None), parts("SUM(1)", None), parts("=SUM(1)+2", Some(9)), parts("=pi()", Some(4))], [None, None, None, None]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__a_repeated_argument_gets_a_box_when_the_last_one_is_filled() {
        let none = FunctionList::default();
        let mut state = dialog("=SUM(", Some(5), &none);
        let first = labels(&state).len();
        write(&mut state, first - 1, "A1:A3");
        assert_eq!(labels(&state).len(), first + 1);
        assert_eq!(*labels(&state).last().unwrap(), format!("[number{}]", first + 1));
        let mut pairs = dialog("=SUMIFS(A1:A9,B1:B9,1,C1:C9,2,D1:D9,3)", None, &none);
        assert_eq!(labels(&pairs)[5..], ["[criteria_range3]", "[criteria3]", "[criteria_range4]"]);
        assert_eq!((FAMILY.shown)(&pairs, argument_id(ROWS)), false);
        pairs.set_text(TOP, "2");
        assert!((FAMILY.shown)(&pairs, argument_id(ROWS)) && !(FAMILY.shown)(&pairs, value_id(1)));
        // PMT has five and no more.
        let mut fixed = dialog("=PMT(1,2,3,4,5)", None, &none);
        write(&mut fixed, 4, "0");
        assert_eq!(labels(&fixed).len(), 5);
        let own = FunctionList { functions: vec![FunctionFacts {
            name: "AddThem".into(), arguments: vec![FunctionArgument { name: "part".into(), repeats: true, ..FunctionArgument::default() }],
            ..FunctionFacts::default()
        }] };
        assert_eq!(labels(&dialog("=addthem(1,2)", None, &own)), ["part", "[part2]", "[part3]"]);
        assert_eq!(labels(&dialog("=NotDescribed(1)", None, &own)), ["Argument 1", "Argument 2"]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__ok_enters_the_formula_or_goes_on_with_one_that_is_not_finished() {
        let none = FunctionList::default();
        let key = Key(0, 1, 5, 1);
        let target = Target {
            workbook: calc_skin::WorkbookId(1), revision: calc_skin::Revision(1), sheet: calc_skin::grid::Sheet(0, 1),
            areas: vec![calc_skin::grid::Area(key, key)], active: key,
        };
        let entered = |state: &State| match commit(state, &target) {
            Ok(Commit::Edit(batch)) => match &batch.changes[0] {
                calc_skin::Change::Model(ModelChange::Enter { at, text, .. }) if *at == key => format!("enters {text}"),
                other => panic!("{other:?}"),
            },
            Ok(Commit::Draft(text)) => format!("goes on with {text}"),
            Ok(other) => panic!("{other:?}"),
            Err(message) => message,
        };
        let mut state = dialog("=IF(A1>0,SUM(", Some(13), &none);
        write(&mut state, 0, "B1:B3");
        assert_eq!(entered(&state), "goes on with =IF(A1>0,SUM(B1:B3)");
        let mut state = dialog("=IF(A1>5,1,2)+1", None, &none);
        write(&mut state, 1, "");
        assert_eq!(entered(&state), "enters =IF(A1>5,,2)+1");
        write(&mut state, 2, " ");
        assert_eq!(entered(&state), "enters =IF(A1>5)+1");
        write(&mut state, 1, "1,2");
        assert_eq!(entered(&state), "Check value_if_true: it needs one value, reference or complete formula.");
        for wrong in ["1)+(2", "SUM(1", "2*"] {
            write(&mut state, 1, wrong);
            assert!(entered(&state).starts_with("Check "), "{wrong}");
        }
    }

    /// `AVERAGE(2,)` is not `AVERAGE(2)`, so OK leaves an empty argument that nobody cleared (empty-argument of the
    /// reviewer's findings).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_empty_argument_at_the_end_stays_unless_it_is_cleared() {
        let none = FunctionList::default();
        for text in [
            "=AVERAGE(2,)", "=IF(FALSE,1,)", "=VLOOKUP(2,{1,12;3,8},2,)", "=SUM(1,,)", "=1+IF(A1,,)*2", "=IF(TRUE,,19)", "=SUM()", "=NotDescribed(1,)",
        ] {
            assert_eq!(formula(&dialog(text, None, &none)), text);
        }
        // Also in a formula that is being typed, where the call itself is finished.
        assert_eq!(formula(&dialog("=AVERAGE(2,)", Some(10), &none)), "=AVERAGE(2,)");
        assert_eq!(formula(&dialog("=IF(A1,SUM(2,)", Some(12), &none)), "=IF(A1,SUM(2,)");
        // Another argument changes, and the last one gets a value and loses it.
        let mut state = dialog("=IF(FALSE,1,)", None, &none);
        write(&mut state, 0, "A1>5");
        assert_eq!(formula(&state), "=IF(A1>5,1,)");
        write(&mut state, 2, "7");
        assert_eq!(formula(&state), "=IF(A1>5,1,7)");
        write(&mut state, 2, "");
        assert_eq!(formula(&state), "=IF(A1>5,1,)");
        write(&mut state, 1, "");
        assert_eq!(formula(&state), "=IF(A1>5,,)");
        // What the person clears goes, and so does the place of one that was still to be typed.
        let mut state = dialog("=SUM(1,2,3)", None, &none);
        write(&mut state, 2, "");
        assert_eq!(formula(&state), "=SUM(1,2)");
        assert_eq!(formula(&dialog("=IF(A1,2,", Some(9), &none)), "=IF(A1,2)");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_6wuz0__the_bar_names_the_macros_and_addin_functions_of_the_formula() {
        assert_eq!(functions("=SUM(GetPrice(A1),getprice(B1))+Rate2(1)"), ["GetPrice", "Rate2"]);
        assert!(functions("=SUM(A1:A3)+IF(B1,1,2)").is_empty());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__text_written_without_its_quotes_gets_them() {
        let none = FunctionList::default();
        let mut state = dialog("=COUNTIF(A1:A9,Unknown)", None, &none);
        state.set_text(value_id(1), "= #NAME?");
        assert_eq!(formula(&state), "=COUNTIF(A1:A9,Unknown)", "a name that was there stays");
        for (text, wants) in [("north east", "\"north east\""), ("A1", "A1"), ("$b$2", "$b$2"), (">5", "\">5\""), ("<>", "\"<>\""), ("=B1", "B1"), ("\"x\"", "\"x\""), ("Foo(1)", "Foo(1)")] {
            write(&mut state, 1, text);
            state.set_text(value_id(1), NO_NAME);
            assert_eq!(formula(&state), format!("=COUNTIF(A1:A9,{wants})"));
        }
        // What was said of the letters before doesn't count for the whole word.
        write(&mut state, 1, "Rat");
        state.set_text(value_id(1), NO_NAME);
        write(&mut state, 1, "Rate");
        assert_eq!(formula(&state), "=COUNTIF(A1:A9,Rate)");
        state.set_text(value_id(1), "= 3");
        write(&mut state, 1, "Rate");
        assert_eq!(formula(&state), "=COUNTIF(A1:A9,Rate)");
    }

    /// The value of a word with its quotes took the quotes away again, without end.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_word_without_its_quotes_comes_to_rest() {
        let mut state = dialog("=LEN(1)", None, &FunctionList::default());
        let mut values = BTreeMap::new();
        for (word, wants) in [("abc", "=LEN(\"abc\")"), ("abcd", "=LEN(\"abcd\")"), ("Rate", "=LEN(Rate)"), (">5", "=LEN(\">5\")"), ("\"abc\"", "=LEN(\"abc\")")] {
            write(&mut state, 0, word);
            let rests = (0..8).any(|_| {
                let before = (meant(&state, 0), state.text(value_id(0)).to_owned());
                let value = match before.0.as_str() {
                    "Rate" => "3".to_owned(),
                    text if text.starts_with('"') => text.to_owned(),
                    _ => "#NAME?".to_owned(),
                };
                values.insert(before.0.clone(), Ok(value));
                if let Some(note) = noted(state.text(argument_id(0)).trim(), &before.0, &values) {
                    state.set_text(value_id(0), &note);
                }
                (meant(&state, 0), state.text(value_id(0)).to_owned()) == before
            });
            assert!(rests, "{word}");
            assert_eq!(formula(&state), wants);
        }
    }
}
