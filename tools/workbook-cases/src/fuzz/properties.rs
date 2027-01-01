//! What must hold of every workbook, whatever Excel says of its values. Each property compares the product
//! with itself, so none needs an Excel answer, and each names a kind of fault it is there to catch.

use super::always::{
    calculates_a_part, cuts_an_array, entered, never_taken, no_circle, reasoned, unasked, unowned,
};
use super::case::Case;
use super::explain::{Area, Facts, Moves, TableFacts, settled, unexplained, unkept};
use super::run::{
    Difference, Except, Run, State, Way, calculates, difference, open, run, start, state_of, take,
};
use super::texts::{Texts, areas_read, miswritten};
use crate::scenario::{
    At, DnaCell, DnaSheet, Drive, Standing, cell_name, key_at, parse_cell_ref, parse_range,
    parse_range_ref, sheet_id,
};
use calc_host::value::{CellKey, GridArea, SheetId};
use calc_host::{
    ArrayKind, DeltaMirror, HostDelta, HostSession, Interest, ProjectedCell, ProjectedValue,
    ProjectionRequest, SavePolicy, ScheduleRecord, SkinIntent, project, record_schedule,
    take_schedule,
};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Property {
    /// Nothing panics, and every calculation finishes.
    Sound,
    /// Under automatic calculation, and after Calculate, no formula is left out of date or with a value it did not
    /// calculate. Under manual calculation a formula may be out of date, but it always shows a value.
    Settled,
    /// A refused step changes nothing, and steps that Excel always takes are not refused.
    Refusal,
    /// After every step the values are those of a full rebuild: no dependency is lost.
    Fresh,
    /// Four threads give what one does.
    Threads,
    /// A calculation put aside after every formula gives what an undisturbed one does.
    Slices,
    /// Edits to the workbook opened from its file give what the same edits give where it was built.
    Loaded,
    /// The order the cells were entered in does not show.
    Order,
    /// A saved workbook opens as it was, with the values it had, and calculates to them again.
    Save,
    /// Undo goes back through every state, and redo forward again.
    Undo,
    /// A row or column inserted and deleted, or a sheet renamed or moved and put back, leaves no trace.
    ThereAndBack,
    /// A client told only of changes holds what a client that asks for every cell gets.
    Followed,
    /// A formula entered again as it is shown is the same formula.
    Reentry,
    /// The recalculations took only steps that the TLA+ model of the scheduler allows.
    Modelled,
    /// A formula shows what its text says of the values the cells it reads show, worked out apart from the engine.
    Explained,
    /// A step that only moves cells, or renames or hides something, leaves a formula its value.
    Kept,
    /// Under manual calculation a formula shows another value only where it was entered or calculated.
    Unasked,
    /// A macro that takes all the steps leaves the workbook as the steps do, and undoing it takes them all back.
    Macro,
    /// Formula texts are written as Excel writes them, and hold after a step what it makes of them.
    Written,
    /// Saving the workbook and opening it again between two steps does not show in what the later steps do.
    Reopened,
    /// Allowing iterative calculation changes nothing where no formula feeds itself.
    Iterated,
    /// Steps taken before the calculation of the one before has ended lead to the same workbook.
    Hasty,
    /// Data bars, charts and validation lists show what the cells show.
    Displays,
    /// Entries made as one group are undone one by one, each to what the one before it left.
    Grouped,
}

impl Property {
    pub const ALL: [Property; 24] = [
        Property::Sound,
        Property::Settled,
        Property::Refusal,
        Property::Fresh,
        Property::Threads,
        Property::Slices,
        Property::Loaded,
        Property::Order,
        Property::Save,
        Property::Undo,
        Property::ThereAndBack,
        Property::Followed,
        Property::Reentry,
        Property::Modelled,
        Property::Explained,
        Property::Kept,
        Property::Unasked,
        Property::Macro,
        Property::Written,
        Property::Reopened,
        Property::Iterated,
        Property::Hasty,
        Property::Displays,
        Property::Grouped,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Property::Sound => "sound",
            Property::Settled => "settled",
            Property::Refusal => "refusal",
            Property::Fresh => "fresh",
            Property::Threads => "threads",
            Property::Slices => "slices",
            Property::Loaded => "loaded",
            Property::Order => "order",
            Property::Save => "save",
            Property::Undo => "undo",
            Property::ThereAndBack => "there-and-back",
            Property::Followed => "followed",
            Property::Reentry => "reentry",
            Property::Modelled => "modelled",
            Property::Explained => "explained",
            Property::Kept => "kept",
            Property::Unasked => "unasked",
            Property::Macro => "macro",
            Property::Written => "written",
            Property::Reopened => "reopened",
            Property::Iterated => "iterated",
            Property::Hasty => "hasty",
            Property::Displays => "displays",
            Property::Grouped => "grouped",
        }
    }

    pub fn named(name: &str) -> Option<Property> {
        Property::ALL
            .into_iter()
            .find(|property| property.name() == name)
    }
}

/// A property that does not hold.
#[derive(Clone, Debug)]
pub(crate) struct Failure {
    pub property: Property,
    /// The kind of fault, without the cells and values of this case.
    pub kind: String,
    pub detail: String,
}

/// What checking a case gave.
#[derive(Debug, Default)]
pub(crate) struct Checked {
    pub failures: Vec<Failure>,
    /// Comparisons left out because arrays contended for the same cells, or a circular reference stood.
    pub skipped: usize,
    pub compared: usize,
    pub states: Vec<State>,
    pub refused_entries: Vec<(String, String)>,
    /// One run took so long that the properties that need further runs were left out.
    pub slow: bool,
}

/// A case with a longer run than this is not run again for each property, when several are asked for.
const SLOW: Duration = Duration::from_millis(400);

thread_local! {
    static PANIC: RefCell<Option<String>> = const { RefCell::new(None) };
    static GUARDED: Cell<bool> = const { Cell::new(false) };
}

/// Keeps where a panic of a checked case happened instead of printing it. Called once by a process that checks cases.
pub(crate) fn quiet_panics() {
    let others = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if !GUARDED.with(Cell::get) {
            return others(info);
        }
        let place = info.location().map_or_else(String::new, |at| {
            let file = at.file().replace('\\', "/");
            let file = file
                .find("crates/")
                .map_or(file.as_str(), |start| &file[start..])
                .to_owned();
            format!("{file}:{}", at.line())
        });
        let said = info.payload();
        let said = said
            .downcast_ref::<&str>()
            .map(|text| (*text).to_owned())
            .or_else(|| said.downcast_ref::<String>().cloned())
            .unwrap_or_default();
        PANIC.with(|held| *held.borrow_mut() = Some(format!("{place}: {said}")));
    }));
}

pub(crate) fn guarded<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, Failure> {
    let fail = |kind: String, detail: String| Failure {
        property: Property::Sound,
        kind,
        detail,
    };
    let within = GUARDED.with(|guarded| guarded.replace(true));
    let done = catch_unwind(AssertUnwindSafe(work));
    GUARDED.with(|guarded| guarded.set(within));
    match done {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(why)) => Err(fail(format!("no run: {}", without_numbers(&why)), why)),
        Err(_) => {
            let said = PANIC
                .with(|held| held.borrow_mut().take())
                .unwrap_or_default();
            let place = said.split(": ").next().unwrap_or_default().to_owned();
            Err(fail(format!("panic at {place}"), said))
        }
    }
}

fn without_numbers(text: &str) -> String {
    let mut out: String = text
        .chars()
        .map(|c| if c.is_ascii_digit() { '#' } else { c })
        .collect();
    while out.contains("##") {
        out = out.replace("##", "#");
    }
    out.truncate(out.char_indices().nth(120).map_or(out.len(), |(at, _)| at));
    out
}

fn class(value: &str) -> &str {
    match value.split_once(':') {
        // An error is told by its number, any other value by its type.
        Some(("e", _)) => value,
        Some((class, _)) => class,
        None => value,
    }
}

fn unlike(property: Property, at: &str, difference: &Difference) -> Failure {
    let Difference {
        what,
        place,
        left,
        right,
    } = difference;
    let kind = match *what {
        "value" => format!("value {} for {}", class(left), class(right)),
        what => what.to_owned(),
    };
    Failure {
        property,
        kind,
        detail: format!("{at}: {what} of {place}: {left}, not {right}"),
    }
}

fn step_text(case: &Case, state: usize) -> String {
    match state {
        0 => "as built".to_owned(),
        k => format!("after step {k} {}", Value::Array(case.steps[k - 1].clone())),
    }
}

/// Functions whose answer names a sheet or its place, or reads one by a text.
const SHEET_FUNCTIONS: [&str; 7] = [
    "CELL",
    "ADDRESS",
    "FORMULATEXT",
    "INDIRECT",
    "SHEET",
    "SHEETS",
    "LEN",
];

/// Judges the formulas a step can only have moved ([`unkept`]). Nothing is judged after a step that does more.
fn kept_by(step: &[Value], before: &State, after: &State) -> (usize, Option<(String, String)>) {
    let calm = |state: &State| {
        settled(state) && !state.circular && !state.book.manual && !state.tables_wait
    };
    match moves_of(step, before, after).filter(|_| calm(before) && calm(after)) {
        Some((moves, rigid)) => unkept(before, after, &*moves, rigid),
        None => (0, None),
    }
}

