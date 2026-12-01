//! Alt+= AutoSum for one cell: the run of numbers directly above, else directly to the left.
//! A selection of several cells is refused until its fill-below/right form is compared with Excel.

use calc_skin::address::address;
use calc_skin::grid::{Area, Key};
use calc_skin::{Interest, Provenance, RawValue, query};
use dna_kit::Session;

/// The farthest cells examined in one direction.
const WINDOW: u32 = 512;

/// The SUM formula for `at` given how many numbers run unbroken above it and to its left.
/// Above wins; with neither, Excel writes an empty SUM.
pub(crate) fn formula(at: (u32, u32), above: u32, left: u32) -> String {
    let (row, column) = at;
    if above > 0 {
        format!("=SUM({}:{})", address(row - above, column), address(row - 1, column))
    } else if left > 0 {
        format!("=SUM({}:{})", address(row, column - left), address(row, column - 1))
    } else {
        "=SUM()".into()
    }
}

fn is_number(cell: &calc_skin::WorkbookCell) -> bool {
    matches!(cell.shown.provenance, Provenance::Literal | Provenance::Calculated { .. })
        && matches!(cell.shown.value, RawValue::Number { .. })
}

/// The length of the unbroken run of numbers that starts next to `at` and walks away from it.
fn run(at: Key, cells: &[calc_skin::WorkbookCell], vertical: bool, limit: u32) -> u32 {
    (1..=limit)
        .take_while(|distance| {
            let (row, column) = if vertical { (at.2 - distance, at.3) } else { (at.2, at.3 - distance) };
            cells.iter().find(|cell| (cell.at.2, cell.at.3) == (row, column)).is_some_and(is_number)
        })
        .count() as u32
}

pub(crate) fn auto_sum(session: Session, areas: &[Area]) -> Result<(), String> {
    let Some(at) = session.active() else { return Err("Select a worksheet cell.".into()) };
    if areas.iter().any(|area| area.area().is_some_and(|area| area.first() != area.last())) {
        return Err("AutoSum over a selection of several cells is not modelled yet (dc-s2xup).".into());
    }
    let (above, left) = (at.2 - 1, at.3 - 1);
    let window = move |vertical: bool| {
        let (rows, columns) = if vertical { (above.min(WINDOW), 0) } else { (0, left.min(WINDOW)) };
        Area(Key(at.0, at.1, at.2 - rows, at.3 - columns), Key(at.0, at.1, at.2 - u32::from(vertical), at.3 - u32::from(!vertical)))
    };
    let enter = move |text: String| session.begin_edit(at, Some(text));
    let ask_left = move || {
        if left == 0 {
            return enter(formula((at.2, at.3), 0, 0));
        }
        session.ask_once(query::Cells { interest: Interest::Area(window(false)) }, move |result| match result {
            Ok(answer) => enter(formula((at.2, at.3), 0, run(at, &answer.body.cells, false, left.min(WINDOW)))),
            Err(reason) => session.refuse(reason),
        });
    };
    if above == 0 {
        ask_left();
        return Ok(());
    }
    session.ask_once(query::Cells { interest: Interest::Area(window(true)) }, move |result| match result {
        Ok(answer) => match run(at, &answer.body.cells, true, above.min(WINDOW)) {
            0 => ask_left(),
            above => enter(formula((at.2, at.3), above, 0)),
        },
        Err(reason) => session.refuse(reason),
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_run_above_wins_then_the_run_to_the_left_then_an_empty_sum() {
        assert_eq!(formula((5, 2), 3, 4), "=SUM(B2:B4)");
        assert_eq!(formula((5, 4), 0, 2), "=SUM(B5:C5)");
        assert_eq!(formula((1, 1), 0, 0), "=SUM()");
    }

}
