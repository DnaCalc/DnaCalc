//! One call of a worksheet function on CalcFunc, without a formula: which arguments are repeated over, and the cells
//! that arguments given as cells are.

use calc_func::locale::CalcEnvironment;
use calc_func::{
    ArgumentDemand, CellReader, EntryClass, EvalServices, FunctionCallScratch, FunctionCallTarget,
    FunctionFault, HostFacts, ParameterClass, PivotLookup, PreparedArguments, RandomSource,
    ReferenceText, SubtotalExclusions, TextReference, Unreadable, WeekState, WorkbookFacts, invoke,
};
use calc_value::{
    ArrayShape, CalcArray, CalcValue, CellKey, CoreRef, GridArea, IdAllocator, NumericMode,
    ReferenceLike, SheetId, WorksheetErrorCode,
};
use std::ops::ControlFlow;
use std::sync::Arc;

/// The cells of the arguments that are cells, each argument's on a sheet of its own from A1 on.
#[derive(Default)]
pub struct Cells {
    ids: IdAllocator<SheetId>,
    sheets: Vec<(SheetId, u32, Vec<CalcValue>)>,
}

impl Cells {
    /// A reference to new cells that hold `values`, row by row.
    pub fn add(&mut self, columns: u32, values: Vec<CalcValue>) -> Option<CalcValue> {
        let sheet = self.ids.issue().ok()?;
        let rows = u32::try_from(values.len()).ok()? / columns;
        let last = CellKey::new(sheet, rows, columns).ok()?;
        self.sheets.push((sheet, columns, values));
        let area = GridArea::new(CellKey::new(sheet, 1, 1).ok()?, last).ok()?;
        Some(CalcValue::reference(if rows == 1 && columns == 1 {
            ReferenceLike::cell(last)
        } else {
            ReferenceLike::from_areas(vec![area]).ok()?
        }))
    }

    fn at(&self, cell: CellKey) -> Option<&CalcValue> {
        let (_, columns, values) = self
            .sheets
            .iter()
            .find(|(sheet, ..)| *sheet == cell.sheet())?;
        let at = u64::from(cell.row() - 1) * u64::from(*columns) + u64::from(cell.column() - 1);
        values.get(usize::try_from(at).ok()?).filter(|_| cell.column() <= *columns)
    }

    /// The values a reference names: one value of one cell, an array of more.
    fn read(&self, reference: &ReferenceLike) -> CalcValue {
        let [area] = reference.areas() else {
            return CalcValue::error(WorksheetErrorCode::Value);
        };
        let (first, last) = (area.first(), area.last());
        let value = |row, column| {
            CellKey::new(first.sheet(), row, column)
                .ok()
                .and_then(|cell| self.at(cell))
                .cloned()
                .unwrap_or_else(CalcValue::empty)
        };
        if first == last {
            return value(first.row(), first.column());
        }
        let shape = ArrayShape {
            rows: (last.row() - first.row() + 1) as usize,
            cols: (last.column() - first.column() + 1) as usize,
        };
        // A whole column of cells that were not given would only be blanks beyond the last value.
        if shape.rows.saturating_mul(shape.cols) > 1 << 24 {
            return CalcValue::error(WorksheetErrorCode::Value);
        }
        let cells = (first.row()..=last.row())
            .flat_map(|row| (first.column()..=last.column()).map(move |column| (row, column)));
        CalcValue::array(
            CalcArray::new(
                shape,
                cells.map(|(row, column)| value(row, column)).collect(),
            )
            .expect("the area's shape"),
        )
    }
}

