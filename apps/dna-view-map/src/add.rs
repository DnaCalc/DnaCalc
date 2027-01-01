//! Boxes made on the map: `Name = value or formula` on one line. A new box is an ordinary cell with its
//! label to the left and a visible workbook name, so Excel shows the same model. A line for a name that
//! exists changes that cell.

use super::*;
use calc_skin::{Batch, Budget, Change, ModelChange, NameChange, NameScope, PlacementKind, Refusal};
use crate::blocks::Kind;
use crate::memories;
use dna_kit::Seam;
use dna_kit::named_line::{Line, definition, line};
use std::collections::VecDeque;

const LOOKUP: Budget = Budget { millis: 5_000, ..SURVEY };

/// The worksheet that takes the next box: the one the map shows, else the active one, else the first visible one.
pub(super) fn backing(session: Session, state: MapState) -> Option<Sheet> {
    let sheets = session.summary()?.sheets;
    // The clock's worksheet has a layout of its own.
    let clock = state.studio.picture().and_then(|picture| picture.clock).map(|clock| Sheet(clock.tick.0, clock.tick.1));
    let several = sheets.iter().filter(|entry| entry.worksheet && entry.visible).count() > 1;
    let open = |sheet: &Sheet| sheets.iter().any(|entry| entry.sheet == *sheet && entry.worksheet && entry.visible) && !(several && clock == Some(*sheet));
    state.scope(session).sheet().filter(open)
        .or_else(|| session.active_sheet().filter(open))
        .or_else(|| sheets.iter().map(|entry| entry.sheet).find(open))
}

/// The one cell a source stands for.
fn one_cell(source: &SourceRef) -> Option<Key> {
    match source {
        SourceRef::Cells { areas, .. } => match areas.as_slice() {
            [Area(first, last)] if first == last => Some(*first),
            _ => None,
        },
        _ => None,
    }
}

/// A line as it was sent, with the box it changes.
#[derive(Clone)]
pub(super) struct Typed {
    text: String,
    line: Line,
    editing: Option<(Key, Option<String>)>,
}

#[derive(Clone)]
pub(super) struct Entering {
    typed: Typed,
    submitted: bool,
}

/// Enters a line. One that follows before the last is done waits for its turn, so nothing typed fast is lost.
pub(super) fn add(session: Session, state: MapState, text: &str) -> Result<(), String> {
    let busy = state.entering.with_untracked(Option::is_some);
    if matches!(session.seam(), Seam::Review { .. }) || !busy && !matches!(session.seam(), Seam::Idle) {
        return Err("Finish the change in progress first.".into());
    }
    let typed = Typed { text: text.into(), line: Line::read(text)?, editing: state.editing.get_untracked() };
    let sheet = backing(session, state).ok_or("The workbook has no visible worksheet for the block.")?;
    // The field is ready for the next line.
    state.line.set(String::new());
    state.editing.set(None);
    if busy {
        state.waiting.update(|waiting| waiting.push_back(typed));
    } else {
        enter(session, state, sheet, typed);
    }
    Ok(())
}

/// Starts the next line when one is done, and gives back a line that the workbook refused.
fn follow(session: Session, state: MapState) {
    Effect::new(move |_| {
        if !matches!(session.seam(), Seam::Idle) {
            return;
        }
        match state.entering.get() {
            Some(entering) if entering.submitted => give_back(state),
            Some(_) => {}
            None => if let Some(typed) = state.waiting.try_update(VecDeque::pop_front).flatten()
                && let Some(sheet) = backing(session, state)
            {
                enter(session, state, sheet, typed);
            },
        }
    });
}

/// Puts a refused line back in the field, unless another is being typed there.
fn give_back(state: MapState) {
    let Some(Entering { typed, .. }) = state.entering.get_untracked() else { return };
    if state.line.with_untracked(String::is_empty) {
        state.line.set(typed.text);
        state.editing.set(typed.editing);
    }
    state.entering.set(None);
}

fn refuse(session: Session, state: MapState, reason: Refusal) {
    session.refuse(reason);
    give_back(state);
}

fn enter(session: Session, state: MapState, sheet: Sheet, typed: Typed) {
    let line = typed.line.clone();
    let editing = typed.editing.clone();
    state.entering.set(Some(Entering { typed, submitted: false }));
    if let Some((at, Some(name))) = editing && !name.eq_ignore_ascii_case(&line.name) {
        return rename(session, state, at, name, line);
    }
    let known = query::DefinedName { scope: NameScope::Workbook, name: line.name.clone() };
    session.ask_once_with_budget(known, LOOKUP, move |answer| match answer {
        // The name is in use: the line changes its cell.
        Ok(answer) => match answer.body.source.as_ref().and_then(one_cell) {
            Some(at) => change(session, state, at, line, answer.stamp.model),
            None => refuse(session, state, Refusal::Invalid {
                reason: format!("{} already names something other than one cell. Use another name.", line.name),
            }),
        },
        // A box without a name is written by its address, as the map shows it.
        Err(_) => {
            let place = query::Resolve { address: line.label.clone() };
            session.ask_once_with_budget(place, LOOKUP, move |answer| {
                let cell = answer.ok().and_then(|answer| Some((one_cell(&answer.body)?, answer.stamp.model)));
                match cell {
                    Some((at, model)) => change(session, state, at, line, model),
                    None => create(session, state, sheet, line),
                }
            });
        }
    });
}

