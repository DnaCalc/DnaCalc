//! Running a case through a session, as the application does, and reading the workbook after every step. The
//! same case can be run in several ways that must not show ([`Way`]).

use super::always::{Found, misread};
use super::case::Case;
use super::explain::{Area, Facts, TableFacts};
use crate::scenario::{
    At, CellRef, DEFAULT_CLOCK, DnaBook, DnaCell, Drive, Entry, RangeRef, Standing, Step, apply,
    area_of, cell_name, parse_cell_ref, parse_entry, parse_range, read_dna, read_step, send,
    settle,
};
use calc_doc::blank_package_for_sheets;
use calc_doc_model::RowHidden;
use calc_host::value::{CellKey, GridArea};
use calc_host::{
    ArrayKind, CalcMode, CellEdit, FormatProfile, HostOptions, HostSession, HostState,
    MemorySource, OpenPolicy, PackageRead, SavePolicy, SkinEditUnit, SkinIntent, TableChange,
    WorkBudget, WorkbookCommand,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

/// How a case is run.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Way {
    /// Evaluation threads; every wave runs on them, however short. 0 is the ordinary single thread.
    pub threads: usize,
    /// Formula evaluations before a calculation is put aside and taken up again; 0 for no limit.
    pub slice: usize,
    /// The workbook's cells entered one at a time, last first, each calculated.
    pub one_by_one: bool,
    /// Everything calculated again, dependencies included, after every step.
    pub rebuild: bool,
    /// The workbook built, saved and opened again before the steps, as a user comes to it.
    pub loaded: bool,
    /// After every step each formula's text is read again, as if it were entered.
    pub reread: bool,
    /// The workbook saved and opened again before this step.
    pub reopened: Option<usize>,
    /// Iterative calculation allowed from the start.
    pub iterates: bool,
    /// Each step taken while the calculation of the one before it still runs.
    pub hasty: bool,
}

/// The workbook after a step.
#[derive(Clone, Debug)]
pub(crate) struct State {
    pub book: DnaBook,
    /// Names with what they refer to, then tables with their ranges.
    pub definitions: Vec<(String, String)>,
    /// Why the step was refused; the workbook is then as it was.
    pub refused: Option<String>,
    /// What stopped a calculation.
    pub trouble: Option<String>,
    /// The workbook holds a circular reference, or an array whose cells feed itself, which is refused when it does
    /// not settle, or its calculation failed: what is then shown depends on the way there.
    pub circular: bool,
    /// The cells on a circle, and the one the user is told of.
    pub circle: Vec<(usize, At)>,
    /// Circles are iterated.
    pub iterates: bool,
    pub named: Option<(usize, At)>,
    /// Data tables wait to be calculated, everything else does not.
    pub tables_wait: bool,
    /// A spill that lies over a cell it cannot fill, one that is merged or holds something: which.
    pub overrun: Option<(&'static str, String)>,
    /// Precision is as displayed. Like the calculation mode it is no part of the history.
    pub displayed_precision: bool,
    /// Undo entries.
    pub depth: usize,
    /// How many formulas were read again as they are shown, and the first that is read otherwise ([`Way::reread`]).
    pub reread: (usize, Option<Found>),
    pub facts: Facts,
}

impl State {
    /// A formula was refused, or stands on a circle: what then shows until the next calculation depends on the way
    /// there, and a cell can be left without a value.
    pub fn unvalued(&self) -> bool {
        let refused = |cell: &DnaCell| matches!(cell.standing, Standing::Refused(_));
        self.circular
            || self
                .book
                .sheets
                .iter()
                .flat_map(|sheet| sheet.cells.values())
                .any(refused)
    }

