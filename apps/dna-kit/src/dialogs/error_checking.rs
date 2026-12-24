//! Error Checking: goes from one cell with an error value to the next on the worksheet, and says what the error means.

use crate::dialog::piece::{Piece, known};
use crate::dialog::{self, Commit, Family, Field, FieldId, Kind, Own, Spec, State, Tab, Target};
use crate::{Live, Session, Watch};
use calc_skin::grid::Key;
use calc_skin::{ErrorIssue, Evidence, SourceRef, address, query};
use crate::commands::{CommandId, Invocation};
use leptos::prelude::*;

const FOUND: FieldId = "error-checking.found";
const TRACE: FieldId = "error-checking.trace";
const EDIT: FieldId = "error-checking.edit";
const PREVIOUS: FieldId = "error-checking.previous";
const NEXT: FieldId = "error-checking.next";

pub(super) static FAMILY: Family = Family {
    id: "error-checking",
    command: "classic.error-checking",
    label: "Error Checking",
    chords: &[],
    when: "mode:ready",
    target: Target::selection,
    spec: |_| Spec {
        id: "error-checking",
        title: "Error Checking",
        accept: "Next",
        tabs: vec![Tab {
            id: "error-checking",
            label: "Error Checking",
            fields: vec![
                Field::new(FOUND, "", Kind::Own(&SAYS)),
                Field::new(TRACE, "&Trace Error", Kind::Button),
                Field::new(EDIT, "Edit in &Formula Bar", Kind::Button),
                Field::new(PREVIOUS, "&Previous", Kind::Button),
            ],
        }],
    },
    begin: |session, target| {
        let local = session.local::<Local>();
        local.at.set(None);
        local.errors.set(Some(session.watch(query::IssuesIn { scope: SourceRef::Sheet(target.sheet) })));
    },
    poll: |session, target, _: &mut State| match errors(session) {
        Live::Ready(errors) => {
            // The active cell's own error first, or the next one after it.
            let start = Key(target.sheet.0, target.sheet.1, target.active.2, target.active.3);
            match errors.iter().find(|error| error.at >= start).or(errors.first()) {
                Some(error) => {
                    show(session, error.at);
                    Live::Ready(())
                }
                None => Live::Refused(calc_skin::Refusal::Excel { reason: NONE.into() }),
            }
        }
        Live::Refused(reason) => Live::Refused(reason),
        _ => Live::Loading,
    },
    end: |session| {
        if let Some(watch) = session.local::<Local>().errors.try_update(Option::take).flatten() {
            session.unwatch(watch);
        }
    },
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act,
    commit: |_, _| Ok(Commit::Press(NEXT)),
    done: Family::no_done,
    modal: false,
};

const NONE: &str = "No cell on this worksheet shows an error.";

#[derive(Clone, Copy, Default)]
struct Local {
    errors: RwSignal<Option<Watch<query::IssuesIn>>>,
    /// The cell whose error the dialog shows.
    at: RwSignal<Option<Key>>,
}

/// The cells of the worksheet that show an error, row by row.
fn errors(session: Session) -> Live<Vec<ErrorIssue>> {
    match session.local::<Local>().errors.get().map(|watch| session.read(watch)) {
        Some(Live::Ready(answer)) => match answer.body {
            Evidence::Observed { body, .. } | Evidence::Derived { body, .. } => {
                let mut errors = body.errors;
                errors.sort_by_key(|error| error.at);
                Live::Ready(errors)
            }
            Evidence::Unavailable { .. } => Live::Ready(Vec::new()),
        },
        Some(Live::Refused(reason)) => Live::Refused(reason),
        _ => Live::Loading,
    }
}

fn show(session: Session, at: Key) {
    session.local::<Local>().at.set(Some(at));
    session.navigate_cell(at);
}

/// The error after or before `at` in the list, going around at its end.
fn beside(errors: &[ErrorIssue], at: Key, forward: bool) -> Option<Key> {
    let found = if forward {
        errors.iter().find(|error| error.at > at).or(errors.first())
    } else {
        errors.iter().rev().find(|error| error.at < at).or(errors.last())
    };
    found.map(|error| error.at)
}

fn act(session: Session, _: &State, field: FieldId) {
    let Some(at) = session.local::<Local>().at.get_untracked() else { return };
    match field {
        NEXT | PREVIOUS => {
            let Live::Ready(errors) = untrack(|| errors(session)) else { return };
            match beside(&errors, at, field == NEXT) {
                Some(next) => show(session, next),
                None => dialog::say(session, NONE.into()),
            }
        }
        EDIT => {
            dialog::close(session);
            session.begin_edit_on_formula_bar(at);
        }
        TRACE => {
            let _ = session.run(&Invocation::of(CommandId::new("grid.trace-error")));
        }
        _ => {}
    }
}

/// What an error value says, as Microsoft's page on each one explains it.
fn meaning(code: &str) -> &'static str {
    match code {
        "#DIV/0!" => "A formula divides by zero or by an empty cell.",
        "#N/A" => "A value that a formula looks for is not available.",
        "#NAME?" => "A formula holds a name or text that is not recognized.",
        "#NULL!" => "A formula names the intersection of two areas that do not meet.",
        "#NUM!" => "A formula has a number it can't use, or its result is too large or too small.",
        "#REF!" => "A formula refers to a cell that is not there any more.",
        "#VALUE!" => "A value in the formula is of the wrong kind.",
        "#SPILL!" => "The cells that the formula's results need are not empty.",
        "#CALC!" => "The calculation engine can't work out this kind of array.",
        _ => "The cell shows an error value.",
    }
}

static SAYS: Own = Own::drawn(|session| {
    let mut piece = Piece::default();
    let Some(at) = session.local::<Local>().at.get() else { return piece };
    let Live::Ready(errors) = errors(session) else { return piece };
    let cell = format!("{}{}", address::column_letters(at.3), at.2);
    let (title, text, count) = match errors.iter().position(|error| error.at == at) {
        Some(index) => (
            format!("Error in cell {cell}: {}", errors[index].code),
            meaning(&errors[index].code),
            format!("{} of {} on this worksheet", index + 1, errors.len()),
        ),
        None => (format!("Cell {cell} shows no error now."), "", format!("{} on this worksheet", errors.len())),
    };
    // The room stays the same from one error to the next, so that the buttons stay under the pointer.
    let heading = piece.text("title", &title, 0., 0., true, WIDTH);
    heading.marks = known("error-found");
    heading.marks.push(("role".into(), "status".into()));
    let mut text = piece.text("meaning", text, 0., 18., false, WIDTH).clone();
    text.place.h = 26.;
    piece.controls.pop();
    piece.add(text);
    piece.text("count", &count, 0., 48., false, WIDTH);
    piece.width = WIDTH;
    piece
});

const WIDTH: f64 = 230.;
