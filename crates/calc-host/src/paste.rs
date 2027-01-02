//! Paste preparation and revision-bound plans. Preview tokens belong to the transport;
//! only the host can construct a plan and the host checks its revision when applying it.
use crate::copy::{FillMode, FillSeriesModifier};
use crate::value::{CellKey, CoreRef, GridArea, WorksheetErrorCode};
use crate::{
    CellEdit, CellInput, CommandError, CopyRefusal, CopySnapshot, FiniteNumber, HostSession,
    HostState, IntentError, PasteMode, ProjectedValue, ProjectionRequest, WorkbookCommand,
};
use calc_doc_model::{Axis, AxisFormatEdit};
use calc_session_types::FillHandleChoice;
use std::collections::{HashMap, HashSet};

/// The arithmetic of an explicit Fill Series step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SeriesStep {
    Linear(f64),
    Growth(f64),
    /// Date series by weekdays: Saturday and Sunday are skipped (Excel 16.0.20625 AutoFill).
    Weekdays(f64),
    /// Date series by calendar months; a year step is twelve months.
    Months(f64),
}

/// Why an explicit series could not be prepared for the selected cells.
#[derive(Debug)]
pub enum SeriesRefusal {
    Destination(CopyRefusal),
    StartingValue,
    CalculatedSeed,
    NonFinite,
    OscillatingStop,
    /// A date seed or step the host has no Excel observation for.
    DateSeed(&'static str),
}

/// Prepares a numeric series using each row's or column's leading value. Existing formats and
/// the selected starting values stay in place, and an optional limit includes the last equal value.
pub fn prepare_numeric_series(
    host: &HostState,
    selected: GridArea,
    down: bool,
    step: SeriesStep,
    stop: Option<f64>,
) -> Result<Vec<CellEdit>, SeriesRefusal> {
    crate::check_destination(host, selected, PasteMode::Values)
        .map_err(SeriesRefusal::Destination)?;
    let amount = match step {
        SeriesStep::Linear(amount)
        | SeriesStep::Growth(amount)
        | SeriesStep::Weekdays(amount)
        | SeriesStep::Months(amount) => amount,
    };
    let date_system = if host.declared_date1904() {
        calc_func::locale::DateSystem::System1904
    } else {
        calc_func::locale::DateSystem::System1900
    };
    if matches!(step, SeriesStep::Weekdays(_) | SeriesStep::Months(_)) && amount.fract() != 0.0 {
        return Err(SeriesRefusal::DateSeed("a fractional date step"));
    }
    if !amount.is_finite() || stop.is_some_and(|limit| !limit.is_finite()) {
        return Err(SeriesRefusal::NonFinite);
    }
    if matches!(step, SeriesStep::Growth(factor) if factor < 0.0) && stop.is_some() {
        return Err(SeriesRefusal::OscillatingStop);
    }
    let next = |value: f64| -> Result<f64, SeriesRefusal> {
        Ok(match step {
            SeriesStep::Linear(amount) => value + amount,
            SeriesStep::Growth(factor) => value * factor,
            SeriesStep::Weekdays(count) => weekday_step(date_system, value, count)?,
            SeriesStep::Months(count) => month_step(date_system, value, count)?,
        })
    };
    let first = selected.first();
    let (lines, span) = if down {
        (selected.column_count(), selected.row_count())
    } else {
        (selected.row_count(), selected.column_count())
    };
    let mut edits = Vec::new();
    let mut has_seed = false;
    for line in 0..lines {
        let at = |offset| {
            let (row, column) = if down { (offset, line) } else { (line, offset) };
            CellKey::new(first.sheet(), first.row() + row, first.column() + column)
                .expect("a cell inside the selected series")
        };
        let seed = match host.model().cell(at(0)) {
            Some(CellInput::Number(seed)) => seed.get(),
            Some(CellInput::Formula(_)) => return Err(SeriesRefusal::CalculatedSeed),
            _ => continue,
        };
        has_seed = true;
        let mut value = seed;
        let increasing = next(seed)? >= seed;
        for offset in 1..span {
            value = next(value)?;
            let number = FiniteNumber::new(value).ok_or(SeriesRefusal::NonFinite)?;
            if stop.is_some_and(|limit| {
                if increasing {
                    value > limit
                } else {
                    value < limit
                }
            }) {
                break;
            }
            edits.push(CellEdit::Set {
                at: at(offset),
                input: CellInput::Number(number),
            });
        }
    }
    if !has_seed {
        return Err(SeriesRefusal::StartingValue);
    }
    Ok(edits)
}

/// Index 0 is Saturday, 1 Sunday, 6 Friday: 1900 serial 1 is a Sunday and 1904 serial 0 a Friday.
fn weekday_index(system: calc_func::locale::DateSystem, serial: i64) -> i64 {
    match system {
        calc_func::locale::DateSystem::System1900 => serial.rem_euclid(7),
        calc_func::locale::DateSystem::System1904 => (serial + 6).rem_euclid(7),
    }
}

fn whole_date(
    system: calc_func::locale::DateSystem,
    value: f64,
) -> Result<i64, SeriesRefusal> {
    if value.fract() != 0.0 || !value.is_finite() {
        return Err(SeriesRefusal::DateSeed("a date seed with a time of day"));
    }
    let serial = value as i64;
    let lowest = if system == calc_func::locale::DateSystem::System1900 { 61 } else { 0 };
    if serial < lowest {
        return Err(SeriesRefusal::DateSeed("a date before 1 March 1900"));
    }
    Ok(serial)
}

fn weekday_step(
    system: calc_func::locale::DateSystem,
    value: f64,
    count: f64,
) -> Result<f64, SeriesRefusal> {
    let mut serial = whole_date(system, value)?;
    // Index 0 is Saturday and 1 is Sunday in the 1900 system (serial 1 = Sunday).
    let weekend = |serial| matches!(weekday_index(system, serial), 0 | 1);
    if weekend(serial) {
        return Err(SeriesRefusal::DateSeed("a weekend seed in a weekday series"));
    }
    let direction = if count < 0.0 { -1 } else { 1 };
    for _ in 0..count.abs() as i64 {
        serial += direction;
        while weekend(serial) {
            serial += direction;
        }
    }
    Ok(serial as f64)
}

fn month_step(
    system: calc_func::locale::DateSystem,
    value: f64,
    count: f64,
) -> Result<f64, SeriesRefusal> {
    let serial = whole_date(system, value)?;
    let (year, month, day) = calc_func::locale::ymd_from_excel_serial(system, serial as f64)
        .ok_or(SeriesRefusal::DateSeed("a date outside the calendar"))?;
    if day > 28 {
        // Excel's clamping of a 29th to 31st day was not observed.
        return Err(SeriesRefusal::DateSeed("a month series from the 29th to the 31st"));
    }
    let index = year * 12 + (month - 1) + count as i64;
    calc_func::locale::excel_serial_from_ymd(system, index.div_euclid(12), index.rem_euclid(12) + 1, day)
        .ok_or(SeriesRefusal::DateSeed("a date outside the calendar"))
}

/// Input to the host paste planner.
pub enum PasteSource<'a> {
    /// Paste an immutable range captured by the host.
    Snapshot {
        /// Captured authored content, styles, and calculated values.
        snapshot: &'a CopySnapshot,
        /// Move the source cells when true.
        cut: bool,
    },
    /// Author references to the source coordinates from an in-workbook copy.
    Link(&'a CopySnapshot),
    /// Extend an existing range into adjacent cells.
    Fill {
        /// Range providing the seed cells.
        from: GridArea,
        /// Fill down when true and right when false.
        down: bool,
        /// Extend a series instead of repeating the seed pattern.
        series: bool,
    },
    /// Paste a matrix of external cell-entry strings.
    External(Vec<Vec<String>>),
    /// Infer values from examples on the worksheet.
    FlashFill,
}

/// Arithmetic requested by Excel's Paste Special operation field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasteArithmetic {
    /// Add the source to the destination.
    Add,
    /// Subtract the source from the destination.
    Subtract,
    /// Multiply the destination by the source.
    Multiply,
    /// Divide the destination by the source.
    Divide,
}