    /// A formula has no value at all, such as one with a table that does not exist, once the next step waits.
    pub fn valueless(&self) -> bool {
        let sheets = &self.book.sheets;
        (sheets.iter().flat_map(|sheet| sheet.cells.values()))
            .any(|cell| matches!(cell.standing, Standing::Stale(_)))
    }
}

pub(crate) struct Run {
    pub session: HostSession,
    /// The state of the workbook as built, then after each step.
    pub states: Vec<State>,
    /// Entries of the workbook that were refused, with the reason.
    pub refused_entries: Vec<(String, String)>,
}

/// The first spill that covers, beside its first cell, a merged cell or one with content of its own.
fn overrun(host: &HostState, book: &DnaBook, filled: &[Area]) -> Option<(&'static str, String)> {
    for (index, (held, sheet)) in host.sheets().iter().zip(&book.sheets).enumerate() {
        let merges: Vec<_> = (host.merged_areas(held.id()).iter())
            .map(|area| {
                (
                    area.first().row()..=area.last().row(),
                    area.first().column()..=area.last().column(),
                )
            })
            .collect();
        for (at, cell) in &sheet.cells {
            let spill = cell
                .spill
                .as_deref()
                .filter(|_| !matches!(cell.standing, Standing::Refused(_)));
            // The values of an opened file, until they are calculated.
            let from_file = || {
                let area = filled
                    .iter()
                    .find(|area| area.sheet == index && area.first == *at)?;
                let shown =
                    cell.standing == Standing::FileCache && cell.value.as_deref() != Some(SPILL);
                shown.then_some((area.first, area.last))
            };
            let Some((first, last)) = spill.and_then(parse_range).or_else(from_file) else {
                continue;
            };
            let beside = (first.0..=last.0)
                .flat_map(|row| (first.1..=last.1).map(move |column| (row, column)))
                .filter(|place| place != at);
            for place in beside.take(400) {
                let what =
                    if merges.iter().any(|(rows, columns)| {
                        rows.contains(&place.0) && columns.contains(&place.1)
                    }) {
                        "a merged cell"
                    } else if sheet.cells.get(&place).is_some_and(|cell| {
                        cell.holds_formula || cell.standing == Standing::Constant
                    }) {
                        "a cell with content"
                    } else {
                        continue;
                    };
                return Some((
                    what,
                    format!(
                        "{}!{} spills over {}",
                        sheet.name,
                        cell_name(*at),
                        cell_name(place)
                    ),
                ));
            }
        }
    }
    None
}

/// The cases stay within these rows.
const LAST_USED: u32 = 60;

fn facts(host: &HostState) -> Facts {
    let held = host.model().definitions();
    let places: BTreeMap<_, _> = (host.sheets().iter().enumerate())
        .map(|(place, sheet)| (sheet.id(), place))
        .collect();
    let area = |area: GridArea| Area {
        sheet: places[&area.sheet()],
        first: (area.first().row(), area.first().column()),
        last: (area.last().row(), area.last().column()),
    };
    // Rows hidden down to the end of a sheet are not listed one by one.
    let mut hidden: Vec<(usize, u32, bool)> = (held.hidden_rows_all())
        .filter_map(|(sheet, row, why)| {
            Some((*places.get(&sheet)?, row, why == RowHidden::Filtered))
        })
        .collect();
    for (place, sheet) in host.sheets().iter().enumerate() {
        let Some(rows) = host.sheet_geometry(sheet.id()) else {
            continue;
        };
        for row in (1..=LAST_USED).filter(|row| rows.row_hidden(*row)) {
            if !hidden.iter().any(|held| held.0 == place && held.1 == row) {
                hidden.push((place, row, false));
            }
        }
    }
    hidden.sort_unstable();
    let arrays: Vec<Area> = (held.arrays())
        .filter(|array| array.kind() == ArrayKind::Legacy)
        .map(|array| area(array.area()))
        .collect();
    Facts {
        tables: (held.tables().iter())
            .map(|table| TableFacts {
                name: table.display_name.clone(),
                area: area(table.area),
                columns: table.columns.clone(),
                headers: table.header_rows,
                totals: table.totals_rows,
            })
            .collect(),
        names: (held.name_table().definitions())
            .map(|name| (name.name.clone(), name.formula.clone()))
            .collect(),
        hidden,
        fixed: (arrays.iter().copied())
            .chain(held.data_tables().iter().map(|table| area(table.area())))
            .collect(),
        arrays,
        filled: (held.arrays())
            .filter(|array| array.kind() != ArrayKind::Legacy)
            .map(|array| area(array.area()))
            .collect(),
    }
}

/// The refusals of an array that feeds itself (dc-b1l, dc-hsa5).
const UNSETTLED: [&str; 2] = ["did not stabilize", "kept changing size"];

pub(crate) fn state_of(
    session: &HostSession,
    drive: Drive,
    refused: Option<String>,
) -> Result<State, String> {
    let host = session.host();
    let model = host.model();
    let sheets: BTreeMap<_, _> = host
        .sheets()
        .iter()
        .map(|s| (s.id(), s.name().text().to_string_lossy()))
        .collect();
    let held = model.definitions();
    let mut definitions: Vec<(String, String)> = held
        .name_table()
        .definitions()
        .map(|name| (format!("name {}", name.name), name.formula.clone()))
        .collect();
    definitions.extend(held.tables().iter().map(|table| {
        let (first, last) = (table.area.first(), table.area.last());
        let range =
            crate::scenario::range_name((first.row(), first.column()), (last.row(), last.column()));
        let sheet = sheets.get(&table.sheet).cloned().unwrap_or_default();
        (
            format!("table {}", table.display_name),
            format!("{sheet}!{range} {:?}", table.columns),
        )
    }));
    let facts = facts(host);
    for (place, sheet) in host.sheets().iter().enumerate() {
        let name = sheet.name().text().to_string_lossy();
        let hidden: Vec<_> = (facts.hidden.iter())
            .filter(|held| held.0 == place)
            .map(|(_, row, filtered)| format!("{row}{}", if *filtered { "f" } else { "" }))
            .collect();
        if !hidden.is_empty() {
            definitions.push((format!("hidden rows of {name}"), hidden.join(" ")));
        }
    }
    definitions.sort();
    let book = read_dna(host, &drive.published)?;
    let unsettled = |cell: &DnaCell| matches!(&cell.standing, Standing::Refused(why) if UNSETTLED.iter().any(|text| why.contains(text)));
    let circular = !host.circular_cells().is_empty()
        || book
            .sheets
            .iter()
            .flat_map(|s| s.cells.values())
            .any(unsettled)
        || drive.trouble.is_some();
    let place = |cell: CellKey| {
        let sheet = (host.sheets().iter()).position(|sheet| sheet.id() == cell.sheet());
        (sheet.unwrap_or(usize::MAX), (cell.row(), cell.column()))
    };
    Ok(State {
        circle: host.circular_cells().into_iter().map(place).collect(),
        iterates: host.model().definitions().iteration().enabled(),
        named: host.circular_reported().map(place),
        tables_wait: host.calc_mode() == CalcMode::AutomaticExceptTables,
        overrun: overrun(host, &book, &facts.filled),
        book,
        definitions,
        refused,
        trouble: drive.trouble,
        circular,
        displayed_precision: host.precision_as_displayed(),
        depth: session.history_depth().0,
        reread: (0, None),
        facts,
    })
}

/// A session over a package. Its clock stands still and its calculation is automatic.
pub(crate) fn open(package: Vec<u8>, way: Way) -> Result<HostSession, String> {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(package).named("book.xlsx"));
    let options = HostOptions {
        calc_mode: Some(CalcMode::Automatic),
        // Without a locale, formulas that format or read numbers have no value and are compared with nothing.
        locale: FormatProfile::for_culture("en-US"),
        ..HostOptions::default()
    };
    let mut host = HostState::open(source, &OpenPolicy::default(), options)
        .map_err(|failure| failure.to_string())?;
    if way.threads > 0 {
        host.set_threads(way.threads);
        host.set_parallel_minimum(1, 1);
    }
    let mut session = HostSession::new(host);
    session.set_file_location("book.xlsx".to_owned());
    session.set_clock(Some(DEFAULT_CLOCK));
    if way.slice > 0 {
        session.set_calculation_budget(WorkBudget::evaluations(way.slice));
    }
    Ok(session)
}

