//! Home > Fill > Across Worksheets and `Sheets.FillAcrossSheets`: ranges of one worksheet copied to the same place on
//! others.

use crate::{CellEdit, CopySnapshot, HostState, PasteMode, PasteSource, check_destination, prepare_paste};
use calc_session_types::FillAcross;
use calc_value::{CellKey, GridArea, SheetId};

/// The edits that give each of `sheets` what `what` names of `areas`. The worksheet that holds the areas is passed over.
pub fn prepare_fill_across(host: &HostState, areas: &[GridArea], sheets: &[SheetId], what: FillAcross) -> Result<Vec<CellEdit>, String> {
    let mode = match what {
        FillAcross::All => PasteMode::All,
        FillAcross::Contents => PasteMode::Formulas,
        FillAcross::Formats => PasteMode::Formats,
    };
    let mut edits = Vec::new();
    for &area in areas {
        let snapshot = CopySnapshot::capture(host, area).map_err(|reason| reason.to_string())?;
        for &sheet in sheets.iter().filter(|sheet| **sheet != area.sheet()) {
            let to = across(area, sheet);
            check_destination(host, to, mode).map_err(|reason| reason.to_string())?;
            let source = PasteSource::Snapshot { snapshot: &snapshot, cut: false };
            edits.extend(prepare_paste(host, source, to, mode)?.into_edits(host)?);
        }
    }
    Ok(edits)
}

/// The same cells on another worksheet.
pub fn across(area: GridArea, sheet: SheetId) -> GridArea {
    let corner = |at: CellKey| CellKey::new(sheet, at.row(), at.column()).expect("the cell is on a worksheet");
    GridArea::new(corner(area.first()), corner(area.last())).expect("both corners are on one worksheet")
}
