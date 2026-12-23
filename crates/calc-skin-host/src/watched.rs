//! Watch Window: the cells that the workbook watches.

use calc_host::value::{CellKey, GridArea};
use calc_host::{CellEdit, HostState};
use calc_skin::{Refusal, WatchedCell, WatchedCells, grid::Key};

/// The most cells that a workbook watches here.
const MOST: u64 = 1_000;

/// The cells of the workbook that are watched, in tab order, with what they hold now.
pub(crate) fn watched(host: &HostState) -> Result<WatchedCells, Refusal> {
    let definitions = host.model().definitions();
    let cells: Vec<CellKey> = host.model().sheets().iter()
        .flat_map(|sheet| definitions.watches(sheet.id())).copied().take(MOST as usize).collect();
    let page = calc_host::project(host, &calc_host::ProjectionRequest { cells: cells.clone() })
        .map_err(|error| Refusal::Excel { reason: error.to_string() })?;
    let cells = cells.iter().zip(page.cells()).map(|(&at, held)| WatchedCell {
        at: Key::of(at),
        name: calc_host::name_of_cell(host, at),
        value: calc_host::shown_text(host, held),
        formula: calc_host::shown_formula(host.model(), at),
    }).collect();
    Ok(WatchedCells { cells })
}

/// The edits after which the cells of `add` are watched and those of `remove` are not.
pub(crate) fn change(host: &HostState, add: &[GridArea], remove: &[CellKey]) -> Result<Vec<CellEdit>, Refusal> {
    let definitions = host.model().definitions();
    let held: u64 = host.model().sheets().iter().map(|sheet| definitions.watches(sheet.id()).len() as u64).sum();
    if add.iter().map(|area| area.cell_count()).sum::<u64>() + held > MOST {
        return Err(Refusal::Excel { reason: format!("Watch at most {MOST} cells at a time.") });
    }
    let mut edits = Vec::new();
    for sheet in host.model().sheets() {
        let sheet = sheet.id();
        let before = definitions.watches(sheet);
        let mut cells: Vec<CellKey> = before.iter().copied().filter(|at| !remove.contains(at)).collect();
        for area in add.iter().filter(|area| area.sheet() == sheet) {
            for row in area.first().row()..=area.last().row() {
                for column in area.first().column()..=area.last().column() {
                    let at = CellKey::new(sheet, row, column).expect("a cell of an area");
                    if !cells.contains(&at) {
                        cells.push(at);
                    }
                }
            }
        }
        if cells != before {
            edits.push(CellEdit::Watches { sheet, cells });
        }
    }
    Ok(edits)
}
