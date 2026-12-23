//! Workbook Statistics: what a worksheet and the workbook hold, counted from the authored model.

use calc_doc_model::{CellInput, ReviewSource, ShapeKind, value::SheetId};
use calc_host::HostState;
use calc_skin::{ContentCounts, WorkbookStatistics, grid::Key};

pub(crate) fn statistics(host: &HostState, sheet: SheetId) -> WorkbookStatistics {
    let mut book = ContentCounts::default();
    for entry in host.sheets() {
        book.add(&counts(host, entry.id()));
    }
    WorkbookStatistics {
        end: host.last_cell(sheet).map(|area| Key::of(area.last())),
        sheet: counts(host, sheet),
        sheets: host.sheets().len() as u32,
        book,
    }
}

fn counts(host: &HostState, sheet: SheetId) -> ContentCounts {
    let model = host.model();
    let definitions = model.definitions();
    let mut counts = ContentCounts {
        tables: definitions.tables().iter().filter(|table| table.area.sheet() == sheet).count() as u32,
        pivots: definitions.pivots().tables().filter(|pivot| pivot.area.sheet() == sheet).count() as u32,
        charts: definitions.charts(sheet).len() as u32,
        controls: definitions.controls(sheet).len() as u32,
        ..ContentCounts::default()
    };
    for (_, input) in model.sheet_cells(sheet).into_iter().flatten() {
        counts.cells += 1;
        counts.formulas += u32::from(matches!(input, CellInput::Formula(_)));
    }
    for shape in definitions.shapes(sheet) {
        match shape.kind {
            ShapeKind::Picture => counts.images += 1,
            _ => counts.objects += 1,
        }
    }
    for note in definitions.review_notes(sheet).iter().filter(|note| !note.compatibility) {
        match &note.source {
            // The replies belong to their comment.
            Some(ReviewSource::Thread { parent, .. }) => counts.comments += u32::from(parent.is_none()),
            _ => counts.notes += 1,
        }
    }
    counts
}