impl CellReader for &Cells {
    fn read_area(
        &mut self,
        area: GridArea,
        visit: &mut dyn FnMut(CellKey, &CalcValue) -> ControlFlow<()>,
    ) -> Result<(), Unreadable> {
        let (first, last) = (area.first(), area.last());
        let Some((sheet, columns, values)) = self
            .sheets
            .iter()
            .find(|(sheet, ..)| *sheet == first.sheet())
        else {
            return Err(Unreadable);
        };
        let rows = values.len() as u32 / columns;
        for row in first.row()..=last.row().min(rows) {
            for column in first.column()..=last.column().min(*columns) {
                let value = &values[((row - 1) * columns + column - 1) as usize];
                if !value.is_empty()
                    && visit(
                        CellKey::new(*sheet, row, column).expect("a cell of the sheet"),
                        value,
                    )
                    .is_break()
                {
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    fn subtotal_exclusions(&mut self, _: GridArea) -> Option<SubtotalExclusions> {
        Some(SubtotalExclusions::default())
    }
}

/// There is no workbook: the cells are values, on sheets without names.
struct NoWorkbook;

impl HostFacts for NoWorkbook {
    fn pivot_data_cell(
        &mut self,
        _: &str,
        _: &[GridArea],
        _: &[(String, CalcValue)],
    ) -> PivotLookup {
        PivotLookup::NotModelled
    }
    fn is_external_sheet(&mut self, _: SheetId) -> bool {
        false
    }
    fn caller(&mut self) -> Option<CellKey> {
        None
    }
    fn is_formula(&mut self, _: CellKey) -> Option<bool> {
        Some(false)
    }
    fn formula_text(&mut self, _: CellKey) -> Option<Option<String>> {
        Some(None)
    }
    fn sheet_index(&mut self, _: SheetId) -> Option<u32> {
        None
    }
    fn sheet_named(&mut self, _: &str) -> Option<SheetId> {
        None
    }
    fn sheet_name(&mut self, _: SheetId) -> Option<String> {
        None
    }
    fn sheet_count(&mut self) -> Option<u32> {
        None
    }
    fn workbook_facts(&mut self) -> Option<Arc<dyn WorkbookFacts>> {
        None
    }
}

impl ReferenceText for NoWorkbook {
    fn resolve(&mut self, _: &[u16], _: bool) -> TextReference {
        TextReference::NotModelled
    }
}

/// The week start the elements of one repeated WEEKNUM leave each other.
struct Week(Option<Option<u8>>);

impl WeekState for Week {
    fn week_start(&self) -> Option<Option<u8>> {
        self.0
    }
    fn set_week_start(&mut self, start: Option<Option<u8>>) {
        self.0 = start;
    }
}

/// The arguments of one call, and the last that the function asked for.
struct Given<'a>(&'a [CalcValue], usize);

impl PreparedArguments for Given<'_> {
    fn count(&self) -> usize {
        self.0.len()
    }
    fn argument(&mut self, index: usize) -> CalcValue {
        self.1 = self.1.max(index);
        self.0[index].clone()
    }
}

pub struct Call<'a> {
    pub target: FunctionCallTarget<'a>,
    pub cells: &'a Cells,
    pub environment: &'a CalcEnvironment,
    pub numeric: &'a NumericMode,
    pub random: &'a mut dyn RandomSource,
    /// The last argument that the last call of the function asked for.
    pub asked: usize,
}

impl Call<'_> {
    /// The function's value, with its reference, if it gives one, read.
    pub fn run(mut self, mut arguments: Vec<CalcValue>) -> Result<CalcValue, FunctionFault> {
        let target = self.target;
        let lazy = target.argument_demand();
        if !target.accepts(arguments.len()) {
            return Err(FunctionFault::ArityMismatch {
                id: target.id(),
                supplied: arguments.len(),
            });
        }
        let mut week = Week(Some(None));
        if lazy.is_lazy() {
            arguments[0] = self.value(&arguments[0]);
            // IF and CHOOSE are repeated over their first argument, IFERROR and IFNA over the second as well once it is
            // the one to give.
            if arguments[0].as_array().is_none() {
                let value = self.once(&arguments, &mut week)?;
                let falls_back = lazy == ArgumentDemand::FallbackOnError && self.asked == 1;
                if !(falls_back && self.value(&arguments[1]).as_array().is_some()) {
                    return Ok(self.finished(value));
                }
            }
            for argument in &mut arguments[1..] {
                *argument = self.value(argument);
            }
            let lifted: Vec<usize> = (0..arguments.len())
                .filter(|&index| arguments[index].as_array().is_some())
                .collect();
            return self.repeated(&arguments, &lifted, &mut week);
        }
        let mut lifted = Vec::new();
        for (index, argument) in arguments.iter_mut().enumerate() {
            let one_value = target.parameter_class(index) == Some(ParameterClass::Value);
            if one_value {
                if rejects_cells(target, index)
                    && argument
                        .as_reference()
                        .is_some_and(|given| given.areas()[0].cell_count() > 1)
                {
                    *argument = CalcValue::error(WorksheetErrorCode::Value);
                } else {
                    *argument = self.value(argument);
                }
                if calc_catalogue::arguments::bounds_computed_text(target.spelling()) {
                    *argument = bounded(argument);
                }
            }
            let takes_one = one_value || target.lifts_arrays(index);
            if argument.as_array().is_some()
                && target
                    .traits()
                    .lifts_admitted_array(index, true, takes_one, || false, || false)
            {
                lifted.push(index);
            }
        }
        // A value where the function takes only cells: the function refuses each element of every array.
        if (0..arguments.len()).any(|index| {
            takes_only_cells(target, index) && arguments[index].as_reference().is_none()
        }) {
            for (index, argument) in arguments.iter_mut().enumerate() {
                let repeats = calc_catalogue::declaration(target.id())
                    .and_then(|entry| entry.parameter(index))
                    .is_some_and(|one| one.kernel_lifts);
                if repeats {
                    *argument = self.value(argument);
                }
                if argument.as_array().is_some()
                    && (repeats || takes_only_cells(target, index))
                    && !lifted.contains(&index)
                {
                    lifted.push(index);
                }
            }
            lifted.sort_unstable();
        }
        // Every link of an array has the first name of an array of names, as in calc-fml's `lifted_elements`.
        if target.spelling() == "HYPERLINK" && lifted == [0, 1] {
            let names = arguments[1].as_array().expect("an array of names");
            arguments[1] = names.get(0, 0).cloned().unwrap_or_else(CalcValue::empty);
            lifted.pop();
        }
        if lifted.is_empty() || target.selects_whole_result(&arguments, self.numeric) {
            let value = self.once(&arguments, &mut week)?;
            return Ok(self.finished(value));
        }
        self.repeated(&arguments, &lifted, &mut week)
    }