/// [`open`], in the calculation mode of the file.
pub(crate) fn open_as_saved(package: Vec<u8>) -> Result<HostSession, String> {
    let source: Arc<dyn PackageRead> = Arc::new(MemorySource::new(package).named("book.xlsx"));
    let options = HostOptions {
        locale: FormatProfile::for_culture("en-US"),
        ..HostOptions::default()
    };
    let host = HostState::open(source, &OpenPolicy::default(), options)
        .map_err(|failure| failure.to_string())?;
    let mut session = HostSession::new(host);
    session.set_file_location("book.xlsx".to_owned());
    session.set_clock(Some(DEFAULT_CLOCK));
    Ok(session)
}

/// Builds the case's workbook: constants, tables, names, formulas, legacy arrays. An entry the session refuses
/// is left out and listed.
fn build(
    session: &mut HostSession,
    case: &Case,
    way: Way,
    drive: &mut Drive,
) -> Vec<(String, String)> {
    let mut refused = Vec::new();
    let mut constants = Vec::new();
    let mut formulas = Vec::new();
    for sheet in &case.sheets {
        for (at, value) in &sheet.cells {
            let cell = CellRef {
                sheet: sheet.name.clone(),
                at: *at,
            };
            let name = format!("{}!{}", sheet.name, cell_name(*at));
            match parse_entry(value) {
                Ok(entry @ Entry::Formula(_)) => formulas.push((name, cell, entry)),
                Ok(entry) => constants.push((name, cell, entry)),
                Err(why) => refused.push((name, why)),
            }
        }
    }
    let mut enter = |session: &mut HostSession,
                     drive: &mut Drive,
                     mut entries: Vec<(String, CellRef, Entry)>| {
        if way.one_by_one {
            entries.reverse();
        } else {
            // As one edit, each formula read by the session as a typed one is.
            let mut edits: Vec<CellEdit> = Vec::new();
            let mut left = Vec::new();
            for (name, cell, entry) in entries {
                match prepared(session, &cell, &entry) {
                    Ok(some) => edits.extend(some),
                    Err(_) => left.push((name, cell, entry)),
                }
            }
            if !edits.is_empty()
                && send(
                    session,
                    SkinIntent::Edit {
                        edits: edits.clone(),
                    },
                    drive,
                )
                .is_err()
            {
                // One bad edit refuses them all: they are then made one by one.
                for edit in edits {
                    let _ = send(session, SkinIntent::Edit { edits: vec![edit] }, drive);
                }
            }
            entries = left;
        }
        for (name, cell, entry) in entries {
            // A formula typed beside a table makes the table longer, which the workbook as described is not.
            let table = (case.sheets.iter())
                .any(|sheet| sheet.name == cell.sheet && !sheet.tables.is_empty());
            let entered = match prepared(session, &cell, &entry) {
                Ok(edits) if table => send(session, SkinIntent::Edit { edits }, drive),
                _ => apply(session, &Step::Set { cell, entry }, drive),
            };
            if let Err(why) = entered {
                refused.push((name, why));
            }
        }
    };
    enter(session, drive, constants);
    let mut others = Vec::new();
    for sheet in &case.sheets {
        for (name, range) in &sheet.tables {
            others.push((
                format!("table {name}"),
                create_table(session, &sheet.name, name, range, drive),
            ));
        }
    }
    for (name, refers_to) in &case.names {
        let step = Step::Name {
            name: name.clone(),
            refers_to: refers_to.clone(),
        };
        others.push((format!("name {name}"), apply(session, &step, drive)));
    }
    enter(session, drive, formulas);
    for sheet in &case.sheets {
        for (range, formula) in &sheet.arrays {
            let entered = area(session, &sheet.name, range).and_then(|area| {
                let edit = session
                    .prepare_legacy_array(area, formula)
                    .map_err(|error| error.to_string())?;
                send(session, SkinIntent::Edit { edits: vec![edit] }, drive)
            });
            others.push((format!("array {range}"), entered));
        }
    }
    refused.extend(
        others
            .into_iter()
            .filter_map(|(name, result)| Some((name, result.err()?))),
    );
    refused
}

