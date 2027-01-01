//! The host's workbook facts that CELL and INFO read (dc-uar): one snapshot per recalculation of
//! the file the workbook was opened from, each cell's format, the columns' widths, the sheets'
//! windows, the calculation mode and the application, given to the engine before each
//! recalculation begins ([`calc_engine::EngineState::set_workbook_facts`]).
//!
//! The host starts with the Excel identity. The application can supply the file and current
//! directory through [`HostState::set_file`] and [`HostState::set_application`]. CalcHost reads
//! neither from the machine. Formats and windows retain their imported facts with authored
//! overrides. Physical column widths come from the current model, including structural moves
//! and authored dimensions.

use crate::automation::information::Snapshot;
use crate::state::HostState;
use calc_doc::{CalcMode, LoadedSheet};
use calc_doc_model::value::{CalcValue, CellKey, GridArea, MAX_COLUMNS, MAX_ROWS, SheetId};
use calc_doc_model::{AxisEdit, ModelRoot, StyleRun, StyleTable};
use calc_fml::{
    ApplicationFacts, CalculationMode, CellFormatFacts, ColumnWidth, HorizontalAlignment,
    WorkbookFacts, WorkbookFile,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

/// `Application.OperatingSystem` and `INFO("osversion")` in the Excel captures.
pub(crate) const EXCEL_OPERATING_SYSTEM: &str = "Windows (64-bit) NT 10.00";

pub(crate) fn excel_application() -> ApplicationFacts {
    // dcuar_cell D67:D69, Excel 16.0.20527.20088. The directory belongs to the session.
    ApplicationFacts {
        release: Some("16.0".into()),
        os_version: Some(EXCEL_OPERATING_SYSTEM.into()),
        system: Some("pcdos".into()),
        directory: None,
    }
}

/// One snapshot of the facts (see the module documentation).
#[derive(Debug)]
pub(crate) struct HostFacts {
    pub(crate) model: Arc<ModelRoot>,
    pub(crate) cube: calc_func::CubeLookup,
    pub(crate) styles: Arc<StyleTable>,
    pub(crate) sheets: Arc<[LoadedSheet]>,
    pub(crate) axis_edits: Arc<[AxisEdit]>,
    pub(crate) file: Option<WorkbookFile>,
    pub(crate) application: Option<ApplicationFacts>,
    pub(crate) open_worksheets: u32,
    pub(crate) calc_mode: CalcMode,
    pub(crate) active_sheet: Option<SheetId>,
    /// What the information functions of the macro language read, where a formula can ask them.
    pub(crate) information: Option<Arc<Snapshot>>,
    /// Each sheet's last row with formatting, worked out when a formula first asks for it.
    pub(crate) formatted_rows: Mutex<BTreeMap<SheetId, Option<u32>>>,
    /// What [`HostState::keep_last_rows`] found.
    pub(crate) last_rows_before: BTreeMap<SheetId, u32>,
    /// What [`HostState::keep_hidden_rows`] kept.
    pub(crate) rows_before: Option<Arc<calc_doc_model::Definitions>>,
    pub(crate) last_rows_cleared: BTreeSet<SheetId>,
    /// Each sheet's merged areas, worked out when a spill first asks for them.
    pub(crate) merges: Mutex<BTreeMap<SheetId, Arc<[GridArea]>>>,
}

impl HostFacts {
    pub(crate) fn matches(&self, host: &HostState) -> bool {
        Arc::ptr_eq(&self.model, &host.model)
            && Arc::ptr_eq(&self.styles, host.styles())
            && Arc::ptr_eq(&self.sheets, &host.loaded.shared_sheets())
            && self.axis_edits.as_ref() == host.axis_edits.as_slice()
            && self.file == host.file
            && self.application == host.application
            && self.open_worksheets == host.open_worksheets()
            && self.calc_mode == host.calc_mode()
            && self.active_sheet == host.loaded.active_sheet()
            && self.information.as_ref().map(Arc::as_ptr) == Snapshot::of(host, self.information.as_ref()).as_ref().map(Arc::as_ptr)
    }
}

/// Where the cell at `at` was when the workbook was opened, through the rows and columns
/// `edits` inserted and deleted since ([`HostState::opened_position`]).
pub(crate) fn opened_position(edits: &[AxisEdit], at: CellKey) -> Option<(u32, u32)> {
    let (mut row, mut column) = (at.row(), at.column());
    for edit in edits.iter().rev().filter(|edit| edit.sheet() == at.sheet()) {
        match edit.axis() {
            calc_doc_model::Axis::Rows => row = calc_doc_model::source_position(*edit, row)?,
            calc_doc_model::Axis::Columns => {
                column = calc_doc_model::source_position(*edit, column)?
            }
        }
    }
    Some((row, column))
}

/// Resolve imported axis defaults even in a new first band or newly exposed grid edge.
/// Ordinary positions keep explicit source-cell formats and preceding-band inheritance.
pub(crate) fn imported_style(sheet: Option<&LoadedSheet>, edits: &[AxisEdit], at: CellKey) -> u32 {
    let Some(sheet) = sheet else {
        return 0;
    };
    if let Some((row, column)) = opened_position(edits, at) {
        return sheet.style(row, column);
    }
    let mut runs = calc_doc_model::StyleRuns::default();
    for run in sheet.default_styles() {
        runs.assign(run);
    }
    for edit in edits {
        runs = runs.moved(*edit);
    }
    runs.get(at).unwrap_or(0)
}

/// The merged ranges of a sheet ([`HostState::merged_areas`]).
pub(crate) fn merged_areas(
    model: &ModelRoot,
    loaded: Option<&LoadedSheet>,
    edits: &[AxisEdit],
    sheet: SheetId,
) -> Vec<GridArea> {
    // An authored set replaces the imported one and moves with the model's own axis edits.
    if let Some(areas) = model.definitions().merges(sheet) {
        return areas.to_vec();
    }
    loaded
        .into_iter()
        .flat_map(LoadedSheet::merged_areas)
        .filter_map(|area| edits.iter().try_fold(*area, |area, edit| calc_doc_model::moved_area(*edit, area)))
        .collect()
}

/// The first and last row and the first and last column that a sheet's formatting makes used,
/// beside the cells that hold something: what `Worksheet.UsedRange` takes in.
///
/// Excel 16.0.20625, 2026-12-17 (dc-gev3i.1): a cell counts for a format other than its row's or
/// column's, a merge or a note; a row for a format other than the columns' under it, a height, or
/// being hidden or grouped; a column for a format, not for its width or being hidden; a validation
/// and a conditional format do not. A row reaches no column and a column no row. Two or more equal
/// rows or columns up to the sheet's edge are its tail, and the used range ends before them: with
/// rows 20:1048576 formatted or hidden it ends at row 19, with I:XFD at column H, with row 1048576
/// alone there. Excel saves the first as a format of every column and plain rows 1 to 19.
/// Excel also counts a cell set to General that has no other format, and does not count a file's
/// row height without `customHeight`; here the first has no format and the second is a height.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FormattedExtent {
    pub(crate) rows: Option<(u32, u32)>,
    pub(crate) columns: Option<(u32, u32)>,
}