/// Independent cell options applied to a prepared copy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PasteCellOptions {
    /// Preserve the destination cell and its format when the source is blank.
    pub skip_blanks: bool,
    /// Combine copied and destination numbers instead of replacing the destination.
    pub arithmetic: Option<PasteArithmetic>,
}

/// Why the host could not prepare the requested Paste Special cell edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasteOptionsRefusal {
    /// Either the open workbook or its revision has changed.
    WorkbookChanged,
    /// The destination could not be projected at the prepared revision.
    ProjectionUnavailable,
    /// The arithmetic case lacks observed Excel behavior.
    NotModelled(&'static str),
}

/// A prepared paste bound to the workbook and revision inspected during preview.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PastePlan {
    coordinates: Option<calc_fml::reference::StructuralEdit>,
    scope: Option<u64>,
    revision: u64,
    target: GridArea,
    /// The whole columns and rows that `target` stands for.
    named: GridArea,
    replaces: u64,
    select_target: bool,
    /// The cells of this workbook whose formulas the paste copies.
    copied: Option<crate::copy::Copied>,
    /// The cells that a pasted formula fills, its own first.
    spilled: Vec<Vec<CellKey>>,
    edits: Vec<CellEdit>,
}
impl PastePlan {
    /// What the pasted formulas show until they are calculated, under Manual calculation.
    pub(crate) fn copied(&self) -> Option<crate::copy::Copied> {
        self.copied.clone()
    }
    /// The same for an edit that takes this plan's edits.
    pub fn shown_from(&self) -> Option<crate::ShownFrom> {
        self.copied.clone().map(|copied| crate::ShownFrom::copied(copied, self.target))
    }
    /// Select the destination as part of this paste's undoable transaction.
    pub fn with_target_selection(mut self) -> Self {
        self.select_target = true;
        self
    }
    pub(crate) fn selection(&self) -> Option<crate::Selection> {
        self.select_target.then(|| crate::Selection {
            active: Some(self.target.first()),
            areas: vec![self.named],
        })
    }
    /// A bounded sample from the actual literal text edits prepared by this plan.
    pub fn text_preview(&self) -> Vec<(CellKey, String)> {
        self.edits
            .iter()
            .filter_map(|e| match e {
                CellEdit::Set {
                    at,
                    input: crate::CellInput::Text(t),
                } => Some((*at, String::from_utf16_lossy(t.text().utf16_code_units()))),
                _ => None,
            })
            .take(8)
            .collect()
    }
    pub(crate) fn edits(&self) -> &[CellEdit] {
        &self.edits
    }
    pub(crate) fn edits_mut(&mut self) -> &mut Vec<CellEdit> {
        &mut self.edits
    }
    /// Apply Paste Special's cell options before previewing or committing a copied range.
    pub fn with_cell_options(
        mut self,
        host: &HostState,
        options: PasteCellOptions,
    ) -> Result<Self, PasteOptionsRefusal> {
        if !self.matches_host(host) {
            return Err(PasteOptionsRefusal::WorkbookChanged);
        }
        if options.skip_blanks {
            // Excel skips a blank source cell whole, including its formatting.
            let blanks: Vec<_> = self
                .edits
                .iter()
                .filter_map(|edit| match edit {
                    CellEdit::Clear { area } => Some(*area),
                    _ => None,
                })
                .collect();
            self.edits.retain(|edit| match edit {
                CellEdit::Clear { .. } => false,
                CellEdit::SetFormat { at, .. } => !blanks.iter().any(|area| area.contains(*at)),
                _ => true,
            });
            crate::copy_metadata::keep_attached(host, self.target, &blanks, &mut self.edits)
                .map_err(|_| PasteOptionsRefusal::NotModelled("A rule of the skipped cells cannot be kept"))?;
        }
        if let Some(arithmetic) = options.arithmetic {
            // Its formulas are others than those copied.
            self.copied = None;
            arrays_apart(host, &mut self.edits, &std::mem::take(&mut self.spilled))?;
            apply_paste_arithmetic(host, &mut self.edits, arithmetic)?;
        }
        Ok(self)
    }
    /// Return the destination after any expansion of the selected range.
    pub fn target(&self) -> GridArea {
        self.target
    }
    /// Return the number of occupied destination cells for overwrite confirmation.
    /// Format-only and Flash Fill plans report zero.
    pub fn replaces(&self) -> u64 {
        self.replaces
    }
    /// Take the prepared edits for a host transaction at the revision inspected by the planner.
    pub fn into_edits(self, host: &HostState) -> Result<Vec<CellEdit>, String> {
        if !self.matches_host(host) {
            return Err("The workbook changed after the preview; paste again".into());
        }
        Ok(self.edits)
    }

