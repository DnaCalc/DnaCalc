//! What the modelling canvas holds while it is open, and the changes it makes: a clock, memories, wires and the
//! models to start from. Every change is one batch of ordinary cells and names, so one
//! Undo takes it back. Only a new worksheet comes in a batch before what fills another one.

use super::*;
use crate::blocks::{Kind, Picture};
use crate::layout::Layout;
use crate::recording::{Recording, Trigger};
use crate::time::{self, Writing};
use calc_skin::{Batch, Change, Interest, ModelChange, PlacementKind, WorkbookCell};
use dna_kit::Seam;
use dna_kit::named_line::{definition, entry};
use std::collections::BTreeMap;
use std::sync::Arc;

pub(super) type Values = Arc<BTreeMap<Key, WorkbookCell>>;

/// What the mounted canvas reads from the workbook.
#[derive(Clone, Copy)]
pub(super) struct Reading {
    pub picture: Memo<Option<Arc<Picture>>>,
    pub values: Memo<Values>,
    pub layout: Memo<Arc<Layout>>,
}

/// The faces of the scope.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Face {
    #[default]
    Traces,
    Orbit,
    Log,
}

/// A block being made in the small form: its kind, and what is typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Form {
    Stock,
    Memory,
}

#[derive(Clone, Copy)]
pub(super) struct Studio {
    pub reading: RwSignal<Option<Reading>>,
    pub recording: RwSignal<Recording>,
    /// The cells on the scope's channels, in order.
    pub probes: RwSignal<Vec<Key>>,
    pub scope: RwSignal<bool>,
    pub face: RwSignal<Face>,
    /// How many ticks the scope shows. `None` is all.
    pub span: RwSignal<Option<usize>>,
    pub trigger: RwSignal<Trigger>,
    /// The recording that stands still while the model runs on.
    pub held: RwSignal<Option<Recording>>,
    /// Each channel on a strip with its own scale.
    pub strips: RwSignal<bool>,
    pub compare: RwSignal<bool>,
    pub zoom: RwSignal<f64>,
    /// The model is kept small enough for the window, until a person chooses its size.
    pub fits: RwSignal<bool>,
    pub moved: RwSignal<BTreeMap<String, (f64, f64)>>,
    /// The loop that is pointed out.
    pub lit: RwSignal<Option<usize>>,
    pub form: RwSignal<Option<Form>>,
}

impl Default for Studio {
    fn default() -> Self {
        Self {
            reading: RwSignal::new(None),
            recording: RwSignal::default(),
            probes: RwSignal::default(),
            scope: RwSignal::new(false),
            face: RwSignal::default(),
            span: RwSignal::new(Some(200)),
            trigger: RwSignal::default(),
            held: RwSignal::new(None),
            strips: RwSignal::new(true),
            compare: RwSignal::new(true),
            zoom: RwSignal::new(1.0),
            fits: RwSignal::new(true),
            moved: RwSignal::default(),
            lit: RwSignal::new(None),
            form: RwSignal::new(None),
        }
    }
}

/// The most channels of the scope: as many as there are colors to tell apart.
pub(super) const CHANNELS: usize = 8;

impl Studio {
    pub fn picture(self) -> Option<Arc<Picture>> {
        self.reading.get_untracked()?.picture.try_get_untracked().flatten()
    }

    /// The cell that says what this memory becomes next. `None` for any other cell.
    pub fn next_of(self, at: Key) -> Option<Key> {
        self.picture()?.blocks.iter().filter_map(|block| block.memory).find(|memory| memory.now == at).map(|memory| memory.next)
    }

    fn values(self) -> Values {
        self.reading.get_untracked().and_then(|reading| reading.values.try_get_untracked()).unwrap_or_default()
    }

    fn drawn(self) -> Result<Arc<Picture>, String> {
        self.picture().ok_or_else(|| "Open the whole model on the Model map first.".into())
    }
}