impl FormattedExtent {
    fn rows(&mut self, first: u32, last: u32) {
        take_bands(&mut self.rows, first, last, MAX_ROWS);
    }

    fn equal_rows<T: PartialEq>(&mut self, rows: impl Iterator<Item = (u32, T)>) {
        let mut rows = rows.peekable();
        while let Some((first, kind)) = rows.next() {
            let mut last = first;
            while rows.next_if(|(row, next)| *row == last + 1 && *next == kind).is_some() {
                last += 1;
            }
            self.rows(first, last);
        }
    }

    fn area(&mut self, area: GridArea) {
        self.rows(area.first().row(), area.last().row());
        take_bands(&mut self.columns, area.first().column(), area.last().column(), MAX_COLUMNS);
    }
}

fn take_bands(bounds: &mut Option<(u32, u32)>, first: u32, last: u32, edge: u32) {
    let (first, last) = if last == edge && first < last { (first - 1, first - 1) } else { (first, last) };
    if last > 0 {
        *bounds = Some(bounds.map_or((first, last), |(f, l)| (f.min(first), l.max(last))));
    }
}

fn whole_rows(run: &StyleRun) -> bool {
    run.area.column_count() == MAX_COLUMNS && run.area.row_count() < MAX_ROWS
}

/// Whether `run` gives some cell a format other than `under` does.
fn differs(run: StyleRun, under: impl Iterator<Item = StyleRun>) -> bool {
    calc_doc_model::StyleRuns::regions(run.area, under).iter().any(|part| part.format != run.format)
}

/// Where the format of `before`, moved to `moved`, holds: that of a whole column or row goes on to the end of the
/// worksheet also after rows or columns before it were deleted.
pub(crate) fn still_whole(before: GridArea, moved: GridArea) -> GridArea {
    let row = if before.row_count() == MAX_ROWS { MAX_ROWS } else { moved.last().row() };
    let column = if before.column_count() == MAX_COLUMNS { MAX_COLUMNS } else { moved.last().column() };
    CellKey::new(moved.sheet(), row, column).and_then(|last| GridArea::new(moved.first(), last)).unwrap_or(moved)
}