    fn matches_host(&self, host: &HostState) -> bool {
        self.scope == Some(host.command_scope) && self.revision == host.revision().get()
    }

    pub(crate) fn coordinates(&self) -> Option<calc_fml::reference::StructuralEdit> {
        self.coordinates.clone()
    }

    /// Replay deliberately applies a recorded command to another open host. Only that route
    /// can rebind a plan; its original revision check and prepared edits remain intact.
    pub(crate) fn for_replay(mut self, host: &HostState, recorded_scope: u64) -> Self {
        self.scope = (self.scope == Some(recorded_scope)).then_some(host.command_scope);
        self
    }
}

impl HostSession {
    /// Stage the gap, transfer and source closure with the existing shift and paste planners.
    /// The live host receives one paste plan and records the resulting selection in its Undo step.
    pub fn prepare_range_insert(
        &mut self,
        source: GridArea,
        destination: GridArea,
        down: bool,
        copy: bool,
    ) -> Result<PastePlan, IntentError> {
        use calc_fml::reference::StructuralEdit;
        let unavailable = |what| {
            IntentError::Command(CommandError::NotModelled {
                owner: "dc-s2xup",
                what,
            })
        };
        let workbook = |reason: &str| IntentError::Workbook(reason.to_owned());
        let same_stripe = if down {
            source.first().column() == destination.first().column()
        } else {
            source.first().row() == destination.first().row()
        };
        if source.sheet() != destination.sheet()
            || !same_stripe
            || source.row_count() != destination.row_count()
            || source.column_count() != destination.column_count()
        {
            return Err(unavailable(
                "Inserting a range outside its original worksheet stripe",
            ));
        }
        let position = |cell: CellKey| if down { cell.row() } else { cell.column() };
        let insertion = position(destination.first());
        let source_end = position(source.last());
        if (position(source.first())..=source_end).contains(&insertion)
            || (!copy && insertion == source_end + 1)
        {
            return Err(workbook(
                "Choose an insertion boundary outside the selected range",
            ));
        }
        let first = source.first().min(destination.first());
        let end = CellKey::new(
            source.sheet(),
            if down {
                calc_doc_model::value::MAX_ROWS
            } else {
                source.last().row()
            },
            if down {
                source.last().column()
            } else {
                calc_doc_model::value::MAX_COLUMNS
            },
        )
        .expect("the stripe ends at the worksheet edge");
        let tail = GridArea::new(first, end).expect("the stripe has valid worksheet coordinates");
        if self
            .host()
            .engine
            .spills()
            .any(|spill| tail.intersection(spill.area()).is_some())
            || self.host().model().view_part().anchors().any(|anchor| {
                anchor
                    .area()
                    .is_some_and(|area| tail.intersection(area).is_some())
            })
        {
            return Err(unavailable(
                "Inserting a range across spill results or anchored view ranges",
            ));
        }
        let shift = |area, insert| WorkbookCommand::ShiftCells {
            area,
            down,
            insert,
            from_after: false,
        };
        let map_shift_error = |error: IntentError| match error {
            IntentError::Workbook(ref reason)
                if reason.contains("not modelled") || reason.contains("need Excel readings") =>
            {
                unavailable(
                    "Inserting a range with worksheet references or layout that need Excel readings",
                )
            }
            _ => error,
        };
        let shift_area = |area: GridArea, edit: &StructuralEdit| {
            edit.cell(area.first())
                .zip(edit.cell(area.last()))
                .and_then(|(first, last)| GridArea::new(first, last).ok())
                .ok_or_else(|| workbook("The inserted range would cross the worksheet edge"))
        };
        let source = shift_area(
            source,
            &StructuralEdit::ShiftCells {
                area: destination,
                down,
                insert: true,
            },
        )?;
        let mut edits = self
            .prepare_workbook_command(shift(destination, true))
            .map_err(map_shift_error)?;
        let with_gap = self.preview_edits(&edits)?;
        let mut staged = self.for_staged_edits(with_gap);
        let snapshot = CopySnapshot::capture(staged.host(), source)
            .map_err(|error| IntentError::Workbook(error.to_string()))?;
        let mut paste = prepare_paste(
            staged.host(),
            PasteSource::Snapshot {
                snapshot: &snapshot,
                cut: !copy,
            },
            destination,
            PasteMode::All,
        )
        .map_err(IntentError::Workbook)?;
        let target = if copy {
            edits.append(&mut paste.edits);
            destination
        } else {
            let after_paste = staged.preview_edits(&paste.edits)?;
            let close = staged
                .for_staged_edits(after_paste)
                .prepare_workbook_command(shift(source, false))
                .map_err(map_shift_error)?;
            edits.append(&mut paste.edits);
            edits.extend(close);
            shift_area(
                destination,
                &StructuralEdit::ShiftCells {
                    area: source,
                    down,
                    insert: false,
                },
            )?
        };
        paste.target = target;
        paste.scope = Some(self.host().command_scope);
        paste.revision = self.host().revision().get();
        paste.coordinates = None;
        paste.edits = edits;
        Ok(paste.with_target_selection())
    }
}