/// A number that a cell shows.
pub(super) fn number(cell: &WorkbookCell) -> Option<f64> {
    match cell.shown.value {
        calc_skin::RawValue::Number { bits } => Some(f64::from_bits(bits)),
        calc_skin::RawValue::Logical(held) => Some(f64::from(u8::from(held))),
        _ => None,
    }
}

pub(super) fn is_true(cell: Option<&WorkbookCell>) -> bool {
    matches!(cell.map(|cell| &cell.shown.value), Some(calc_skin::RawValue::Logical(true)))
}

fn enter(at: Key, text: impl Into<String>) -> Change {
    Change::Model(ModelChange::Enter { at, text: text.into(), over: false })
}

/// A number as it is, without the decimal sign of any language.
fn literal(at: Key, value: f64) -> Change {
    Change::Model(ModelChange::EnterLiteral { at, areas: vec![Area(at, at)], value: calc_skin::RawValue::Number { bits: value.to_bits() } })
}

fn idle(session: Session) -> Result<(), String> {
    if matches!(session.seam(), Seam::Idle) { Ok(()) } else { Err("Finish the change in progress first.".into()) }
}

fn submit(session: Session, label: &str, changes: Vec<Change>, then: impl FnOnce() + 'static) -> Result<(), String> {
    idle(session)?;
    let stamp = session.stamp().ok_or("Open a workbook first.")?;
    session.submit_then(Batch {
        id: String::new(),
        workbook: Some(stamp.workbook),
        base: Some(stamp.model),
        expects: vec![],
        selection_seq: None,
        label: Some(label.into()),
        changes,
    }, then);
    Ok(())
}

fn settings(session: Session) -> Option<calc_skin::IterationChoice> {
    session.summary().and_then(|summary| summary.iteration)
}

/// A name for a new worksheet that no sheet has.
fn free_sheet(session: Session, name: &str) -> String {
    let sheets = session.summary().map(|summary| summary.sheets).unwrap_or_default();
    let taken = |name: &str| sheets.iter().any(|sheet| sheet.name.eq_ignore_ascii_case(name));
    if !taken(name) {
        return name.into();
    }
    (2_u32..).map(|number| format!("{name} ({number})")).find(|name| !taken(name)).expect("a free sheet name")
}

/// Asks for the identity of a new worksheet and submits the changes that begin with it.
fn on_new_sheet(session: Session, name: &str, label: &'static str, changes: impl FnOnce(Sheet, &str) -> Vec<Change> + 'static, then: impl FnOnce() + 'static) -> Result<(), String> {
    idle(session)?;
    let name = free_sheet(session, name);
    let place = query::NewSheetPlacement { name: name.clone(), kind: PlacementKind::Scalar, shape: None };
    session.ask_once_with_budget(place, SURVEY, move |answer| match answer {
        Ok(answer) => {
            let sheet = Sheet(answer.body.at.0, answer.body.at.1);
            let mut all = vec![Change::Model(ModelChange::InsertWorksheet { name: name.clone(), sheet, hidden: false })];
            all.extend(changes(sheet, &name));
            if let Err(reason) = submit(session, label, all, then) {
                session.refuse(calc_skin::Refusal::Invalid { reason });
            }
        }
        Err(reason) => session.refuse(reason),
    });
    Ok(())
}

/// The cell to select again after a change that adds a worksheet.
fn back_to(session: Session) -> impl FnOnce() + 'static {
    let at = session.active();
    move || if let Some(at) = at { session.select_cell(at); }
}

/// Gives the model a clock, on a worksheet of its own.
pub(super) fn add_time(session: Session, state: Studio, then: impl FnOnce() + 'static) -> Result<(), String> {
    if state.drawn()?.clock.is_some() {
        return Err("This model has a clock already.".into());
    }
    let now = settings(session);
    let back = back_to(session);
    on_new_sheet(session, time::SHEET, "Add time", move |sheet, name| time::clock_changes(sheet, name, now), move || {
        back();
        then();
    })
}