/// Whether `step` deletes all the data rows of a table. The table keeps one, so other rows go than the step names.
fn empties_a_table(step: &[Value], facts: &Facts) -> bool {
    let deleted = |place: usize| step.get(place).and_then(Value::as_u64);
    let (true, Some(first), Some(count)) = (step[0] == "delete-rows", deleted(2), deleted(3)) else {
        return false;
    };
    facts.tables.iter().any(|table| {
        let top = u64::from(table.area.first.0 + table.headers);
        let bottom = u64::from(table.area.last.0 - table.totals);
        first <= top && bottom < first + count
    })
}

/// Where a step puts each cell, and whether a range that grows or shrinks by it is left out of what is judged.
fn moves_of<'a>(
    step: &[Value],
    before: &'a State,
    after: &'a State,
) -> Option<(Box<Moves<'a>>, bool)> {
    let text = |place: usize| step.get(place).and_then(Value::as_str).unwrap_or_default();
    let number = |place: usize| step.get(place).and_then(Value::as_u64).unwrap_or(0) as u32;
    let place = |name: &str| {
        let sheets = &before.book.sheets;
        sheets
            .iter()
            .position(|sheet| sheet.name.eq_ignore_ascii_case(name))
    };
    let op = text(0);
    match op {
        "rename-name"
        | "table-rename"
        | "table-column-rename"
        | "hide-rows"
        | "show-rows"
        | "filter"
        | "filter-off"
        | "filter-again"
        | "number-format"
        | "table-unlist"
        | "calculate"
        | "rename-sheet" => Some((Box::new(|sheet, at| Some((sheet, at))), false)),
        "add-sheet" | "delete-sheet" | "move-sheet" => {
            let to = move |sheet: usize| {
                let name = &before.book.sheets.get(sheet)?.name;
                (after.book.sheets.iter()).position(|other| other.name == *name)
            };
            Some((Box::new(move |sheet, at| Some((to(sheet)?, at))), false))
        }
        "insert-rows" | "delete-rows" | "insert-cols" | "delete-cols" => {
            let (on, first, count) = (place(text(1))?, number(2), number(3));
            let (insert, rows) = (op.starts_with("insert"), op.ends_with("rows"));
            // A row that comes into a table gets the formulas of its columns.
            let within = |table: &TableFacts| {
                let area = &table.area;
                area.sheet == on && area.first.0 < first && first <= area.last.0
            };
            if insert && rows && before.facts.tables.iter().any(within) {
                return None;
            }
            let along = move |line: u32| match (insert, line >= first) {
                (_, false) => Some(line),
                (true, _) => Some(line + count),
                (false, _) => (line >= first + count).then(|| line - count),
            };
            let moves = move |sheet, at: At| {
                Some(match (sheet == on, rows) {
                    (false, _) => (sheet, at),
                    (_, true) => (sheet, (along(at.0)?, at.1)),
                    (_, false) => (sheet, (at.0, along(at.1)?)),
                })
            };
            Some((Box::new(moves), false))
        }
        "insert-cells" | "delete-cells" => {
            let range = parse_range_ref(text(1)).ok()?;
            let (on, first, last) = (place(&range.sheet)?, range.first, range.last);
            let (insert, down) = (op.starts_with("insert"), text(2) == "rows");
            let moves = move |sheet, at: At| {
                let (band, line, from, to) = if down {
                    ((first.1..=last.1).contains(&at.1), at.0, first.0, last.0)
                } else {
                    ((first.0..=last.0).contains(&at.0), at.1, first.1, last.1)
                };
                let count = to - from + 1;
                let line = match line >= from {
                    _ if sheet != on || !band => return Some((sheet, at)),
                    false => return Some((sheet, at)),
                    true if insert => line + count,
                    true if line <= to => return None,
                    true => line - count,
                };
                Some((sheet, if down { (line, at.1) } else { (at.0, line) }))
            };
            Some((Box::new(moves), true))
        }
        "cut" => {
            let from = parse_range_ref(text(1)).ok()?;
            let to = parse_cell_ref(text(2)).ok()?;
            let (source, target) = (place(&from.sheet)?, place(&to.sheet)?);
            let size = (from.last.0 - from.first.0, from.last.1 - from.first.1);
            let moves = move |sheet, at: At| {
                let within = |first: At| {
                    (first.0..=first.0 + size.0).contains(&at.0)
                        && (first.1..=first.1 + size.1).contains(&at.1)
                };
                if sheet == source && within(from.first) {
                    let at = (at.0 - from.first.0 + to.at.0, at.1 - from.first.1 + to.at.1);
                    return Some((target, at));
                }
                (sheet != target || !within(to.at)).then_some((sheet, at))
            };
            Some((Box::new(moves), true))
        }
        _ => None,
    }
}

/// What a state shows that no workbook may, whatever led to it: a formula without a value or left behind, a value
/// that no formula gives, a spill over a cell that holds something. A workbook that `waits` for a calculation may show
/// values that are out of date.
fn astray(state: &State, waits: bool, opened: bool) -> Option<(String, String)> {
    if let Some((what, detail)) = &state.overrun {
        return Some((format!("a spill covers {what}"), detail.clone()));
    }
    for sheet in &state.book.sheets {
        for (at, cell) in &sheet.cells {
            let kind = match &cell.standing {
                Standing::Stale(_) | Standing::Empty if waits && cell.holds_formula => {
                    "no value under manual calculation"
                }
                _ if waits => continue,
                Standing::Held(_) => "out of date",
                Standing::Stale(_) => "never calculated",
                Standing::FileCache => "a file's value",
                Standing::Empty if cell.holds_formula => "no value",
                _ => continue,
            };
            let detail = format!(
                "{}!{} {} shows {:?}, {}",
                sheet.name,
                cell_name(*at),
                cell.formula.as_deref().unwrap_or_default(),
                cell.value,
                cell.standing.label()
            );
            return Some((kind.to_owned(), detail));
        }
    }
    // An opened workbook does not say which formula gave each value of its file.
    if opened { None } else { unowned(state) }
}

struct Checker<'a> {
    case: &'a Case,
    /// How many of its steps are its own; the calculation of a workbook under manual calculation comes after.
    own_steps: usize,
    out: Checked,
}

/// The case without its steps from the first that adds a sheet some formula names already: Excel takes no such formula
/// before the sheet is there, it asks for a file.
fn without_late_sheets(case: &Case) -> Case {
    let late = |step: &Vec<Value>| {
        let name = (step[0] == "add-sheet")
            .then(|| step.get(1)?.as_str())
            .flatten();
        name.is_some_and(|name| {
            case.formulas().any(|text| text.contains(name))
                && !case.sheets.iter().any(|sheet| sheet.name.as_str() == name)
        })
    };
    let mut case = case.clone();
    if let Some(end) = case.steps.iter().position(late) {
        case.steps.truncate(end);
    }
    case
}

/// Checks `properties` of `case`. The plain run comes first; when it does not finish, nothing else is asked.
pub(crate) fn check(case: &Case, properties: &[Property]) -> Checked {
    let mut case = without_late_sheets(case);
    let own_steps = case.steps.len();
    // What a workbook under manual calculation has lost track of shows in its next calculation.
    let mut modes = (case.steps.iter().rev())
        .filter(|step| step[0] == "calc-mode" || step[0] == "except-tables");
    if (modes.next()).is_some_and(|step| step[0] == "except-tables" || step[1] == "manual") {
        case.steps.push(vec![json!("calculate")]);
    }
    let case = &case;
    let mut checker = Checker {
        case,
        own_steps,
        out: Checked::default(),
    };
    let began = Instant::now();
    let modelled = properties.contains(&Property::Modelled);
    if modelled {
        record_schedule();
    }
    let reread = properties.contains(&Property::Reentry);
    let plain = guarded(|| {
        run(
            case,
            Way {
                reread,
                ..Way::default()
            },
        )
    });
    let schedule = if modelled {
        take_schedule()
    } else {
        Vec::new()
    };
    let plain = match plain {
        Ok(plain) => plain,
        Err(failure) => {
            checker.out.failures.push(failure);
            return checker.out;
        }
    };
    let Run {
        session,
        states,
        refused_entries,
    } = plain;
    let mut session = Some(session);
    checker.out.refused_entries = refused_entries;
    checker.out.slow = properties.len() > 1 && began.elapsed() > SLOW;
    let by_the_way = array_reformatted(case, &states) || spill_row_hidden(case, &states) || format_read(case, &states)
        || used_range_read(case, &states);
    let whole_lines = fills_from_whole_lines(case);
    for property in properties {
        if checker.out.slow
            && !matches!(
                property,
                Property::Sound
                    | Property::Settled
                    | Property::Refusal
                    | Property::Modelled
                    | Property::Explained
                    | Property::Kept
                    | Property::Unasked
                    | Property::Written
            )
        {
            continue;
        }
        if by_the_way
            && !matches!(
                property,
                Property::Sound
                    | Property::Settled
                    | Property::Refusal
                    | Property::Followed
                    | Property::Modelled
                    | Property::Threads
                    | Property::Slices
            )
        {
            checker.out.skipped += 1;
            continue;
        }
        if whole_lines && matches!(property, Property::Loaded | Property::Reopened) {
            checker.out.skipped += 1;
            continue;
        }
        let judged = match property {
            Property::Sound => checker.sound(&states),
            // A recalculation that failed leaves cells without a value; it is reported already.
            Property::Settled
                if properties.contains(&Property::Sound) && !checker.out.failures.is_empty() =>
            {
                Ok(())
            }
            Property::Settled => checker.settled(&states),
            Property::Refusal => checker.refusal(&states),
            Property::Followed => checker.followed(&states),
            Property::Modelled => checker.modelled(&schedule),
            Property::Explained => checker.explained(&states),
            Property::Kept => checker.kept(&states),
            Property::Unasked => checker.unasked(&states),
            Property::Macro => checker.whole_macro(&states),
            Property::Written => checker.written(&states),
            Property::Fresh => checker.other_way(
                *property,
                &states,
                Way {
                    rebuild: true,
                    ..Way::default()
                },
            ),
            Property::Threads => checker.other_way(
                *property,
                &states,
                Way {
                    threads: 4,
                    ..Way::default()
                },
            ),
            Property::Slices => checker.other_way(
                *property,
                &states,
                Way {
                    slice: 1,
                    ..Way::default()
                },
            ),
            Property::Loaded => checker.other_way(
                *property,
                &states,
                Way {
                    loaded: true,
                    ..Way::default()
                },
            ),
            Property::Reopened => checker.reopened(&states),
            Property::Iterated => checker.other_way(
                *property,
                &states,
                Way {
                    iterates: true,
                    ..Way::default()
                },
            ),
            Property::Hasty => checker.hasty(&states),
            Property::Grouped => checker.grouped(&states),
            Property::Order => checker.other_way(
                *property,
                &states[..1],
                Way {
                    one_by_one: true,
                    ..Way::default()
                },
            ),
            _ => {
                // These go on from the finished session and leave it changed. What is out of date must still be so when a
                // workbook under manual calculation is saved or a step taken back: the calculation at the end would hide
                // what was lost.
                let early = matches!(
                    property,
                    Property::Save | Property::Undo | Property::Displays
                ) && own_steps < case.steps.len();
                let from = match session.take_if(|_| !early) {
                    Some(session) => Ok(session),
                    None => guarded(|| {
                        let mut case = case.clone();
                        case.steps
                            .truncate(if early { own_steps } else { case.steps.len() });
                        run(&case, Way::default())
                    })
                    .map(|run| run.session),
                };
                let states = &states[..if early { own_steps + 1 } else { states.len() }];
                from.and_then(|from| {
                    guarded(AssertUnwindSafe(|| match property {
                        Property::Save => checker.save(from, states),
                        Property::Undo => checker.undo(from, states),
                        Property::Displays => checker.displays(from, states),
                        Property::ThereAndBack => checker.there_and_back(from, states),
                        _ => checker.reentry(from, states),
                    }))
                })
            }
        };
        if let Err(mut failure) = judged {
            if failure.property == Property::Sound && *property != Property::Sound {
                failure.detail = format!("while checking {}: {}", property.name(), failure.detail);
                failure.property = *property;
            }
            checker.out.failures.push(failure);
        }
    }
    checker.out.states = states;
    checker.out.states.truncate(own_steps + 1);
    checker.out
}

