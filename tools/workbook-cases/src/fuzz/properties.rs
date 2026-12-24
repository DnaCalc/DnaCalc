//! What must hold of every workbook, whatever Excel says of its values. Each property compares the product
//! with itself, so none needs an Excel answer, and each names a kind of fault it is there to catch.

use super::case::Case;
use super::explain::{Moves, settled, unexplained, unkept};
use super::run::{Difference, Except, Run, State, Way, difference, open, run, state_of, take};
use crate::scenario::{
    At, DnaCell, Drive, Standing, cell_name, key_at, parse_cell_ref, parse_range_ref, sheet_id,
};
use calc_host::value::{CellKey, GridArea, SheetId};
use calc_host::{
    ArrayKind, DeltaMirror, HostDelta, HostSession, Interest, ProjectedCell, ProjectedValue,
    ProjectionRequest, SavePolicy, ScheduleRecord, SkinIntent, project, record_schedule,
    take_schedule,
};
use serde_json::{Value, json};
use std::cell::RefCell;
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
}

impl Property {
    pub const ALL: [Property; 16] = [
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
}

/// Keeps where a panic happened instead of printing it. Called once by a process that checks cases.
pub(crate) fn quiet_panics() {
    std::panic::set_hook(Box::new(|info| {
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

fn guarded<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, Failure> {
    let fail = |kind: String, detail: String| Failure {
        property: Property::Sound,
        kind,
        detail,
    };
    match catch_unwind(AssertUnwindSafe(work)) {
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
    let calm = |state: &State| settled(state) && !state.book.manual;
    match moves_of(step, before, after).filter(|_| calm(before) && calm(after)) {
        Some((moves, rigid)) => unkept(before, after, &*moves, rigid),
        None => (0, None),
    }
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

struct Checker<'a> {
    case: &'a Case,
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
    let case = &without_late_sheets(case);
    let mut checker = Checker {
        case,
        out: Checked::default(),
    };
    let began = Instant::now();
    let modelled = properties.contains(&Property::Modelled);
    if modelled {
        record_schedule();
    }
    let plain = guarded(|| run(case, Way::default()));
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
            )
        {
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
            Property::Order => checker.other_way(
                *property,
                &states[..1],
                Way {
                    one_by_one: true,
                    ..Way::default()
                },
            ),
            _ => {
                // These go on from the finished session and leave it changed.
                let from = match session.take() {
                    Some(session) => Ok(session),
                    None => guarded(|| run(case, Way::default())).map(|run| run.session),
                };
                from.and_then(|from| {
                    guarded(AssertUnwindSafe(|| match property {
                        Property::Save => checker.save(from, &states),
                        Property::Undo => checker.undo(from, &states),
                        Property::ThereAndBack => checker.there_and_back(from, &states),
                        _ => checker.reentry(from, &states),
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
    checker.out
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
        for (k, state) in states.iter().enumerate() {
            // Under manual calculation only what was just calculated follows from what the cells show.
            let calculate = k > 0 && self.case.steps[k - 1][0] == "calculate";
            if !settled(state) || state.book.manual && !(calculate && state.refused.is_none()) {
                continue;
            }
            let (judged, wrong) = unexplained(state);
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

    fn kept(&mut self, states: &[State]) -> Result<(), Failure> {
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

    /// Compares, counting; a skipped comparison agrees.
    fn alike(&mut self, a: &State, b: &State, except: Except) -> Result<(), Difference> {
        // While a circular reference stands, a cell keeps what it had before, so the way there shows.
        if (a.circular || b.circular) && !except.values && !except.same_way {
            self.out.skipped += 1;
            return Ok(());
        }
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
            if state.circular {
                continue;
            }
            let calculate =
                k > 0 && self.case.steps[k - 1][0] == "calculate" && state.refused.is_none();
            let waits = state.book.manual && !calculate;
            if waits && states[..=k].iter().any(State::unvalued) {
                continue;
            }
            if let Some((what, detail)) = state.overrun.as_ref().filter(|_| !waits) {
                return Err(Failure {
                    property: Property::Settled,
                    kind: format!("a spill covers {what}"),
                    detail: format!("{}: {detail}", step_text(self.case, k)),
                });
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
                        "{}: {}!{} {} shows {:?}, {}",
                        step_text(self.case, k),
                        sheet.name,
                        cell_name(*at),
                        cell.formula.as_deref().unwrap_or_default(),
                        cell.value,
                        cell.standing.label()
                    );
                    return Err(Failure {
                        property: Property::Settled,
                        kind: kind.to_owned(),
                        detail,
                    });
                }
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
                    && (way.rebuild || way.loaded && states[..=k].iter().any(State::unvalued)),
                uncalculated: way.loaded,
                same_way: way.threads > 0,
                ..Except::default()
            };
            self.alike(state, again, except)
                .map_err(|difference| unlike(property, &step_text(case, k), &difference))?;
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

    fn save(&mut self, mut session: HostSession, states: &[State]) -> Result<(), String> {
        let last = states.last().expect("a state");
        let mut saved: Vec<u8> = Vec::new();
        session
            .save(&SavePolicy::default(), &mut saved)
            .map_err(|error| format!("the save failed: {error}"))?;
        let mut again = open(saved, Way::default())
            .map_err(|error| format!("the saved file did not open: {error}"))?;
        let except = Except {
            values: last.book.manual,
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
        for (k, state) in states.iter().enumerate() {
            at_depth.resize(state.depth, None);
            at_depth.push(Some(k));
        }
        let top = states.last().expect("a state").depth;
        let built = states[0].depth;
        let mut before = states.last().expect("a state").clone();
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
                let Some(k) = at_depth.get(depth).copied().flatten() else {
                    continue;
                };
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
                before = state.clone();
                // Values are compared where both were calculated: the mode is no part of the history.
                let values = state.book.manual || states[k].book.manual || !same_precision;
                let except = Except {
                    values,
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
        if last.book.manual || last.circular {
            return Ok(());
        }
        let names: Vec<&String> = last.book.sheets.iter().map(|sheet| &sheet.name).collect();
        let mut trips: Vec<(bool, [Value; 2])> = Vec::new();
        for (index, name) in names.iter().enumerate() {
            for (axis, places) in [("rows", vec![1, 2, 5]), ("cols", vec![1, 3])] {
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
                else {
                    continue;
                };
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