/// Lets Excel calculate the circles that no memory breaks.
pub(super) fn iterate(session: Session) -> Result<(), String> {
    let choice = calc_skin::IterationChoice { enabled: true, max_iterations: 100, max_change_bits: 1e-9_f64.to_bits() };
    submit(session, "Turn on iterative calculation", vec![Change::Model(ModelChange::Iteration(choice))], || {})
}

/// What the buttons of the clock do.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) enum Turn {
    /// Runs, or pauses while it runs.
    Run,
    Step,
    Start,
    Rate(String),
    Size(String),
    Stop(String),
}

pub(super) fn turn(session: Session, state: Studio, turn: Turn) -> Result<(), String> {
    let picture = state.drawn()?;
    let clock = picture.clock.ok_or("This model has no clock yet. Add time first.")?;
    let values = state.values();
    let own = |cell: Option<Key>, what: &str| cell.ok_or_else(|| format!("The clock's formula has no cell for {what}. Change its formula on the worksheet."));
    let count = |cell: Key| values.get(&cell).and_then(number).unwrap_or(0.0) + 1.0;
    let running = clock.running.is_some_and(|cell| is_true(values.get(&cell)));
    let pause = || clock.running.filter(|_| running).map(|cell| enter(cell, "FALSE"));
    let (label, changes) = match turn {
        Turn::Run => {
            let cell = own(clock.running, "running")?;
            if !running && is_true(clock.stop.and_then(|cell| values.get(&cell))) {
                return Err("The condition to stop holds, so the clock doesn't run. Go back to the start, or change the condition.".into());
            }
            if !running {
                show_stocks(state, &picture);
            }
            (if running { "Pause the clock" } else { "Run the clock" }, vec![enter(cell, if running { "FALSE" } else { "TRUE" })])
        }
        Turn::Step => {
            let cell = own(clock.by_hand, "steps by hand")?;
            ("Step the clock", pause().into_iter().chain([enter(cell, count(cell).to_string())]).collect())
        }
        Turn::Start => {
            let cell = own(clock.resets, "starting again")?;
            ("Back to the start", pause().into_iter().chain([enter(cell, count(cell).to_string())]).collect())
        }
        Turn::Rate(text) => ("Change the clock's speed", vec![enter(own(clock.rate, "its speed")?, text)]),
        Turn::Size(text) => ("Change the size of a tick", vec![enter(own(clock.step, "the size of a tick")?, entry(&text))]),
        Turn::Stop(text) => {
            let text = if text.trim().is_empty() { "FALSE".into() } else { entry(&text) };
            ("Change when the clock stops", vec![enter(own(clock.stop, "a condition to stop")?, text)])
        }
    };
    submit(session, label, changes, || {})
}

/// A model that starts to run without anything on the scope gets its stocks and memories there.
fn show_stocks(state: Studio, picture: &Picture) {
    if state.probes.with_untracked(|probes| !probes.is_empty()) {
        return;
    }
    let stocks: Vec<_> = picture.blocks.iter().filter(|block| block.kind.remembers()).map(crate::blocks::Block::at).take(4).collect();
    if !stocks.is_empty() {
        state.probes.set(stocks);
        state.scope.set(true);
    }
}

/// Puts the block's value on the scope, or takes it off.
pub(super) fn probe(state: Studio, at: Key) -> Result<(), String> {
    let full = state.probes.with_untracked(|probes| probes.len() == CHANNELS && !probes.contains(&at));
    if full {
        return Err(format!("The scope has {CHANNELS} channels. Take one off first."));
    }
    state.probes.update(|probes| match probes.iter().position(|held| *held == at) {
        Some(index) => { probes.remove(index); }
        None => probes.push(at),
    });
    if state.probes.with_untracked(|probes| probes.contains(&at)) {
        state.scope.set(true);
    }
    Ok(())
}