fn prepared(session: &HostSession, cell: &CellRef, entry: &Entry) -> Result<Vec<CellEdit>, String> {
    let sheet = crate::scenario::sheet_id(session.host(), &cell.sheet)?;
    let at = CellKey::new(sheet, cell.at.0, cell.at.1).map_err(|error| error.to_string())?;
    match entry {
        Entry::Formula(text) => session
            .prepare_cell_entry(at, text)
            .map_err(|error| error.to_string()),
        _ => crate::scenario::constant_of(entry).map(|input| {
            input
                .map(|input| CellEdit::Set { at, input })
                .into_iter()
                .collect()
        }),
    }
}

fn area(
    session: &HostSession,
    sheet: &str,
    range: &str,
) -> Result<calc_host::value::GridArea, String> {
    let (first, last) = parse_range(range).ok_or_else(|| format!("{range:?} is no range"))?;
    area_of(
        session.host(),
        &RangeRef {
            sheet: sheet.to_owned(),
            first,
            last,
        },
    )
}

fn create_table(
    session: &mut HostSession,
    sheet: &str,
    name: &str,
    range: &str,
    drive: &mut Drive,
) -> Result<(), String> {
    let area = area(session, sheet, range)?;
    let command = WorkbookCommand::Table {
        revision: session.host().revision().get(),
        change: TableChange::Create {
            area,
            name: name.to_owned(),
        },
    };
    send(session, SkinIntent::Command(command), drive)
}