/// Gives a box another name. The formulas that read it follow, and so does the label beside it.
fn rename(session: Session, state: MapState, at: Key, name: String, line: Line) {
    describe(session, state, at, move |_, input, left, model| {
        let mut changes = vec![Change::Model(ModelChange::Name {
            scope: NameScope::Workbook,
            change: NameChange::Rename { name: name.clone(), to: line.name.clone() },
        })];
        if let Some((label, _)) = left.filter(|(_, text)| text.replace(' ', "_") == name) {
            changes.push(Change::Model(ModelChange::Enter { at: label, text: format!("'{}", line.label), over: false }));
        }
        if line.entry != input {
            changes.push(Change::Model(ModelChange::Enter { at, text: line.entry, over: false }));
        }
        send(session, state, at, format!("Rename {name} to {}", line.name), model, changes);
    });
}

fn change(session: Session, state: MapState, at: Key, line: Line, model: calc_skin::Revision) {
    // The cell that shows a memory holds how it remembers. A line for its name is what it becomes next.
    let into = state.studio.next_of(at).unwrap_or(at);
    let enter = Change::Model(ModelChange::Enter { at: into, text: line.entry, over: false });
    send(session, state, at, format!("Change {}", line.label), model, vec![enter]);
}

fn create(session: Session, state: MapState, sheet: Sheet, line: Line) {
    // A block that goes elsewhere would read the cells of that worksheet.
    if let Some(open) = state.scope(session).sheet().filter(|open| *open != sheet) {
        return refuse(session, state, Refusal::Invalid {
            reason: format!(
                "{} can't take a block. Open another worksheet on the map first; a block there can read {0}'s cells, such as {}!B2.",
                sheet_name(session, open), calc_skin::address::quoted_sheet(&sheet_name(session, open)),
            ),
        });
    }
    let free = query::Placement { sheet, kind: PlacementKind::Scalar, shape: None, reserved: Vec::new() };
    session.ask_once_with_budget(free, LOOKUP, move |answer| match answer {
        Ok(answer) => {
            let at = answer.body.at;
            let mut changes = Vec::new();
            if let Some(label) = answer.body.label {
                changes.push(Change::Model(ModelChange::Enter { at: label, text: format!("'{}", line.label), over: false }));
            }
            changes.push(definition(&line.name, &sheet_name(session, Sheet(at.0, at.1)), at));
            if !line.entry.is_empty() {
                changes.push(Change::Model(ModelChange::Enter { at, text: line.entry, over: false }));
            }
            send(session, state, at, format!("Add {}", line.label), answer.stamp.model, changes);
        }
        Err(reason) => refuse(session, state, reason),
    });
}

/// Asks for the workbook name of one cell, and for what the cell and its left neighbor hold.
fn describe(session: Session, state: MapState, at: Key, then: impl FnOnce(Option<String>, String, Option<(Key, String)>, calc_skin::Revision) + 'static) {
    let of = query::StructureOf { scope: SourceRef::Workbook };
    session.ask_once_with_budget(of, LOOKUP, move |answer| {
        let name = answer.ok().and_then(|answer| evidence(answer.body)).and_then(|structure| {
            structure.ports.into_iter()
                .find(|port| port.area == Area(at, at) && port.scope == NameScope::Workbook)
                .map(|port| port.name)
        });
        let left = (at.3 > 1).then_some(Key(at.0, at.1, at.2, at.3 - 1));
        let cells = query::Cells { interest: calc_skin::Interest::Area(Area(left.unwrap_or(at), at)) };
        session.ask_once_with_budget(cells, LOOKUP, move |answer| match answer {
            Ok(answer) => {
                let input = |at: Key| answer.body.cells.iter().find(|cell| cell.at == at).map(|cell| cell.input.clone()).unwrap_or_default();
                then(name, input(at), left.map(|left| (left, input(left))), answer.stamp.model);
            }
            Err(reason) => refuse(session, state, reason),
        });
    });
}

/// Puts the selected box into the line, ready to be changed.
pub(super) fn edit(session: Session, state: MapState) -> Result<(), String> {
    let at = session.active().ok_or("Select a block first.")?;
    if memories::edit_memory(state, at) {
        return Ok(());
    }
    describe(session, state, at, move |name, input, _, _| {
        state.editing.set(Some((at, name.clone())));
        let name = name.unwrap_or_else(|| {
            format!("{}!{}", calc_skin::address::quoted_sheet(&sheet_name(session, Sheet(at.0, at.1))), a1(at))
        });
        state.line.set(line(&name, &input));
        focus(state);
    });
    Ok(())
}