/// Where the clock keeps memories, and how a formula there writes its tick.
struct Shelf {
    sheet: Sheet,
    name: String,
    row: u32,
    tick: String,
    step: Option<String>,
}

/// Finds an empty row for a memory on the clock's worksheet.
fn shelf(session: Session, picture: &Picture, then: impl FnOnce(Shelf) + 'static) -> Result<(), String> {
    let clock = picture.clock.ok_or("This model has no clock yet. Add time first.")?;
    let sheet = Sheet(clock.tick.0, clock.tick.1);
    let name = sheet_name(session, sheet);
    let word = |at: Key| picture.name_of(at).map_or_else(|| {
        let column = calc_skin::address::column_letters(at.3);
        format!("{}!${column}${}", calc_skin::address::quoted_sheet(&sheet_name(session, Sheet(at.0, at.1))), at.2)
    }, str::to_owned);
    let (tick, step) = (word(clock.tick), clock.step.map(word));
    let first = time::FIRST_MEMORY;
    let area = Area(time::cell(sheet, first, 1), time::cell(sheet, first + 199, 5));
    session.ask_once_with_budget(query::Cells { interest: Interest::Area(area) }, SURVEY, move |answer| match answer {
        Ok(answer) => {
            let taken: std::collections::BTreeSet<u32> = answer.body.cells.iter().filter(|cell| !cell.input.is_empty()).map(|cell| cell.at.2).collect();
            match (first..first + 200).find(|row| !taken.contains(row)) {
                Some(row) => then(Shelf { sheet, name, row, tick, step }),
                None => session.refuse(calc_skin::Refusal::Invalid { reason: "The clock's worksheet has no free row for a memory.".into() }),
            }
        }
        Err(reason) => session.refuse(reason),
    });
    Ok(())
}

fn told(session: Session, done: Result<(), String>) {
    if let Err(reason) = done {
        session.refuse(calc_skin::Refusal::Invalid { reason });
    }
}

/// Makes a block keep the value of the tick before. Its formula becomes what it will be next.
pub(super) fn remember(session: Session, state: Studio, at: Key) -> Result<(), String> {
    let picture = state.drawn()?;
    let block = picture.block_at(at).map(|index| &picture.blocks[index]).ok_or("Select a block first.")?;
    if picture.clock.is_none() {
        // Time comes first, and then this block.
        return add_time(session, state, move || later(session, state, move || remember(session, state, at)));
    }
    let name = block.name.clone().ok_or("Give the block a name first: only a named block can remember.")?;
    // A value holds what it holds until something is added to it; a formula shows what it gave a tick ago.
    let (stock, entry) = match block.kind {
        Kind::Value => (true, block.entry.clone()),
        Kind::Formula => (false, block.entry.clone()),
        Kind::Stock | Kind::Memory => return Err(format!("{name} remembers already.")),
        _ => return Err("Only a value or a formula in one cell can remember.".into()),
    };
    let now = block.at();
    let value = state.values().get(&now).and_then(number).filter(|_| !stock);
    shelf(session, &picture, move |shelf| {
        let next = if stock { next_formula(&name, "0", true, shelf.step.as_deref()) } else { entry.clone() };
        let start = if stock && !entry.is_empty() { &entry } else { "0" };
        let mut changes = time::memory_changes(shelf.sheet, &shelf.name, shelf.row, &shelf.tick, &Writing { now, name: &name, start, next: &next });
        if let Some(value) = value {
            let at = time::cell(shelf.sheet, shelf.row, 2);
            changes.retain(|change| !matches!(change, Change::Model(ModelChange::Enter { at: held, .. }) if *held == at));
            changes.push(literal(at, value));
        }
        if let Some(choice) = time::iteration(settings(session)) {
            changes.insert(0, Change::Model(ModelChange::Iteration(choice)));
        }
        told(session, submit(session, &format!("Make {name} remember"), changes, back_to(session)));
    })
}