/// The [`FormattedExtent`] of `sheet`, in which the formats of whole columns count only with `whole_columns`, and the
/// heights and hiding of rows only with `heights`.
pub(crate) fn extent_of_formats(
    model: &ModelRoot,
    loaded: Option<&LoadedSheet>,
    edits: &[AxisEdit],
    sheet: SheetId,
    whole_columns: bool,
    heights: bool,
) -> FormattedExtent {
    let definitions = model.definitions();
    let runs = &definitions.styles().runs;
    let counts = |area: &GridArea| whole_columns || area.row_count() != MAX_ROWS;
    // The part of a column's format above a row with one of its own: the column's last cell has it too.
    let of_columns = |run: &StyleRun| CellKey::new(sheet, MAX_ROWS, run.area.first().column()).is_ok_and(|at| runs.get(at) == Some(run.format));
    let mut extent = FormattedExtent::default();
    for (at, format) in definitions.cell_formats() {
        if at.sheet() == sheet && format != 0 {
            extent.area(GridArea::cell(at));
        }
    }
    let layers: Vec<StyleRun> = runs.iter().filter(|run| run.area.sheet() == sheet).collect();
    // The part of a row's format over columns with one of their own: it says as much as the whole row.
    let of_rows = |run: &StyleRun| {
        let below = |column| CellKey::new(sheet, MAX_ROWS, column).ok().and_then(|at| runs.get(at));
        let (first, last) = (run.area.first(), run.area.last());
        let row = GridArea::new(CellKey::new(sheet, first.row(), 1).ok()?, CellKey::new(sheet, last.row(), MAX_COLUMNS).ok()?).ok()?;
        let edges = (first.column() == 1 || below(first.column() - 1) != below(first.column()))
            && (last.column() == MAX_COLUMNS || below(last.column() + 1) != below(last.column()));
        (edges && layers.iter().any(|layer| whole_rows(layer) && layer.area.first().row() <= first.row() && layer.area.last().row() >= last.row()))
            .then_some(row)
    };
    for (index, run) in layers.iter().enumerate() {
        // A cell lies over the sheet's rows and columns, a row over its columns.
        let under = layers[..index].iter().filter(|under| under.area.row_count() == MAX_ROWS || whole_rows(under) && !whole_rows(run));
        if (whole_columns || !of_columns(run)) && differs(*run, under.copied()) {
            extent.area(of_rows(run).filter(|_| !whole_columns).unwrap_or(run.area));
        }
    }
    if let Some(loaded) = loaded {
        let authored = |at: CellKey| definitions.cell_format(at).or_else(|| runs.get(at));
        let moved = |area: GridArea| edits.iter().try_fold(area, |area, edit| calc_doc_model::moved_area(*edit, area));
        for (row, column, style) in loaded.explicit_styles() {
            if style != loaded.default_style(row, column)
                && let Some(area) = CellKey::new(sheet, row, column).ok().and_then(|at| moved(GridArea::cell(at)))
                && authored(area.first()).is_none_or(|format| format != 0)
            {
                extent.area(area);
            }
        }
        let columns = loaded.default_styles().filter(|run| !whole_rows(run));
        let row = GridArea::new(CellKey::new(sheet, 1, 1).unwrap(), CellKey::new(sheet, 1, MAX_COLUMNS).unwrap()).unwrap();
        let columns = calc_doc_model::StyleRuns::regions(row, columns);
        for run in loaded.default_styles() {
            let own = if whole_rows(&run) { columns.iter().any(|part| part.format != run.format) } else { run.format != 0 };
            // A row's or column's own format shows in its last cell, unless the session changed it.
            if own
                && let Some(area) = moved(run.area)
                    .map(|area| still_whole(run.area, area))
                    .filter(&counts)
                && authored(area.last()).is_none_or(|format| format != 0)
            {
                extent.area(area);
            }
        }
    }
    for area in merged_areas(model, loaded, edits, sheet) {
        extent.area(area);
    }
    for note in definitions.review_notes(sheet) {
        extent.area(GridArea::cell(note.at));
    }
    if !heights {
        return extent;
    }
    // A height that the row's letters gave it does not count.
    let grown = |format: &calc_doc_model::AxisFormat| format.best_fit() && !format.hidden() && format.outline_level() == 0 && format.collapsed() == 0;
    extent.equal_rows(definitions.axis_layouts().bands(sheet, calc_doc_model::Axis::Rows).filter(|(_, format)| !grown(format)));
    extent.equal_rows(definitions.hidden_rows(sheet, 1, MAX_ROWS));
    extent
}

/// The pixel density the measured widths below were recorded at (GDI LOGPIXELSX).
pub(crate) const REFERENCE_DPI: f64 = 96.0;

/// The default font of a workbook: the first cell style's font, else the first font, else
/// Excel's default (Aptos Narrow 11 when the styles part has no font).
pub(crate) fn default_font(styles: &StyleTable) -> Option<(&str, f64)> {
    let font = styles
        .cell_style_formats
        .first()
        .and_then(|format| format.font_id)
        .and_then(|id| styles.fonts.get(usize::try_from(id).ok()?))
        .or_else(|| styles.fonts.first());
    match font {
        Some(font) => Some((
            font.name.as_deref()?,
            font.size.as_deref()?.trim().parse().ok()?,
        )),
        None => Some(("Aptos Narrow", 11.0)),
    }
}

/// The default font name of a workbook. A workbook without fonts uses the same Aptos Narrow
/// default as a new workbook in Excel 16.0.20527.
pub(crate) fn default_font_name(styles: &StyleTable) -> Option<&str> {
    default_font(styles).map(|(name, _)| name)
}

/// The Normal font's maximum digit width in pixels at 96 DPI and default row height in points.
/// Calibri and Aptos Narrow were measured in Excel build 20527 (UI30, dw2 `om.json`, dw3
/// `dw3-spark-weights.xlsx`). Mac1 Windows case 41 measured Yu Gothic in build 20625.
/// The earlier dc-piw0 Q9 Safe Mode capture used an Arial fallback for Aptos Narrow.
fn default_font_metrics(styles: &StyleTable) -> Option<(f64, f64)> {
    let (name, size) = default_font(styles)?;
    crate::font_measures::measured(name, size)
}

/// The default row height in points when a sheet has no stored `defaultRowHeight`.
pub(crate) fn default_row_points(styles: &StyleTable) -> f64 {
    default_font_metrics(styles).map_or(15.0, |(_, height)| height)
}

/// The maximum digit width, in pixels at `dpi`, of the workbook's default font. The 96 DPI
/// measure scales with the density; points and file widths do not depend on it.
pub(crate) fn maximum_digit_width_at(styles: &StyleTable, dpi: f64) -> Option<f64> {
    let (width, _) = default_font_metrics(styles)?;
    Some((width * dpi / REFERENCE_DPI).round())
}

fn maximum_digit_width(styles: &StyleTable) -> Option<f64> {
    maximum_digit_width_at(styles, REFERENCE_DPI)
}

/// The width in whole pixels of a column of file width `width` (characters of `mdw` pixels with
/// the cell padding; ECMA-376 Part 1, 18.3.1.13).
pub(crate) fn column_pixels(width: f64, mdw: f64) -> f64 {
    (((256.0 * width + (128.0 / mdw).trunc()) / 256.0) * mdw).trunc()
}

