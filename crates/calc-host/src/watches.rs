//! The cells that Watch Window follows.
use crate::value::{CellKey, GridArea};
use crate::{CellEdit, HostState};

/// The most cells that a workbook watches here.
const MOST: u64 = 1_000;

/// The cells of the workbook that are watched, in tab order.
pub fn cells(host: &HostState) -> Vec<CellKey> {
    let definitions = host.model().definitions();
    host.model().sheets().iter().flat_map(|sheet| definitions.watches(sheet.id())).copied().take(MOST as usize).collect()
}

/// The edits with which the watched cells of `from`, which are cut, are watched at `to`.
pub(crate) fn cut(host: &HostState, from: GridArea, to: GridArea) -> Vec<CellEdit> {
    let definitions = host.model().definitions();
    let watched = |sheet| definitions.watches(sheet).to_vec();
    if !watched(from.sheet()).iter().any(|at| from.contains(*at)) {
        return Vec::new();
    }
    let moved = |at: CellKey| {
        let (row, column) = (at.row() - from.first().row() + to.first().row(), at.column() - from.first().column() + to.first().column());
        CellKey::new(to.sheet(), row, column).ok()
    };
    let (mut own, mut there) = (Vec::new(), if from.sheet() == to.sheet() { Vec::new() } else { watched(to.sheet()) });
    for at in watched(from.sheet()) {
        match from.contains(at).then(|| moved(at)).flatten() {
            Some(at) if from.sheet() != to.sheet() => there.push(at),
            Some(at) => own.push(at),
            None => own.push(at),
        }
    }
    let mut lists = vec![(from.sheet(), own)];
    if from.sheet() != to.sheet() {
        lists.push((to.sheet(), there));
    }
    lists.into_iter().map(|(sheet, cells)| {
        let mut once = Vec::with_capacity(cells.len());
        for at in cells {
            if !once.contains(&at) {
                once.push(at);
            }
        }
        CellEdit::Watches { sheet, cells: once }
    }).collect()
}

/// The edits after which the cells of `add` are watched and those of `remove` are not.
///
/// # Errors
/// What to tell the person, where that is too many.
pub fn change(host: &HostState, add: &[GridArea], remove: &[CellKey]) -> Result<Vec<CellEdit>, String> {
    let definitions = host.model().definitions();
    let held: u64 = host.model().sheets().iter().map(|sheet| definitions.watches(sheet.id()).len() as u64).sum();
    if add.iter().map(|area| area.cell_count()).sum::<u64>() + held > MOST {
        return Err(format!("Watch at most {MOST} cells at a time."));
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