/// Runs a step when this holds and the change before it is in.
fn after(session: Session, ready: impl Fn() -> bool + Send + Sync + 'static, step: impl FnOnce() -> Result<(), String> + 'static) {
    let step = StoredValue::new_local(Some(step));
    Effect::new(move |_| {
        if ready() && matches!(session.seam(), Seam::Idle) && let Some(step) = step.try_update_value(Option::take).flatten() {
            told(session, step());
        }
    });
}

/// Runs a step that needs the clock that the change before it added.
fn later(session: Session, state: Studio, step: impl FnOnce() -> Result<(), String> + 'static) {
    let reading = state.reading;
    // The picture follows its cells a moment after the change is in.
    after(session, move || {
        reading.try_get().flatten().and_then(|reading| reading.picture.try_get()).flatten().is_some_and(|picture| picture.clock.is_some())
    }, step);
}

/// The opposite of [`remember`].
pub(super) fn forget(session: Session, state: Studio, at: Key) -> Result<(), String> {
    let picture = state.drawn()?;
    let block = picture.block_at(at).map(|index| &picture.blocks[index]).ok_or("Select a block first.")?;
    let memory = block.memory.ok_or("This block remembers nothing.")?;
    let name = block.name.clone().unwrap_or_default();
    // What it adds to itself has nothing to add to any more.
    let next = crate::blocks::added(&block.entry, &name).map_or_else(|| block.entry.clone(), |adds| format!("={}", adds.trim_start_matches('+').trim_start()));
    submit(session, &format!("{name} remembers no more"), time::forget_changes(&memory, &next, parts(&picture, &memory)), back_to(session))
}

fn parts(picture: &Picture, memory: &time::Memory) -> Vec<String> {
    [memory.start, Some(memory.next), Some(memory.odd), Some(memory.even)].into_iter().flatten().filter_map(|at| picture.name_of(at)).map(str::to_owned).collect()
}

/// Removes a memory with all its cells. `false` when the block is no memory.
pub(super) fn remove_memory(session: Session, state: Studio, at: Key) -> Result<bool, String> {
    let Some(picture) = state.picture() else { return Ok(false) };
    let Some(block) = picture.block_at(at).map(|index| &picture.blocks[index]) else { return Ok(false) };
    if block.kind == Kind::Clock {
        return Err("Time is on its own worksheet. Delete that worksheet to take time out of the model.".into());
    }
    let Some(memory) = block.memory else { return Ok(false) };
    let name = block.name.clone().unwrap_or_default();
    let values = state.values();
    let mut names = parts(&picture, &memory);
    names.push(name.clone());
    let mut changes = time::forget_changes(&memory, "", names);
    let label = Key(memory.now.0, memory.now.1, memory.now.2, memory.now.3.saturating_sub(1).max(1));
    // The label beside it is the view's own only when it says the name.
    let own = values.get(&label).is_some_and(|cell| cell.input.replace(' ', "_") == name);
    changes.push(Change::Model(ModelChange::ClearContents { areas: if own { vec![Area(label, label)] } else { vec![Area(memory.now, memory.now)] } }));
    submit(session, &format!("Remove {name}"), changes, || {})?;
    Ok(true)
}

/// What the form for a stock or a memory sends.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct NewMemory {
    pub name: String,
    pub start: String,
    /// What a stock gains in one unit of time, or what a memory shows a tick later.
    pub next: String,
    pub stock: bool,
}