/// Removes the selected box: its cell, its name, and the label that a box made here has beside it.
pub(super) fn remove(session: Session, state: MapState) -> Result<(), String> {
    if !matches!(session.seam(), Seam::Idle) {
        return Err("Finish the change in progress first.".into());
    }
    let at = session.active().ok_or("Select a block first.")?;
    if memories::remove_memory(session, state.studio, at)? {
        return Ok(());
    }
    describe(session, state, at, move |name, _, left, model| {
        let mut areas = vec![Area(at, at)];
        let mut changes = Vec::new();
        if let Some(name) = &name {
            if let Some((label, _)) = left.filter(|(_, text)| text.replace(' ', "_") == *name) {
                areas.push(Area(label, label));
            }
            changes.push(Change::Model(ModelChange::Name {
                scope: NameScope::Workbook,
                change: NameChange::Remove { name: name.clone() },
            }));
        }
        changes.push(Change::Model(ModelChange::ClearContents { areas }));
        let label = format!("Remove {}", name.unwrap_or_else(|| a1(at)));
        send(session, state, at, label, model, changes);
    });
    Ok(())
}

/// A wire drawn from one block to another starts the reader's formula in the line. Nothing changes before Enter.
pub(super) fn connect(state: MapState, from: Key, to: Option<Key>) -> Result<(), String> {
    let picture = state.studio.picture().ok_or("Open the Model map first.")?;
    let source = picture.name_of(from).ok_or("Give the block a name first: a wire reads a name.")?;
    let Some(to) = to else {
        state.editing.set(None);
        state.line.set(format!(" = {source}"));
        focus_at(state, 0);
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
    focus(state);
    Ok(())
}

pub(super) fn focus(state: MapState) {
    focus_at(state, u32::MAX);
}

/// Goes to the line, with the caret before this character or at the end.
pub(super) fn focus_at(state: MapState, caret: u32) {
    if let Some(field) = state.field.get_untracked() {
        let _ = field.focus();
        let caret = caret.min(field.value().encode_utf16().count() as u32);
        let _ = field.set_selection_range(caret, caret);
    }
}

fn typing(state: MapState) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        let active = leptos::prelude::document().active_element();
        state.field.get_untracked().is_some_and(|field| active.is_some_and(|active| active.is_same_node(Some(&field))))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = state;
        true
    }
}

/// Gives the keys back to the map.
fn leave(state: MapState) {
    if let Some(field) = state.field.get_untracked() {
        let _ = field.blur();
    }
    #[cfg(target_arch = "wasm32")]
    if let Ok(Some(map)) = leptos::prelude::document().query_selector("[data-dnacalc='model-map']") {
        use wasm_bindgen::JsCast;
        if let Some(map) = map.dyn_ref::<leptos::web_sys::HtmlElement>() {
            let _ = map.focus();
        }
    }
}

fn send(session: Session, state: MapState, at: Key, label: String, base: calc_skin::Revision, changes: Vec<Change>) {
    let batch = Batch {
        id: String::new(),
        workbook: session.stamp().map(|stamp| stamp.workbook),
        base: Some(base),
        expects: vec![],
        selection_seq: None,
        label: Some(label),
        changes,
    };
    session.submit_then(batch, move || {
        state.entering.set(None);
        session.select_cell(at);
        // The boxes are drawn anew, so a key pressed on one needs a place to go.
        if !typing(state) {
            leave(state);
        }
    });
    if state.entering.with_untracked(Option::is_some) {
        state.entering.update(|entering| if let Some(entering) = entering {
            entering.submitted = true;
        });
    }
}

/// The line under the map's toolbar where boxes are typed.
pub(super) fn form(session: Session, state: MapState) -> impl IntoView {
    follow(session, state);
    view! {
        <form class="dna-map-add" data-map-add on:submit=move |event| {
            event.prevent_default();
            invoke(session, "map.add", state.line.get_untracked());
        } on:keydown=move |event| {
            if event.is_composing() {
                return;
            }
            if event.key() == "Escape" {
                event.prevent_default();
                event.stop_propagation();
                state.line.set(String::new());
                state.editing.set(None);
                leave(state);
            } else if state.line.with_untracked(String::is_empty) && (event.ctrl_key() || event.meta_key()) && !event.alt_key() {
                // Nothing is typed, so there is only the workbook to undo.
                let command = match (event.key().to_ascii_lowercase().as_str(), event.shift_key()) {
                    ("z", false) => "edit.undo",
                    ("y", false) | ("z", true) => "edit.redo",
                    _ => return,
                };
                event.prevent_default();
                event.stop_propagation();
                let _ = session.command(command);
            }
        }>
            <input type="text" node_ref=state.field aria-label="Add a block: name = value or formula"
                placeholder="Revenue = Price * Units" autocomplete="off" spellcheck="false"
                prop:value=move || state.line.get()
                on:input=move |event| state.line.set(event_target_value(&event))/>
            <button type="submit" data-command="map.add">{move || match state.editing.get() {
                Some((_, Some(name))) => format!("Change {name}"),
                Some((_, None)) => "Change block".into(),
                None => "Add block".into(),
            }}</button>
        </form>
    }
}
