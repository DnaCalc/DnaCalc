//! Watch Window: the cells that the workbook watches.

use calc_host::HostState;
use calc_skin::{Refusal, WatchedCell, WatchedCells, grid::Key};

/// The cells of the workbook that are watched, in tab order, with what they hold now.
pub(crate) fn watched(host: &HostState) -> Result<WatchedCells, Refusal> {
    let cells = calc_host::watches::cells(host);
    let page = calc_host::project(host, &calc_host::ProjectionRequest { cells: cells.clone() })
        .map_err(|error| Refusal::Excel { reason: error.to_string() })?;
    let cells = cells.iter().zip(page.cells()).map(|(&at, held)| WatchedCell {
        at: Key::of(at),
        name: calc_host::name_of_cell(host, at),
        value: calc_host::shown_text(host, held),
        formula: host.shown_formula(at),
    }).collect();
    Ok(WatchedCells { cells })
}