pub(super) fn add_memory(session: Session, state: MapState, new: NewMemory) -> Result<(), String> {
    let studio = state.studio;
    let picture = studio.drawn()?;
    let label = new.name.split_whitespace().collect::<Vec<_>>().join(" ");
    if label.is_empty() {
        return Err("Type a name for the block.".into());
    }
    if picture.clock.is_none() {
        return add_time(session, studio, move || later(session, studio, move || add_memory(session, state, new)));
    }
    let name = label.replace(' ', "_");
    if picture.cell_of(&name).is_some() {
        return Err(format!("{name} is in the model already. Select it and choose Make it remember."));
    }
    let sheet = add::backing(session, state).ok_or("The workbook has no visible worksheet for the block.")?;
    let clock_sheet = picture.clock.map(|clock| Sheet(clock.tick.0, clock.tick.1));
    let sheet = if Some(sheet) == clock_sheet { first_other(session, sheet).unwrap_or(sheet) } else { sheet };
    shelf(session, &picture, move |shelf| {
        let free = query::Placement { sheet, kind: PlacementKind::Scalar, shape: None, reserved: Vec::new() };
        session.ask_once_with_budget(free, SURVEY, move |answer| match answer {
            Ok(answer) => {
                let at = answer.body.at;
                let start = Some(new.start.trim()).filter(|text| !text.is_empty()).map_or_else(|| "0".into(), entry);
                let next = next_formula(&name, &new.next, new.stock, shelf.step.as_deref());
                let mut changes = Vec::new();
                if let Some(beside) = answer.body.label {
                    changes.push(enter(beside, format!("'{label}")));
                }
                changes.push(definition(&name, &sheet_name(session, Sheet(at.0, at.1)), at));
                changes.extend(time::memory_changes(shelf.sheet, &shelf.name, shelf.row, &shelf.tick, &Writing { now: at, name: &name, start: &start, next: &next }));
                if let Some(choice) = time::iteration(settings(session)) {
                    changes.insert(0, Change::Model(ModelChange::Iteration(choice)));
                }
                told(session, submit(session, &format!("Add {label}"), changes, move || {
                    studio.form.set(None);
                    session.select_cell(at);
                }));
            }
            Err(reason) => session.refuse(reason),
        });
    })
}

fn first_other(session: Session, not: Sheet) -> Option<Sheet> {
    session.summary()?.sheets.into_iter().find(|entry| entry.worksheet && entry.visible && entry.sheet != not).map(|entry| entry.sheet)
}

/// What a new stock or memory becomes with each tick.
fn next_formula(name: &str, typed: &str, stock: bool, step: Option<&str>) -> String {
    let typed = typed.trim().trim_start_matches('=').trim();
    match (stock, typed) {
        (false, "") => format!("={name}"),
        (true, "") => next_formula(name, "0", stock, step),
        (true, adds) => step.map_or_else(|| format!("={name}+({adds})"), |step| format!("={name}+{step}*({adds})")),
        (false, next) => format!("={next}"),
    }
}

/// A wire drawn from one block to another starts the reader's formula in the line. Nothing changes before Enter.
pub(super) fn connect(state: MapState, from: Key, to: Option<Key>) -> Result<(), String> {
    let picture = state.studio.drawn()?;
    let source = picture.name_of(from).ok_or("Give the block a name first: a wire reads a name.")?;
    let Some(to) = to else {
        state.editing.set(None);
        state.line.set(format!(" = {source}"));
        add::focus_at(state, 0);
        return Ok(());
    };
    let block = picture.block_at(to).map(|index| &picture.blocks[index]).ok_or("Drop the wire on a block.")?;
    let target = block.memory.map_or(block.at(), |memory| memory.next);
    if !block.single() || block.kind == Kind::Clock {
        return Err("A wire can end at one cell. Change this block on the worksheet.".into());
    }
    let name = picture.name_of(target).ok_or("Give the block a name first.")?;
    // A value makes place for the formula; a formula keeps what it has.
    let text = match block.entry.strip_prefix('=') {
        Some(formula) if crate::model::names_read(&block.entry).iter().any(|held| held.eq_ignore_ascii_case(source)) => formula.to_owned(),
        Some(formula) => format!("{formula} + {source}"),
        None => source.to_owned(),
    };
    state.editing.set(Some((target, Some(name.to_owned()))));
    state.line.set(format!("{name} = {text}"));
    add::focus(state);
    Ok(())
}

