//! Data > Remove Duplicates.
//!
//! Of the rows that hold and show the same in the chosen columns, the first stays; those below move up inside the range,
//! and nothing outside it moves. Microsoft's page "Filter for unique values or remove duplicate values" states both
//! rules, and that the comparison is of what the cells show: one date in two formats is two values. Different numbers
//! that show the same are not duplicates either (Excel 16.0.20729, 1 January 2027: 1.01 and 1.02 under the format 0).

use crate::{CellEdit, HostSession, HostState};
use calc_value::{CellKey, GridArea};
use std::collections::BTreeSet;

/// The rows Remove Duplicates works on, and what it would do to them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Duplicates {
    /// The range, its heading row included.
    pub area: GridArea,
    /// Whether the first row of `area` holds headings.
    pub header: bool,
    /// The package part of the table whose data rows these are.
    pub table: Option<String>,
    /// The worksheet rows that stay, then the duplicates, both from top to bottom.
    pub order: Vec<u32>,
    /// How many of `order` stay.
    pub kept: usize,
}

impl Duplicates {
    /// How many rows go.
    pub fn removed(&self) -> usize {
        self.order.len() - self.kept
    }
}

/// What a cell shows in a column wide enough for it, or nothing for a cell without a value.
pub fn shown_text(host: &HostState, cell: &crate::ProjectedCell) -> String {
    crate::automation::WorkbookAutomation::text_in_width(host, cell, cell.at(), None).unwrap_or_default()
}

/// Find the duplicate rows of the table or range that `selected` stands for: one cell stands for the region around it.
/// `columns` counts from the range's first column, and none means all of them. Without `header` the first row is
/// judged, as a sort judges it.
pub fn find_duplicates(
    host: &HostState,
    selected: GridArea,
    columns: &[u32],
    header: Option<bool>,
) -> Result<Duplicates, String> {
    let sheet = selected.sheet();
    let definitions = host.model().definitions();
    let rows = |area: GridArea, from: u32, to: u32| {
        let at = |row, column| CellKey::new(sheet, row, column).ok();
        at(from, area.first().column())
            .zip(at(to, area.last().column()))
            .and_then(|(from, to)| GridArea::new(from, to).ok())
            .ok_or_else(|| "Select a range with at least one data row.".to_owned())
    };
    let table = definitions.tables().iter().find(|table| table.sheet == sheet && table.area.contains(selected.first()));
    let (area, header) = match table {
        Some(table) => {
            let (first, last) = (table.area.first().row(), table.area.last().row());
            (rows(table.area, first, last - table.totals_rows)?, table.header_rows > 0)
        }
        None => {
            let area = if selected.cell_count() == 1 {
                crate::current_region(host, selected.first())
            } else {
                host.used_area(sheet).and_then(|used| used.intersection(selected)).ok_or("The selected cells are empty.")?
            };
            (area, header.unwrap_or_else(|| crate::actions::has_header(host, area)))
        }
    };
    let data = rows(area, area.first().row() + u32::from(header), area.last().row())?;
    let columns: BTreeSet<u32> =
        if columns.is_empty() { (0..area.column_count()).collect() } else { columns.iter().copied().collect() };
    if columns.last().is_some_and(|last| *last >= area.column_count()) {
        return Err("Every column must lie inside the range.".into());
    }
    let cells = (data.first().row()..=data.last().row())
        .flat_map(|row| columns.iter().map(move |column| (row, area.first().column() + column)))
        .map(|(row, column)| CellKey::new(sheet, row, column).expect("inside the range"))
        .collect();
    let page = crate::project(host, &crate::ProjectionRequest { cells }).map_err(|error| error.to_string())?;
    let mut seen = BTreeSet::new();
    let (mut kept, mut gone) = (Vec::new(), Vec::new());
    for cells in page.cells().chunks(columns.len()) {
        let mut shown = Vec::with_capacity(cells.len());
        for cell in cells {
            if !matches!(
                cell.value(),
                crate::ProjectedValue::Empty | crate::ProjectedValue::Literal(_) | crate::ProjectedValue::Calculated { .. }
            ) {
                return Err("Calculate the range before removing duplicates.".into());
            }
            let text = crate::automation::WorkbookAutomation::text_in_width(host, cell, cell.at(), None)
                .map_err(|_| "A cell in the range shows something that can't be compared.")?;
            let number = match cell.value() {
                crate::ProjectedValue::Literal(value) | crate::ProjectedValue::Calculated { value, .. } => value.as_number(),
                _ => None,
            };
            // Numbers are compared by their 15 digits.
            shown.push((text.to_lowercase(), number.map(|number| format!("{number:.14e}"))));
        }
        let row = cells[0].at().row();
        if seen.insert(shown) { kept.push(row) } else { gone.push(row) }
    }
    let count = kept.len();
    kept.append(&mut gone);
    Ok(Duplicates { area, header, table: table.map(|table| table.part.clone()), order: kept, kept: count })
}