/// The formula at `anchor` as an ordinary one in each of `cells`, with its relative references moved along.
fn in_each(host: &HostState, formula: &calc_doc_model::FormulaText, anchor: CellKey, cells: impl IntoIterator<Item = CellKey>) -> Result<Vec<CellEdit>, PasteOptionsRefusal> {
    let refused = || PasteOptionsRefusal::NotModelled("with a formula that cannot be copied from cell to cell");
    let each = |at: CellKey| {
        let moved = if at == anchor { formula.clone() } else { calc_engine::relocate_formula(host.model(), formula, anchor, at).ok_or_else(refused)? };
        let ordinary = calc_doc_model::FormulaText::with_form(moved.text().clone(), calc_doc_model::FormulaForm::Legacy).map_err(|_| refused())?;
        Ok(CellEdit::Set { at, input: CellInput::Formula(ordinary) })
    };
    cells.into_iter().map(each).collect()
}

/// An operation leaves no array and no spill, but an ordinary formula in each cell: `=60+(SEQUENCE(2))` and
/// `=80+(SEQUENCE(2))`, `=60+(G1:G2*2)` and `=80+(G2:G3*2)` (Excel 16.0.20729, 1 January 2027). Excel shows 0 for the
/// spilled ones until they are entered again; here they give what such formulas give in a file, the first value.
fn arrays_apart(host: &HostState, edits: &mut Vec<CellEdit>, spilled: &[Vec<CellKey>]) -> Result<(), PasteOptionsRefusal> {
    let mut apart = Vec::with_capacity(edits.len());
    for edit in edits.drain(..) {
        let CellEdit::SetArray { array, formula } = edit else {
            apart.push(edit);
            continue;
        };
        let area = array.area();
        let cells = (area.first().row()..=area.last().row()).flat_map(|row| (area.first().column()..=area.last().column()).map(move |column| (row, column)));
        let cells = cells.map(|(row, column)| CellKey::new(area.sheet(), row, column).expect("a cell of the array"));
        apart.extend(in_each(host, &formula, array.anchor(), cells)?);
    }
    *edits = apart;
    for cells in spilled {
        let Some(anchor) = cells.first().copied() else { continue };
        let Some(formula) = edits.iter().find_map(|edit| match edit {
            CellEdit::Set { at, input: CellInput::Formula(formula) } if *at == anchor => Some(formula.clone()),
            _ => None,
        }) else {
            continue;
        };
        edits.retain(|edit| match edit {
            CellEdit::Set { at, .. } => !cells.contains(at),
            CellEdit::Clear { area } => !cells.contains(&area.first()),
            _ => true,
        });
        edits.extend(in_each(host, &formula, anchor, cells.iter().copied())?);
    }
    Ok(())
}