    /// The function's value for each element of the arguments at `lifted`: a row is repeated down, a column across, and
    /// an array too small for an element is #N/A there.
    fn repeated(
        &mut self,
        arguments: &[CalcValue],
        lifted: &[usize],
        week: &mut Week,
    ) -> Result<CalcValue, FunctionFault> {
        let target = self.target;
        let mut shape = ArrayShape { rows: 1, cols: 1 };
        for index in lifted {
            let ArrayShape { rows, cols } = arguments[*index].as_array().expect("an array").shape();
            shape = ArrayShape {
                rows: shape.rows.max(rows),
                cols: shape.cols.max(cols),
            };
        }
        let count = shape
            .rows
            .checked_mul(shape.cols)
            .filter(|count| *count <= 1 << 24);
        let count = count.ok_or(FunctionFault::NotImplemented {
            id: target.id(),
            argument: None,
        })?;
        let limited: Vec<CalcValue>;
        let arguments = if calc_catalogue::arguments::bounds_lifted_text(target.spelling())
            && arguments[0].as_array().is_some()
        {
            limited = arguments.iter().map(bounded).collect();
            &limited
        } else {
            arguments
        };
        let mut element = arguments.to_vec();
        let mut results = Vec::with_capacity(count);
        // SORT, SORTBY and UNIQUE use up their data with the first array they give.
        let sorts = matches!(target.spelling(), "SORT" | "SORTBY" | "UNIQUE");
        for row in 0..shape.rows {
            for column in 0..shape.cols {
                let mut short = None;
                for &index in lifted {
                    let array = arguments[index].as_array().expect("an array");
                    let ArrayShape { rows, cols } = array.shape();
                    let given = array.get(
                        if rows == 1 { 0 } else { row },
                        if cols == 1 { 0 } else { column },
                    );
                    if given.is_none() && target.padding_precedes_call() {
                        short.get_or_insert(index);
                    }
                    element[index] = given
                        .cloned()
                        .unwrap_or_else(|| CalcValue::error(WorksheetErrorCode::NA));
                }
                if let Some(short) = short {
                    let error = element[..short]
                        .iter()
                        .find(|value| matches!(value.core_ref(), CoreRef::Error(_)));
                    results.push(
                        error
                            .cloned()
                            .unwrap_or_else(|| CalcValue::error(WorksheetErrorCode::NA)),
                    );
                    continue;
                }
                let value = self.once(&element, week)?;
                let empty = matches!(value.core_ref(), CoreRef::Error(WorksheetErrorCode::Calc))
                    && !matches!(element[0].core_ref(), CoreRef::Error(_));
                if sorts && (value.as_array().is_some() || empty) {
                    element[..2].fill(CalcValue::empty());
                }
                let traits = target.traits();
                let zeroes = traits.zero_lifted_blank
                    || traits.zero_dynamic_lifted_blank
                    || target.argument_demand() == ArgumentDemand::FallbackOnError;
                results.push(match value.core_ref() {
                    CoreRef::Reference(_) if target.spelling() == "OFFSET" => {
                        return Err(FunctionFault::NotImplemented {
                            id: target.id(),
                            argument: None,
                        });
                    }
                    CoreRef::Reference(reference) => shown(
                        self.cells
                            .read(&ReferenceLike::cell(reference.areas()[0].first())),
                    ),
                    CoreRef::Array(array) => {
                        array.get(0, 0).cloned().unwrap_or_else(CalcValue::empty)
                    }
                    CoreRef::Missing => CalcValue::number(0.0),
                    CoreRef::Empty if zeroes => CalcValue::number(0.0),
                    _ => value,
                });
            }
        }
        Ok(CalcValue::array(
            CalcArray::new(shape, results).expect("a result for each element"),
        ))
    }