/// The edits that remove the duplicates [`find_duplicates`] finds: none when there are none.
pub(crate) fn prepare(
    session: &HostSession,
    selected: GridArea,
    columns: &[u32],
    header: Option<bool>,
) -> Result<(Vec<CellEdit>, Duplicates, Option<crate::ShownFrom>), String> {
    let host = session.host();
    let found = find_duplicates(host, selected, columns, header)?;
    if found.removed() == 0 {
        return Ok((Vec::new(), found, None));
    }
    let sheet = found.area.sheet();
    if host.protection_refuses(sheet, crate::ProtectedEdit::Sort(found.area)).unwrap_or(true) {
        return Err("The cells are on a protected sheet.".into());
    }
    let (mut edits, mut rows) = crate::actions::prepare_row_order(host, found.area, found.header, &found.order)?;
    let corner = |row, column| CellKey::new(sheet, row, column).expect("inside the range");
    let last = found.area.last();
    let tail = GridArea::new(corner(last.row() + 1 - found.removed() as u32, found.area.first().column()), last)
        .expect("the last rows of the range");
    // A row goes as a whole or not at all: clearing takes nothing from a formula that fills its cells from outside them.
    let arrays = host.model().definitions().arrays_meeting(tail).map(|array| (array.anchor(), host.array_extent(array)));
    let spills = host.engine.standing_spills().map(|spill| (spill.anchor(), spill.area()));
    if arrays.chain(spills).any(|(anchor, extent)| !tail.contains(anchor) && extent.intersection(tail).is_some()) {
        return Err("Duplicates can't be removed here: a formula outside the rows to remove fills some of their cells.".into());
    }
    // The rows that stay show what they showed, in Manual too (Excel 16.0.20729, 1 January 2027).
    rows.retain(|_, target| *target < tail.first().row());
    let from = Some(crate::ShownFrom::moved(found.area, rows));
    // The notes and links of the duplicates go with them.
    let definitions = host.model().definitions();
    let mut notes = definitions.review_notes(sheet).to_vec();
    let mut links = host.sheet_review(sheet).links;
    for edit in &edits {
        match edit {
            CellEdit::ReviewNotes { notes: moved, .. } => notes.clone_from(moved),
            CellEdit::ReviewLinks { links: moved, .. } => links.clone_from(moved),
            _ => {}
        }
    }
    if notes.iter().any(|note| tail.contains(note.at)) {
        notes.retain(|note| !tail.contains(note.at));
        edits.push(CellEdit::ReviewNotes { sheet, notes });
    }
    if links.iter().any(|link| tail.contains(link.area.first())) {
        links.retain(|link| !tail.contains(link.area.first()));
        edits.push(CellEdit::ReviewLinks { sheet, links });
    }
    let Some(part) = found.table.clone() else {
        edits.push(CellEdit::Clear { area: tail });
        // The rules above stay at their cells; those of the rows that are gone go (Excel 16.0.20729).
        let gone = calc_value::ReferenceLike::area(tail);
        edits.extend(crate::copy_metadata::prepare_clear_validations(host, &gone).map_err(|error| error.to_string())?);
        edits.extend(crate::copy_metadata::prepare_clear_conditional_rules(host, &gone).map_err(|error| error.to_string())?);
        return Ok((edits, found, from));
    };
    // The table ends higher, and what lies below it stays. A totals row moves up with the cells below, so there it
    // must be the last thing in its columns.
    let table = definitions.tables().iter().find(|table| table.part == part).expect("the table was found");
    let change = if table.totals_rows == 0 {
        let end = corner(tail.first().row() - 1, last.column());
        crate::TableChange::Resize { part, area: GridArea::new(table.area.first(), end).expect("a shorter table") }
    } else {
        let bottom = table.area.last();
        let below = bottom.row() < calc_value::MAX_ROWS
            && GridArea::new(corner(bottom.row() + 1, table.area.first().column()), corner(calc_value::MAX_ROWS, bottom.column()))
                .is_ok_and(|below| host.model().cells(below).is_some_and(|mut cells| cells.next().is_some()));
        if below {
            return Err("Turn off the table's total row first: there are cells below it that must not move.".into());
        }
        crate::TableChange::ShiftRow { part, cells: tail, insert: false }
    };
    let clear = matches!(change, crate::TableChange::Resize { .. });
    let shorter = |session: &HostSession| {
        let revision = session.host().revision().get();
        let command = crate::WorkbookCommand::Table { revision, change };
        let mut edits = session.prepare_workbook_command(command).map_err(|error| error.to_string())?;
        if clear {
            edits.push(CellEdit::Clear { area: tail });
        }
        Ok::<_, String>(edits)
    };
    if edits.is_empty() {
        return Ok((shorter(session)?, found, None));
    }
    let sorted = session
        .for_staged_edits(host.model().clone())
        .preview_edits(&edits)
        .map_err(|error| error.to_string())?;
    edits.extend(shorter(&session.for_staged_edits(sorted))?);
    Ok((edits, found, from))
}