/// An entry of a step as one unit of a group.
pub(crate) fn unit(session: &HostSession, step: &[Value]) -> Result<SkinEditUnit, String> {
    let given = |place: usize| step.get(place).ok_or("an entry without its cell or text");
    let cell = parse_cell_ref(given(1)?.as_str().unwrap_or_default())?;
    let entry = match step[0].as_str() {
        Some("formula") => Entry::Formula(given(2)?.as_str().unwrap_or_default().to_owned()),
        _ => parse_entry(given(2)?)?,
    };
    let edits = prepared(session, &cell, &entry)?;
    if edits.is_empty() {
        return Err("an entry that empties its cell".to_owned());
    }
    Ok(SkinEditUnit {
        edits,
        history: crate::scenario::history(session),
        coordinates: None,
        selection: None,
    })
}

/// Takes one step, written as `scenario.json` writes it.
pub(crate) fn take(
    session: &mut HostSession,
    step: &[Value],
    drive: &mut Drive,
) -> Result<(), String> {
    let op = step
        .first()
        .and_then(Value::as_str)
        .ok_or("a step without its operation")?;
    apply(session, &read_step(op, &step[1..])?, drive)
}

/// Whether the workbook can hold array formulas that typing their text would not make: one entered as an array, as a
/// macro does with Formula2, one of which a range lost its other columns or rows or was
/// copied as another, or one with a name that is gone.
fn any_form(case: &Case) -> bool {
    let makes = [
        "enter",
        "delete-rows",
        "delete-cols",
        "delete-cells",
        "table-delete-row",
        "table-delete-column",
        "table-resize",
        "delete-name",
        "rename-name",
        "copy",
        "fill-down",
        "fill-right",
        "paste-transposed",
        "cut",
        "table-unlist",
    ];
    (case.steps.iter()).any(|step| makes.iter().any(|op| step[0] == *op))
}