fn apply_paste_arithmetic(
    host: &HostState,
    edits: &mut Vec<CellEdit>,
    operation: PasteArithmetic,
) -> Result<(), PasteOptionsRefusal> {
    let refuse = PasteOptionsRefusal::NotModelled;
    let cells = edits
        .iter()
        .filter_map(|edit| match edit {
            CellEdit::Set { at, .. } => Some(*at),
            CellEdit::Clear { area } => Some(area.first()),
            _ => None,
        })
        .collect();
    let page = crate::project(host, &ProjectionRequest { cells })
        .map_err(|_| PasteOptionsRefusal::ProjectionUnavailable)?;
    let mut current = HashMap::new();
    let mut dest_empty = HashSet::new();
    for cell in page.cells() {
        let number = match cell.value() {
            ProjectedValue::Empty => {
                dest_empty.insert(cell.at());
                0.0
            }
            ProjectedValue::Literal(value) => match value.core_ref() {
                CoreRef::Number(number) => number,
                _ => return Err(refuse("onto a destination cell that is not a number")),
            },
            _ => return Err(refuse("onto a formula destination")),
        };
        current.insert(cell.at(), number);
    }
    for edit in edits {
        let (at, source) = match edit {
            CellEdit::Set { at, input } => match input {
                CellInput::Number(source) => (*at, source.get()),
                // `=1000+(B3*2)` (Excel 16.0.20729, 26 December 2026).
                CellInput::Formula(formula) if !dest_empty.contains(at) => {
                    let sign = match operation {
                        PasteArithmetic::Add => '+',
                        PasteArithmetic::Subtract => '-',
                        PasteArithmetic::Multiply => '*',
                        PasteArithmetic::Divide => '/',
                    };
                    let number = crate::automation::formula::edited_digits(current[at]);
                    let text = format!("{number}{sign}({})", formula.text().to_string_lossy());
                    let text = calc_value::ExcelText::from_utf16_code_units(text.encode_utf16().collect());
                    let formula = formula.rewritten(text).map_err(|_| refuse("with a formula that long"))?;
                    *edit = CellEdit::Set { at: *at, input: CellInput::Formula(formula) };
                    continue;
                }
                _ => return Err(refuse("with a source that is not a number")),
            },
            CellEdit::Clear { area } => {
                let at = area.first();
                if dest_empty.contains(&at) {
                    continue;
                }
                (at, 0.0)
            }
            _ => continue,
        };
        let dest = current[&at];
        let result = match operation {
            PasteArithmetic::Add => dest + source,
            PasteArithmetic::Subtract => dest - source,
            PasteArithmetic::Multiply => dest * source,
            PasteArithmetic::Divide if source == 0.0 => {
                *edit = CellEdit::Set {
                    at,
                    input: CellInput::Error(WorksheetErrorCode::Div0),
                };
                continue;
            }
            PasteArithmetic::Divide => dest / source,
        };
        *edit = CellEdit::Set {
            at,
            input: FiniteNumber::new(result)
                .map(CellInput::Number)
                .unwrap_or(CellInput::Error(WorksheetErrorCode::Num)),
        };
    }
    Ok(())
}

/// Prepare Column Widths from a copy, returning the actual target and its axis edits.
pub fn prepare_paste_column_widths(
    host: &HostState,
    snapshot: &CopySnapshot,
    to: GridArea,
) -> Result<(GridArea, Vec<CellEdit>), CopyRefusal> {
    if host.model().sheet_by_id(to.sheet()).is_none() {
        return Err(CopyRefusal::UnknownSheet);
    }
    let shape = snapshot.shape();
    let (_, source_columns) = shape.size();
    // Whole copies tile across the destination. A narrower selection still takes one copy.
    let tiles = (to.column_count() / source_columns).max(1);
    let columns = tiles * source_columns;
    let end = CellKey::new(
        to.sheet(),
        to.last().row(),
        to.first().column() + columns - 1,
    )
    .map_err(|_| CopyRefusal::PastTheGrid)?;
    let target = GridArea::new(to.first(), end).map_err(|_| CopyRefusal::PastTheGrid)?;
    let layouts = host.model().definitions().axis_layouts();
    let mut edits = Vec::with_capacity(columns as usize);
    for offset in 0..columns {
        let source_column = shape.source(0, offset % source_columns).column();
        let copied = snapshot.axis_format(Axis::Columns, source_column);
        let column = to.first().column() + offset;
        let destination = layouts.get(to.sheet(), Axis::Columns, column);
        // The width and hidden state transfer. The destination keeps its outline level.
        let layout = destination
            .with_size(copied.size(), copied.custom())
            .ok_or(CopyRefusal::PastTheGrid)?
            .with_best_fit(copied.best_fit())
            .with_hidden(copied.hidden());
        let edit = AxisFormatEdit::new(to.sheet(), Axis::Columns, column, layout)
            .ok_or(CopyRefusal::PastTheGrid)?;
        edits.push(CellEdit::AxisFormat(edit));
    }
    Ok((target, edits))
}

fn prepare_paste_links(
    host: &HostState,
    snapshot: &CopySnapshot,
    to: GridArea,
) -> Result<(Vec<CellEdit>, GridArea), String> {
    use calc_fml::reference::column_letters;

    let shape = snapshot.shape();
    let source = shape.bounds;
    let (rows, columns) = shape.size();
    let target = snapshot.target(to).map_err(|reason| reason.to_string())?;
    if target.row_count() % rows != 0 || target.column_count() % columns != 0 {
        return Err("The paste area must be a whole multiple of the source size".into());
    }
    let own = snapshot.is_of(host);
    // The links name the cells as they stood at the copy, whatever was inserted since (Excel 16.0.20729, 1 January 2027).
    let all = (0..rows).flat_map(|row| (0..columns).map(move |column| (row, column)));
    if own && all.into_iter().any(|(row, column)| snapshot.stood_at(row, column).is_some_and(|at| target.contains(at))) {
        return Err("Paste Link over its source cells is unavailable (dc-s2xup)".into());
    }
    crate::check_destination(host, target, PasteMode::Formulas)
        .map_err(|reason| reason.to_string())?;
    let qualifier = if own && source.sheet() == target.sheet() { String::new() } else { snapshot.qualifier(host)? };
    // Several cells get relative references, of the own workbook and of another (Excel 16.0.20729, 1 January 2027 and
    // 26 December 2026).
    let fixed = if rows * columns == 1 { "$" } else { "" };
    let mut edits = Vec::with_capacity(target.cell_count() as usize);
    for row in target.first().row()..=target.last().row() {
        for column in target.first().column()..=target.last().column() {
            let source = snapshot
                .stood_at((row - target.first().row()) % rows, (column - target.first().column()) % columns)
                .ok_or("The source reference could not be authored")?;
            let source_row = source.row();
            let letters = column_letters(source.column());
            let formula = format!("={qualifier}{fixed}{letters}{fixed}{source_row}");
            let input = crate::interpret_entry(&formula)
                .map_err(|reason| reason.to_string())?
                .ok_or("The source reference could not be authored")?;
            let at = CellKey::new(target.sheet(), row, column).expect("inside the paste target");
            edits.push(CellEdit::Set { at, input });
        }
    }
    Ok((edits, target))
}

