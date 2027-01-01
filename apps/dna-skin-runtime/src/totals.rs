//! AutoSum and its relatives: which cells a total takes, and the formula it is.

use calc_skin::address::address;
use calc_skin::grid::{Area, Key};
use calc_skin::metrics::GridMetrics;
use calc_skin::{ModelChange, Provenance, RawValue, WorkbookCell};
use std::collections::BTreeMap;

/// The farthest cells examined in one direction.
const WINDOW: u32 = 512;

/// The function that a command totals with. `None` for a command that is no total.
pub fn function(command: &str) -> Option<&'static str> {
    Some(match command {
        "grid.auto-sum" => "SUM",
        "grid.auto-average" => "AVERAGE",
        "grid.auto-count" => "COUNT",
        "grid.auto-max" => "MAX",
        "grid.auto-min" => "MIN",
        _ => return None,
    })
}

/// Where a command such as AutoSum puts its totals.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// The active cell, whose formula the person looks at first.
    Cell(Key),
    Line(Line),
}

impl Place {
    /// The place for a selection, or what cannot be done.
    pub fn of(at: Key, selected: &[Area]) -> Result<Self, &'static str> {
        if let [Area(first, last)] = selected
            && first != last && (first.2 == last.2 || first.3 == last.3)
        {
            return Line::of(*first, *last).map(Self::Line);
        }
        if selected.iter().any(|area| area.area().is_some_and(|area| area.first() != area.last())) {
            return Err("AutoSum over this selection of cells");
        }
        Ok(Self::Cell(at))
    }
}

/// The cells to read above `at`, or to its left. `None` at the edge of the sheet.
pub fn before(at: Key, vertical: bool) -> Option<Area> {
    let most = (if vertical { at.2 } else { at.3 } - 1).min(WINDOW);
    (most > 0).then(|| Area(previous(at, vertical, most), previous(at, vertical, 1)))
}

/// How many numbers run unbroken from `at` through the cells of [`before`].
pub fn count(at: Key, vertical: bool, cells: &[WorkbookCell]) -> u32 {
    run(at, vertical, WINDOW.min(if vertical { at.2 } else { at.3 } - 1), &indexed(cells))
}

/// The formula of `function` for `at` given how many numbers run unbroken above it and to its left.
/// Above wins; with neither, Excel writes an empty call.
pub fn formula(function: &str, at: Key, above: u32, left: u32) -> String {
    let Key(_, _, row, column) = at;
    let call = |first: String, last: String| if first == last { format!("={function}({first})") } else { format!("={function}({first}:{last})") };
    if above > 0 {
        call(address(row - above, column), address(row - 1, column))
    } else if left > 0 {
        call(address(row, column - left), address(row, column - 1))
    } else {
        format!("={function}()")
    }
}

/// A selected line of blank cells, each of which gets a total. A row totals the columns above it, a column the rows
/// to its left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    first: Key,
    last: Key,
    vertical: bool,
    available: u32,
}

impl Line {
    fn of(first: Key, last: Key) -> Result<Self, &'static str> {
        let vertical = first.2 == last.2;
        let available = if vertical { first.2 - 1 } else { first.3 - 1 };
        if available == 0 { Err("AutoSum without adjacent source cells") } else { Ok(Self { first, last, vertical, available }) }
    }

    fn limit(&self) -> u32 {
        self.available.min(WINDOW)
    }

    /// The cells to read: the line and what it may total.
    pub fn reads(&self) -> Area {
        Area(previous(self.first, self.vertical, self.limit()), self.last)
    }

    /// The totals, given every cell of [`Line::reads`], or what cannot be done. As in Excel 16.0.20729 they all take the
    /// same cells, those of the longest run, so that an amount entered in a gap later counts too, and they stop at a
    /// hidden row or column.
    pub fn totals(&self, function: &str, cells: &[WorkbookCell], layout: &GridMetrics) -> Result<Vec<ModelChange>, &'static str> {
        let (first, vertical, limit, cells) = (self.first, self.vertical, self.limit(), indexed(cells));
        let hidden = |distance| {
            let Key(_, _, row, column) = previous(first, vertical, distance);
            if vertical { layout.height(row) <= 0.0 } else { layout.width(column) <= 0.0 }
        };
        let shown = (1..=limit).take_while(|&distance| !hidden(distance)).count() as u32;
        let (start, end) = if vertical { (first.3, self.last.3) } else { (first.2, self.last.2) };
        let mut runs = Vec::new();
        for line in start..=end {
            let at = if vertical { Key(first.0, first.1, first.2, line) } else { Key(first.0, first.1, line, first.3) };
            if cells.get(&at).is_some_and(|cell| !cell.input.is_empty() || cell.shown.value != RawValue::Blank) {
                return Err("AutoSum over destination cells that already have contents");
            }
            let count = run(at, vertical, shown, &cells);
            if count == 0 || (count == limit && limit < self.available) {
                return Err("AutoSum without a complete adjacent run of numbers");
            }
            runs.push((at, count));
        }
        let longest = runs.iter().map(|(_, count)| *count).max().unwrap_or(0);
        let (above, left) = if vertical { (longest, 0) } else { (0, longest) };
        Ok(runs.into_iter().map(|(at, _)| ModelChange::Enter { at, text: formula(function, at, above, left), over: false }).collect())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_run_above_wins_then_the_run_to_the_left_then_an_empty_sum() {
        assert_eq!(formula("SUM", Key(1, 0, 5, 2), 3, 4), "=SUM(B2:B4)");
        assert_eq!(formula("SUM", Key(1, 0, 5, 4), 0, 2), "=SUM(B5:C5)");
        assert_eq!(formula("SUM", Key(1, 0, 1, 1), 0, 0), "=SUM()");
        assert_eq!(formula("AVERAGE", Key(1, 0, 5, 2), 3, 4), "=AVERAGE(B2:B4)");
    }
}