/// Whether a number format was changed while CELL reads one: it keeps its text until something calculates it, as in Excel
/// (engine cases ms-cellformat-*), so the values tell the way there.
fn format_read(case: &Case, states: &[State]) -> bool {
    (case.steps.iter().zip(states)).any(|(step, before)| {
        step[0] == "number-format"
            && (before.book.sheets.iter().flat_map(|sheet| sheet.cells.values()))
                .filter_map(|cell| cell.formula.as_deref())
                .any(|text| text.contains("CELL("))
    })
}

/// Whether a step changed how far the worksheet is used while DCOUNT or DCOUNTA counts records of it without a field: a
/// hidden row or a format counts as used, and the count keeps its value until something calculates it, as in Excel (engine
/// cases ms-fitpaths-dmin and -dlimit).
fn used_range_read(case: &Case, states: &[State]) -> bool {
    (case.steps.iter().zip(states)).any(|(step, before)| {
        step[0].as_str().is_some_and(|op| ["hide-rows", "show-rows", "number-format"].contains(&op) || op.starts_with("filter"))
            && (before.book.sheets.iter().flat_map(|sheet| sheet.cells.values()))
                .filter_map(|cell| cell.formula.as_deref())
                .any(|text| ["DCOUNT(", "DCOUNTA("].iter().any(|name| text.contains(name)) && text.contains(",,"))
    })
}

/// Whether a range written over every row or column, `A1:A1048576`, may be copied to another place: it gives #REF! there,
/// but not once it was in a file, which has `A:A` for it (Excel 16.0.20729, engine cases wholelines-*).
fn fills_from_whole_lines(case: &Case) -> bool {
    let copies = |step: &Vec<Value>| step[0].as_str().is_some_and(|op| op.contains("fill") || op.contains("copy") || op.contains("paste"));
    case.steps.iter().any(copies) && case.formulas().any(|text| text.contains("1048576") || text.contains("XFD"))
}

/// Whether a row was hidden or shown while a subtotal reads a spill as `B2#`: it keeps its value until its spill's first
/// row is hidden or something calculates it (Excel 16.0.20729, engine cases creator-spillhide-*), so the values tell
/// the way there.
fn spill_row_hidden(case: &Case, states: &[State]) -> bool {
    (case.steps.iter().zip(states)).any(|(step, before)| {
        step[0].as_str().is_some_and(|op| ["hide-rows", "show-rows"].contains(&op) || op.starts_with("filter"))
            && (before.book.sheets.iter().flat_map(|sheet| sheet.cells.values()))
                .filter_map(|cell| cell.formula.as_deref())
                .any(|text| text.contains('#') && ["SUBTOTAL(", "AGGREGATE("].iter().any(|name| text.contains(name)))
    })
}

/// Whether a cell that an array fills got another number format under precision as displayed: it keeps the value
/// rounded to the old one until the array is calculated for another reason, as in Excel (dc-v3ikr.45), so the values
/// tell the way there.
fn array_reformatted(case: &Case, states: &[State]) -> bool {
    (case.steps.iter().zip(states)).any(|(step, before)| {
        before.displayed_precision
            && step[0] == "number-format"
            && entered(&[json!("clear"), step[1].clone()], before)
                .into_iter()
                .flatten()
                .any(|cells| {
                    let spills = (before.book.sheets[cells.sheet].cells.values())
                        .filter_map(|cell| parse_range(cell.spill.as_deref()?))
                        .map(|(first, last)| Area {
                            sheet: cells.sheet,
                            first,
                            last,
                        });
                    spills
                        .chain(before.facts.fixed.iter().copied())
                        .any(|area| area.meets(&cells))
                })
    })
}

/// The cells of a sheet the followers are compared in; the cases stay within them.
const FOLLOWED_ROWS: u32 = 60;
const FOLLOWED_COLUMNS: u32 = 14;

fn key(sheet: SheetId, row: u32, column: u32) -> Result<CellKey, String> {
    CellKey::new(sheet, row, column).map_err(|error| error.to_string())
}

/// One subscription with the cells it was sent.
struct Follower {
    sent: Rc<RefCell<Vec<HostDelta>>>,
    held: DeltaMirror,
    window: Option<GridArea>,
}

impl Follower {
    fn new(session: &mut HostSession, interest: Interest) -> Result<Self, String> {
        let sent: Rc<RefCell<Vec<HostDelta>>> = Rc::default();
        let sink = Rc::clone(&sent);
        let window = match &interest {
            Interest::Area(area) => Some(*area),
            _ => None,
        };
        session
            .subscribe(
                interest,
                Box::new(move |delta: &HostDelta| sink.borrow_mut().push(delta.clone())),
            )
            .map_err(|error| format!("{error:?}"))?;
        Ok(Follower {
            sent,
            held: DeltaMirror::default(),
            window,
        })
    }

    /// The first cell held otherwise than shown.
    fn differs(
        &mut self,
        shown: &[ProjectedCell],
    ) -> Result<Option<(CellKey, String, String)>, String> {
        for delta in self.sent.borrow_mut().drain(..) {
            self.held
                .apply(&delta)
                .map_err(|gap| format!("a change was sent out of turn: {gap:?}"))?;
        }
        let empty = |cell: &&ProjectedCell| {
            cell.input().is_none() && cell.value() == &ProjectedValue::Empty
        };
        for cell in shown {
            if self
                .window
                .is_some_and(|window| !window.contains(cell.at()))
            {
                continue;
            }
            let held = self.held.cell(cell.at()).filter(|cell| !empty(cell));
            let shown = Some(cell).filter(|cell| !empty(cell));
            if held != shown {
                let text = |cell: Option<&ProjectedCell>| {
                    cell.map_or("nothing".to_owned(), |cell| {
                        format!("{:?} {:?}", cell.input(), cell.value())
                    })
                };
                return Ok(Some((cell.at(), text(held), text(shown))));
            }
        }
        Ok(None)
    }
}

/// What an undo or redo from `before` to `now` has lost: a formula without a value, or on a sheet it brought back
/// a cell that shows nothing where it did in `then`, the state it goes to. Nothing can have changed that sheet
/// in between.
fn lost_value(before: &State, now: &State, then: &State) -> Option<String> {
    for sheet in &now.book.sheets {
        let unvalued = |cell: &DnaCell| {
            cell.holds_formula && matches!(cell.standing, Standing::Stale(_) | Standing::Empty)
        };
        if let Some((at, _)) = sheet.cells.iter().find(|(_, cell)| unvalued(cell)) {
            return Some(format!("{}!{} shows no value", sheet.name, cell_name(*at)));
        }
        if then.circular
            // Under automatic calculation what was out of date is calculated.
            || then.book.manual != now.book.manual
            // A sheet that only has its name back was there to be calculated.
            || before.book.sheets.len() >= now.book.sheets.len()
            || before
                .book
                .sheets
                .iter()
                .any(|other| other.name == sheet.name)
        {
            continue;
        }
        let was = then
            .book
            .sheets
            .iter()
            .find(|other| other.name == sheet.name);
        let shown = |at| sheet.cells.get(at).is_some_and(|cell| cell.value.is_some());
        for (at, cell) in was.into_iter().flat_map(|was| &was.cells) {
            if let Some(value) = cell.value.as_ref().filter(|_| !shown(at)) {
                return Some(format!(
                    "{}!{} shows nothing, not {value}",
                    sheet.name,
                    cell_name(*at)
                ));
            }
        }
    }
    None
}