/// Validate the source and destination and prepare a paste in its original orientation.
pub fn prepare_paste(
    host: &HostState,
    source: PasteSource<'_>,
    to: GridArea,
    mode: PasteMode,
) -> Result<PastePlan, String> {
    prepare_paste_oriented(host, source, to, mode, false)
}

/// The same revision-bound planner with rows and columns exchanged at the copy boundary.
pub fn prepare_paste_oriented(
    host: &HostState,
    source: PasteSource<'_>,
    to: GridArea,
    mode: PasteMode,
    transpose: bool,
) -> Result<PastePlan, String> {
    prepare_paste_plan(host, source, to, mode, transpose, FillMode::default())
}

/// Prepare Fill Down or Fill Right, or `back` Fill Up or Fill Left, of the cells `selected`: their first line goes into
/// the others, and one line alone is filled from the line before it, `Ok(None)` when none comes before. While a filter
/// hides rows, the hidden ones stay as they are, the source is the first row that shows, and only one that shows counts
/// as one line alone; when none shows all are filled (Excel 16.0.20729, engine cases ms-fillrows-*).
pub fn prepare_fill(host: &HostState, selected: GridArea, down: bool, back: bool) -> Result<Option<PastePlan>, String> {
    let sheet = selected.sheet();
    let area = |rows: (u32, u32), columns: (u32, u32)| {
        GridArea::new(CellKey::new(sheet, rows.0, columns.0).ok()?, CellKey::new(sheet, rows.1, columns.1).ok()?).ok()
    };
    let mut rows = (selected.first().row(), selected.last().row());
    let columns = (selected.first().column(), selected.last().column());
    let definitions = host.model().definitions();
    let hidden = rows_left_out(host, selected);
    let shows = |row: &u32| !hidden.contains(row);
    if let (Some(first), Some(last)) = ((rows.0..=rows.1).find(shows), (rows.0..=rows.1).rev().find(shows)) {
        rows = (first, last);
    }
    let (first, last) = if down { rows } else { columns };
    let (from, to) = match (first == last, back) {
        (true, false) => (first - 1, (first, last)),
        (true, true) => (last + 1, (first, last)),
        (false, false) => (first, (first + 1, last)),
        (false, true) => (last, (first, last - 1)),
    };
    let ends = if down { (area((from, from), columns), area(to, columns)) } else { (area(rows, (from, from)), area(rows, to)) };
    let (Some(from), Some(to)) = ends else { return Ok(None) };
    let mut plan = match prepare_fill_handle_choice(host, from, to, down, FillHandleChoice::Copy, &[]) {
        // A part of an array formula goes as it does in a copy (engine case fuzz-9415acd874e2a886).
        Err(_) if definitions.arrays_meeting(from).any(|array| array.kind() == calc_doc_model::ArrayKind::Legacy) => {
            let snapshot = crate::CopySnapshot::capture(host, from).map_err(|why| why.to_string())?;
            prepare_paste(host, PasteSource::Snapshot { snapshot: &snapshot, cut: false }, to, PasteMode::All)
        }
        plan => plan,
    }?;
    leave_rows(&mut plan.edits, &hidden);
    // A fill takes links along but no notes, and leaves those that are there (Excel 16.0.20729, set 35 of 2 January 2027).
    plan.edits.retain(|edit| !matches!(edit, CellEdit::ReviewNotes { .. }));
    // The rules, notes, links and sparklines of hidden cells stay too.
    crate::copy_metadata::keep_attached(host, to, &in_rows(to, &hidden), &mut plan.edits).map_err(|why| why.to_string())?;
    Ok(Some(plan))
}

/// The rows of `area` that a filter hides: one entry, copied cell or fill over them goes into those that show. None when all
/// are hidden, and then all are written.
pub(crate) fn rows_left_out(host: &HostState, area: GridArea) -> HashSet<u32> {
    let (sheet, rows) = (area.sheet(), (area.first().row(), area.last().row()));
    let definitions = host.model().definitions();
    if rows.0 == rows.1 || !definitions.hidden_rows_count_as_filtered(sheet) {
        return HashSet::new();
    }
    let hidden: HashSet<u32> = definitions.hidden_rows(sheet, rows.0, rows.1).map(|(row, _)| row).collect();
    if (rows.0..=rows.1).all(|row| hidden.contains(&row)) { HashSet::new() } else { hidden }
}

/// Over a filtered list one row that is copied to several goes into the rows that show, by an ordinary paste alone: every
/// kind of Paste Special writes the hidden ones too (Excel 16.0.20729, set 36 of 2 January 2027).
pub(crate) fn leaves_hidden_rows(mode: PasteMode, from: GridArea) -> bool {
    mode == PasteMode::All && from.row_count() == 1
}

/// Whether a filter hides some of the rows of `area`.
pub(crate) fn hides_rows(host: &HostState, area: GridArea) -> bool {
    !rows_left_out(host, area).is_empty()
}

/// The parts of `area` in the `hidden` rows.
fn in_rows(area: GridArea, hidden: &HashSet<u32>) -> Vec<GridArea> {
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for row in (area.first().row()..=area.last().row()).filter(|row| hidden.contains(row)) {
        match runs.last_mut() {
            Some((_, last)) if *last + 1 == row => *last = row,
            _ => runs.push((row, row)),
        }
    }
    let at = |row, column| CellKey::new(area.sheet(), row, column).expect("inside the area");
    runs.into_iter().map(|(first, last)| {
        GridArea::new(at(first, area.first().column()), at(last, area.last().column())).expect("rows of the area")
    }).collect()
}