/// The pixels of the default column when the sheet gives no width: the base width's digits and
/// the padding, rounded up to a multiple of 8 pixels (8 characters of 7 pixels give 64 pixels,
/// of 8 pixels give 72).
pub(crate) fn default_column_pixels(base: f64, mdw: f64) -> f64 {
    ((base * mdw + 5.0) / 8.0).ceil() * 8.0
}

/// The characters of the default column of `base` digits.
fn shown_characters_of_default(base: f64, mdw: f64) -> f64 {
    (((default_column_pixels(base, mdw) - 5.0) / mdw * 100.0 + 0.5).trunc() / 100.0).max(0.0)
}

/// The width in characters Excel shows for a file's column width `width` (characters of the
/// maximum digit width `mdw` with the cell padding), in hundredths of a character.
/// Below one digit and its padding, Excel scales both together (mac1 Windows case 41).
pub(crate) fn shown_characters(width: f64, mdw: f64) -> f64 {
    let pixels = column_pixels(width, mdw);
    let width = if pixels < mdw + 5.0 {
        pixels / (mdw + 5.0)
    } else {
        (pixels - 5.0) / mdw
    };
    ((width * 100.0 + 0.5).trunc() / 100.0).max(0.0)
}

/// The one alignment lookup for workbook facts and visual consumers. Cell records override
/// their named style; a missing alignment inherits the named style's record.
pub fn alignment(styles: &StyleTable, style: u32) -> Option<&calc_doc_model::Alignment> {
    let format = styles.cell_formats.get(usize::try_from(style).ok()?)?;
    format.alignment.as_ref().or_else(|| {
        format
            .xf_id
            .and_then(|id| styles.cell_style_formats.get(id as usize))
            .and_then(|parent| parent.alignment.as_ref())
    })
}

impl HostFacts {
    fn sheet(&self, id: SheetId) -> Option<&LoadedSheet> {
        self.sheets.iter().find(|sheet| sheet.id() == id)
    }

    /// The cell format index of the cell at `at` ([`HostState::cell_style`]).
    fn style(&self, at: CellKey) -> u32 {
        if let Some(format) = self.model.definitions().cell_format(at) {
            return format;
        }
        if let Some(format) = self.model.definitions().styles().runs.get(at) {
            return format;
        }
        imported_style(self.sheet(at.sheet()), &self.axis_edits, at)
    }
}

/// Capture source rows at a known revision. Formula cells must have a current calculated value.
fn model_snapshot(
    model: &ModelRoot,
    host: Option<&HostState>,
) -> Option<calc_doc_model::ModelSnapshot> {
    use calc_doc_model::{
        CachedValue, CellInput, CellText, FiniteNumber, ModelSnapshot, ModelSnapshotTable,
    };
    let data = model.definitions().data_model()?;
    let fed = |name: &String| {
        data.tables
            .iter()
            .any(|n| calc_value::workbook_names_equal(n, name))
    };
    if data.tables.is_empty() || !data.model_tables.iter().all(fed) {
        return None;
    }
    let mut tables = Vec::new();
    for name in &data.tables {
        let table = model.definitions().tables().iter().find(|t| {
            calc_value::workbook_names_equal(&t.name, name)
                || calc_value::workbook_names_equal(&t.display_name, name)
        });
        let Some(table) = table else {
            // The model retains its existing copy when its worksheet table is removed.
            let previous = data
                .snapshot
                .as_ref()?
                .tables
                .iter()
                .find(|t| calc_value::workbook_names_equal(&t.name, name))?;
            tables.push(previous.clone());
            continue;
        };
        let last = table.area.last().row().checked_sub(table.totals_rows)?;
        let first = table.area.first().row().checked_add(table.header_rows)?;
        if table.area.cell_count() > 1_000_000 {
            return None;
        }
        let projected = if let Some(host) = host {
            let cells = (first..=last)
                .flat_map(|row| {
                    (0..table.columns.len()).map(move |offset| {
                        CellKey::new(
                            table.sheet,
                            row,
                            table.area.first().column() + offset as u32,
                        )
                        .ok()
                    })
                })
                .collect::<Option<Vec<_>>>()?;
            Some(crate::project(host, &crate::ProjectionRequest { cells }).ok()?)
        } else {
            None
        };
        let mut rows = Vec::new();
        for row in first..=last {
            let mut values = Vec::new();
            for offset in 0..table.columns.len() {
                let at = CellKey::new(
                    table.sheet,
                    row,
                    table.area.first().column() + offset as u32,
                )
                .ok()?;
                let value = if let Some(page) = &projected {
                    let index = (row - first) as usize * table.columns.len() + offset;
                    match page.cells().get(index)?.value() {
                        crate::ProjectedValue::Empty => None,
                        crate::ProjectedValue::Literal(value) => Some(value.clone()),
                        crate::ProjectedValue::Calculated { value, calculation }
                            if !calculation.reads_external_links()
                                && !calculation.held_by_circular_rule() =>
                        {
                            Some(value.clone())
                        }
                        _ => return None,
                    }
                } else {
                    match model.cell(at) {
                        None => None,
                        Some(CellInput::Number(n)) => Some(calc_value::CalcValue::number(n.get())),
                        Some(CellInput::Text(t)) => {
                            Some(calc_value::CalcValue::text(t.text().clone()))
                        }
                        Some(CellInput::Logical(b)) => Some(calc_value::CalcValue::logical(*b)),
                        Some(CellInput::Error(e)) => Some(calc_value::CalcValue::error(*e)),
                        Some(CellInput::Formula(_)) => return None,
                    }
                };
                values.push(match value.as_ref().map(|v| v.core_ref()) {
                    None | Some(calc_value::CoreRef::Empty) => None,
                    Some(calc_value::CoreRef::Number(n)) => {
                        Some(CachedValue::Number(FiniteNumber::new(n)?))
                    }
                    Some(calc_value::CoreRef::Text(t)) => {
                        Some(CachedValue::Text(CellText::new(t.clone())?))
                    }
                    Some(calc_value::CoreRef::Logical(b)) => Some(CachedValue::Logical(b)),
                    Some(calc_value::CoreRef::Error(e)) => Some(CachedValue::Error(e)),
                    _ => return None,
                });
            }
            rows.push(values);
        }
        tables.push(ModelSnapshotTable {
            provenance: calc_doc_model::ModelSnapshotProvenance::WorksheetTables {
                revision: model.revision().get(),
            },
            name: name.clone(),
            columns: table.columns.clone(),
            rows,
        });
    }
    Some(ModelSnapshot { tables })
}

