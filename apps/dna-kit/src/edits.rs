//! Runs the commands of [`dna_skin_runtime::edits`], the table that says what they do, over a page's session.

use crate::{InputMode, Live, Session, ViewCommand};
use calc_skin::{Batch, CellFormatting, Change, ModelChange, Refusal, Selection, SourceRef, Stamp, query};
pub use dna_skin_runtime::edits::*;
use leptos::prelude::untrack;
use serde_json::Value;

/// A command of the table. It works on a ready, writable sheet, and on selected objects where it changes these too.
pub fn command(
    view: &(impl crate::view::Scoped + ?Sized), session: Session, id: &'static str, label: &'static str, chords: &[&'static str],
) -> ViewCommand {
    debug_assert!(rule(id).is_some(), "{id} is not in the table");
    // Without an argument it may refuse, but it knows whether it is for objects.
    let objects = on_objects(id, &Value::Null, None).is_some();
    ViewCommand::new(view, id, label, chords, move |invocation| run(session, id, label, &invocation.args))
        .when(if objects { "!editing && !mode:notebook-command && !mode:key-tips && writable" } else { "mode:ready && writable" })
}

/// Does what the table says for a command.
pub fn run(session: Session, id: &str, label: &str, args: &Value) -> Result<(), String> {
    run_at(session, id, label, args, None)
}

/// [`run`] for a command that also depends on where the window stands: whether it has left the sheet's first cell.
pub fn run_at(session: Session, id: &str, label: &str, args: &Value, off_origin: Option<bool>) -> Result<(), String> {
    let selected = match session.selection().map(|selection| selection.target) {
        Some(SourceRef::Cells { areas, .. }) => areas,
        _ => Vec::new(),
    };
    let label = step_name(id, label);
    // With an object selected the Home tab is for its text and its fill.
    if crate::charts::object_selected(session) {
        let now = untrack(|| crate::charts::object_text(session));
        if let Some(made) = on_objects(id, args, now.as_ref()) {
            return made?.map_or(Ok(()), |edit| crate::charts::change(session, label, edit));
        }
    }
    let make = match rule(id).ok_or_else(|| format!("{id} is not in the table."))? {
        Rule::Make(make) => make,
        Rule::Format(format) => {
            let stamp = session.stamp().filter(|_| !selected.is_empty()).ok_or(TO_FORMAT)?;
            session.submit(format_batch(stamp, label, selected, format));
            return Ok(());
        }
        Rule::Step(step) => return step_format(session, label, step),
        Rule::Operate(operation) => {
            session.operate(operation, None);
            return Ok(());
        }
    };
    let stamp = session.stamp().ok_or("The workbook is unavailable.")?;
    let given = Given {
        workbook: stamp.workbook,
        sheet: session.active_sheet(),
        at: session.active(),
        selected: &selected,
        args,
        off_origin,
        geometry: &|| match untrack(|| session.worksheet_geometry()) {
            Live::Ready(answer) => Some(answer.body),
            _ => None,
        },
    };
    match make(&given)? {
        Edit::Nothing => {}
        Edit::Change(change) => session.submit(batch(stamp, label, change)),
        Edit::Operate(operation) => session.operate(operation, None),
        Edit::Ask(command) => return session.command(command).map_err(|error| format!("{error:?}")),
    }
    Ok(())
}

/// One change as one step of the undo list.
pub fn batch(stamp: Stamp, label: &str, change: ModelChange) -> Batch {
    Batch {
        id: String::new(),
        workbook: Some(stamp.workbook),
        base: Some(stamp.model),
        expects: Vec::new(),
        selection_seq: None,
        label: Some(label.into()),
        changes: vec![Change::Model(change)],
    }
}

pub fn format_batch(stamp: Stamp, label: &str, areas: Vec<calc_skin::grid::Area>, format: CellFormatting) -> Batch {
    batch(stamp, label, ModelChange::FormatCells { areas, format: Box::new(format) })
}

// A worker echo replaces the optimistic sequence number, sometimes before
// the format query returns. The target, active cell, group and item must still match.
pub fn selection_unchanged(session: Session, original: Selection) -> bool {
    session.selection().is_some_and(|mut current| {
        current.seq = original.seq;
        current == original
    })
}

/// Submits what `step` makes of the format that the selected cells have.
fn step_format(session: Session, label: &str, step: Step) -> Result<(), String> {
    let (Some(selection), Some(stamp)) = (session.selection(), session.stamp()) else {
        return Err("Select worksheet cells to format.".into());
    };
    let (SourceRef::Cells { areas, .. }, Some(active)) = (&selection.target, selection.active) else {
        return Err("Select worksheet cells to format.".into());
    };
    let (areas, label) = (areas.clone(), label.to_owned());
    let view = session.view();
    let revision = |stamp: Stamp| (stamp.workbook, stamp.model);
    let request = query::CellFormatFor { areas: areas.clone(), active };
    session.ask_in_turn(request, move |result| {
        if !selection_unchanged(session, selection) || session.view() != view
            || session.mode() != InputMode::Ready || session.stamp().map(revision) != Some(revision(stamp))
        {
            return;
        }
        let answer = match result {
            Ok(answer) if revision(answer.stamp) == revision(stamp) => answer,
            Ok(_) => return,
            Err(reason) => return session.refuse(reason),
        };
        let Some(format) = next_format(step, &answer.body) else {
            return session.refuse(Refusal::NotModelled {
                owner: "dc-s2xup".into(),
                what: format!("{label} for a mixed-format selection"),
            });
        };
        // A step that finds nothing to change makes no history entry.
        if format != CellFormatting::default() {
            session.submit(format_batch(stamp, &label, areas, format));
        }
    });
    Ok(())
}