/// Takes what goes into the `hidden` rows out of the edits.
fn leave_rows(edits: &mut Vec<CellEdit>, hidden: &HashSet<u32>) {
    if hidden.is_empty() {
        return;
    }
    let shown = |area: GridArea| {
        let line = move |row| {
            let at = |column| CellKey::new(area.sheet(), row, column).expect("inside the area");
            GridArea::new(at(area.first().column()), at(area.last().column())).expect("one row")
        };
        (area.first().row()..=area.last().row()).filter(|row| !hidden.contains(row)).map(line).collect::<Vec<_>>()
    };
    let all = std::mem::take(edits);
    edits.extend(all.into_iter().flat_map(|edit| match edit {
        CellEdit::Set { at, .. } | CellEdit::SetFormat { at, .. } if hidden.contains(&at.row()) => Vec::new(),
        CellEdit::Clear { area } => shown(area).into_iter().map(|area| CellEdit::Clear { area }).collect(),
        edit => vec![edit],
    }));
}

/// Prepare a Fill Handle drag, with the default copy or series behavior inverted by Control.
/// `lists` are the user's own fill lists, which come after the built-in days and months.
pub fn prepare_fill_handle(
    host: &HostState,
    from: GridArea,
    to: GridArea,
    down: bool,
    invert_series: bool,
    lists: &[Vec<String>],
) -> Result<PastePlan, String> {
    let source = PasteSource::Fill {
        from,
        down,
        series: true,
    };
    let modifier = if invert_series {
        FillSeriesModifier::Invert
    } else {
        FillSeriesModifier::Default
    };
    let mode = FillMode {
        modifier,
        lists,
        ..FillMode::default()
    };
    prepare_paste_plan(host, source, to, PasteMode::All, false, mode)
}

/// Prepare an explicit menu choice through the normal Fill Handle planner.
pub fn prepare_fill_handle_choice(
    host: &HostState,
    from: GridArea,
    to: GridArea,
    down: bool,
    choice: FillHandleChoice,
    lists: &[Vec<String>],
) -> Result<PastePlan, String> {
    let default = FillMode {
        lists,
        ..FillMode::default()
    };
    let ask = |ask| (true, FillMode { modifier: FillSeriesModifier::Ask(ask), ..default });
    let (series, mode) = match choice {
        FillHandleChoice::Copy => (false, default),
        FillHandleChoice::Series => ask(calc_func::FillAsk::Series),
        FillHandleChoice::Days => ask(calc_func::FillAsk::Days),
        FillHandleChoice::Weekdays => ask(calc_func::FillAsk::Weekdays),
        FillHandleChoice::Months => ask(calc_func::FillAsk::Months),
        FillHandleChoice::Years => ask(calc_func::FillAsk::Years),
        FillHandleChoice::LinearTrend | FillHandleChoice::GrowthTrend => (
            true,
            FillMode {
                modifier: if choice == FillHandleChoice::LinearTrend {
                    FillSeriesModifier::LinearTrend
                } else {
                    FillSeriesModifier::GrowthTrend
                },
                ..default
            },
        ),
        FillHandleChoice::FormatsOnly => (
            false,
            FillMode {
                paste: PasteMode::Formats,
                ..default
            },
        ),
        FillHandleChoice::WithoutFormatting => (
            true,
            FillMode {
                paste: PasteMode::Formulas,
                ..default
            },
        ),
    };
    let source = PasteSource::Fill { from, down, series };
    prepare_paste_plan(host, source, to, mode.paste, false, mode)
}