pub(crate) fn initial_model(model: &Arc<ModelRoot>) -> Arc<ModelRoot> {
    let Some(data) = model.definitions().data_model() else {
        return model.clone();
    };
    let mut data = (**data).clone();
    data.snapshot = model_snapshot(model, None);
    model.with_initial_data_model(data)
}

/// A model pivot of the opened workbook reads the workbook's own retained model rows, as a worksheet
/// pivot reads its source: its cache carries the snapshot taken at open, and the pivot calculates from
/// it until a refresh takes a new one. Excel reads a model pivot on open the same way: GETPIVOTDATA and
/// the pivot's cells answer without a refresh (M6, Excel 16.0.20527). A cache whose pivots the
/// engine cannot lay out keeps none and refuses as before.
pub(crate) fn with_model_pivots(
    model: &Arc<ModelRoot>,
    numeric: &calc_value::NumericMode,
) -> Arc<ModelRoot> {
    use calc_doc_model::pivot::{PivotSnapshot, PivotSnapshotOrigin};
    let definitions = model.definitions();
    let Some(data) = definitions.data_model() else {
        return model.clone();
    };
    let Some(connection) = data.model_connection_id else {
        return model.clone();
    };
    if data.snapshot.is_none() || !data.other_connections.is_empty() {
        return model.clone();
    }
    let mut state = (**definitions.pivots()).clone();
    let mut changed = false;
    for (id, cache) in state.caches.caches.clone() {
        if cache.snapshot.is_some()
            || cache.source_type != "external"
            || cache.source_connection_id != Some(connection)
        {
            continue;
        }
        let mut held = (*cache).clone();
        held.snapshot = Some(Arc::new(PivotSnapshot {
            records: Vec::new(),
            origin: PivotSnapshotOrigin::DataModel {
                model: data.clone(),
            },
            source_revision: model.revision().get(),
            numeric: numeric.clone(),
        }));
        let laid_out = {
            let mut tables = state
                .tables()
                .filter(|table| table.cache_id == id)
                .peekable();
            tables.peek().is_some()
                && tables.all(|table| {
                    calc_engine::pivot::layout(table, &held)
                        .is_ok_and(|layout| layout.table.area == table.area)
                })
        };
        if !laid_out {
            continue;
        }
        state.caches.caches.insert(id, Arc::new(held));
        changed = true;
    }
    if changed {
        model.with_initial_pivots(state)
    } else {
        model.clone()
    }
}

pub(crate) fn prepare_model_refresh(
    host: &HostState,
    revision: u64,
) -> Result<Vec<crate::CellEdit>, String> {
    if revision != host.revision().get() {
        return Err("The workbook changed before Refresh All (dc-8wp)".into());
    }
    let Some(data) = host.model.definitions().data_model() else {
        return Err("The workbook has no data model (dc-8wp)".into());
    };
    if !data.other_connections.is_empty() {
        return Err(
            "Refresh All includes external connections that are not modelled (dc-8wp.21)".into(),
        );
    }
    let mut data = (**data).clone();
    data.snapshot = Some(
        model_snapshot(&host.model, Some(host))
            .ok_or("The data model source is unavailable or has uncalculated values (dc-8wp)")?,
    );
    let data = Arc::new(data);
    let pivots = host.model.definitions().pivots();
    let mut tables = pivots.tables();
    let mut edits = vec![crate::CellEdit::DataModel(data.clone())];
    if let Some(table) = tables.next() {
        if tables.next().is_some()
            || !pivots.caches.issues.is_empty()
            || pivots.sheets.values().any(|sheet| !sheet.issues.is_empty())
        {
            return Err(
                "Refresh All cannot yet refresh this set of pivot tables (dc-8wp.19)".into(),
            );
        }
        let cache = pivots
            .caches
            .caches
            .get(&table.cache_id)
            .ok_or("The model-pivot cache is unavailable (dc-8wp.19)")?;
        edits.extend(crate::pivot::prepare_model_pivot_refresh(
            host,
            pivots,
            table,
            cache,
            data.clone(),
        )?);
    }
    let mut admitted = host.admitted_model_snapshots.borrow_mut();
    admitted.retain(|entry| entry.strong_count() != 0);
    admitted.push(Arc::downgrade(&data));
    Ok(edits)
}

fn build_cube(data: &calc_doc_model::DataModel) -> calc_func::CubeLookup {
    calc_engine::pivot::cube_model(data)
}

impl WorkbookFacts for HostFacts {
    fn array_area(&self, cell: CellKey) -> Option<GridArea> {
        let array = self.model.array_containing(cell)?;
        (array.kind() == calc_doc_model::ArrayKind::Legacy).then(|| array.area())
    }

    fn open_worksheets(&self) -> Option<u32> {
        Some(self.open_worksheets)
    }

