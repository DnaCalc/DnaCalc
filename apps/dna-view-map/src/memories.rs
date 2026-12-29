//! Blocks that remember: making one, making a block remember or forget, and removing it with all its cells.

use super::*;
use crate::blocks::{Kind, Picture};
use crate::clock::add_time;
use crate::edits::{back_to, enter, later, literal, settings, submit, told};
use crate::studio::{Studio, number};
use crate::time::{self, Writing};
use calc_skin::{Change, Interest, ModelChange, PlacementKind};
use dna_kit::named_line::{definition, entry};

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
pub(super) fn next_formula(name: &str, typed: &str, stock: bool, step: Option<&str>) -> String {
    let typed = typed.trim().trim_start_matches('=').trim();
    match (stock, typed) {
        (false, "") => format!("={name}"),
        (true, "") => next_formula(name, "0", stock, step),
        (true, adds) => step.map_or_else(|| format!("={name}+({adds})"), |step| format!("={name}+{step}*({adds})")),
        (false, next) => format!("={next}"),
    }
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