/// The line that changes a memory: what it becomes next. `false` when the block is no memory.
pub(super) fn edit_memory(state: MapState, at: Key) -> bool {
    let Some(picture) = state.studio.picture() else { return false };
    let Some(block) = picture.block_at(at).map(|index| &picture.blocks[index]) else { return false };
    let Some(memory) = block.memory else { return false };
    // A part that is chosen itself is changed itself.
    let at = if at == memory.now { memory.next } else { at };
    let Some(name) = picture.name_of(at) else { return false };
    let held = state.studio.values().get(&at).map(|cell| cell.input.clone()).unwrap_or_default();
    state.editing.set(Some((at, Some(name.to_owned()))));
    state.line.set(dna_kit::named_line::line(name, &held));
    add::focus(state);
    true
}

/// Writes what the scope recorded on a new worksheet, with a chart.
pub(super) fn keep(session: Session, state: Studio) -> Result<(), String> {
    let picture = state.drawn()?;
    let recording = state.held.get_untracked().unwrap_or_else(|| state.recording.get_untracked());
    let probes = state.probes.get_untracked();
    let run = recording.now;
    if run.ticks.len() < 2 || probes.is_empty() {
        return Err("There is nothing on the scope to keep yet.".into());
    }
    // A chart of more points than this says no more, and a worksheet of fewer cells is there at once.
    const ROWS: usize = 1_000;
    let from = run.ticks.len().saturating_sub(ROWS);
    let names: Vec<_> = probes.iter().map(|at| picture.name_of(*at).map_or_else(|| a1(*at), str::to_owned)).collect();
    let back = back_to(session);
    let made = RwSignal::new(None::<Sheet>);
    let (rows, columns) = (run.ticks.len() - from, probes.len());
    on_new_sheet(session, "Recording", "Keep the recording", move |sheet, _| {
        made.set(Some(sheet));
        let at = |row: usize, column: usize| time::cell(sheet, row as u32 + 1, column as u32 + 1);
        let mut changes = vec![enter(at(0, 0), "'Tick")];
        changes.extend(names.iter().enumerate().map(|(column, name)| enter(at(0, column + 1), format!("'{name}"))));
        for (row, index) in (from..run.ticks.len()).enumerate() {
            changes.push(literal(at(row + 1, 0), run.ticks[index]));
            for (column, probe) in probes.iter().enumerate() {
                if let Some(value) = run.series.get(probe).and_then(|series| series.get(index)).filter(|value| value.is_finite()) {
                    changes.push(literal(at(row + 1, column + 1), *value));
                }
            }
        }
        changes
    }, move || {
        back();
        // The host takes a chart as a change of its own.
        let there = move || session.summary().is_some_and(|summary| summary.sheets.iter().any(|entry| Some(entry.sheet) == made.get_untracked()));
        after(session, there, move || {
            let Some(sheet) = made.get_untracked() else { return Ok(()) };
            let at = |row: usize, column: usize| time::cell(sheet, row as u32 + 1, column as u32 + 1);
            let chart = Change::Model(ModelChange::InsertChart {
                selected: Area(at(0, 0), at(rows, columns)),
                chart: calc_skin::ChartChoice::Scatter,
                shown: Area(at(1, columns + 2), at(20, columns + 12)),
            });
            submit(session, "Chart the recording", vec![chart], move || session.say("The recording is on a worksheet of its own, with a chart."))
        });
    })
}

/// A model to start from.
pub(super) struct Example {
    pub id: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    /// The size of a tick and the ticks per second, for a model with time.
    time: Option<(&'static str, &'static str)>,
    cells: &'static [(&'static str, &'static str)],
    /// Name, start, what it becomes next, and whether that is added to it.
    memories: &'static [(&'static str, &'static str, &'static str, bool)],
}