    fn merged_areas(&self, sheet: SheetId) -> Arc<[GridArea]> {
        let mut known = self.merges.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let loaded = self.sheets.iter().find(|loaded| loaded.id() == sheet);
        known
            .entry(sheet)
            .or_insert_with(|| merged_areas(&self.model, loaded, &self.axis_edits, sheet).into())
            .clone()
    }

    fn cube_model(&self, connection: &str) -> calc_func::CubeLookup {
        let Some(model) = self.model.definitions().data_model() else {
            return calc_func::CubeLookup::NoConnection;
        };
        if !model
            .connections
            .iter()
            .any(|name| calc_value::workbook_names_equal(name, connection))
        {
            return calc_func::CubeLookup::NoConnection;
        }
        if model
            .model_connection
            .as_ref()
            .is_none_or(|name| !calc_value::workbook_names_equal(name, connection))
        {
            if model
                .server_olap_connections
                .iter()
                .any(|name| calc_value::workbook_names_equal(name, connection))
            {
                return calc_func::CubeLookup::ServerOlap;
            }
            return calc_func::CubeLookup::NotReadable;
        }
        self.cube.clone()
    }

    fn cell_format(&self, cell: CellKey) -> Option<CellFormatFacts> {
        let style = self.style(cell);
        let number_format = self.styles.number_format_code(style)?.to_owned();
        let format = self.styles.cell_formats.get(usize::try_from(style).ok()?);
        let id = format
            .and_then(|format| format.number_format_id)
            .unwrap_or(0);
        let builtin = (!self
            .styles
            .number_formats
            .iter()
            .any(|declared| declared.id == id))
        .then_some(id);
        let horizontal = match alignment(&self.styles, style)
            .and_then(|alignment| alignment.horizontal.as_deref())
            .map(str::trim)
        {
            None | Some("general") => HorizontalAlignment::General,
            Some("left") => HorizontalAlignment::Left,
            Some("center") => HorizontalAlignment::Center,
            Some("right") => HorizontalAlignment::Right,
            Some("fill") => HorizontalAlignment::Fill,
            Some("justify") => HorizontalAlignment::Justify,
            Some("centerContinuous") => HorizontalAlignment::CenterContinuous,
            Some("distributed") => HorizontalAlignment::Distributed,
            Some(_) => return None,
        };
        let locked = format
            .and_then(|format| format.protection.as_ref())
            .and_then(|protection| protection.locked)
            .unwrap_or(true);
        Some(CellFormatFacts {
            number_format,
            builtin,
            horizontal,
            locked,
        })
    }

    fn column_width(&self, sheet: SheetId, column: u32) -> Option<ColumnWidth> {
        let mdw = maximum_digit_width(&self.styles)?;
        // A sheet added in this session has no file geometry: a new sheet's defaults (Excel
        // 16.0.20527, 2026-11-16, Touchstone sheet cases: `=CELL("width",Data!C3)` on an added
        // sheet is {8,TRUE}, as on the workbook's first sheet).
        let added = calc_doc::SheetGeometry::default();
        let geometry = match self.sheet(sheet) {
            Some(loaded) => loaded.geometry(),
            None if self.model.sheets().iter().any(|entry| entry.id() == sheet) => &added,
            None => return None,
        };
        let format = self.model.definitions().axis_layouts().get(
            sheet,
            calc_doc_model::Axis::Columns,
            column,
        );
        let authored = self.model.definitions().axis_layouts().default_column_width(sheet);
        let default_characters = || match authored.map(|width| width.get()).or(geometry.default_column_width) {
            Some(width) => shown_characters(width, mdw),
            None => shown_characters_of_default(geometry.base_column_width.unwrap_or(8.0), mdw),
        };
        Some(if format.hidden() {
            ColumnWidth {
                characters: 0.0,
                default: false,
            }
        } else {
            match format.size() {
                Some(width) => ColumnWidth {
                    characters: shown_characters(width, mdw),
                    default: !format.custom(),
                },
                None => ColumnWidth {
                    characters: default_characters(),
                    default: true,
                },
            }
        })
    }

    fn file(&self) -> Option<WorkbookFile> {
        self.file.clone()
    }

    fn active_cell(&self) -> Option<CellKey> {
        let sheet = self.active_sheet?;
        let (row, column) = self.sheet(sheet)?.view().active_cell.unwrap_or((1, 1));
        CellKey::new(sheet, row, column).ok()
    }

    fn top_left_cell(&self, sheet: SheetId) -> Option<CellKey> {
        let (row, column) = self.sheet(sheet)?.view().top_left.unwrap_or((1, 1));
        CellKey::new(sheet, row, column).ok()
    }

    fn last_formatted_row(&self, sheet: SheetId) -> Option<u32> {
        let mut known = self.formatted_rows.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        *known.entry(sheet).or_insert_with(|| {
            let loaded = self.sheet(sheet);
            let extent = extent_of_formats(&self.model, loaded, &self.axis_edits, sheet, true, true);
            let read = loaded.filter(|_| !self.last_rows_cleared.contains(&sheet)).map(LoadedSheet::last_row);
            let read = read.filter(|row| *row > 0).and_then(|last| {
                let edits = self.axis_edits.iter();
                let mut edits = edits.filter(|edit| edit.sheet() == sheet && edit.axis() == calc_doc_model::Axis::Rows);
                edits.try_fold((1, last), |(first, last), edit| calc_doc_model::moved_run(*edit, first, last))
            });
            let before = self.last_rows_before.get(&sheet).copied();
            // Those hidden until now, too.
            let hidden = self.rows_before.as_ref().and_then(|before| before.hidden_rows(sheet, 1, MAX_ROWS).map(|(row, _)| row).max());
            extent.rows.into_iter().chain(read).map(|(_, last)| last).chain(before).chain(hidden).max()
        })
    }