/// The workbook the case starts from, built.
pub(crate) fn start(case: &Case, way: Way) -> Result<Run, String> {
    let names: Vec<&str> = case
        .sheets
        .iter()
        .map(|sheet| sheet.name.as_str())
        .collect();
    let mut session = open(blank_package_for_sheets(&names)?, way)?;
    let mut drive = Drive::default();
    let refused_entries = build(&mut session, case, way, &mut drive);
    if way.rebuild {
        take(&mut session, &[json!("calculate-rebuild")], &mut drive)?;
    }
    let mut saved = Vec::new();
    // A save that is refused is another property's to judge.
    if way.loaded && session.save(&SavePolicy::default(), &mut saved).is_ok() {
        session = open(saved, way)?;
    }
    if way.iterates {
        take(&mut session, &[json!("iteration"), json!(true)], &mut drive)?;
    }
    let mut states = vec![state_of(&session, drive, None)?];
    let any_form = any_form(case);
    if way.reread {
        states[0].reread = misread(&session, &states[0], any_form);
    }
    Ok(Run {
        session,
        states,
        refused_entries,
    })
}

/// Whether a step calculates all that is out of date.
pub(crate) fn calculates(step: &[Value]) -> bool {
    let op = step.first().and_then(Value::as_str).unwrap_or_default();
    ["calculate", "calculate-full", "calculate-rebuild"].contains(&op)
}

/// Whether what a step does depends on the values shown just then, or on the calculation mode it sets.
fn takes_values(step: &[Value]) -> bool {
    let op = step.first().and_then(Value::as_str).unwrap_or_default();
    [
        "calc-mode",
        "except",
        "displayed",
        "paste",
        "table",
        "sort",
        "filter",
        "data-table",
        "name",
        "delete-name",
        "copy",
        "fill",
    ]
    .iter()
    .any(|start| op.starts_with(start))
}

/// Runs the whole case.
pub(crate) fn run(case: &Case, way: Way) -> Result<Run, String> {
    let mut run = start(case, way)?;
    let built = run.session.history_depth().0;
    for (k, step) in case.steps.iter().enumerate() {
        let mut drive = Drive::default();
        if way.reopened == Some(k) {
            let session = &mut run.session;
            if session.host().calc_mode() == CalcMode::Manual {
                // Otherwise the save calculates first.
                send(
                    session,
                    SkinIntent::SetCalculateBeforeSave(false),
                    &mut drive,
                )?;
            }
            let mut saved = Vec::new();
            session
                .save(&SavePolicy::default(), &mut saved)
                .map_err(|error| format!("the save failed: {error}"))?;
            *session = open_as_saved(saved)?;
        }
        if way.hasty {
            drive.hasty = (case.steps.get(k + 1)).is_some_and(|next| !takes_values(next));
            run.session
                .set_calculation_budget(WorkBudget::evaluations(1));
        }
        // The entries that built the workbook are no part of the user's history.
        let refused = if step[0] == "undo" && run.session.history_depth().0 <= built {
            Some("there is nothing to undo".to_owned())
        } else {
            take(&mut run.session, step, &mut drive).err()
        };
        if way.hasty && !drive.hasty {
            // A step that is refused leaves the calculation of the one before it running.
            settle(&mut run.session, None, &mut drive);
        }
        let manual = run.states.last().is_some_and(|state| state.book.manual);
        if way.rebuild && (!manual || refused.is_none() && calculates(step)) {
            take(&mut run.session, &[json!("calculate-rebuild")], &mut drive)?;
        }
        let mut state = state_of(&run.session, drive, refused)?;
        if way.reread {
            state.reread = misread(&run.session, &state, any_form(case));
        }
        run.states.push(state);
    }
    Ok(run)
}