/// Steps that move cells, so that what a cell shows after them is another cell's, or write formulas that read the same in
/// other words.
fn moves_cells(step: &[Value]) -> bool {
    let op = step.first().and_then(Value::as_str).unwrap_or_default();
    [
        "insert-",
        "delete-",
        "cut",
        "sort",
        "move-",
        "table-",
        "shift",
        "copy-sheet",
        "subtotal",
        "rename-",
        "name",
    ]
    .iter()
    .any(|start| op.starts_with(start))
}

/// A cell that shows after an undo or redo what it showed neither just before that, in `before`, nor in `then`, the state
/// it goes back to, and a constant that changed though the step in between did not write it: it is the same in `sides`, the
/// states around the step when it was first taken. Holds under every calculation mode, where the values of `then` itself
/// hold only until the next calculation.
fn strange(
    before: &State,
    now: &State,
    then: &State,
    sides: [&State; 2],
    values: bool,
) -> Option<(&'static str, String)> {
    fn sheet_of<'a>(state: &'a State, name: &str) -> Option<&'a crate::scenario::DnaSheet> {
        state.book.sheets.iter().find(|sheet| sheet.name == name)
    }
    for sheet in &now.book.sheets {
        let (Some(was), Some(old)) = (sheet_of(before, &sheet.name), sheet_of(then, &sheet.name))
        else {
            continue;
        };
        let sides = sides.map(|side| sheet_of(side, &sheet.name));
        let places: std::collections::BTreeSet<_> =
            sheet.cells.keys().chain(old.cells.keys()).collect();
        for at in places {
            let cells = [&sheet.cells, &was.cells, &old.cells].map(|cells| cells.get(at));
            let shown = |cell: Option<&DnaCell>| cell.and_then(|cell| cell.value.clone());
            let constant = |cell: Option<&DnaCell>| {
                shown(cell.filter(|cell| cell.standing == Standing::Constant))
            };
            let [value, just, long] = cells.map(shown);
            let place = format!("{}!{}", sheet.name, cell_name(*at));
            if let [Some(one), Some(other)] = sides {
                let (kept, next) = (constant(one.cells.get(at)), constant(other.cells.get(at)));
                if kept.is_some() && kept == next && constant(cells[1]) != constant(cells[0]) {
                    let detail = format!("{place} holds {value:?}, and {just:?} just before");
                    return Some(("changes a constant of another step", detail));
                }
            }
            // A formula that was another one just before shows what it did when it last stood there.
            let formula = |cell: Option<&DnaCell>| cell.and_then(|cell| cell.formula.clone());
            let same = formula(cells[0]) == formula(cells[1]);
            // What it brings back can block a spill that a calculation since then made.
            let blocked = value.as_deref() == Some(super::run::SPILL)
                && cells[1].is_some_and(|cell| cell.spill.is_some())
                || value.is_none() && cells[1].is_some_and(|cell| cell.anchor.is_some());
            if values && value != long && !(same && value == just) && !blocked {
                let detail = format!(
                    "{place} shows {value:?}, {just:?} just before and {long:?} when it was last so"
                );
                return Some(("shows a value from elsewhere", detail));
            }
        }
    }
    None
}