    fn rows_were_hidden(&self, sheet: SheetId, first: u32, last: u32) -> bool {
        self.rows_before.as_ref().is_some_and(|before| before.hidden_rows(sheet, first, last).next().is_some())
    }

    fn calculation_mode(&self) -> Option<CalculationMode> {
        Some(match self.calc_mode {
            CalcMode::Automatic => CalculationMode::Automatic,
            CalcMode::AutomaticExceptTables => CalculationMode::AutomaticExceptTables,
            CalcMode::Manual => CalculationMode::Manual,
        })
    }

    fn application(&self) -> Option<ApplicationFacts> {
        self.application.clone()
    }

    fn information(
        &self,
        function: i32,
        operands: &[CalcValue],
        home: Option<SheetId>,
        view: Option<calc_func::UserView>,
        read: &mut dyn FnMut(CellKey) -> Result<CalcValue, String>,
    ) -> Option<Result<CalcValue, (i32, String)>> {
        self.information.as_ref().map(|own| own.answer(function, operands, home, view, read))
    }
}

impl HostState {
    /// The width in characters of a column without a width of its own (`Worksheet.StandardWidth`).
    pub(crate) fn standard_column_characters(&self, sheet: SheetId) -> Option<f64> {
        let mdw = maximum_digit_width(self.styles())?;
        let geometry = self.loaded.sheet(sheet).map(|sheet| sheet.geometry().clone()).unwrap_or_default();
        let authored = self.model.definitions().axis_layouts().default_column_width(sheet).map(|width| width.get());
        Some(match authored.or(geometry.default_column_width) {
            Some(width) => shown_characters(width, mdw),
            None => shown_characters_of_default(geometry.base_column_width.unwrap_or(8.0), mdw),
        })
    }

    /// The snapshot of the workbook facts at the current revision (see the module documentation).
    pub fn workbook_facts(&self) -> Arc<dyn WorkbookFacts> {
        if let Some(facts) = &self.current_facts
            && facts.matches(self)
        {
            return facts.clone();
        }
        self.capture_workbook_facts()
    }

    fn capture_workbook_facts(&self) -> Arc<HostFacts> {
        let cube = if let Some(data) = self.model.definitions().data_model() {
            let mut cache = self.cube_cache.borrow_mut();
            if cache
                .as_ref()
                .is_none_or(|(old, _)| !Arc::ptr_eq(old, data))
            {
                *cache = Some((data.clone(), build_cube(data)));
            }
            cache.as_ref().unwrap().1.clone()
        } else {
            calc_func::CubeLookup::NoConnection
        };
        Arc::new(HostFacts {
            cube,
            model: Arc::clone(&self.model),
            styles: Arc::clone(self.styles()),
            sheets: self.loaded.shared_sheets(),
            axis_edits: self.axis_edits.clone().into(),
            file: self.file.clone(),
            application: self.application.clone(),
            open_worksheets: self.open_worksheets(),
            calc_mode: self.calc_mode(),
            active_sheet: self.loaded.active_sheet(),
            information: Snapshot::of(self, self.current_facts.as_ref().and_then(|facts| facts.information.as_ref())),
            formatted_rows: Mutex::default(),
            last_rows_before: self
                .last_rows_before
                .as_ref()
                .filter(|(revision, _)| *revision == self.model.revision())
                .map(|(_, rows)| rows.clone())
                .unwrap_or_default(),
            rows_before: self
                .rows_before
                .as_ref()
                .filter(|(revision, _)| *revision == self.model.revision())
                .map(|(_, definitions)| Arc::clone(definitions)),
            last_rows_cleared: self.last_rows_cleared.clone(),
            merges: Mutex::default(),
        })
    }

    /// Notes where the last inputs of `sheets` were in `before`, where this edit cleared or deleted them. The
    /// calculation an edit starts still counts the rows down to there as used, a later one doesn't: DCOUNT without a
    /// field over blank records is 4 after the last cell was cleared and 1 once something else makes it calculate
    /// (Excel 16.0.20729, engine cases ms-dbedit-entered, -saved, -deleted and -manualsaved).
    pub(crate) fn keep_last_rows(&mut self, before: &ModelRoot, sheets: BTreeSet<SheetId>) {
        let last_row = |model: &ModelRoot, sheet| {
            let mut last = 0;
            for page in model.pages(sheet).into_iter().flatten() {
                if page.last_row() > last {
                    last = last.max(page.iter().map(|(row, _, _)| row).max().unwrap_or(0));
                }
            }
            last
        };
        let mut kept = BTreeMap::new();
        for sheet in sheets {
            let row = last_row(before, sheet);
            if row > last_row(&self.model, sheet) {
                kept.insert(sheet, row);
                self.last_rows_cleared.insert(sheet);
            }
        }
        self.last_rows_before = (!kept.is_empty()).then(|| (self.model.revision(), kept));
    }

    /// Keeps which rows were hidden in `before`, where this edit hides, shows or filters rows. The calculation an edit
    /// starts still counts a row that it shows as used, a later one doesn't: COUNTBLANK over blank rows counts exactly and
    /// DCOUNT without a field counts down to there (Excel 16.0.20729, engine cases ms-fitpaths-left, -filterspan, -hidevol
    /// and -drecalc).
    pub(crate) fn keep_hidden_rows(&mut self, before: &ModelRoot, rows_change: bool) {
        self.rows_before = rows_change.then(|| (self.model.revision(), Arc::clone(before.definitions())));
    }