/// Where two states of a workbook differ first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Difference {
    /// `value`, `spill`, `formula`, `constant`, `cell`, `sheets` or `definitions`.
    pub what: &'static str,
    pub place: String,
    pub left: String,
    pub right: String,
}

/// What a comparison leaves out.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Except {
    pub values: bool,
    /// Turning on precision as displayed rounds the constants for good, whatever is undone after.
    pub constants: bool,
    pub sheet_names: bool,
    /// A file just opened keeps values and no refusals or spill ranges: those come with its first calculation.
    pub uncalculated: bool,
    /// With iteration on every calculation takes the formulas that may be on a circle again, so they are out of date
    /// after any edit.
    pub iterates: bool,
    /// Both took the same steps one after another, so that circular references too give the same.
    pub same_way: bool,
    /// One of the two went through a file, which says of a deleted sheet only `#REF!`, without the address.
    pub filed: bool,
    /// A name got another meaning. The `@` before it stays as the formula was entered, and a file has it by what the
    /// name means now, as in Excel (engine cases other-areaorder-*).
    pub redefined: bool,
}

/// `text` without the addresses after the `#REF!` of a deleted sheet.
fn as_filed(text: &str) -> String {
    // Deleted cells of a deleted sheet say it twice.
    let text = text.replace("#REF!#REF!", "#REF!");
    let address = |c: char| c.is_alphanumeric() || "$_.".contains(c);
    let mut parts = text.split("#REF!");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let rest = part.trim_start_matches(address);
        let area = rest
            .strip_prefix(':')
            .filter(|area| rest.len() < part.len() && area.starts_with(address));
        out += "#REF!";
        out += area.map_or(rest, |area| area.trim_start_matches(address));
    }
    out
}

pub(crate) const SPILL: &str = "e:2045";

/// The number a cell shows.
fn number(cell: &DnaCell) -> Option<f64> {
    let bits = cell.value.as_deref()?.strip_prefix("n:")?;
    u64::from_str_radix(bits, 16).ok().map(f64::from_bits)
}