pub(super) const EXAMPLES: &[Example] = &[
    Example {
        id: "thermostat",
        title: "A thermostat that is late",
        about: "A room, a heater and a sensor that is one tick behind. Turn Gain up and the room starts to swing.",
        time: Some(("=1/2", "10")),
        cells: &[
            ("Goal", "20"), ("Outside", "5"), ("Gain", "1"), ("Heating", "=MAX(0,Gain*(Goal-Sensor))"), ("Loss", "=(Room-Outside)/5"),
        ],
        memories: &[("Room", "5", "Heating-Loss", true), ("Sensor", "5", "Room", false)],
    },
    Example {
        id: "foxes",
        title: "Foxes and rabbits",
        about: "Two stocks that feed each other. Put them on the scope against each other to see the orbit.",
        time: Some(("=1/20", "20")),
        cells: &[
            ("Births", "=Rabbits*11/10"), ("Eaten", "=Rabbits*Foxes*4/10"), ("Litters", "=Rabbits*Foxes/10"), ("Deaths", "=Foxes*4/10"),
        ],
        memories: &[("Rabbits", "10", "Births-Eaten", true), ("Foxes", "5", "Litters-Deaths", true)],
    },
    Example {
        id: "interest",
        title: "Interest on the average balance",
        about: "A circle within one calculation, without time: the interest needs the closing balance, and that needs the interest.",
        time: None,
        cells: &[
            ("Opening", "1000"), ("Rate", "10%"), ("Payment", "200"), ("Average", "=(Opening+Closing)/2"), ("Interest", "=Average*Rate"),
            ("Closing", "=Opening+Interest-Payment"),
        ],
        memories: &[],
    },
];

pub(super) fn example(session: Session, state: MapState, id: &str) -> Result<(), String> {
    let example = EXAMPLES.iter().find(|example| example.id == id).ok_or("Choose one of the models.")?;
    let sheet = add::backing(session, state).ok_or("The workbook has no visible worksheet for the model.")?;
    let own_name = sheet_name(session, sheet);
    let boxes = move |clock: Option<(Sheet, &str)>| {
        let mut changes = Vec::new();
        let names = example.cells.iter().map(|(name, _)| *name).chain(example.memories.iter().map(|(name, ..)| *name));
        for (row, name) in (2..).zip(names) {
            changes.push(enter(time::cell(sheet, row, 1), format!("'{name}")));
            changes.push(definition(name, &own_name, time::cell(sheet, row, 2)));
        }
        changes.extend((2..).zip(example.cells).map(|(row, (_, held))| enter(time::cell(sheet, row, 2), *held)));
        if let Some((shelf, shelf_name)) = clock {
            for (index, (name, start, next, stock)) in example.memories.iter().enumerate() {
                let now = time::cell(sheet, (2 + example.cells.len() + index) as u32, 2);
                let next = next_formula(name, next, *stock, Some("Time.Step"));
                changes.extend(time::memory_changes(shelf, shelf_name, time::FIRST_MEMORY + index as u32, "Time.Tick", &Writing { now, name, start, next: &next }));
            }
        }
        changes
    };
    let Some((step, rate)) = example.time else {
        return submit(session, "Start from a model", boxes(None), || {});
    };
    let (now, studio, back) = (settings(session), state.studio, back_to(session));
    // The model fills another worksheet than the clock's, so it is a change of its own.
    on_new_sheet(session, time::SHEET, "Add time", move |sheet, name| {
        let mut changes = time::clock_changes(sheet, name, now);
        changes.extend([enter(time::cell(sheet, 3, 2), step), enter(time::cell(sheet, 4, 2), rate)]);
        changes
    }, move || {
        back();
        later(session, studio, move || {
            let clock = studio.drawn()?.clock.ok_or("The clock is gone.")?;
            let shelf = Sheet(clock.tick.0, clock.tick.1);
            submit(session, "Start from a model", boxes(Some((shelf, &sheet_name(session, shelf)))), || {})
        });
    })
}