    /// Share the existing owner snapshot while all of its sources still match.
    pub(crate) fn refresh_workbook_facts(&mut self) -> Arc<HostFacts> {
        if let Some(facts) = &self.current_facts
            && facts.matches(self)
        {
            return facts.clone();
        }
        self.renew_workbook_facts()
    }

    /// Cell passes retain their existing new fact version at each admission.
    pub(crate) fn renew_workbook_facts(&mut self) -> Arc<HostFacts> {
        let facts = self.capture_workbook_facts();
        self.engine.set_workbook_facts(Some(facts.clone()));
        self.current_facts = Some(facts.clone());
        facts
    }

    pub(crate) fn revoke_calculation_handles(&mut self) {
        self.calculation_authority = self
            .calculation_authority
            .checked_add(1)
            .expect("owner calculation authority exhausted");
    }

    /// Sets the file the workbook was opened from, which CELL("filename") and a reference to
    /// another sheet in CELL("address") name: its folder (with its trailing separator) and file
    /// name; a folder of `None` for a workbook never saved. `None` refuses them again.
    pub fn set_file(&mut self, file: Option<WorkbookFile>) {
        if self.file != file {
            self.revoke_calculation_handles();
        }
        self.file = file;
    }

    /// Sets the facts about the application and its platform that INFO reads (`release`,
    /// `osversion`, `system`, `directory`); `None` refuses them again.
    pub fn set_application(&mut self, application: Option<ApplicationFacts>) {
        if self.application != application {
            self.revoke_calculation_handles();
        }
        self.application = application;
    }
}

#[cfg(test)]
mod tests {
    use super::{column_pixels, default_column_pixels, maximum_digit_width_at, shown_characters};

    /// dc-rlkcm (normal-mode Excel build 20527, 96 DPI; UI30, dw2 `om.json`, dw3
    /// `dw3-spark-weights.xlsx`): both Aptos Narrow 11 and Calibri 11 have a maximum digit width
    /// of 7 px, px = 7 * characters + 5, default column 64 px (48 pt, file width 9.140625, shown
    /// 8.43), and default row 15 pt (20 px).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn q9_the_default_font_sets_the_digit_width() {
        let mut styles = calc_doc_model::StyleTable::default();
        let font = |name: &str| calc_doc_model::Font {
            name: Some(name.into()),
            size: Some("11".into()),
            ..Default::default()
        };
        styles.fonts.push(font("Aptos Narrow"));
        assert_eq!(maximum_digit_width_at(&styles, 96.0), Some(7.0));
        // The pixel measure scales with the density; points do not.
        assert_eq!(maximum_digit_width_at(&styles, 192.0), Some(14.0));
        // UI30 measured screen pixels for Aptos Narrow 11 at 96 DPI (px = 7 * chars + 5).
        for (chars, pixels, points) in [
            (1.0_f64, 12.0_f64, 9.0_f64),
            (2.0, 19.0, 14.25),
            (5.0, 40.0, 30.0),
            (10.0, 75.0, 56.25),
            (15.0, 110.0, 82.5),
            (20.0, 145.0, 108.75),
            (40.0, 285.0, 213.75),
            (60.0, 425.0, 318.75),
        ] {
            let file_width = (pixels / 7.0 * 256.0).floor() / 256.0;
            assert_eq!(column_pixels(file_width, 7.0), pixels, "{chars}");
            assert_eq!(shown_characters(file_width, 7.0), chars, "{chars}");
            assert_eq!(pixels * 0.75, points, "{chars}");
        }
        // dw3-spark-weights.xlsx (Aptos Narrow 11): ColumnWidth 24 saved as 24.7109375 (173 px).
        assert_eq!(column_pixels(24.7109375, 7.0), 173.0);
        assert_eq!(shown_characters(24.7109375, 7.0), 24.0);
        assert_eq!(default_column_pixels(8.0, 7.0), 64.0);
        assert_eq!(shown_characters(9.140625, 7.0), 8.43);
        styles.fonts[0] = font("Calibri");
        assert_eq!(maximum_digit_width_at(&styles, 96.0), Some(7.0));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn alignment_resolves_one_record_for_cell_facts_and_visual_consumers() {
        use calc_doc_model::{Alignment, CellFormat, StyleTable};
        let inherited = Alignment {
            horizontal: Some("right".into()),
            vertical: Some("top".into()),
            indent: Some("2".into()),
            ..Default::default()
        };
        let direct = Alignment {
            horizontal: Some("center".into()),
            ..Default::default()
        };
        let table = StyleTable {
            cell_style_formats: vec![CellFormat {
                alignment: Some(inherited.clone()),
                ..Default::default()
            }].into(),
            cell_formats: vec![
                CellFormat {
                    xf_id: Some(0),
                    ..Default::default()
                },
                CellFormat {
                    xf_id: Some(0),
                    alignment: Some(direct.clone()),
                    ..Default::default()
                },
            ].into(),
            ..Default::default()
        };
        assert_eq!(super::alignment(&table, 0), Some(&inherited));
        assert_eq!(super::alignment(&table, 1), Some(&direct));
        assert_eq!(super::alignment(&table, 9), None);
    }

    /// File widths Excel wrote for column widths set in characters (Calibri 11, 7 pixels).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn file_widths_show_as_excel_shows_them() {
        assert_eq!(shown_characters(20.7109375, 7.0), 20.0);
        assert_eq!(shown_characters(9.140625, 7.0), 8.43);
        assert_eq!(shown_characters(0.0, 7.0), 0.0);
    }
}