/// The first difference of `a` and `b`, or `Err` when two arrays that contend for the same cells came out
/// the other way round: the first to fill them keeps them, which depends on the order of calculation.
pub(crate) fn difference(a: &State, b: &State, except: Except) -> Result<Option<Difference>, ()> {
    let found = |what, place: String, left: String, right: String| {
        Ok(Some(Difference {
            what,
            place,
            left,
            right,
        }))
    };
    let names = |state: &State| {
        state
            .book
            .sheets
            .iter()
            .map(|sheet| sheet.name.clone())
            .collect::<Vec<_>>()
    };
    if !except.sheet_names && names(a) != names(b) || a.book.sheets.len() != b.book.sheets.len() {
        return found(
            "sheets",
            String::new(),
            format!("{:?}", names(a)),
            format!("{:?}", names(b)),
        );
    }
    if !except.values && contended(&a.book, &b.book) {
        return Err(());
    }
    if !except.sheet_names && a.definitions != b.definitions {
        let (left, right) = (
            format!("{:?}", a.definitions),
            format!("{:?}", b.definitions),
        );
        if !except.filed || as_filed(&left) != as_filed(&right) {
            return found("definitions", String::new(), left, right);
        }
    }
    // A rounding past the largest number is a number in its cell and #NUM! in a file, as Excel writes it, and what reads
    // the cell tells the two apart.
    let past_the_largest = |state: &State| {
        (state.book.sheets.iter().flat_map(|sheet| sheet.cells.values())).any(|cell| number(cell).is_some_and(f64::is_nan))
    };
    let values = except.values
        || except.filed && except.uncalculated && (past_the_largest(a) || past_the_largest(b));
    for (x, y) in a.book.sheets.iter().zip(&b.book.sheets) {
        let places = x
            .cells
            .keys()
            .chain(y.cells.keys())
            .collect::<std::collections::BTreeSet<_>>();
        for at in places {
            let place = format!("{}!{}", x.name, cell_name(*at));
            let (left, right) = (x.cells.get(at), y.cells.get(at));
            let constant = |cell: Option<&DnaCell>| {
                cell.filter(|cell| cell.standing == Standing::Constant)
                    .and_then(|cell| cell.value.clone())
            };
            if !except.constants && constant(left) != constant(right) {
                return found(
                    "constant",
                    place,
                    format!("{:?}", constant(left)),
                    format!("{:?}", constant(right)),
                );
            }
            let formula = |cell: Option<&DnaCell>| {
                let mut text = cell?.formula.clone()?;
                if except.filed && except.redefined {
                    text = text.replace('@', "");
                }
                Some(if except.filed && text.contains("#REF!") {
                    as_filed(&text)
                } else {
                    text
                })
            };
            if !except.sheet_names && formula(left) != formula(right) {
                let plain = |cell| formula(cell).map(|text| text.replace('\'', "").to_uppercase());
                return found(
                    if plain(left) == plain(right) {
                        "quotes and capitals"
                    } else {
                        "formula"
                    },
                    place,
                    format!("{:?}", formula(left)),
                    format!("{:?}", formula(right)),
                );
            }
            if values {
                continue;
            }
            // A value from a file is not marked when an edit under manual calculation leaves it behind.
            let shown = |cell: Option<&DnaCell>| match cell {
                None => "nothing".to_owned(),
                Some(cell) => match &cell.standing {
                    Standing::Refused(_) => "refused".to_owned(),
                    standing => {
                        let held = (matches!(standing, Standing::Held(_)) && !except.uncalculated && !except.iterates)
                            .then_some(" (stale)")
                            .unwrap_or_default();
                        format!("{}{held}", cell.value.as_deref().unwrap_or("nothing"))
                    }
                },
            };
            if except.uncalculated {
                // A file has 0 for a subnormal result, as Excel writes it, and shows it until the cell is calculated.
                let saved_as_zero = |held: Option<&DnaCell>, filed: Option<&DnaCell>| {
                    filed.is_some_and(|cell| cell.standing == Standing::FileCache && number(cell) == Some(0.0))
                        && held.and_then(number).is_some_and(f64::is_subnormal)
                };
                if saved_as_zero(left, right) || saved_as_zero(right, left) {
                    continue;
                }
                let refused = |cell: Option<&DnaCell>| {
                    cell.is_some_and(|cell| matches!(cell.standing, Standing::Refused(_)))
                };
                if !refused(left) && !refused(right) && shown(left) != shown(right) {
                    return found("value", place, shown(left), shown(right));
                }
                continue;
            }
            if shown(left) != shown(right) {
                return found("value", place, shown(left), shown(right));
            }
            let spill = |cell: Option<&DnaCell>| cell.and_then(|cell| cell.spill.clone());
            if spill(left) != spill(right) {
                return found(
                    "spill",
                    place,
                    format!("{:?}", spill(left)),
                    format!("{:?}", spill(right)),
                );
            }
        }
    }
    Ok(None)
}

fn contended(a: &DnaBook, b: &DnaBook) -> bool {
    let blocked = |book: &DnaBook| {
        let mut out = Vec::new();
        let mut arrays = 0;
        for sheet in &book.sheets {
            for (at, cell) in &sheet.cells {
                // An array of #SPILL! errors, read from a cell that shows one, is not blocked itself.
                if cell.holds_formula
                    && cell.value.as_deref() == Some(SPILL)
                    && cell.spill.is_none()
                {
                    out.push((sheet.name.clone(), *at));
                    arrays += 1;
                }
                arrays += usize::from(cell.spill.is_some());
            }
        }
        (out, arrays)
    };
    let ((x, in_x), (y, in_y)) = (blocked(a), blocked(b));
    x != y && in_x.max(in_y) > 1
}