    fn once(
        &mut self,
        arguments: &[CalcValue],
        week: &mut Week,
    ) -> Result<CalcValue, FunctionFault> {
        // ISFORMULA and FORMULATEXT take a value where they want a cell, and give its error or #VALUE!.
        if self.target.traits().lift_computed_array
            && self.target.parameter_class(0) == Some(ParameterClass::Reference)
            && let [value] = arguments
            && value.as_reference().is_none()
        {
            return Ok(if matches!(value.core_ref(), CoreRef::Error(_)) {
                value.clone()
            } else {
                CalcValue::error(WorksheetErrorCode::Value)
            });
        }
        let (mut cells, mut host, mut text) = (self.cells, NoWorkbook, NoWorkbook);
        let mut services = EvalServices::with_cells(self.numeric, &mut cells)
            .with_host(&mut host)
            .with_reference_text(&mut text)
            .with_environment(self.environment)
            .with_random(self.random)
            .with_week_state(week);
        let mut given = Given(arguments, 0);
        let value = invoke(
            self.target,
            &mut given,
            &mut services,
            &mut FunctionCallScratch::new(),
        );
        self.asked = given.1;
        value
    }

    /// `given` where one value is taken: the values of cells.
    fn value(&self, given: &CalcValue) -> CalcValue {
        match given.core_ref() {
            CoreRef::Reference(reference) => self.cells.read(reference),
            _ => given.clone(),
        }
    }

    /// What a cell with the call would hold: the values of cells, and 0 for a blank.
    fn finished(&self, value: CalcValue) -> CalcValue {
        let zeroes = value.as_reference().is_some() || self.target.traits().zero_array_blanks;
        let value = self.value(&value);
        match value.as_array() {
            Some(array) if zeroes => {
                let cells = array
                    .iter_row_major()
                    .map(|cell| shown(cell.clone()))
                    .collect();
                CalcValue::array(CalcArray::new(array.shape(), cells).expect("the same shape"))
            }
            Some(_) => value,
            None => shown(value),
        }
    }
}

/// A blank or left-out value as a result: 0.
fn shown(value: CalcValue) -> CalcValue {
    match value.core_ref() {
        CoreRef::Empty | CoreRef::Missing => CalcValue::number(0.0),
        _ => value,
    }
}

/// Whether the function takes only cells at this argument.
fn takes_only_cells(target: FunctionCallTarget<'_>, index: usize) -> bool {
    target.entry_class(index) == Some(EntryClass::Reference)
        || target.parameter_class(index) == Some(ParameterClass::Reference)
}

/// Whether an array for this argument is put in cells: where only cells do, and for a D function's criteria, whose
/// arrays Excel does not read.
pub fn reads_cells(target: FunctionCallTarget<'_>, index: usize) -> bool {
    takes_only_cells(target, index) || target.traits().computed_criteria && index == 2
}

/// Whether more than one cell is #VALUE! at this argument, where an array is repeated over.
fn rejects_cells(target: FunctionCallTarget<'_>, index: usize) -> bool {
    target.traits().reject_multi_cell_reference
        || calc_catalogue::declaration(target.id()).is_some_and(|entry| {
            calc_catalogue::rejects_multi_cell_reference(entry, index)
                || calc_catalogue::refuses_range_by_turns(entry, index)
        })
}

/// A value that some functions take only up to 255 characters of text.
fn bounded(value: &CalcValue) -> CalcValue {
    let one = |value: &CalcValue| match value.core_ref() {
        CoreRef::Text(text) if text.len_utf16_code_units() > 255 => {
            CalcValue::error(WorksheetErrorCode::Value)
        }
        _ => value.clone(),
    };
    match value.as_array() {
        Some(array) => CalcValue::array(
            CalcArray::new(array.shape(), array.iter_row_major().map(one).collect())
                .expect("the same shape"),
        ),
        None => one(value),
    }
}
