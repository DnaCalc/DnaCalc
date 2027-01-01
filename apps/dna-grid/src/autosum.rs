//! Alt+= drafts one total or commits totals for a selected line of blank cells.

use calc_skin::grid::Area;
use calc_skin::{Batch, Budget, Change, Coverage, Interest, query};
use dna_kit::Session;
use dna_kit::totals::{Line, Place, before, below_filter, count, formula};

/// Totals with `function`: SUM for the button itself, AVERAGE and the others from its menu.
pub(crate) fn auto_sum(session: Session, areas: &[Area], function: &'static str) -> Result<(), String> {
    let Some(at) = session.active() else { return Err("Select a worksheet cell.".into()) };
    let at = match Place::of(at, areas) {
        Ok(Place::Cell(at)) => at,
        Ok(Place::Line(line)) => return total_line(session, line, function),
        Err(what) => {
            super::refuse_selection(session, what);
            return Ok(());
        }
    };
    let enter = move |above, left| session.begin_edit(at, Some(formula(function, at, above, left)));
    let ask_left = move || {
        let Some(area) = before(at, false) else { return enter(0, 0) };
        session.ask_in_turn(query::Cells { interest: Interest::Area(area) }, move |result| match result {
            Ok(answer) => enter(0, count(at, false, &answer.body.cells)),
            Err(reason) => session.refuse(reason),
        });
    };
    let Some(area) = before(at, true) else {
        ask_left();
        return Ok(());
    };
    session.ask_in_turn(query::Cells { interest: Interest::Area(area) }, move |result| match result {
        Ok(answer) => match count(at, true, &answer.body.cells) {
            0 => ask_left(),
            above => session.begin_edit(at, Some(formula(with_geometry(session, |shown| below_filter(function, at, shown)), at, above, 0))),
        },
        Err(reason) => session.refuse(reason),
    });
    Ok(())
}

fn with_geometry<T>(session: Session, read: impl FnOnce(Option<&calc_skin::WorksheetGeometry>) -> T) -> T {
    match leptos::prelude::untrack(|| session.worksheet_geometry()) {
        dna_kit::Live::Ready(geometry) => read(Some(&geometry.body)),
        _ => read(None),
    }
}

fn total_line(session: Session, line: Line, function: &'static str) -> Result<(), String> {
    let (Some(stamp), Some(selection)) = (session.stamp(), session.selection()) else {
        return Err("Select worksheet cells for AutoSum.".into());
    };
    let area = line.reads();
    let count = area.area().map_or(0, |area| area.cell_count());
    let budget = Budget { cells: count, nodes: count, edges: count, bytes: 4 * 1024 * 1024, millis: 2_000 };
    let sequence = selection.seq;
    session.ask_in_turn_with_budget(query::Cells { interest: Interest::Area(area) }, budget, move |result| {
        let Some(current) = session.stamp() else { return };
        if current.workbook != stamp.workbook || current.model != stamp.model
            || session.selection().is_none_or(|selected| selected.seq != sequence)
        {
            return;
        }
        let answer = match result {
            Ok(answer) => answer,
            Err(reason) => return session.refuse(reason),
        };
        if answer.stamp.workbook != current.workbook || answer.stamp.model != current.model
            || answer.stamp.calc != current.calc
        {
            return;
        }
        if answer.coverage != Coverage::Complete {
            return super::refuse_selection(session, "AutoSum over a partly available worksheet window");
        }
        let changes = match with_geometry(session, |shown| line.totals(function, shown, &answer.body.cells)) {
            Ok(changes) => changes.into_iter().map(Change::Model).collect(),
            Err(what) => return super::refuse_selection(session, what),
        };
        session.submit(Batch {
            id: String::new(),
            workbook: Some(stamp.workbook),
            base: Some(stamp.model),
            expects: Vec::new(),
            selection_seq: Some(sequence),
            label: Some("AutoSum".into()),
            changes,
        });
    });
    Ok(())
}

