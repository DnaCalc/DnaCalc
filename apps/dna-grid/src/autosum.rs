//! Alt+= drafts one total or commits totals for a selected line of blank cells.

use calc_skin::address::address;
use calc_skin::grid::{Area, Key};
use calc_skin::{Batch, Budget, Change, Coverage, Interest, ModelChange, Provenance, RawValue, WorkbookCell, query};
use dna_kit::Session;
use std::collections::BTreeMap;

/// The farthest cells examined in one direction.
const WINDOW: u32 = 512;

/// The formula of `function` for `at` given how many numbers run unbroken above it and to its left.
/// Above wins; with neither, Excel writes an empty call.
pub(crate) fn formula(function: &str, at: (u32, u32), above: u32, left: u32) -> String {
    let (row, column) = at;
    if above > 0 {
        format!("={function}({}:{})", address(row - above, column), address(row - 1, column))
    } else if left > 0 {
        format!("={function}({}:{})", address(row, column - left), address(row, column - 1))
    } else {
        format!("={function}()")
    }
}

fn is_number(cell: &WorkbookCell) -> bool {
    matches!(cell.shown.provenance, Provenance::Literal | Provenance::Calculated { .. })
        && matches!(cell.shown.value, RawValue::Number { .. })
}

/// The length of the unbroken run of numbers that starts next to `at` and walks away from it.
fn run(at: Key, vertical: bool, limit: u32, cells: &BTreeMap<Key, &WorkbookCell>) -> u32 {
    (1..=limit)
        .take_while(|&distance| cells.get(&previous(at, vertical, distance)).copied().is_some_and(is_number))
        .count() as u32
}

fn indexed(cells: &[WorkbookCell]) -> BTreeMap<Key, &WorkbookCell> {
    cells.iter().map(|cell| (cell.at, cell)).collect()
}

fn previous(at: Key, vertical: bool, distance: u32) -> Key {
    if vertical {
        Key(at.0, at.1, at.2 - distance, at.3)
    } else {
        Key(at.0, at.1, at.2, at.3 - distance)
    }
}

/// Totals with `function`: SUM for the button itself, AVERAGE and the others from its menu.
pub(crate) fn auto_sum(session: Session, areas: &[Area], function: &'static str) -> Result<(), String> {
    let Some(at) = session.active() else { return Err("Select a worksheet cell.".into()) };
    if let [Area(first, last)] = areas
        && first != last && (first.2 == last.2 || first.3 == last.3)
    {
        return total_line(session, *first, *last, function);
    }
    if areas.iter().any(|area| area.area().is_some_and(|area| area.first() != area.last())) {
        super::refuse_selection(session, "AutoSum over this selection of cells");
        return Ok(());
    }
    let (above, left) = (at.2 - 1, at.3 - 1);
    let window = move |vertical, limit| Area(previous(at, vertical, limit), previous(at, vertical, 1));
    let enter = move |text: String| session.begin_edit(at, Some(text));
    let ask_left = move || {
        if left == 0 {
            return enter(formula(function, (at.2, at.3), 0, 0));
        }
        let length = left.min(WINDOW);
        session.ask_in_turn(query::Cells { interest: Interest::Area(window(false, length)) }, move |result| match result {
            Ok(answer) => {
                let count = run(at, false, length, &indexed(&answer.body.cells));
                enter(formula(function, (at.2, at.3), 0, count));
            }
            Err(reason) => session.refuse(reason),
        });
    };
    if above == 0 {
        ask_left();
        return Ok(());
    }
    let length = above.min(WINDOW);
    session.ask_in_turn(query::Cells { interest: Interest::Area(window(true, length)) }, move |result| match result {
        Ok(answer) => {
            let count = run(at, true, length, &indexed(&answer.body.cells));
            if count == 0 {
                ask_left();
            } else {
                enter(formula(function, (at.2, at.3), count, 0));
            }
        }
        Err(reason) => session.refuse(reason),
    });
    Ok(())
}

fn total_line(session: Session, first: Key, last: Key, function: &'static str) -> Result<(), String> {
    let (Some(stamp), Some(selection)) = (session.stamp(), session.selection()) else {
        return Err("Select worksheet cells for AutoSum.".into());
    };
    // A row of destinations totals the columns above it. A column totals the rows to its left.
    let vertical = first.2 == last.2;
    let (start, end, available) = if vertical {
        (first.3, last.3, first.2 - 1)
    } else {
        (first.2, last.2, first.3 - 1)
    };
    let limit = available.min(WINDOW);
    if limit == 0 {
        super::refuse_selection(session, "AutoSum without adjacent source cells");
        return Ok(());
    }
    let area = Area(previous(first, vertical, limit), last);
    let count = u64::from(end - start + 1) * u64::from(limit + 1);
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
        let cells = indexed(&answer.body.cells);
        let mut changes = Vec::new();
        for line in start..=end {
            let at = if vertical { Key(first.0, first.1, first.2, line) } else { Key(first.0, first.1, line, first.3) };
            if cells.get(&at).is_some_and(|cell| !cell.input.is_empty() || cell.shown.value != RawValue::Blank) {
                return super::refuse_selection(session, "AutoSum over destination cells that already have contents");
            }
            let count = run(at, vertical, limit, &cells);
            if count == 0 || (count == limit && limit < available) {
                return super::refuse_selection(session, "AutoSum without a complete adjacent run of numbers");
            }
            let (above, left) = if vertical { (count, 0) } else { (0, count) };
            changes.push(Change::Model(ModelChange::Enter { at, text: formula(function, (at.2, at.3), above, left), over: false }));
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_run_above_wins_then_the_run_to_the_left_then_an_empty_sum() {
        assert_eq!(formula("SUM", (5, 2), 3, 4), "=SUM(B2:B4)");
        assert_eq!(formula("SUM", (5, 4), 0, 2), "=SUM(B5:C5)");
        assert_eq!(formula("SUM", (1, 1), 0, 0), "=SUM()");
        assert_eq!(formula("AVERAGE", (5, 2), 3, 4), "=AVERAGE(B2:B4)");
    }

}