impl Checker<'_> {
    fn modelled(&mut self, schedule: &[ScheduleRecord]) -> Result<(), Failure> {
        let judged = super::waves::follow(schedule);
        self.out.compared += judged.steps;
        self.out.skipped += judged.outside;
        judged.verdict.map_err(|(rule, detail)| Failure {
            property: Property::Modelled,
            kind: rule.to_owned(),
            detail,
        })
    }

    fn explained(&mut self, states: &[State]) -> Result<(), Failure> {
        if self.redefines() {
            return Ok(());
        }
        for (k, state) in states.iter().enumerate() {
            if !settled(state) {
                continue;
            }
            // Under manual calculation what is marked as up to date follows from what the cells show, and so does what was
            // just entered.
            let mut only = None;
            if state.book.manual {
                if let Some(step) = (k.checked_sub(1).filter(|_| state.refused.is_none()))
                    .map(|step| &self.case.steps[step])
                    .filter(|step| !calculates(step))
                {
                    // A copied formula shows the value it was copied with.
                    let typed = ["set", "type", "formula", "enter"]
                        .contains(&step[0].as_str().unwrap_or_default());
                    // What is typed beside a table can make the table grow, after it was calculated.
                    let grown = !(states[k - 1].facts.tables.iter().map(|table| table.area))
                        .eq(state.facts.tables.iter().map(|table| table.area));
                    only = entered(step, state).filter(|_| typed && !grown);
                }
            }
            let (mut judged, mut wrong) = unexplained(state, None);
            if let (None, Some(only)) = (&wrong, only) {
                let (more, found) = unexplained(state, Some(&only));
                (judged, wrong) = (judged + more, found);
            }
            self.out.compared += judged;
            if let Some((kind, detail)) = wrong {
                return Err(Failure {
                    property: Property::Explained,
                    kind: format!("wrong value of {kind}"),
                    detail: format!("{}: {detail}", step_text(self.case, k)),
                });
            }
        }
        Ok(())
    }

    /// Whether a step sets what Undo leaves as it is.
    fn sets_an_option(&self) -> bool {
        self.case.steps.iter().any(|step| {
            let op = step[0].as_str().unwrap_or_default();
            ["calc-mode", "except", "iteration", "max-", "displayed"]
                .iter()
                .any(|start| op.starts_with(start))
        })
    }

    /// Whether a step gives a name another meaning. An ordinary formula that reads a range by a name takes from it
    /// the cell beside itself, and does not say so when the name was one cell as it was entered.
    fn redefines(&self) -> bool {
        let mut names: Vec<&str> = (self.case.names.iter())
            .map(|(name, _)| name.as_str())
            .collect();
        for step in self.case.steps.iter().filter(|step| step[0] == "name") {
            let name = step[1].as_str().unwrap_or_default();
            if names.contains(&name) {
                return true;
            }
            names.push(name);
        }
        false
    }

    fn kept(&mut self, states: &[State]) -> Result<(), Failure> {
        if self.redefines() {
            return Ok(());
        }
        for k in 1..states.len() {
            let (before, after) = (&states[k - 1], &states[k]);
            let step = &self.case.steps[k - 1];
            if after.refused.is_some() {
                continue;
            }
            let judged = kept_by(step, before, after);
            self.out.compared += judged.0;
            if let Some((kind, detail)) = judged.1 {
                return Err(Failure {
                    property: Property::Kept,
                    kind: format!("changed value of {kind}"),
                    detail: format!("{}: {detail}", step_text(self.case, k)),
                });
            }
        }
        Ok(())
    }

    fn unasked(&mut self, states: &[State]) -> Result<(), Failure> {
        for k in 1..states.len() {
            let (before, after) = (&states[k - 1], &states[k]);
            let step = &self.case.steps[k - 1];
            if after.refused.is_some() || empties_a_table(step, &before.facts) {
                continue;
            }
            let moves = match moves_of(step, before, after) {
                Some((moves, _)) => moves,
                None if step[0].as_str().is_some_and(|op| op.starts_with("insert-")) => continue,
                // An entry in a table can fill its column, or rename it.
                None if entered(step, before).is_some_and(|cells| {
                    let mut tables = before.facts.tables.iter();
                    tables.any(|table| cells.iter().any(|cells| cells.meets(&table.area)))
                }) =>
                {
                    continue;
                }
                None => Box::new(|sheet, at| Some((sheet, at))),
            };
            let (judged, wrong) = unasked(step, before, after, &*moves);
            self.out.compared += judged;
            if let Some((kind, detail)) = wrong {
                return Err(Failure {
                    property: Property::Unasked,
                    kind,
                    detail: format!("{}: {detail}", step_text(self.case, k)),
                });
            }
        }
        Ok(())
    }

    fn written(&mut self, states: &[State]) -> Result<(), Failure> {
        let texts = |state: &State| -> Texts {
            let sheets = state.book.sheets.iter();
            sheets
                .map(|sheet| {
                    let cells = sheet.cells.iter();
                    let formulas =
                        cells.filter_map(|(at, cell)| Some((*at, cell.formula.clone()?)));
                    (sheet.name.clone(), formulas.collect())
                })
                .collect()
        };
        let mut before = texts(&states[0]);
        for k in 1..states.len() {
            if states[k].refused.is_some() {
                continue;
            }
            let after = texts(&states[k]);
            let (step, facts) = (&self.case.steps[k - 1], &states[k - 1].facts);
            if empties_a_table(step, facts) {
                before = after;
                continue;
            }
            let mut fixed = facts.fixed.clone();
            // A formula entered in a table's column can become that of the whole column.
            if entered(step, &states[k - 1]).is_some_and(|cells| !cells.is_empty()) {
                fixed.extend(facts.tables.iter().map(|table| table.area));
            }
            let grown: Vec<_> = facts.tables.iter().filter_map(|table| {
                let now = states[k].facts.tables.iter().find(|now| now.name == table.name && now.area.first == table.area.first)?;
                let data = |table: &TableFacts| Area {
                    first: (table.area.first.0 + table.headers, table.area.first.1),
                    last: (table.area.last.0 - table.totals, table.area.last.1),
                    ..table.area
                };
                (data(now).last.0 > data(table).last.0).then(|| (data(table), data(now).last.0))
            }).collect();
            let rejected: Vec<_> = (facts.hidden.iter())
                .filter(|(_, _, filtered)| *filtered)
                .map(|(sheet, row, _)| (*sheet, *row))
                .collect();
            let (judged, wrong) = miswritten(step, &before, &after, &fixed, &grown, &rejected);
            self.out.compared += judged;
            if let Some((kind, detail)) = wrong {
                return Err(Failure {
                    property: Property::Written,
                    kind,
                    detail: format!("{}: {detail}", step_text(self.case, k)),
                });
            }
            before = after;
        }
        Ok(())
    }

    /// Takes the later steps within one macro, then undoes the macro. The first ones go before it, so that under manual
    /// calculation some values are out of date by then, and must come back so.
    fn whole_macro(&mut self, states: &[State]) -> Result<(), Failure> {
        self.in_one_run(states, false)?;
        self.in_one_run(states, true)
    }

    /// [`Self::whole_macro`] of a macro, or of an add-in's command, which an ordinary Undo takes back when it wrote cells
    /// alone.
    fn in_one_run(&mut self, states: &[State], addin: bool) -> Result<(), Failure> {
        let case = self.case;
        // A macro has no undo of its own, and a step that is refused would end it.
        let whole = |step: &Vec<Value>| step[0] != "undo" && step[0] != "redo";
        if !case.steps.iter().all(whole) || states.iter().any(|state| state.circular) {
            return Ok(());
        }
        let calculates = |step: &Vec<Value>| {
            (step[0].as_str()).is_some_and(|op| {
                op.starts_with("calc") || op == "iteration" || op == "except-tables"
            })
        };
        // The calculation that a case under manual calculation ends with is no part of the macro.
        let ends = case.steps.len() - usize::from(case.steps.last().is_some_and(calculates));
        let settled = case.steps[..ends]
            .iter()
            .rposition(calculates)
            .map_or(0, |last| last + 1);
        let split = match ends - settled {
            0 => 0,
            left => settled + left / 2,
        };
        let before = &states[split];
        let ran = guarded(|| {
            let mut started = start(case, Way::default())?;
            let session = &mut started.session;
            let mut drive = Drive::default();
            for step in &case.steps[..split] {
                let _ = take(session, step, &mut drive);
            }
            let run = |session: &mut HostSession| {
                for step in &case.steps[split..ends] {
                    // Refused here as it was in the plain run, which judges it.
                    let _ = take(session, step, &mut drive);
                }
            };
            if addin {
                session.with_addin_history("Fuzz", run);
            } else {
                session.with_macro_history("macro:fuzz".to_owned(), "Fuzz", run);
            }
            let mut seen = vec![state_of(session, drive, None)?];
            // What a macro did is not done again: Excel keeps no redo of it, and neither do we.
            if session.history_depth().0 > before.depth {
                let entry = session.skin_entry_for_restore(false);
                let restore =
                    SkinIntent::RestoreMacroCheckpoint(entry.ok_or("no entry of the macro")?.id);
                let mut drive = Drive::default();
                if !addin || crate::scenario::send(session, SkinIntent::Undo, &mut drive).is_err() {
                    crate::scenario::send(session, restore, &mut drive)?;
                }
                seen.push(state_of(session, drive, None)?);
            }
            Ok(seen)
        })?;
        let last = &states[ends];
        for (state, (held, at)) in ran.iter().zip([
            (last, "after all steps in a macro"),
            (before, "after the macro was undone"),
        ]) {
            let undone = std::ptr::eq(held, before) && split > 0;
            // A formula without a value is judged where it came in.
            let lost = states[..=ends]
                .iter()
                .any(|state| state.unvalued() || state.valueless());
            if let Some((kind, detail)) = astray(state, true, false).filter(|_| !lost) {
                return Err(Failure {
                    property: Property::Macro,
                    kind,
                    detail: format!("{at}: {detail}"),
                });
            }
            let except = Except {
                values: (state.book.manual || held.book.manual) && !undone
                    || state.displayed_precision != held.displayed_precision,
                constants: state.displayed_precision != held.displayed_precision,
                // What a cell shows comes back; whether it is marked as out of date does not matter.
                uncalculated: undone,
                ..Except::default()
            };
            self.alike(state, held, except)
                .map_err(|difference| unlike(Property::Macro, at, &difference))?;
        }
        Ok(())
    }

    /// Compares, counting; a skipped comparison agrees.
    fn alike(&mut self, a: &State, b: &State, except: Except) -> Result<(), Difference> {
        // While a circular reference stands, a cell keeps what it had before, so the way there shows.
        if (a.circular || b.circular) && !except.values && !except.same_way {
            self.out.skipped += 1;
            return Ok(());
        }
        // Which data tables are out of date is marked, and depends on the way there.
        let except = Except {
            values: except.values || (a.tables_wait || b.tables_wait) && !except.same_way,
            ..except
        };
        match difference(a, b, except) {
            Ok(None) => {
                self.out.compared += 1;
                Ok(())
            }
            Ok(Some(difference)) => Err(difference),
            Err(()) => {
                self.out.skipped += 1;
                Ok(())
            }
        }
    }

    fn sound(&self, states: &[State]) -> Result<(), Failure> {
        for (k, state) in states.iter().enumerate() {
            if let Some(trouble) = &state.trouble {
                return Err(Failure {
                    property: Property::Sound,
                    kind: format!("calculation: {}", without_numbers(trouble)),
                    detail: format!("{}: {trouble}", step_text(self.case, k)),
                });
            }
        }
        Ok(())
    }

    fn settled(&self, states: &[State]) -> Result<(), Failure> {
        for (k, state) in states.iter().enumerate() {
            if let Some((sheet, at)) = state.named.filter(|cell| !state.circle.contains(cell)) {
                let name = state.book.sheets.get(sheet).map(|sheet| &sheet.name);
                return Err(Failure {
                    property: Property::Settled,
                    kind: "the circular reference shown is none".to_owned(),
                    detail: format!("{}: {name:?} {}", step_text(self.case, k), cell_name(at)),
                });
            }
            if state.circular {
                let ended =
                    !state.book.manual && state.trouble.is_none() && state.refused.is_none();
                if let Some((kind, detail)) = ended.then(|| no_circle(state)).flatten() {
                    return Err(Failure {
                        property: Property::Settled,
                        kind,
                        detail: format!("{}: {detail}", step_text(self.case, k)),
                    });
                }
                continue;
            }
            let calculate =
                k > 0 && self.case.steps[k - 1][0] == "calculate" && state.refused.is_none();
            let waits = (state.book.manual || state.tables_wait) && !calculate;
            if waits && states[..=k].iter().any(State::unvalued) {
                continue;
            }
            if let Some((kind, detail)) = astray(state, waits, false) {
                return Err(Failure {
                    property: Property::Settled,
                    kind,
                    detail: format!("{}: {detail}", step_text(self.case, k)),
                });
            }
        }
        Ok(())
    }

    fn refusal(&mut self, states: &[State]) -> Result<(), Failure> {
        for k in 1..states.len() {
            if let Some(why) = states[k]
                .refused
                .as_ref()
                .filter(|_| self.always_taken(&states[k - 1], k))
            {
                return Err(Failure {
                    property: Property::Refusal,
                    kind: format!("Excel always takes this step: {}", without_numbers(why)),
                    detail: format!("{}: {why}", step_text(self.case, k)),
                });
            }
            let (step, before) = (&self.case.steps[k - 1], &states[k - 1]);
            if let Some(why) =
                (states[k].refused.as_ref()).filter(|why| !reasoned(step, before, why))
            {
                return Err(Failure {
                    property: Property::Refusal,
                    kind: format!("for no reason Excel has: {}", without_numbers(why)),
                    detail: format!("{}: {why}", step_text(self.case, k)),
                });
            }
            // The object model says so of a calculation; the ribbon has none of a range.
            if states[k].refused.is_none() && calculates_a_part(step, before) {
                return Err(Failure {
                    property: Property::Refusal,
                    kind: "Excel never calculates a part of an array".to_owned(),
                    detail: format!("{}, taken", step_text(self.case, k)),
                });
            }
            if states[k].refused.is_none() && cuts_an_array(step, before) == Some(true) {
                return Err(Failure {
                    property: Property::Refusal,
                    kind: "Excel never changes a part of an array".to_owned(),
                    detail: format!("{}, taken", step_text(self.case, k)),
                });
            }
            if let Some(why) = never_taken(step, before).filter(|_| states[k].refused.is_none()) {
                return Err(Failure {
                    property: Property::Refusal,
                    kind: why.to_owned(),
                    detail: format!("{}, taken", step_text(self.case, k)),
                });
            }
            // Adding a sheet at a place is two commands, and only the second may be refused.
            let two = self.case.steps[k - 1][0] == "add-sheet";
            if states[k].refused.is_some() && !two {
                self.alike(&states[k - 1], &states[k], Except::default())
                    .map_err(|difference| {
                        unlike(
                            Property::Refusal,
                            &format!("{}, refused", step_text(self.case, k)),
                            &difference,
                        )
                    })?;
            }
        }
        Ok(())
    }

    /// Whether Excel takes step `k` whatever the cells hold: a calculation, or a sheet deleted while another is
    /// left, moved, or renamed to a free name.
    fn always_taken(&self, before: &State, k: usize) -> bool {
        let step = &self.case.steps[k - 1];
        let sheets = &before.book.sheets;
        let held = |place: usize| {
            let name = step.get(place).and_then(Value::as_str).unwrap_or_default();
            sheets
                .iter()
                .any(|sheet| sheet.name.eq_ignore_ascii_case(name))
        };
        match step[0].as_str().unwrap_or_default() {
            "calculate" | "calculate-full" | "calculate-rebuild" => true,
            "calculate-sheet" => held(1),
            "delete-sheet" => held(1) && sheets.len() > 1,
            "rename-sheet" => held(1) && !held(2),
            "move-sheet" => {
                held(1)
                    && (step.get(2).and_then(Value::as_u64))
                        .is_some_and(|to| (1..=sheets.len() as u64).contains(&to))
            }
            _ => false,
        }
    }

    fn other_way(&mut self, property: Property, states: &[State], way: Way) -> Result<(), Failure> {
        let case = self.case;
        let other = guarded(|| {
            let only_built = Case {
                steps: Vec::new(),
                ..case.clone()
            };
            run(if way.one_by_one { &only_built } else { case }, way)
        })?;
        for (k, (state, again)) in states.iter().zip(&other.states).enumerate() {
            if let (None, Some(trouble), false) = (&state.trouble, &again.trouble, state.circular) {
                return Err(Failure {
                    property,
                    kind: format!("calculation: {}", without_numbers(trouble)),
                    detail: format!("{}: {trouble}", step_text(case, k)),
                });
            }
            // Where values are not compared, what is shown must still be possible.
            if way.loaded && !states[..=k].iter().any(State::unvalued) && !again.unvalued() {
                // Until something is calculated an opened workbook shows the values of its file.
                let waits = k == 0 || !calculates(&case.steps[k - 1]);
                if let Some((kind, detail)) = astray(again, waits, true) {
                    return Err(Failure {
                        property,
                        kind,
                        detail: format!("{}: {detail}", step_text(case, k)),
                    });
                }
            }
            // From here on the way there may show in every value that reads another's. Threads take the same way.
            if (state.circular || again.circular) && way.threads == 0 {
                self.out.skipped += states.len() - k;
                return Ok(());
            }
            if state.refused.is_some() != again.refused.is_some() {
                let detail = format!(
                    "{}: {:?}, not {:?}",
                    step_text(case, k),
                    state.refused,
                    again.refused
                );
                return Err(Failure {
                    property,
                    kind: format!(
                        "refused one way: {}",
                        without_numbers(
                            state
                                .refused
                                .as_ref()
                                .or(again.refused.as_ref())
                                .expect("one of the two")
                        )
                    ),
                    detail,
                });
            }
            let except = Except {
                values: state.book.manual
                    && !(k > 0 && calculates(&case.steps[k - 1]))
                    && (way.rebuild || way.loaded && states[..=k].iter().any(State::unvalued)),
                uncalculated: way.loaded || way.reopened.is_some_and(|place| k >= place),
                iterates: way.iterates,
                same_way: way.threads > 0 || way.iterates,
                filed: way.loaded || way.reopened.is_some_and(|place| k >= place),
                redefined: self.redefines(),
                ..Except::default()
            };
            self.alike(state, again, except)
                .map_err(|difference| unlike(property, &step_text(case, k), &difference))?;
        }
        Ok(())
    }

    /// Saves and opens the workbook halfway, and before a step that follows a change to a data table, whose values only
    /// the file has then.
    fn reopened(&mut self, states: &[State]) -> Result<(), Failure> {
        let steps = &self.case.steps;
        let table = steps.iter().position(|step| step[0] == "data-table");
        let mut places = vec![steps.len() / 2];
        places.extend(table.map(|step| step + 1));
        places.extend(
            steps
                .iter()
                .rposition(|step| step[0] == "calc-mode")
                .map(|step| step + 1),
        );
        places.sort_unstable();
        places.dedup();
        for place in places.into_iter().filter(|place| *place < steps.len()) {
            // The history does not outlive the session, and a refused formula has no value in the file.
            let back = |step: &Vec<Value>| step[0] == "undo" || step[0] == "redo";
            if steps[place..].iter().any(back) || states[..=place].iter().any(State::unvalued) {
                continue;
            }
            self.other_way(
                Property::Reopened,
                states,
                Way {
                    reopened: Some(place),
                    ..Way::default()
                },
            )?;
        }
        Ok(())
    }

    /// Only the end is compared: in between a calculation still runs.
    fn hasty(&mut self, states: &[State]) -> Result<(), Failure> {
        let mut case = self.case.clone();
        case.steps.truncate(self.own_steps);
        let (case, states) = (&case, &states[..=self.own_steps]);
        let again = guarded(|| {
            run(
                case,
                Way {
                    hasty: true,
                    ..Way::default()
                },
            )
        })?;
        let refused = |states: &[State]| -> Vec<bool> {
            states.iter().map(|state| state.refused.is_some()).collect()
        };
        let circular = |states: &[State]| states.iter().any(|state| state.circular);
        // Some steps need values, and are refused while there are none.
        if refused(states) != refused(&again.states) || circular(states) || circular(&again.states)
        {
            self.out.skipped += 1;
            return Ok(());
        }
        let (last, state) = (states.last(), again.states.last());
        let (last, state) = (last.expect("a state"), state.expect("a state"));
        // What is marked as out of date depends on the way there.
        let except = Except {
            uncalculated: true,
            values: last.book.manual,
            // Pasted values are constants then, and depend on how far a calculation under manual calculation had come.
            constants: last.book.manual && case.steps.iter().any(|step| step[0] == "paste-values"),
            ..Except::default()
        };
        let fail = |difference: Difference| unlike(Property::Hasty, "without waiting", &difference);
        self.alike(last, state, except).map_err(fail)?;
        if !last.book.manual || states.iter().any(State::unvalued) {
            return Ok(());
        }
        // Under manual calculation a value that was there to be read when a formula was calculated depends on how far
        // the calculation had come. What was entered last shows its own value, and is in the way of a spill at once.
        let entries: Vec<Vec<Area>> = (case.steps.iter().zip(states).rev())
            .take_while(|(step, _)| {
                ["set", "type", "formula", "enter"].contains(&step[0].as_str().unwrap_or_default())
            })
            .map(|(step, before)| entered(step, before).unwrap_or_default())
            .collect();
        for (index, (one, other)) in last.book.sheets.iter().zip(&state.book.sheets).enumerate() {
            for (at, cell) in one.cells.iter().filter(|(_, cell)| cell.holds_formula) {
                let own = |cell: &DnaCell| {
                    let (first, last) =
                        (cell.spill.as_deref().and_then(parse_range)).unwrap_or((*at, *at));
                    Area {
                        sheet: index,
                        first,
                        last,
                    }
                };
                let Some(again) = other.cells.get(at) else {
                    continue;
                };
                let read = |sheet: &DnaSheet, area: &(Option<String>, At, At)| -> Vec<_> {
                    let within = |place: &At| {
                        (area.1.0..=area.2.0).contains(&place.0)
                            && (area.1.1..=area.2.1).contains(&place.1)
                    };
                    (sheet.cells.iter())
                        .filter(|(place, _)| within(place))
                        .map(|(place, cell)| (*place, cell.value.clone()))
                        .collect()
                };
                let alone = (cell.formula.as_deref().and_then(areas_read)).is_some_and(|areas| {
                    (areas.iter())
                        .all(|area| area.0.is_none() && read(one, area) == read(other, area))
                });
                let touches = |areas: &Vec<Area>| {
                    (areas.iter()).any(|area| area.meets(&own(cell)) || area.meets(&own(again)))
                };
                // What was entered later into a cell the formula reads can be there before it is calculated.
                let before_it = entries.iter().position(touches);
                let read_later = before_it.is_some_and(|place| {
                    let read = cell.formula.as_deref().and_then(areas_read).unwrap_or_default();
                    (entries[..place].iter().flatten()).any(|entry| {
                        (read.iter()).any(|(_, first, last)| {
                            let (first, last) = (*first, *last);
                            entry.meets(&Area { sheet: index, first, last })
                        })
                    })
                });
                if before_it.is_some() && !read_later && alone && cell.value != again.value {
                    return Err(fail(Difference {
                        what: "value",
                        place: format!("{}!{}", one.name, cell_name(*at)),
                        left: format!("{:?}", cell.value),
                        right: format!("{:?}", again.value),
                    }));
                }
            }
        }
        Ok(())
    }

    /// The application's grid holds cells it was sent, one subscription for a sheet and one for a window of it.
    fn followed(&mut self, states: &[State]) -> Result<(), Failure> {
        let case = self.case;
        let built = Case {
            steps: Vec::new(),
            ..case.clone()
        };
        let unlike = guarded(|| {
            let mut session = run(&built, Way::default())?.session;
            let mut followers: BTreeMap<SheetId, [Follower; 2]> = BTreeMap::new();
            for k in 0..states.len() {
                if let Some(k) = k.checked_sub(1) {
                    // A refusal is the plain run's to judge.
                    let _ = take(&mut session, &case.steps[k], &mut Drive::default());
                }
                let sheets: Vec<SheetId> = session
                    .host()
                    .sheets()
                    .iter()
                    .map(|sheet| sheet.id())
                    .collect();
                followers.retain(|sheet, _| sheets.contains(sheet));
                for sheet in sheets {
                    if let std::collections::btree_map::Entry::Vacant(place) =
                        followers.entry(sheet)
                    {
                        let window = GridArea::new(key(sheet, 1, 1)?, key(sheet, 8, 5)?)
                            .map_err(|error| error.to_string())?;
                        place.insert([
                            Follower::new(&mut session, Interest::Sheet(sheet))?,
                            Follower::new(&mut session, Interest::Area(window))?,
                        ]);
                    }
                    let every: Vec<CellKey> = (1..=FOLLOWED_ROWS)
                        .flat_map(|row| {
                            (1..=FOLLOWED_COLUMNS).map(move |column| key(sheet, row, column))
                        })
                        .collect::<Result<_, _>>()?;
                    let shown = project(session.host(), &ProjectionRequest { cells: every })
                        .map_err(|error| error.to_string())?;
                    for follower in &mut followers.get_mut(&sheet).expect("just put there")[..] {
                        if let Some((at, held, asked)) = follower.differs(shown.cells())? {
                            let place = cell_name((at.row(), at.column()));
                            return Ok(Some((k, format!("{place}: sent {held}, shown {asked}"))));
                        }
                    }
                }
            }
            Ok(None)
        })?;
        self.out.compared += states.len();
        match unlike {
            None => Ok(()),
            Some((k, detail)) => Err(Failure {
                property: Property::Followed,
                kind: "a change was not sent".to_owned(),
                detail: format!("{}: {detail}", step_text(case, k)),
            }),
        }
    }

    fn displays(&mut self, mut session: HostSession, states: &[State]) -> Result<(), String> {
        let last = states.last().expect("a state");
        if last.unvalued() {
            return Ok(());
        }
        let (judged, wrong) = super::displays::astray(&mut session, last)?;
        self.out.compared += judged;
        self.out
            .failures
            .extend(wrong.map(|(kind, detail)| Failure {
                property: Property::Displays,
                kind,
                detail,
            }));
        Ok(())
    }

    /// The last two or more entries that stand together, entered as one group, as an agent's proposal is.
    fn grouped(&mut self, states: &[State]) -> Result<(), Failure> {
        let mut case = self.case.clone();
        case.steps.truncate(self.own_steps);
        let single =
            |step: &[Value]| ["set", "formula"].contains(&step[0].as_str().unwrap_or_default());
        let Some(end) = (1..case.steps.len())
            .rev()
            .find(|k| single(&case.steps[*k]) && single(&case.steps[*k - 1]))
        else {
            return Ok(());
        };
        let first = (0..end)
            .rev()
            .take_while(|k| single(&case.steps[*k]))
            .last()
            .expect("the entry before");
        let span = &states[first..=end + 1];
        // An entry at a table can make it longer, which is a step of its own; without a history step nothing is undone.
        // Under manual calculation a formula of the group reads what the others wrote, and one entered by itself does not.
        let reads = states[first].book.manual
            && case.steps[first..=end].iter().any(|step| {
                let text = step[2].as_str().filter(|_| step[0] == "formula");
                text.is_some_and(|text| areas_read(text).is_none_or(|areas| !areas.is_empty()))
            });
        let empties = case.steps[first..=end].iter().any(|step| step[2].is_null());
        let plain = !reads
            && !empties
            && span
                .windows(2)
                .all(|pair| pair[0].depth + 1 == pair[1].depth);
        if !plain
            || span.iter().any(|state| {
                state.refused.is_some() || state.circular || !state.facts.tables.is_empty()
            })
        {
            return Ok(());
        }
        let ran = guarded(|| {
            let mut before = case.clone();
            before.steps.truncate(first);
            let mut session = run(&before, Way::default())?.session;
            let mut units = Vec::new();
            for step in &case.steps[first..=end] {
                units.push(super::run::unit(&session, step)?);
            }
            let mut drive = Drive::default();
            let receipt = session.dispatch_skin_group(units, Vec::new());
            crate::scenario::received(&mut session, receipt, &mut drive)?;
            let mut seen = vec![state_of(&session, drive, None)?];
            for _ in first..=end {
                let mut drive = Drive::default();
                crate::scenario::send(&mut session, SkinIntent::Undo, &mut drive)?;
                seen.push(state_of(&session, drive, None)?);
            }
            Ok(seen)
        })?;
        let unvalued = span
            .iter()
            .any(|state| state.unvalued() || state.valueless());
        for (state, held) in ran.iter().zip(span.iter().rev()) {
            let at = "entered as a group, and undone one by one";
            if let Some((kind, detail)) = astray(state, true, false).filter(|_| !unvalued) {
                return Err(Failure {
                    property: Property::Grouped,
                    kind,
                    detail: format!("{at}: {detail}"),
                });
            }
            // What is marked as out of date depends on when each was calculated.
            let except = Except {
                uncalculated: true,
                ..Except::default()
            };
            self.alike(state, held, except)
                .map_err(|difference| unlike(Property::Grouped, at, &difference))?;
        }
        Ok(())
    }

    fn save(&mut self, mut session: HostSession, states: &[State]) -> Result<(), String> {
        let last = states.last().expect("a state");
        let mut saved: Vec<u8> = Vec::new();
        if last.book.manual {
            // Otherwise the save calculates first, and the file holds other values than the cells show.
            let mut drive = Drive::default();
            crate::scenario::send(
                &mut session,
                SkinIntent::SetCalculateBeforeSave(false),
                &mut drive,
            )?;
        }
        session
            .save(&SavePolicy::default(), &mut saved)
            .map_err(|error| format!("the save failed: {error}"))?;
        let mut again = open(saved, Way::default())
            .map_err(|error| format!("the saved file did not open: {error}"))?;
        let except = Except {
            values: last.book.manual,
            filed: true,
            redefined: self.redefines(),
            ..Except::default()
        };
        for calculated in [false, true] {
            let mut drive = Drive::default();
            if calculated {
                take(&mut again, &[json!("calculate-rebuild")], &mut drive)?;
            }
            let state = state_of(&again, drive, None)?;
            let at = if calculated {
                "saved, opened and calculated"
            } else {
                "saved and opened"
            };
            let except = Except {
                uncalculated: !calculated,
                // Under manual calculation the file holds what the cells show.
                values: except.values && calculated,
                ..except
            };
            if let Err(difference) = self.alike(last, &state, except) {
                self.out
                    .failures
                    .push(unlike(Property::Save, at, &difference));
                return Ok(());
            }
        }
        Ok(())
    }

    fn undo(&mut self, mut session: HostSession, states: &[State]) -> Result<(), String> {
        // The last state seen at each depth of the history; a later branch replaces an earlier one's.
        let mut at_depth: Vec<Option<usize>> = Vec::new();
        // The step that made each depth.
        let mut made: Vec<Option<usize>> = Vec::new();
        for (k, state) in states.iter().enumerate() {
            at_depth.resize(state.depth, None);
            at_depth.push(Some(k));
            made.resize(state.depth + 1, None);
            if k > 0 && states[k - 1].depth < state.depth {
                made[state.depth] = Some(k);
            }
        }
        // What the workbook showed when it last stood there, an undo included.
        let mut seen: Vec<Option<State>> = (at_depth.iter())
            .map(|k| k.map(|k| states[k].clone()))
            .collect();
        let top = states.last().expect("a state").depth;
        let built = states[0].depth;
        let mut before = states.last().expect("a state").clone();
        let mut from = top;
        for (intent, depths) in [
            (SkinIntent::Undo, (built..top).rev().collect::<Vec<_>>()),
            (SkinIntent::Redo, (built + 1..=top).collect()),
        ] {
            let word = if intent == SkinIntent::Undo {
                "undo"
            } else {
                "redo"
            };
            for depth in depths {
                let mut drive = Drive::default();
                if let Err(why) = crate::scenario::send(&mut session, intent.clone(), &mut drive) {
                    let kind = format!("{word} refused");
                    self.out.failures.push(Failure {
                        property: Property::Undo,
                        kind,
                        detail: why,
                    });
                    return Ok(());
                }
                let state = state_of(&session, drive, None)?;
                if word == "undo"
                    && depth == built
                    && !self.sets_an_option()
                    // On a circle a cell keeps what it had, so the way there shows.
                    && !(states.iter().chain([&state])).any(|state| state.circular)
                {
                    let file = |session: &mut HostSession| {
                        let mut saved: Vec<u8> = Vec::new();
                        (session.save(&SavePolicy::default(), &mut saved)).map(|_| saved)
                    };
                    let mut fresh = start(self.case, Way::default())?.session;
                    let as_built = state_of(&fresh, Drive::default(), None)?;
                    // Which of two arrays that want the same cells fills them depends on the way there.
                    if difference(&as_built, &state, Except::default()).is_err() {
                        self.out.skipped += 1;
                    } else if let (Ok(first), Ok(now)) = (file(&mut fresh), file(&mut session)) {
                        self.out.compared += 1;
                        if first != now {
                            if let Ok(folder) = std::env::var("WORKBOOK_FUZZ_KEEP") {
                                let write = |name: &str, bytes: &[u8]| {
                                    std::fs::write(format!("{folder}/{name}.xlsx"), bytes)
                                };
                                write("built", &first)
                                    .and_then(|()| write("undone", &now))
                                    .map_err(|error| error.to_string())?;
                            }
                            self.out.failures.push(Failure {
                                property: Property::Undo,
                                kind: "everything undone, the file is another".to_owned(),
                                detail: format!("{} bytes, not {}", now.len(), first.len()),
                            });
                            return Ok(());
                        }
                    }
                }
                let Some(k) = at_depth.get(depth).copied().flatten() else {
                    continue;
                };
                if let Some((what, detail)) = &state.overrun {
                    self.out.failures.push(Failure {
                        property: Property::Undo,
                        kind: format!("{word}: {what}"),
                        detail: format!(
                            "{word} to the state {}: {detail}",
                            step_text(self.case, k)
                        ),
                    });
                    return Ok(());
                }
                let same_precision = state.displayed_precision == states[k].displayed_precision;
                if same_precision
                    && !state.unvalued()
                    && !states.iter().any(State::unvalued)
                    && let Some(detail) = lost_value(&before, &state, &states[k])
                {
                    self.out.failures.push(Failure {
                        property: Property::Undo,
                        kind: format!("{word} leaves a cell without its value"),
                        detail: format!(
                            "{word} to the state {}: {detail}",
                            step_text(self.case, k)
                        ),
                    });
                    return Ok(());
                }
                // The step taken back or done again, and the state on its other side.
                let taken = made.get(depth.max(from)).copied().flatten();
                let then = seen[depth].as_ref().expect("seen with its place");
                let circular = states.iter().any(|state| state.circular) || state.circular;
                let judged = taken.filter(|k| {
                    let step = &self.case.steps[*k - 1];
                    !circular && !moves_cells(step) && step[0] != "undo" && step[0] != "redo"
                });
                if let Some(taken) = judged {
                    let sides = [&states[taken - 1], &states[taken]];
                    let values = !states
                        .iter()
                        .any(|state| state.unvalued() || state.valueless())
                        && state.book.manual;
                    if let Some((kind, detail)) = strange(&before, &state, then, sides, values) {
                        self.out.failures.push(Failure {
                            property: Property::Undo,
                            kind: format!("{word} {kind}"),
                            detail: format!(
                                "{word} to the state {}: {detail}",
                                step_text(self.case, k)
                            ),
                        });
                        return Ok(());
                    }
                }
                seen[depth] = Some(state.clone());
                from = depth;
                before = state.clone();
                // Values are compared where both were calculated: the mode is no part of the history.
                let values = state.book.manual || states[k].book.manual || !same_precision;
                let except = Except {
                    values,
                    constants: !same_precision,
                    ..Except::default()
                };
                if let Err(difference) = self.alike(&state, &states[k], except) {
                    let at = format!("{word} to the state {}", step_text(self.case, k));
                    self.out
                        .failures
                        .push(unlike(Property::Undo, &at, &difference));
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    fn there_and_back(&mut self, mut session: HostSession, states: &[State]) -> Result<(), String> {
        let last = states.last().expect("a state");
        if last.book.manual || last.circular || self.redefines() {
            return Ok(());
        }
        let names: Vec<&String> = last.book.sheets.iter().map(|sheet| &sheet.name).collect();
        // A reference that ends at the last line of the sheet loses that line on the way: `=B:XFD` is `=C:XFD` once
        // a column went in, and `=B:XFC` once it went out again, in Excel too.
        let ends_at = |line: &str| {
            let cells = last.book.sheets.iter().flat_map(|sheet| sheet.cells.values());
            cells.filter_map(|cell| cell.formula.as_deref()).any(|formula| formula.contains(line))
        };
        let clipped = [ends_at("1048576"), ends_at("XFD")];
        let mut trips: Vec<(bool, [Value; 2])> = Vec::new();
        for (index, name) in names.iter().enumerate() {
            for (axis, places, clipped) in [("rows", vec![1, 2, 5], clipped[0]), ("cols", vec![1, 3], clipped[1])] {
                if clipped {
                    continue;
                }
                for place in places {
                    let step = |verb| json!([format!("{verb}-{axis}"), name, place, 1]);
                    trips.push((false, [step("insert"), step("delete")]));
                }
            }
            trips.push((
                true,
                [
                    json!(["rename-sheet", name, "Other name"]),
                    json!(["rename-sheet", "Other name", name]),
                ],
            ));
            // A sheet at the end of a span of sheets takes the span's end with it, or leaves it: Excel's rule.
            if names.len() > 1 && !self.case.spans_sheets() {
                let to = (index + 1) % names.len();
                trips.push((
                    false,
                    [
                        json!(["move-sheet", name, to + 1]),
                        json!(["move-sheet", name, index + 1]),
                    ],
                ));
            }
        }
        let by_name = self.case.calls(&SHEET_FUNCTIONS);
        for (renames, [there, back]) in trips {
            let step = |value: &Value| value.as_array().cloned().unwrap_or_default();
            let mut drive = Drive::default();
            if take(&mut session, &step(&there), &mut drive).is_err() {
                continue;
            }
            let away = state_of(&session, drive, None)?;
            let judged = kept_by(&step(&there), last, &away);
            self.out.compared += judged.0;
            if let Some((kind, detail)) = judged.1 {
                self.out.failures.push(Failure {
                    property: Property::ThereAndBack,
                    kind: format!("changed value of {kind}"),
                    detail: format!("after {there}: {detail}"),
                });
                return Ok(());
            }
            if renames && !by_name {
                let except = Except {
                    sheet_names: true,
                    ..Except::default()
                };
                if let Err(difference) = self.alike(last, &away, except) {
                    self.out.failures.push(unlike(
                        Property::ThereAndBack,
                        &format!("after {there}"),
                        &difference,
                    ));
                    return Ok(());
                }
            }
            let mut drive = Drive::default();
            if let Err(why) = take(&mut session, &step(&back), &mut drive) {
                let kind = "no way back".to_owned();
                let detail = format!("{there} was taken and {back} refused: {why}");
                self.out.failures.push(Failure {
                    property: Property::ThereAndBack,
                    kind,
                    detail,
                });
                return Ok(());
            }
            let state = state_of(&session, drive, None)?;
            if let Err(difference) = self.alike(last, &state, Except::default()) {
                let at = format!("after {there} and {back}");
                self.out
                    .failures
                    .push(unlike(Property::ThereAndBack, &at, &difference));
                return Ok(());
            }
        }
        Ok(())
    }

    fn reentry(&mut self, mut session: HostSession, states: &[State]) -> Result<(), String> {
        for (k, state) in states.iter().enumerate() {
            self.out.compared += state.reread.0;
            if let Some((kind, detail)) = &state.reread.1 {
                self.out.failures.push(Failure {
                    property: Property::Reentry,
                    kind: kind.clone(),
                    detail: format!("{}: {detail}", step_text(self.case, k)),
                });
                return Ok(());
            }
        }
        let last = states.last().expect("a state");
        if last.book.manual {
            return Ok(());
        }
        for sheet in &last.book.sheets {
            for (at, cell) in &sheet.cells {
                // A data table's `=TABLE(,A1)` is shown and not entered.
                let Some(formula) = cell
                    .formula
                    .as_ref()
                    .filter(|text| !text.starts_with("=TABLE("))
                    // `=-0` typed again is `=0` (Excel 20729, engine case signed-zeros).
                    .filter(|text| calc_fml::eval::without_signed_zeros(text).is_none())
                else {
                    continue;
                };
                // With another meaning of a name, the formula entered again can be of another kind.
                let renamed = (self.case.steps.iter()).any(|step| {
                    step[0] == "name" && step[1].as_str().is_some_and(|name| formula.contains(name))
                });
                if renamed {
                    continue;
                }
                let place = format!("{}!{}", sheet.name, cell_name(*at));
                // A cell of a legacy array takes no entry of its own, and its first cell a different one.
                let model = session.host().model();
                let key = key_at(sheet_id(session.host(), &sheet.name)?, *at)?;
                if model
                    .definitions()
                    .array_containing(key)
                    .is_some_and(|array| array.kind() == ArrayKind::Legacy)
                {
                    continue;
                }
                let stored = |session: &HostSession| {
                    calc_host::search::entry_text(session.host().model().cell(key))
                };
                // Typed in a table's column a formula fills the column when nothing else is in it.
                if (session.host().model().definitions().tables().iter())
                    .any(|table| table.area.contains(key))
                {
                    continue;
                }
                let function_value = |text: &str| text.contains("_xleta.");
                let before = stored(&session);
                let format = |session: &HostSession| {
                    let host = session.host();
                    host.number_format(key).map(str::to_owned)
                };
                let format_before = format(&session);
                let mut drive = Drive::default();
                let step = [json!("formula"), json!(place), json!(formula)];
                if let Err(why) = take(&mut session, &step, &mut drive) {
                    let kind = format!("refused: {}", without_numbers(&why));
                    let detail = format!("{place} shows {formula}, which is refused: {why}");
                    self.out.failures.push(Failure {
                        property: Property::Reentry,
                        kind,
                        detail,
                    });
                    return Ok(());
                }
                // =Rate is the function RATE where no name Rate is, and the name where one is: once the name is
                // deleted or defined, the text typed again is another formula.
                if function_value(&stored(&session)) != function_value(&before) {
                    self.out.skipped += 1;
                    return Ok(());
                }
                // An entry takes the format of a cell it reads, and with precision as displayed that rounds its value.
                if last.displayed_precision && format(&session) != format_before {
                    self.out.skipped += 1;
                    return Ok(());
                }
                let state = state_of(&session, drive, None)?;
                if let Err(difference) = self.alike(&state, last, Except::default()) {
                    let at = format!("{formula} entered again in {place}");
                    self.out
                        .failures
                        .push(unlike(Property::Reentry, &at, &difference));
                    return Ok(());
                }
            }
        }
        Ok(())
    }
}