fn prepare_paste_plan(
    host: &HostState,
    source: PasteSource<'_>,
    to: GridArea,
    mode: PasteMode,
    transpose: bool,
    fill_mode: FillMode<'_>,
) -> Result<PastePlan, String> {
    let flash = matches!(&source, PasteSource::FlashFill);
    let mode = match &source {
        PasteSource::FlashFill => PasteMode::Values,
        PasteSource::Link(_) if transpose => return Err("Paste Link cannot transpose".into()),
        PasteSource::Link(_) => PasteMode::Formulas,
        _ => mode,
    };
    if transpose && matches!(&source, PasteSource::Fill { .. } | PasteSource::FlashFill) {
        return Err(crate::CopyRefusal::TransposeFill.to_string());
    }
    let coordinates = match &source {
        PasteSource::Snapshot {
            snapshot,
            cut: true,
        } if snapshot.is_of(host) => Some(crate::copy::move_coordinates(
            host,
            snapshot.named_area(),
            to.first(),
        )),
        _ => None,
    };
    let mut named = None;
    let (copied_rows, copied_columns) = match &source {
        PasteSource::Snapshot { snapshot, .. } => {
            (snapshot.shape().packed_rows().map(<[u32]>::to_vec), snapshot.shape().packed_columns().map(<[u32]>::to_vec))
        }
        _ => (None, None),
    };
    let from = match &source {
        PasteSource::Snapshot { snapshot, cut: false } if snapshot.holds_copied(host) => Some((snapshot.area(), None)),
        PasteSource::Fill { from, .. } => Some((*from, Some(from.first()))),
        _ => None,
    };
    // AutoFill and the fill handle fill the rows that a filter hides too (Excel 16.0.20729, 1 January 2027); Fill Down
    // leaves them out itself, in `prepare_fill`.
    let spreads = match &source {
        PasteSource::Snapshot { snapshot, cut } => !cut && !transpose && leaves_hidden_rows(mode, snapshot.named_area()),
        PasteSource::External(rows) => !transpose && mode == PasteMode::All && rows.len() == 1,
        PasteSource::Fill { .. } | PasteSource::Link(_) | PasteSource::FlashFill => false,
    };
    let mode = if mode == PasteMode::AllSpecial { PasteMode::All } else { mode };
    let from = from.filter(|_| matches!(mode.base(), PasteMode::All | PasteMode::Formulas));
    let spilling = match &source {
        PasteSource::Snapshot { snapshot, cut: false } if !transpose && matches!(mode.base(), PasteMode::All | PasteMode::Formulas) => Some(*snapshot),
        _ => None,
    };
    let (mut edits, target) = match source {
        PasteSource::Snapshot { snapshot, cut } => {
            if cut && mode.base() != PasteMode::All {
                return Err(
                    "Paste Special is unavailable for a cut; copy the cells instead".to_owned(),
                );
            }
            let target = snapshot
                .target_oriented(to, transpose)
                .map_err(|e| e.to_string())?;
            // Excel 16.0.20625, dc-v3ikr.48.
            if transpose && snapshot.area().cell_count() > 1 && snapshot.area().intersection(target).is_some() {
                return Err("This selection isn't valid. Make sure the copy and paste areas don't overlap unless they are the same size and shape.".to_owned());
            }
            let edits = snapshot
                .edits_oriented(host, to, mode, cut, None, transpose)
                .map_err(|e| e.to_string())?;
            named = Some(snapshot.named_target(target, transpose));
            (edits, target)
        }
        PasteSource::Link(snapshot) => prepare_paste_links(host, snapshot, to)?,
        PasteSource::Fill { from, down, series } => {
            let snapshot = crate::CopySnapshot::capture(host, from).map_err(|e| e.to_string())?;
            let edits = snapshot
                .fill_edits_with_mode(host, to, down, series, fill_mode)
                .map_err(|e| e.to_string())?;
            (edits, to)
        }
        PasteSource::FlashFill => (crate::flash_fill::prepare(host, to)?, to),
        PasteSource::External(rows) => {
            let rows = if transpose {
                let (height, width) = matrix_shape(&rows)?;
                (0..width as usize)
                    .map(|column| {
                        (0..height as usize)
                            .map(|row| rows[row][column].clone())
                            .collect()
                    })
                    .collect()
            } else {
                rows
            };
            if mode == PasteMode::Formats {
                return Err(
                    "External table formats are not modelled; copy formats within this workbook"
                        .to_owned(),
                );
            }
            let (height, width) = matrix_shape(&rows)?;
            let target = if to.cell_count() == 1 {
                GridArea::new(
                    to.first(),
                    CellKey::new(
                        to.sheet(),
                        to.first().row() + height - 1,
                        to.first().column() + width - 1,
                    )
                    .map_err(|_| "The paste reaches past the grid")?,
                )
                .unwrap()
            } else {
                to
            };
            if target.row_count() % height != 0 || target.column_count() % width != 0 {
                return Err(
                    "The paste area must be a whole multiple of the table's size".to_owned(),
                );
            }
            crate::check_destination(host, target, mode).map_err(|e| e.to_string())?;
            let mut edits = Vec::new();
            for row in target.first().row()..=target.last().row() {
                for col in target.first().column()..=target.last().column() {
                    let at = CellKey::new(target.sheet(), row, col).unwrap();
                    let text = &rows[((row - target.first().row()) % height) as usize]
                        [((col - target.first().column()) % width) as usize];
                    let input = crate::interpret_entry_in(text, Some(&host.entry_environment()))
                        .map_err(|e| e.to_string())?;
                    if mode.base() == PasteMode::Values
                        && matches!(input, Some(crate::CellInput::Formula(_)))
                    {
                        return Err(
                            "External formula text has no calculated value; choose Formulas or All"
                                .to_owned(),
                        );
                    }
                    edits.push(match input {
                        Some(input) => CellEdit::Set { at, input },
                        None => CellEdit::Clear {
                            area: GridArea::cell(at),
                        },
                    });
                }
            }
            (edits, target)
        }
    };
    if transpose
        && host
            .model()
            .definitions()
            .tables()
            .iter()
            .any(|t| t.area.intersection(target).is_some())
    {
        return Err(crate::CopyRefusal::TransposeTable.to_string());
    }
    if spreads {
        let hidden = rows_left_out(host, target);
        leave_rows(&mut edits, &hidden);
        crate::copy_metadata::keep_attached(host, target, &in_rows(target, &hidden), &mut edits).map_err(|why| why.to_string())?;
    }
    let replaces = if flash || !mode.writes_contents() {
        0
    } else {
        host.model().cells(target).into_iter().flatten().count() as u64
    };
    Ok(PastePlan {
        coordinates,
        scope: Some(host.command_scope),
        revision: host.revision().get(),
        target,
        named: named.unwrap_or(target),
        replaces,
        select_target: false,
        copied: from.map(|(from, start)| crate::copy::Copied {
            from,
            rows: copied_rows,
            columns: copied_columns,
            start: start.unwrap_or(target.first()),
            transposed: transpose,
        }),
        spilled: spilling.map(|snapshot| snapshot.spilled_in(target)).unwrap_or_default(),
        edits,
    })
}

pub use calc_value::matrix_shape;
