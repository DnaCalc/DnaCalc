//! How a view changes the workbook: one batch of ordinary cells and names for each change, so that one Undo takes
//! it back. Only a new worksheet comes in a batch before what fills another one.

use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{Batch, Budget, Change, ModelChange, PlacementKind, query};
use leptos::prelude::*;

use crate::{Seam, Session};

const PLACE: Budget = Budget { cells: 2_000_000, nodes: 32_768, edges: 2_000_000, bytes: 4 * 1024 * 1024, millis: 5_000 };

/// Text typed in a cell.
pub fn enter(at: Key, text: impl Into<String>) -> Change {
    Change::Model(ModelChange::Enter { at, text: text.into(), over: false })
}

/// A number as it is, without the decimal sign of any language.
pub fn literal(at: Key, value: f64) -> Change {
    Change::Model(ModelChange::EnterLiteral { at, areas: vec![Area(at, at)], value: calc_skin::RawValue::Number { bits: value.to_bits() } })
}

fn idle(session: Session) -> Result<(), String> {
    if matches!(session.seam(), Seam::Idle) { Ok(()) } else { Err("Finish the change in progress first.".into()) }
}

/// One change of the workbook, with the name Undo shows for it. `then` runs once it is in.
pub fn submit(session: Session, label: &str, changes: Vec<Change>, then: impl FnOnce() + 'static) -> Result<(), String> {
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
pub fn on_new_sheet(session: Session, name: &str, label: &'static str, changes: impl FnOnce(Sheet, &str) -> Vec<Change> + 'static, then: impl FnOnce() + 'static) -> Result<(), String> {
    idle(session)?;
    let name = free_sheet(session, name);
    let place = query::NewSheetPlacement { name: name.clone(), kind: PlacementKind::Scalar, shape: None };
    session.ask_once_with_budget(place, PLACE, move |answer| match answer {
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
pub fn back_to(session: Session) -> impl FnOnce() + 'static {
    let at = session.active();
    move || if let Some(at) = at { session.select_cell(at); }
}

/// Tells the person why a step was not done.
pub fn told(session: Session, done: Result<(), String>) {
    if let Err(reason) = done {
        session.refuse(calc_skin::Refusal::Invalid { reason });
    }
}

/// Runs a step when this holds and the change before it is in.
pub fn after(session: Session, ready: impl Fn() -> bool + Send + Sync + 'static, step: impl FnOnce() -> Result<(), String> + 'static) {
    let step = StoredValue::new_local(Some(step));
    Effect::new(move |_| {
        if ready() && matches!(session.seam(), Seam::Idle) && let Some(step) = step.try_update_value(Option::take).flatten() {
            told(session, step());
        }
    });
}

/// Runs a step now when no change is on its way, otherwise after that one. What waits goes when the part of the page that
/// asked is gone, so a step that can run now does.
pub fn soon(session: Session, step: impl FnOnce() -> Result<(), String> + 'static) {
    if untrack(|| matches!(session.seam(), Seam::Idle)) {
        told(session, step());
    } else {
        after(session, || true, step);
    }
}

/// Runs a step when the page shows the workbook as it is after the next change. A receipt comes before the picture,
/// and a change made for the older one is refused.
pub fn once_shown(session: Session, step: impl FnOnce() -> Result<(), String> + 'static) -> impl FnOnce() + 'static {
    let model = move || session.stamp().map(|stamp| stamp.model);
    let before = untrack(model);
    move || after(session, move || model() != before, step)
}

/// Changes that the workbook takes only one at a time, each when the one before it is in. Each is a step of Undo.
pub fn in_turn(session: Session, label: &'static str, mut batches: Vec<Vec<Change>>, then: Box<dyn FnOnce()>) -> Result<(), String> {
    if batches.is_empty() {
        then();
        return Ok(());
    }
    let first = batches.remove(0);
    submit(session, label, first, once_shown(session, move || in_turn(session, label, batches, then)))
}
