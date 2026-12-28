//! Explicit worksheet pivot refresh over captured source records. This is aggregation, not a
//! second worksheet evaluator. Ordinary source edits do not refresh these snapshots.
use crate::{CalcTick, Calculation};
use calc_doc_model::{AuthoredRevision, pivot::*};
use calc_value::{CalcValue, CellKey, ExcelText, GridArea, WorksheetErrorCode};
use std::{cmp::Ordering, collections::BTreeMap};

/// Create a typed pivot issue for the indicated package part.
pub fn refusal(part: &str, detail: impl Into<String>) -> PivotIssue {
    PivotIssue {
        part: part.into(),
        detail: detail.into(),
        owner: "dc-8wp",
    }
}
struct Group {
    pub(super) key: PivotItem,
    pub(super) shared: u32,
    pub(super) first: usize,
    pub(super) total: Total,
    pub(super) old: usize,
    pub(super) hidden: bool,
    /// The saved item's own caption, shown instead of the key.
    pub(super) caption: Option<String>,
    /// The label of a date as text.
    pub(super) text: Option<String>,
    /// The number format of the label's cell.
    pub(super) format: Option<u32>,
}
/// Materialized layout for a single pivot table.
#[derive(Debug)]
pub struct PivotLayout {
    /// Pivot table definition and layout metadata.
    pub table: PivotTable,
    /// Worksheet cells materialized by this pivot layout.
    pub cells: BTreeMap<CellKey, CalcValue>,
    /// Explicit data-field number format IDs, keyed by output cell.
    pub number_formats: BTreeMap<CellKey, u32>,
}

mod aggregate;
mod axis;
mod filter;
mod formula;
mod items;
mod model;
mod plain;
mod records;
mod render;
mod retained;
mod slicers;
use aggregate::Total;
use axis::render_axes;
pub use formula::{FormulaIssue, kept_formula, kept_item_formula, shown_item_formula};
pub use items::{NO_AVERAGES, NO_CHOSEN_SUBTOTALS, has_chosen_subtotals};
pub(crate) use model::data_cell as model_data_cell;
pub use model::{cube_model, valid_model_snapshot};
pub use records::{SHORT_DATE, SHORT_DATE_AND_TIME, item_format, item_value, label_format};
use records::{compare, field_groups, page_allows, page_field_items, resolve};
use render::{Form, label_text, truthy};
pub use render::{cache_items, cache_text, item_label, item_number, keep_bases};
pub use slicers::{items_with_data, list_sliced, slicer_order};

/// Whether the formula of a calculated field can be read: only other fields' names, and no circle.
pub fn read_calculated_field(cache: &PivotCache, field: usize) -> Result<(), FormulaIssue> {
    let anywhere = CellKey::new(calc_value::SheetId::from_parts(0, 1), 1, 1)
        .map_err(|_| FormulaIssue::NotModelled("Invalid cell"))?;
    formula::FieldFormula::read(cache, field, anywhere).map(|_| ())
}

/// Whether the formula of a calculated item can be read.
pub fn read_calculated_item(
    cache: &PivotCache,
    item: &PivotCalculatedItem,
) -> Result<(), PivotIssue> {
    let anywhere = CellKey::new(calc_value::SheetId::from_parts(0, 1), 1, 1)
        .map_err(|_| refusal(&cache.part, "Invalid cell"))?;
    formula::ItemFormula::of(cache, item, anywhere).map(|_| ())
}

/// Calculate a pivot from its retained worksheet records or data-model snapshot.
pub fn layout(table: &PivotTable, cache: &PivotCache) -> Result<PivotLayout, PivotIssue> {
    if matches!(
        cache.snapshot.as_ref().map(|snapshot| &snapshot.origin),
        Some(PivotSnapshotOrigin::DataModel { .. })
    ) {
        model::layout(table, cache)
    } else {
        items::layout(table, cache)
    }
}

/// Materialized results and diagnostic information for the workbook's pivots.
#[derive(Clone, Debug, Default)]
pub struct PivotResults {
    /// Published pivot values and their calculation evidence.
    pub cells: BTreeMap<CellKey, (CalcValue, Calculation)>,
    /// Number format IDs for materialized pivot cells.
    pub number_formats: BTreeMap<CellKey, u32>,
    /// Issues recorded while computing the pivot results.
    pub issues: Vec<PivotIssue>,
}
/// Whether [`calculate`] gives any output: from records, or for a pivot without room for its own.
pub(crate) fn has_output(state: &PivotState) -> bool {
    state
        .caches
        .caches
        .values()
        .any(|cache| cache.snapshot.is_some())
        || state.tables().any(|table| table.collapsed)
}
/// Rebuild only derived output; snapshot records remain the actual source readings.
pub(crate) fn calculate(state: &PivotState, tick: CalcTick) -> PivotResults {
    let mut out = PivotResults::default();
    for table in state.tables() {
        let Some(cache) = state.caches.caches.get(&table.cache_id) else {
            continue;
        };
        if table.collapsed {
            // No room for the output: one cell, the top-left, holds the error Excel shows (code 2045). It needs no
            // records, so a pivot that its file saved in this state shows it too.
            let calculation = Calculation::new(
                AuthoredRevision::new(
                    cache
                        .snapshot
                        .as_ref()
                        .map_or(0, |snapshot| snapshot.source_revision),
                ),
                tick,
                cache
                    .snapshot
                    .as_ref()
                    .map(|snapshot| snapshot.numeric.clone())
                    .unwrap_or_default(),
            );
            out.cells.insert(
                table.area.first(),
                (CalcValue::error(WorksheetErrorCode::Spill), calculation),
            );
            continue;
        }
        let Some(snapshot) = cache.snapshot.as_ref() else {
            continue;
        };
        if table.is_frame() {
            // The empty pivot: Excel's placeholder frame holds no value (m7-names stub-*).
            continue;
        }
        match layout(table, cache) {
            Ok(layout) if layout.table.area == table.area => {
                let calculation = Calculation::new(
                    AuthoredRevision::new(snapshot.source_revision),
                    tick,
                    snapshot.numeric.clone(),
                );
                for (at, value) in layout.cells {
                    out.cells.insert(at, (value, calculation.clone()));
                }
                out.number_formats.extend(layout.number_formats);
            }
            Ok(_) => out.issues.push(refusal(
                &table.part,
                "The stored output extent does not match its source snapshot",
            )),
            Err(issue) => out.issues.push(issue),
        }
    }
    out
}

mod index;
pub(crate) use index::invalid_model_request;
pub use index::{DataReference, ValueDetail, data_cell, data_reference, legacy_cell, value_detail};
