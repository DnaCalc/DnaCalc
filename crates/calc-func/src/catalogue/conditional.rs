//! The conditional aggregate family fragment: COUNTIF, COUNTIFS, SUMIF, SUMIFS, AVERAGEIF,
//! AVERAGEIFS, MAXIFS and MINIFS, their criteria language and their kernels.
//!
//! A call pairs criteria ranges with criteria. Each criteria range is a reference of one area; the
//! cells of all of a call's ranges are aligned by their row-major offset inside their own area, so
//! ranges of one shape need not share a position. SUMIF and AVERAGEIF shape their third argument
//! from its top-left cell to the criteria range's size; the *IFS functions require every range to
//! have the target range's shape (COUNTIFS: the first criteria range's) and return #VALUE!
//! otherwise, decided before any cell or criterion is read. A range argument that is not a
//! reference ends the call in ReferenceRequired, and a reference of several areas is #VALUE!,
//! before any criterion is read (dc-b1l, measured in Excel 16.0.20430 on 2026-10-25: a union at
//! any range of each function, with a text or an error criterion). A shaped third argument may
//! extend past the reference the formula gives: the call reads the cells past it through the
//! cell reader, and the engine files every area an evaluation read beyond its placed references
//! as a dynamic prerequisite (L2), so a change there recalculates the formula. Past the last row
//! of the sheet it holds no cells (Excel: SUMIF(B3:B6,"a",A1048575) adds A1048576 alone), nor past
//! the last column, each criteria cell pairing with the target cell at its own row and column
//! (Excel: SUMIF(G1:I2,">0",XFC1) adds XFC1:XFD2).
//!
//! A criterion is read once, before any range. A reference criterion is dereferenced through the
//! cell reader, a blank cell reading as Empty. A number, a logical, an error, or Empty or an
//! omitted argument (both 0) asks for equality. Text longer than 255 characters, operator
//! included, is #VALUE!. Otherwise text may start with an operator (=, <>, <, >, <=, >=; none is
//! =) followed by its operand: nothing (`""` matches blank cells and empty text, `=` blank cells
//! only, `<>` every cell but a blank one, and <, <=, > or >= no cell), an error literal, a
//! wildcard pattern ([`wildcard`]) when = or <> is followed by text holding * or ? (there ~
//! takes any next character literally and a final ~ is dropped; without * or ? a ~ is text), else a number when the operand reads as one by worksheet number coercion, a logical
//! when it spells TRUE or FALSE, and text otherwise (a label such as 2016-17 Winter, which
//! coercion finds is no number, is text). An array criterion, or a reference of several cells, is
//! answered element by element ([`lift`]). An operand that coercion refuses (number text by locale
//! rules) is not modelled. Only the seven error literals up to #N/A and #GETTING_DATA name errors:
//! a criterion spelling #SPILL!, #CALC! or another error Excel added after #N/A meets no cell, and
//! with <> every cell ([`Criterion::Unwritten`]).
//!
//! A cell meets a criterion by kind. A number criterion compares numbers; text meets it under =
//! when the text reads as that number, never under <, <=, > or >=, and always under <>. A text
//! criterion compares text; a logical criterion logicals, FALSE below TRUE; an error criterion
//! errors, in the order #NULL!, #DIV/0!, #VALUE!, #REF!, #NAME?, #NUM!, #N/A, #GETTING_DATA,
//! #SPILL!, #FIELD!, #CALC! (XMATCH's order); a cell of another kind does not meet it. Apart from text under a number criterion, <> holds exactly where =
//! does not, blank cells included. Numbers compare by the comparison operators' rule and text by
//! their text rule, so where that rule refuses (text holding a character beyond its collation's
//! repertoire, and nearly equal numbers in the bands where Excel's rounding departs from the exact
//! one) the cell's verdict is unknown; a pattern's literal runs match stretches of their own
//! length that the comparison holds equal (so ß matches no ss), unknown where it cannot decide. The verdict is also unknown for text
//! that coercion refuses against = a number, and for #BUSY!, #BLOCKED! or #CONNECT! ordered against
//! another error; text spelling TRUE or FALSE is text, which no logical criterion meets. Text of any
//! length compares, and text spelling an error literal is text, which no error criterion meets. A row's verdict is no when any criterion rules it
//! out, else unknown when any verdict is unknown. A call refuses as not modelled when an unknown
//! row decides its result: any such row for a count, and for the others one whose target cell
//! holds a number or an error.
//!
//! The kernels read every range through the services' cell reader, which visits the cells that
//! hold a value (a blank cell it visits as Empty is blank), so a call's work and memory follow the
//! cells the reader visits and not the ranges' size: a criteria range keeps one verdict per
//! visited cell, a blank cell takes the criterion's verdict on a blank, and a count adds the
//! blank rows of all ranges at once. The ranges are read in argument order, the target last
//! unless it is a criteria range already read. In the target, numbers are used and text,
//! logicals and blank cells are skipped; the first error in a matched row, in row-major order, is
//! the result. Comparing two different numbers and reading number text are arithmetic sites, as
//! they are for the comparison operators and for coercion. The sums and averages are a
//! sequential left fold from 0 in row-major order, each operation an arithmetic site; every site
//! rounds under the call's numeric mode, so under Exact, which has no implementation, a call that
//! reaches one is refused with ExactUnavailable. The extremes choose without rounding.

use super::aggregate::{read_reference_by, reader};
use super::comparison::{self, Want};
use super::wildcard::{self, Pattern};
use crate::call::{Alike, EvalServices, FunctionFault, HeldCells, KeptRange};
use crate::coerce;
use crate::kernel::{Exit, Site, Step};
use crate::value::CalcArray;
use crate::value::{
    CalcValue, CellKey, CoreRef, ExcelText, GridArea, MAX_COLUMNS, MAX_ROWS, ReferenceLike,
    WorksheetErrorCode,
};
use std::cmp::Ordering;
use std::sync::Arc;

/// The longest criterion text, operator and escapes included, in UTF-16 code units: a longer one
/// is #VALUE! (a 255-character criterion from a cell or a concatenation is read, 256 is #VALUE!).
/// A cell's text of any length is compared (Excel 16.0.20625, lane fxc1 2026-12-11), whatever
/// Excel's pages for SUMIF and COUNTIF say about results beyond 255 characters.
const LONGEST_TEXT: usize = 255;

use calc_catalogue::conditional::{
    AVERAGEIF, AVERAGEIFS, CODE, COUNTIF, COUNTIFS, ENTRIES as DECLARATIONS, MAXIFS, MINIFS, SUMIF,
    SUMIFS,
};

attach_eager_family! {
    code: CODE; declarations: DECLARATIONS;
    COUNTIF => countif_lifted;
    COUNTIFS => countifs_lifted;
    SUMIF => sumif_lifted;
    SUMIFS => sumifs_lifted;
    AVERAGEIF => averageif_lifted;
    AVERAGEIFS => averageifs_lifted;
    MAXIFS => maxifs_lifted;
    MINIFS => minifs_lifted;
}

/// A detached inspection of a conditional calculation using the kernel's verdicts.
pub trait ConditionalObserver {
    /// Admit the full scan before the observer receives verdicts. False ends the diagnostic call.
    fn begin(&mut self, id: super::FunctionId, ranges: &[GridArea], target: Option<GridArea>) -> bool;

    /// The verdict of every criterion at a row-major offset. False ends the diagnostic call.
    fn observe(&mut self, offset: u64, verdicts: &[CriterionVerdict]) -> bool;

    /// The winning offset when the kernel chooses one position from its candidates.
    fn selected(&mut self, _offset: u64) {}
}

/// The call once per element when a criterion (or an argument of a CUBE function that the catalogue
/// declares so) is an array or a reference of several cells: an
/// array of the answers, as tall as the tallest such criterion and as wide as the widest. A
/// criterion of one row or one column is repeated over the others, so a column of names against
/// a row of months fills a table; past the end of a longer one the criterion is the value #N/A,
/// which finds the #N/A cells (Excel 16.0, 2026-12-16, Touchstone sheet cases:
/// `=SUMIFS(AA1:AA6,Y1:Y6,{"a";"b";"c"},Z1:Z6,{1;2})` adds, in its third row, the rows holding "c"
/// and #N/A). A cell of a criteria reference is passed as a one-cell reference.
/// Lifted positions follow the catalogue declaration (`Parameter::kernel_lifts` with `ArgumentGroups`).
pub(super) fn lift(
    id: super::FunctionId,
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
    kernel: impl Fn(&[CalcValue], &mut EvalServices<'_>) -> Result<CalcValue, FunctionFault>,
) -> Result<CalcValue, FunctionFault> {
    enum Many<'a> {
        Array(&'a CalcArray),
        Area(GridArea),
    }
    let entry = calc_catalogue::declaration(id).expect("conditional entry is declared");
    let many: Vec<(usize, Many<'_>)> = arguments
        .iter()
        .enumerate()
        .filter(|(index, _)| {
            entry
                .parameter(*index)
                .is_some_and(|parameter| parameter.kernel_lifts)
        })
        .filter_map(|(index, value)| match value.core_ref() {
            CoreRef::Array(array) => Some((index, Many::Array(array))),
            CoreRef::Reference(reference) => match reference.areas() {
                [area] if area.cell_count() > 1 => Some((index, Many::Area(*area))),
                _ => None,
            },
            _ => None,
        })
        .collect();
    if many.is_empty() {
        return kernel(arguments, services);
    }
    let shape_of = |m: &Many<'_>| match m {
        Many::Array(array) => (array.shape().rows, array.shape().cols),
        Many::Area(area) => (area.row_count() as usize, area.column_count() as usize),
    };
    let rows = many.iter().map(|(_, m)| shape_of(m).0).max().unwrap_or(1);
    let cols = many.iter().map(|(_, m)| shape_of(m).1).max().unwrap_or(1);
    if rows.saturating_mul(cols) > 1 << 20 {
        return Err(FunctionFault::NotImplemented { id, argument: Some(many[0].0) });
    }
    let outer = services.kept_ranges.replace(Vec::new());
    let cells = lifted(arguments, services, kernel, (rows, cols), |r, c, call| {
        for (index, m) in &many {
            let (h, w) = shape_of(m);
            let (r, c) = (if h == 1 { 0 } else { r }, if w == 1 { 0 } else { c });
            call[*index] = if r >= h || c >= w {
                CalcValue::error(WorksheetErrorCode::NA)
            } else {
                match m {
                    Many::Array(array) => array.get(r, c).cloned().expect("inside the array"),
                    Many::Area(area) => {
                        let first = area.first();
                        let cell = CellKey::new(area.sheet(), first.row() + r as u32, first.column() + c as u32)
                            .expect("inside the area");
                        CalcValue::reference(ReferenceLike::cell(cell))
                    }
                }
            };
        }
    });
    services.kept_ranges = outer;
    let cells = cells?;
    Ok(CalcValue::array(
        CalcArray::new(crate::value::ArrayShape { rows, cols }, cells).expect("one answer per position"),
    ))
}

/// The kernel's answer at each position of `shape`, `place` putting that position's arguments in the
/// call.
fn lifted(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
    kernel: impl Fn(&[CalcValue], &mut EvalServices<'_>) -> Result<CalcValue, FunctionFault>,
    (rows, cols): (usize, usize),
    place: impl Fn(usize, usize, &mut [CalcValue]),
) -> Result<Vec<CalcValue>, FunctionFault> {
    let mut cells = Vec::with_capacity(rows * cols);
    let mut call = arguments.to_vec();
    for r in 0..rows {
        for c in 0..cols {
            place(r, c, &mut call);
            cells.push(kernel(&call, services)?);
        }
    }
    Ok(cells)
}

fn countif_lifted(a: &[CalcValue], sv: &mut EvalServices<'_>) -> Result<CalcValue, FunctionFault> {
    lift(COUNTIF, a, sv, countif)
}
fn countifs_lifted(a: &[CalcValue], sv: &mut EvalServices<'_>) -> Result<CalcValue, FunctionFault> {
    lift(COUNTIFS, a, sv, countifs)
}
fn sumif_lifted(a: &[CalcValue], sv: &mut EvalServices<'_>) -> Result<CalcValue, FunctionFault> {
    lift(SUMIF, a, sv, sumif)
}
fn sumifs_lifted(a: &[CalcValue], sv: &mut EvalServices<'_>) -> Result<CalcValue, FunctionFault> {
    lift(SUMIFS, a, sv, sumifs)
}
fn averageif_lifted(a: &[CalcValue], sv: &mut EvalServices<'_>) -> Result<CalcValue, FunctionFault> {
    lift(AVERAGEIF, a, sv, averageif)
}
fn averageifs_lifted(a: &[CalcValue], sv: &mut EvalServices<'_>) -> Result<CalcValue, FunctionFault> {
    lift(AVERAGEIFS, a, sv, averageifs)
}
fn maxifs_lifted(a: &[CalcValue], sv: &mut EvalServices<'_>) -> Result<CalcValue, FunctionFault> {
    lift(MAXIFS, a, sv, maxifs)
}
fn minifs_lifted(a: &[CalcValue], sv: &mut EvalServices<'_>) -> Result<CalcValue, FunctionFault> {
    lift(MINIFS, a, sv, minifs)
}

/// COUNTIF: the cells of the range that meet the criterion.
fn countif(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(COUNTIF, services);
    Site::finish(single(&site, arguments, services, false).and_then(|plan| {
        let mut kept = Vec::new();
        if let Some(rows) = plan.rows_from_kept(&site, services, &mut kept) {
            return site.number(rows.len() as f64);
        }
        let conditions = plan.read_conditions(&site, services, &kept)?;
        count(&site, &conditions, plan.size)
    }))
}

/// COUNTIFS: the positions at which every criteria range's cell meets its criterion.
fn countifs(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(COUNTIFS, services);
    Site::finish(pairs(&site, arguments, services, false).and_then(|plan| {
        let mut kept = Vec::new();
        if let Some(rows) = plan.rows_from_kept(&site, services, &mut kept) {
            return site.number(rows.len() as f64);
        }
        plan.admit_observation(&site, services)?;
        let conditions = plan.read_conditions(&site, services, &kept)?;
        plan.observe(&site, services, &conditions)?;
        count(&site, &conditions, plan.size)
    }))
}

/// SUMIF: the numbers of the sum range, or of the range when it is omitted, in the rows whose
/// range cell meets the criterion, added from 0. A total that overflows is #NUM!.
fn sumif(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(SUMIF, services);
    Site::finish(
        single(&site, arguments, services, true).and_then(|plan| total(&site, &plan, services)),
    )
}

/// SUMIFS: SUMIF over the rows that meet every criterion.
fn sumifs(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(SUMIFS, services);
    Site::finish(
        pairs(&site, arguments, services, true).and_then(|plan| total(&site, &plan, services)),
    )
}

/// AVERAGEIF: the matched numbers added from 0 and divided by how many there are; #DIV/0! when
/// there is none.
fn averageif(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(AVERAGEIF, services);
    Site::finish(
        single(&site, arguments, services, true).and_then(|plan| mean(&site, &plan, services)),
    )
}

/// AVERAGEIFS: AVERAGEIF over the rows that meet every criterion.
fn averageifs(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(AVERAGEIFS, services);
    Site::finish(
        pairs(&site, arguments, services, true).and_then(|plan| mean(&site, &plan, services)),
    )
}

/// MAXIFS: the largest matched number, or 0 when there is none.
fn maxifs(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(MAXIFS, services);
    Site::finish(
        pairs(&site, arguments, services, true)
            .and_then(|plan| extreme(&site, &plan, services, false)),
    )
}

/// MINIFS: the smallest matched number, or 0 when there is none.
fn minifs(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(MINIFS, services);
    Site::finish(
        pairs(&site, arguments, services, true)
            .and_then(|plan| extreme(&site, &plan, services, true)),
    )
}

fn total(site: &Site<'_>, plan: &Plan, services: &mut EvalServices<'_>) -> Step<CalcValue> {
    let mut total = 0.0;
    plan.each_matched(site, services, &mut |n, overflow| {
        if overflow.is_some() {
            total = f64::INFINITY;
        } else {
            total = site.add(total, n)?;
        }
        Ok(())
    })?;
    // SUMIF and SUMIFS keep a subnormal cancellation, as SUM does (dc-jkw0c).
    super::kit::out_with_subnormal(site, Ok(total))
}

fn mean(site: &Site<'_>, plan: &Plan, services: &mut EvalServices<'_>) -> Step<CalcValue> {
    let (mut total, mut counted) = (0.0, 0u64);
    plan.each_matched(site, services, &mut |n, overflow| {
        if overflow.is_some() {
            total = f64::INFINITY;
        } else {
            total = site.add(total, n)?;
        }
        counted += 1;
        Ok(())
    })?;
    // A count is below 2^53, so it converts to binary64 exactly.
    super::kit::out_flushing_subnormal(site, Ok(site.divide(total, counted as f64)?))
}

fn extreme(
    site: &Site<'_>,
    plan: &Plan,
    services: &mut EvalServices<'_>,
    is_min: bool,
) -> Step<CalcValue> {
    let mut best: Option<CalcValue> = None;
    plan.each_matched(site, services, &mut |n, overflow| {
        let replace = match &best {
            None => true,
            Some(prior) => {
                let order = if prior.is_excel_overflow() || overflow.is_some() {
                    comparison::overflow_numbers(
                        site,
                        n,
                        prior.as_number().expect("selected number"),
                    )?
                } else {
                    n.total_cmp(&prior.as_number().expect("selected number"))
                };
                if is_min {
                    order.is_lt()
                } else {
                    order.is_gt()
                }
            }
        };
        if replace {
            best = Some(match overflow {
                Some(value) => value.clone(),
                None => CalcValue::number(n),
            });
        }
        Ok(())
    })?;
    // The number chosen is published as it was read, a subnormal too (Excel 16.0.20625, cfr2
    // N06: `=MAXIFS(F1:F8,E1:E8,"s2")` is 2^-1062 over 2^-1062 and 0, `=MINIFS(...,"s1")` 2^-1023).
    match best {
        Some(value) if value.is_excel_overflow() => Ok(value),
        Some(value) => super::kit::out_chosen(site, value.as_number().expect("selected number")),
        None => site.number(0.0),
    }
}

// ---------------------------------------------------------------------------------------------
// What a call reads.

/// A range argument: its argument index, its one area, and the columns its cells' offsets count
/// in (the area's own, or for a target cut at the sheet's last column the criteria range's).
#[derive(Clone, Copy)]
struct Range {
    index: usize,
    area: GridArea,
    width: u32,
}

impl Range {
    fn of(index: usize, area: GridArea) -> Self {
        Range { index, area, width: area.column_count() }
    }

    /// Whether its cells' offsets count in the area's own columns.
    fn is_whole(self) -> bool {
        self.width == self.area.column_count()
    }

    fn shape(self) -> (u32, u32) {
        (self.area.row_count(), self.area.column_count())
    }
}

/// A call's criteria ranges with their criteria, its target range (for every function but the
/// counts) and the number of cells of each range.
struct Plan {
    conditions: Vec<(Range, Criterion)>,
    target: Option<Range>,
    size: u64,
}

/// The reference argument at `index` as a range of one area.
fn range(
    site: &Site<'_>,
    services: &mut EvalServices<'_>,
    arguments: &[CalcValue],
    index: usize,
) -> Step<Range> {
    let CoreRef::Reference(reference) = arguments[index].core_ref() else {
        return Err(Exit::Fault(FunctionFault::ReferenceRequired {
            id: site.id(),
            index,
        }));
    };
    match reference.areas() {
        // dc-ylr: Excel gives the conditional family #VALUE! for a range of a closed workbook.
        [area]
            if services
                .host()
                .is_some_and(|host| host.is_external_sheet(area.sheet())) =>
        {
            Err(Exit::Error(WorksheetErrorCode::Value))
        }
        [area] => Ok(Range::of(index, *area)),
        _ => Err(Exit::Error(WorksheetErrorCode::Value)),
    }
}

/// The plan of COUNTIF (no target), SUMIF and AVERAGEIF: the range, its criterion, and the
/// target, which is the range when the third argument is omitted and otherwise the third
/// argument's top-left cell extended to the range's size, cut at the sheet's last row and last
/// column. A criteria cell pairs with the target cell at its row and column; one past the cut has
/// none (Excel 16.0.20625, sweep280 look.b and whole/w6-groupby, G1:I2 holding 1, 3, "t" over 10,
/// 30, 99 and XFC1:XFD2 10, 20 over 100, 200: `=SUMIF(G1:I2,">0",XFC1)` is 330,
/// `=SUMIF(G1:I2,">0",XFD1)` 220 and `=AVERAGEIF(G1:I2,">0",XFC1)` 82.5).
fn single(
    site: &Site<'_>,
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
    with_target: bool,
) -> Step<Plan> {
    let criteria_range = range(site, services, arguments, 0)?;
    let target = match (with_target, arguments.get(2)) {
        (false, _) => None,
        (true, None) => Some(criteria_range),
        (true, Some(_)) => {
            // The target takes the criteria range's shape from its first cell, cut at the sheet's
            // last row and column; a criteria cell past the cut has no target cell (Excel
            // 16.0.20625, sweep280 look.b: with 1, 3 and a text in G1:I1 and 10, 20 in XFC1:XFD1,
            // `=SUMIF(G1:I1,">0",XFC1)` is 30, `=SUMIF(G1:I1,">0",XFD1)` 20 and
            // `=AVERAGEIF(G1:I1,">0",XFC1)` 15).
            let given = range(site, services, arguments, 2)?;
            let (rows, columns) = criteria_range.shape();
            // The cells beyond the given ones are no precedents in Excel, which calculates the formula every time
            // instead (VOLATILITY.md, section 3; engine case cw-filtervolatile-sumif).
            if (given.area.row_count() < rows || given.area.column_count() < columns)
                && let Some(host) = services.host()
            {
                host.calculated_each_time();
            }
            let first = given.area.first();
            let last_column = (u64::from(first.column()) + u64::from(columns) - 1).min(u64::from(MAX_COLUMNS));
            let last_row = (u64::from(first.row()) + u64::from(rows) - 1).min(u64::from(MAX_ROWS));
            let last = CellKey::new(first.sheet(), last_row as u32, last_column as u32)
                .expect("a cell on the sheet");
            let area = GridArea::new(first, last).expect("an area from the given first cell");
            Some(Range { index: 2, area, width: columns })
        }
    };
    let criterion = criterion(site, services, 1, &arguments[1])?;
    Ok(Plan {
        conditions: vec![(criteria_range, criterion)],
        target,
        size: criteria_range.area.cell_count(),
    })
}

/// The plan of an *IFS function: its pairs from argument 1 behind the target range (argument 0)
/// when `with_target`, from argument 0 otherwise. A count of arguments that does not form pairs
/// is an arity the entry does not admit. Every range must have the first range's shape.
fn pairs(
    site: &Site<'_>,
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
    with_target: bool,
) -> Step<Plan> {
    let first_pair = usize::from(with_target);
    if !(arguments.len() - first_pair).is_multiple_of(2) {
        return Err(Exit::Fault(FunctionFault::ArityMismatch {
            id: site.id(),
            supplied: arguments.len(),
        }));
    }
    let target = if with_target {
        Some(range(site, services, arguments, 0)?)
    } else {
        None
    };
    let mut ranges = Vec::with_capacity((arguments.len() - first_pair) / 2);
    for index in (first_pair..arguments.len()).step_by(2) {
        ranges.push(range(site, services, arguments, index)?);
    }
    let shape = target.unwrap_or(ranges[0]).shape();
    if ranges.iter().any(|range| range.shape() != shape) {
        return Err(Exit::Error(WorksheetErrorCode::Value));
    }
    let mut conditions = Vec::with_capacity(ranges.len());
    for range in ranges {
        let index = range.index + 1;
        conditions.push((range, criterion(site, services, index, &arguments[index])?));
    }
    Ok(Plan {
        conditions,
        target,
        size: u64::from(shape.0) * u64::from(shape.1),
    })
}

/// One criteria range's verdicts: at each cell the reader visited with a value, by row-major
/// offset in increasing order, and at a blank cell.
struct Verdicts {
    index: usize,
    held: Vec<(u64, Match)>,
    blank: Match,
}

/// A target cell that a matched row uses: a number, a qualified overflow number, or an error,
/// which is the result.
#[derive(Clone)]
enum Used {
    Number(f64),
    Overflow(CalcValue),
    Error(WorksheetErrorCode),
}

impl Plan {
    fn inspecting(site: &Site<'_>) -> bool {
        matches!(site.id(), COUNTIFS | SUMIFS | AVERAGEIFS)
    }

    fn admit_observation(&self, site: &Site<'_>, services: &mut EvalServices<'_>) -> Step<()> {
        if Self::inspecting(site) && let Some(observer) = services.conditional_observer() {
            let ranges: Vec<_> = self.conditions.iter().map(|(range, _)| range.area).collect();
            if !observer.begin(site.id(), &ranges, self.target.map(|range| range.area)) {
                return Err(site.not_modelled(None));
            }
        }
        Ok(())
    }

    fn observe(&self, site: &Site<'_>, services: &mut EvalServices<'_>, conditions: &[Verdicts]) -> Step<()> {
        if Self::inspecting(site) && let Some(observer) = services.conditional_observer() {
            let mut cursors = vec![0; conditions.len()];
            let mut decisions = Vec::with_capacity(conditions.len());
            for offset in 0..self.size {
                decisions.clear();
                decisions.extend(conditions.iter().zip(&mut cursors).map(|(verdicts, cursor)| {
                    verdict_at(verdicts, cursor, offset)
                }));
                if !observer.observe(offset, &decisions) {
                    return Err(site.not_modelled(None));
                }
            }
        }
        Ok(())
    }

    /// The offsets, in order, of the rows that every criterion matches, where earlier calls left the cells of all
    /// criteria ranges: each value there is tested once, and only the rows that the first criterion matches are
    /// looked at. `None` where a verdict is not known or blank cells match the first. The cells asked for are put
    /// in `kept`, in argument order: asked for again they would count as read twice.
    fn rows_from_kept(
        &self,
        site: &Site<'_>,
        services: &mut EvalServices<'_>,
        kept: &mut Vec<Arc<HeldCells>>,
    ) -> Option<Vec<u64>> {
        if services.conditional_observer().is_some() {
            return None;
        }
        let mut rows: Option<Vec<u64>> = None;
        for (range, criterion) in &self.conditions {
            let held = held_cells(services, *range)?;
            kept.push(held.clone());
            let (cells, alike) = (held.cells(), held.alike());
            let test = |value: &CalcValue| match criterion.verdict(site, range.index, value) {
                Ok(Match::Yes) => Some(true),
                Ok(Match::No) => Some(false),
                Ok(Match::Unknown) | Err(_) => None,
            };
            let first_of = |group| &cells[alike.members(group)[0] as usize].1;
            let matches = (0..alike.groups()).map(|group| test(first_of(group))).collect::<Option<Vec<bool>>>()?;
            let blank = test(&CalcValue::empty())?;
            match &mut rows {
                None if blank => return None,
                None => {
                    let matching: Vec<usize> = (0..matches.len()).filter(|group| matches[*group]).collect();
                    let mut found: Vec<u32> = matching.iter().flat_map(|group| alike.members(*group)).copied().collect();
                    if matching.len() > 1 {
                        found.sort_unstable();
                    }
                    rows = Some(found.into_iter().map(|cell| cells[cell as usize].0).collect());
                }
                Some(rows) => rows.retain(|at| held.at(*at).map_or(blank, |cell| matches[alike.group[cell] as usize])),
            }
        }
        rows
    }

    /// Reads every criteria range, in argument order, into its verdicts; the first ones are `kept` already.
    fn read_conditions(
        &self,
        site: &Site<'_>,
        services: &mut EvalServices<'_>,
        kept: &[Arc<HeldCells>],
    ) -> Step<Vec<Verdicts>> {
        let mut all = Vec::with_capacity(self.conditions.len());
        for (index, (range, criterion)) in self.conditions.iter().enumerate() {
            let read = verdicts(site, services, *range, kept.get(index).cloned(), criterion, &all, None)?;
            all.push(read);
        }
        Ok(all)
    }

    /// Calls `take` with every number (and optional qualified overflow CalcValue) of the target in
    /// a row that every criterion matches, in row-major order; the first error in such a row is
    /// the result.
    fn each_matched(
        &self,
        site: &Site<'_>,
        services: &mut EvalServices<'_>,
        take: &mut dyn FnMut(f64, Option<&CalcValue>) -> Step<()>,
    ) -> Step<()> {
        let target = self.target.expect("a function with a target range");
        let mut asked = Vec::new();
        let rows = self.rows_from_kept(site, services, &mut asked);
        // The target may be one of the criteria ranges, which are read already.
        let same = self.conditions.iter().position(|(range, _)| range.area == target.area);
        let cells = match (&rows, same) {
            (None, _) => None,
            (Some(_), Some(same)) => Some(asked[same].clone()),
            (Some(_), None) => held_cells(services, target),
        };
        if let (Some(rows), Some(cells)) = (rows, cells.as_ref().filter(|cells| cells.is_plain())) {
            for at in rows {
                match cells.at(at).map(|cell| used(site, target.index, &cells.cells()[cell].1)).transpose()?.flatten() {
                    Some(Used::Number(n)) => take(n, None)?,
                    Some(Used::Error(code)) => return Err(Exit::Error(code)),
                    Some(Used::Overflow(_)) | None => {}
                }
            }
            return Ok(());
        }
        self.admit_observation(site, services)?;
        let mut used: Option<Vec<(u64, Used)>> = None;
        let mut conditions = Vec::with_capacity(self.conditions.len());
        for (index, (range, criterion)) in self.conditions.iter().enumerate() {
            let keep = used.is_none() && range.area == target.area;
            let mut kept = Vec::new();
            let known = asked.get(index).cloned();
            let read = verdicts(site, services, *range, known, criterion, &conditions, keep.then_some(&mut kept))?;
            conditions.push(read);
            if keep {
                used = Some(kept);
            }
        }
        let used = match used {
            Some(used) => used,
            None => target_cells(site, services, target, cells, &conditions)?,
        };
        self.observe(site, services, &conditions)?;
        let mut cursors = vec![0usize; conditions.len()];
        for (offset, cell) in used {
            match row(&conditions, &mut cursors, offset) {
                Row::Yes => match cell {
                    Used::Number(n) => take(n, None)?,
                    Used::Overflow(value) => {
                        take(value.as_number().expect("qualified overflow"), Some(&value))?
                    }
                    Used::Error(code) => return Err(Exit::Error(code)),
                },
                Row::No => {}
                Row::Unknown(index) => return Err(site.not_modelled(Some(index))),
            }
        }
        Ok(())
    }
}

/// The verdict of one row across the criteria ranges.
enum Row {
    Yes,
    No,
    /// No criterion rules the row out, and the verdict of the range at this argument is unknown.
    Unknown(usize),
}

/// The verdict of the row at `offset`, at or past every cursor's position: each range's verdict
/// at a cell it holds there, else its verdict on a blank. Moves each cursor to its first held
/// cell at or past `offset`.
fn row(conditions: &[Verdicts], cursors: &mut [usize], offset: u64) -> Row {
    let mut unknown = None;
    for (verdicts, cursor) in conditions.iter().zip(cursors.iter_mut()) {
        match verdict_at(verdicts, cursor, offset) {
            Match::No => return Row::No,
            Match::Unknown => {
                unknown.get_or_insert(verdicts.index);
            }
            Match::Yes => {}
        }
    }
    match unknown {
        Some(index) => Row::Unknown(index),
        None => Row::Yes,
    }
}

fn verdict_at(verdicts: &Verdicts, cursor: &mut usize, offset: u64) -> Match {
    while verdicts.held.get(*cursor).is_some_and(|&(at, _)| at < offset) {
        *cursor += 1;
    }
    match verdicts.held.get(*cursor) {
        Some(&(at, verdict)) if at == offset => verdict,
        _ => verdicts.blank,
    }
}

/// The positions, among `size`, at which every range's verdict is yes. The rows where some range
/// holds a value are taken one by one, in offset order; the rest are blank in every range and are
/// counted at once.
fn count(site: &Site<'_>, conditions: &[Verdicts], size: u64) -> Step<CalcValue> {
    let mut cursors = vec![0usize; conditions.len()];
    let (mut counted, mut held) = (0u64, 0u64);
    while let Some(offset) = conditions
        .iter()
        .zip(&cursors)
        .filter_map(|(verdicts, &cursor)| verdicts.held.get(cursor).map(|&(at, _)| at))
        .min()
    {
        held += 1;
        match row(conditions, &mut cursors, offset) {
            Row::Yes => counted += 1,
            Row::No => {}
            Row::Unknown(index) => return Err(site.not_modelled(Some(index))),
        }
        for (verdicts, cursor) in conditions.iter().zip(cursors.iter_mut()) {
            if verdicts
                .held
                .get(*cursor)
                .is_some_and(|&(at, _)| at == offset)
            {
                *cursor += 1;
            }
        }
    }
    if conditions
        .iter()
        .all(|verdicts| verdicts.blank == Match::Yes)
    {
        counted += size - held;
    }
    // At most 2^34 cells, which binary64 holds exactly.
    site.number(counted as f64)
}

/// The row-major offset of `key` in `area`.
fn offset(area: GridArea, width: u32, key: CellKey) -> u64 {
    let first = area.first();
    u64::from(key.row() - first.row()) * u64::from(width) + u64::from(key.column() - first.column())
}

/// The cells of `range` as an earlier read of all of it gave them: one for another criterion of this call
/// ([`EvalServices::kept_ranges`]), or one of another call that left them with the reader.
fn held_cells(services: &mut EvalServices<'_>, range: Range) -> Option<Arc<HeldCells>> {
    if range.area.cell_count() < 2 {
        return None;
    }
    let same = |known: &&KeptRange| known.area == range.area && known.width == range.width;
    if let Some(known) = services.kept_ranges.iter().flatten().find(same) {
        return Some(known.held.clone());
    }
    let held = services.cells().filter(|_| range.is_whole())?.shared_cells(range.area, false)?;
    if let Some(kept) = &mut services.kept_ranges {
        kept.push(KeptRange { area: range.area, width: range.width, held: held.clone() });
    }
    Some(held)
}

/// Reads `range` through the cell reader, which has no earlier read of it ([`held_cells`]), calling `visit`
/// with the offset and value of each cell visited with a value, in increasing offset order. A reader that
/// visits a cell outside the area or out of row-major order cannot supply it. What was read is kept where
/// another criterion or another call will ask for it again. With `ready` the caller can do without the cells
/// that can't be given yet ([`CellReader::read_ready_area`](crate::call::CellReader::read_ready_area)).
fn read_range(
    site: &Site<'_>,
    services: &mut EvalServices<'_>,
    range: Range,
    ready: bool,
    visit: &mut dyn FnMut(u64, &CalcValue) -> Step<()>,
) -> Step<()> {
    let shares = range.area.cell_count() > 1
        && range.is_whole()
        && services.cells().is_some_and(|cells| cells.wants_cells(range.area));
    let again = range.area.cell_count() > 1 && services.kept_ranges.is_some();
    if !shares && !again {
        return read_range_cells(site, services, range, ready, visit);
    }
    let mut held = Vec::new();
    read_range_cells(site, services, range, ready, &mut |at, value| {
        held.push((at, value.clone()));
        visit(at, value)
    })?;
    let held = Arc::new(HeldCells::new(held));
    if shares && let Some(cells) = services.cells() {
        cells.keep_cells(range.area, held.clone());
    }
    if let Some(kept) = &mut services.kept_ranges {
        kept.push(KeptRange { area: range.area, width: range.width, held });
    }
    Ok(())
}

fn read_range_cells(
    site: &Site<'_>,
    services: &mut EvalServices<'_>,
    range: Range,
    ready: bool,
    visit: &mut dyn FnMut(u64, &CalcValue) -> Step<()>,
) -> Step<()> {
    let cells = reader(site, services, range.index)?;
    let reference = ReferenceLike::area(range.area);
    let mut last: Option<u64> = None;
    read_reference_by(
        site,
        cells,
        &reference,
        range.index,
        ready,
        &mut |area, key, value| {
            if matches!(value.core_ref(), CoreRef::Empty | CoreRef::Missing) {
                return Ok(());
            }
            let at = offset(area, range.width, key);
            if last.is_some_and(|last| last >= at) {
                return Err(Exit::Fault(FunctionFault::ReferenceUnreadable {
                    id: site.id(),
                    index: range.index,
                }));
            }
            last = Some(at);
            visit(at, value)
        },
    )
}

/// The groups of `cells` that a criterion cannot tell from each other.
pub(crate) fn alike(cells: &[(u64, CalcValue)]) -> Alike {
    #[derive(PartialEq, Eq, Hash)]
    enum Same<'a> {
        Number(u64, bool),
        Text(&'a [u16]),
        Logical(bool),
        Error(WorksheetErrorCode),
        Itself(usize),
    }
    let mut groups = std::collections::HashMap::new();
    let group = cells.iter().enumerate().map(|(index, (_, value))| {
        let same = match value.core_ref() {
            CoreRef::Number(n) => Same::Number(n.to_bits(), value.is_excel_overflow()),
            CoreRef::Text(text) => Same::Text(text.utf16_code_units()),
            CoreRef::Logical(b) => Same::Logical(b),
            CoreRef::Error(code) => Same::Error(code),
            CoreRef::Empty | CoreRef::Missing | CoreRef::Array(_) | CoreRef::Reference(_) => Same::Itself(index),
        };
        let next = groups.len() as u32;
        *groups.entry(same).or_insert(next)
    });
    let group = group.collect();
    Alike::new(group, groups.len())
}

/// Reads a criteria range, whose cells may be `known`, into its verdicts under `criterion`; with `kept`, also keeps the cells
/// a target uses, when the target is this range. When a cell of it is not worked out yet, only the rows
/// that the criteria `before` it leave open are read ([`open_cells`]).
fn verdicts(
    site: &Site<'_>,
    services: &mut EvalServices<'_>,
    range: Range,
    known: Option<Arc<HeldCells>>,
    criterion: &Criterion,
    before: &[Verdicts],
    mut kept: Option<&mut Vec<(u64, Used)>>,
) -> Step<Verdicts> {
    let mut held: Vec<(u64, Match)> = Vec::new();
    let keep = |kept: Option<&mut Vec<(u64, Used)>>, value: &CalcValue, at: u64| -> Step<()> {
        if let Some(kept) = kept
            && let Some(cell) = used(site, range.index, value)?
        {
            kept.push((at, cell));
        }
        Ok(())
    };
    // Of the cells of an earlier read, those that hold the same value are tested once.
    if let Some(known) = known.or_else(|| held_cells(services, range)) {
        held.reserve_exact(known.cells().len());
        let alike = known.alike();
        let mut tested = vec![None; alike.groups()];
        for ((at, value), group) in known.cells().iter().zip(&alike.group) {
            let tested = &mut tested[*group as usize];
            let verdict = match *tested {
                Some(verdict) => verdict,
                None => *tested.insert(criterion.verdict(site, range.index, value)?),
            };
            held.push((*at, verdict));
            keep(kept.as_deref_mut(), value, *at)?;
        }
    } else {
        let take = |at: u64, value: &CalcValue, held: &mut Vec<(u64, Match)>, kept: Option<&mut Vec<(u64, Used)>>| {
            held.push((at, criterion.verdict(site, range.index, value)?));
            keep(kept, value, at)
        };
        let read = read_range(site, services, range, !before.is_empty(), &mut |at, value| {
            take(at, value, &mut held, kept.as_deref_mut())
        });
        match read {
            Err(Exit::Fault(FunctionFault::ReferenceUnreadable { .. })) if !before.is_empty() => {
                held.clear();
                if let Some(kept) = kept.as_deref_mut() {
                    kept.clear();
                }
                open_cells(site, services, range, before, &mut |at, value| {
                    take(at, value, &mut held, kept.as_deref_mut())
                })?;
            }
            read => read?,
        }
    }
    Ok(Verdicts {
        index: range.index,
        held,
        blank: criterion.verdict(site, range.index, &CalcValue::empty())?,
    })
}

/// Reads the target range, whose cells may be `known`: the cells a matched row would use, by offset. A target cut at the
/// sheet's last column counts its offsets in the criteria range's columns ([`Range::width`]), so
/// each cell keeps its place among the criteria cells. When one of them is not worked out yet, only the
/// rows that `conditions` leave open are read ([`open_cells`]).
fn target_cells(
    site: &Site<'_>,
    services: &mut EvalServices<'_>,
    target: Range,
    known: Option<Arc<HeldCells>>,
    conditions: &[Verdicts],
) -> Step<Vec<(u64, Used)>> {
    let mut kept = Vec::new();
    let keep = |kept: &mut Vec<(u64, Used)>, at: u64, value: &CalcValue| -> Step<()> {
        if let Some(cell) = used(site, target.index, value)? {
            kept.push((at, cell));
        }
        Ok(())
    };
    if let Some(held) = known.or_else(|| held_cells(services, target)) {
        held.cells().iter().try_for_each(|(at, value)| keep(&mut kept, *at, value))?;
        return Ok(kept);
    }
    match read_range(site, services, target, true, &mut |at, value| keep(&mut kept, at, value)) {
        Err(Exit::Fault(FunctionFault::ReferenceUnreadable { .. })) => {
            kept.clear();
            open_cells(site, services, target, conditions, &mut |at, value| keep(&mut kept, at, value))?;
        }
        read => read?,
    }
    Ok(kept)
}

/// Reads of `range` only the rows that none of `conditions` rules out, calling `visit` with the offset in
/// the whole range and the value. Excel reads no other cell of a target, so a conditional sum whose range
/// holds its own cell in a row it leaves out is on no circular reference: `=SUMIF(A1:A3,"in",B1:B3)` in B3
/// beside A3 "out" follows B1 and B2, and SUMIFS, AVERAGEIF and AVERAGEIFS alike (Excel 16.0.20729, engine
/// cases other-ep-excluded-*, other-ep-conditional-* and other-ep-multi-*). Of a criteria range it reads
/// what the criteria before it leave open: `=COUNTIFS(A1:D1,"y",A2:D2,"<>")` in A2 under "n" follows its
/// edits, and with the pairs the other way round it is circular (other-ep-count-self-first and -last). A
/// cell that is left open and not worked out yet is unreadable here too: the call waits for it, or is circular.
fn open_cells(
    site: &Site<'_>,
    services: &mut EvalServices<'_>,
    range: Range,
    conditions: &[Verdicts],
    visit: &mut dyn FnMut(u64, &CalcValue) -> Step<()>,
) -> Step<()> {
    for (from, to) in open_rows(conditions, u64::from(range.area.row_count()) * u64::from(range.width)) {
        for area in areas_between(range, from, to) {
            let first = offset(range.area, range.width, area.first());
            read_range_cells(site, services, Range { area, ..range }, false, &mut |at, value| visit(first + at, value))?;
        }
    }
    Ok(())
}

/// The offsets below `size` that no criterion rules out, as runs from one offset up to another. Between
/// the cells the criteria ranges hold every row is blank and has one verdict.
fn open_rows(conditions: &[Verdicts], size: u64) -> Vec<(u64, u64)> {
    let mut held: Vec<u64> = conditions.iter().flat_map(|range| range.held.iter().map(|(at, _)| *at)).collect();
    held.sort_unstable();
    held.dedup();
    let blanks_open = conditions.iter().all(|range| range.blank != Match::No);
    let mut runs: Vec<(u64, u64)> = Vec::new();
    let mut add = |from: u64, to: u64| match runs.last_mut() {
        _ if from >= to => {}
        Some(last) if last.1 == from => last.1 = to,
        _ => runs.push((from, to)),
    };
    let mut cursors = vec![0usize; conditions.len()];
    let mut next = 0;
    for at in held {
        if blanks_open {
            add(next, at);
        }
        if !matches!(row(conditions, &mut cursors, at), Row::No) {
            add(at, at + 1);
        }
        next = at + 1;
    }
    if blanks_open {
        add(next, size);
    }
    runs
}

/// The cells of `target` at the offsets from `from` up to `to`, as at most three areas in row-major order.
fn areas_between(target: Range, from: u64, to: u64) -> Vec<GridArea> {
    let width = u64::from(target.width);
    let place = |at: u64| ((at / width) as u32, (at % width) as u32);
    let ((top, left), (bottom, right)) = (place(from), place(to - 1));
    let full = target.width - 1;
    let parts = if top == bottom {
        vec![(top, bottom, left, right)]
    } else {
        // A part of the first row, the whole rows, and a part of the last.
        let (head, tail) = (u32::from(left > 0), u32::from(right < full));
        let mut parts = Vec::with_capacity(3);
        if head > 0 {
            parts.push((top, top, left, full));
        }
        if top + head + tail <= bottom {
            parts.push((top + head, bottom - tail, 0, full));
        }
        if tail > 0 {
            parts.push((bottom, bottom, 0, right));
        }
        parts
    };
    let (rows, columns) = target.shape();
    let first = target.area.first();
    parts
        .into_iter()
        .filter(|&(top, _, left, _)| top < rows && left < columns)
        .map(|(top, bottom, left, right)| {
            let key = |row: u32, column: u32| {
                CellKey::new(first.sheet(), first.row() + row, first.column() + column).expect("a cell of the target")
            };
            GridArea::new(key(top, left), key(bottom.min(rows - 1), right.min(columns - 1))).expect("an area of the target")
        })
        .collect()
}

/// What a target cell gives a matched row: a number, an error, or nothing (text, logicals and
/// blank cells are skipped).
fn used(site: &Site<'_>, index: usize, value: &CalcValue) -> Step<Option<Used>> {
    match value.core_ref() {
        CoreRef::Number(_) if value.is_excel_overflow() => Ok(Some(Used::Overflow(value.clone()))),
        CoreRef::Number(n) => Ok(Some(Used::Number(
            site.argument(index, coerce::operand(n))?,
        ))),
        CoreRef::Error(code) => Ok(Some(Used::Error(code))),
        CoreRef::Text(_) | CoreRef::Logical(_) | CoreRef::Empty | CoreRef::Missing => Ok(None),
        CoreRef::Array(_) | CoreRef::Reference(_) => Err(site.not_modelled(Some(index))),
    }
}

// ---------------------------------------------------------------------------------------------
// The criteria language.

/// A cell's verdict under a criterion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CriterionVerdict {
    /// The cell passes the criterion.
    Yes,
    /// The cell fails the criterion.
    No,
    /// Excel's verdict needs a rule that is not modelled.
    Unknown,
}

pub(super) type Match = CriterionVerdict;

impl CriterionVerdict {
    fn of(holds: bool) -> Self {
        if holds { Match::Yes } else { Match::No }
    }

    fn negated(self) -> Self {
        match self {
            Match::Yes => Match::No,
            Match::No => Match::Yes,
            Match::Unknown => Match::Unknown,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Op {
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

impl Op {
    fn holds(self, ordering: Ordering) -> bool {
        match self {
            Op::Equal => ordering.is_eq(),
            Op::NotEqual => ordering.is_ne(),
            Op::Less => ordering.is_lt(),
            Op::LessOrEqual => ordering.is_le(),
            Op::Greater => ordering.is_gt(),
            Op::GreaterOrEqual => ordering.is_ge(),
        }
    }

    fn is_equality(self) -> bool {
        matches!(self, Op::Equal | Op::NotEqual)
    }
}

/// A criterion as read from its argument.
#[derive(Debug)]
pub(super) enum Criterion {
    /// `""`: blank cells and empty text.
    BlankOrEmptyText,
    /// `=`: blank cells.
    Blank,
    /// `<>`: every cell but a blank one.
    NotBlank,
    /// `<`, `<=`, `>` or `>=` with no operand: no cell.
    Never,
    /// An error named by a spelling the formula language does not write (#SPILL!, #CALC!,
    /// #FIELD! and the others, in any case): it equals no cell, so `<>` meets every cell and the
    /// other operators none.
    Unwritten(Op),
    /// Numeric criterion; the flag records whether the operand is a qualified overflow encoding.
    Number(Op, f64, bool),
    Logical(Op, bool),
    Error(Op, WorksheetErrorCode),
    /// Text, its escapes resolved: equality, or an order.
    Text(Op, Vec<u16>),
    /// A wildcard pattern ([`wildcard`]): equality only.
    Pattern(Op, Pattern),
    /// How a text begins: its first units, as many as these, equal these as = compares texts.
    Beginning(Vec<u16>),
}

/// The error literals a criterion may name, as the formula language spells them. Another error's
/// spelling names no value: `"#SPILL!"` or `"#CALC!"` meets no cell, neither the error nor the
/// text ([`Criterion::Unwritten`]; Excel 16.0.20625, 2026-12-16: SUMIF over #SPILL!, 5, #CALC!,
/// #DIV/0! and #N/A with criterion "#SPILL!" or "#CALC!" adds nothing, "<>#CALC!" every row,
/// "#BUSY!", "<#BUSY!", "<#FIELD!" and ">#BLOCKED!" nothing; COUNTIF over #DIV/0!, the text
/// #CALC!, #FIELD!, #CALC!, the text #CALC!zz and the text #FIELD! counts 0 for "#CALC!", "#calc!",
/// "=#CALC!", ">#CALC!" and "#FIELD!", 6 for "<>#CALC!" and "<>#FIELD!", 2 for "#CALC!*"), while
/// "<#GETTING_DATA" adds the #DIV/0! and #N/A rows.
const ERROR_CRITERIA: [(&str, WorksheetErrorCode); 8] = [
    ("#NULL!", WorksheetErrorCode::Null),
    ("#DIV/0!", WorksheetErrorCode::Div0),
    ("#VALUE!", WorksheetErrorCode::Value),
    ("#REF!", WorksheetErrorCode::Ref),
    ("#NAME?", WorksheetErrorCode::Name),
    ("#NUM!", WorksheetErrorCode::Num),
    ("#N/A", WorksheetErrorCode::NA),
    ("#GETTING_DATA", WorksheetErrorCode::GettingData),
];

/// Excel's other errors, which the formula language does not write: a criterion spelling one
/// meets no cell ([`Criterion::Unwritten`]). Excel 16.0.20625 (lookup r3b/ERRTEXT, 2026-12-17,
/// over twenty cells each holding one of these spellings as text): COUNTIF with "#UNKNOWN!",
/// "#PYTHON!", "#TIMEOUT!", "#BLOCKED!", "#CONNECT!", "#BUSY!", "#FIELD!", "#CALC!", "#SPILL!",
/// "#unknown!" or "#Python!" counts 0 and with "<>" before it 20, while "#EXTERNAL!", "#LOCKED!",
/// "#FOO!", "#UNKNOWN", "#N/A!" and "#GETTING_DATA!" are text and count their one cell.
const UNWRITTEN_ERRORS: [&str; 9] = [
    "#SPILL!", "#CALC!", "#FIELD!", "#BLOCKED!", "#CONNECT!", "#BUSY!", "#UNKNOWN!", "#PYTHON!",
    "#TIMEOUT!",
];

/// The order an ordering criterion compares errors in: the literals' order, then the errors Excel
/// added after #N/A in XMATCH's order (Excel 16.0.20625, 2026-12-16, over the same cells:
/// ">#N/A" adds the #SPILL! and #CALC! rows, "<#N/A" the #DIV/0! row, ">#NULL!" every error
/// row). Where #BUSY!, #BLOCKED! and #CONNECT! fall is not known.
const ERROR_ORDER: [WorksheetErrorCode; 11] = [
    WorksheetErrorCode::Null,
    WorksheetErrorCode::Div0,
    WorksheetErrorCode::Value,
    WorksheetErrorCode::Ref,
    WorksheetErrorCode::Name,
    WorksheetErrorCode::Num,
    WorksheetErrorCode::NA,
    WorksheetErrorCode::GettingData,
    WorksheetErrorCode::Spill,
    WorksheetErrorCode::Field,
    WorksheetErrorCode::Calc,
];

const TRUE_TEXT: &str = "TRUE";
const FALSE_TEXT: &str = "FALSE";

fn spells(units: &[u16], word: &str) -> bool {
    units.len() == word.len()
        && units.iter().zip(word.bytes()).all(|(&unit, byte)| {
            u8::try_from(unit).is_ok_and(|unit| unit.to_ascii_uppercase() == byte)
        })
}

/// The criterion argument at `index`, dereferenced when it is a reference to one cell.
fn criterion(
    site: &Site<'_>,
    services: &mut EvalServices<'_>,
    index: usize,
    argument: &CalcValue,
) -> Step<Criterion> {
    let dereferenced;
    let value = match argument.core_ref() {
        CoreRef::Reference(reference) => {
            // A reference of several areas reads as #VALUE!, which finds the #VALUE! cells
            // (Excel 16.0.20625, 2026-12-16: SUMIF, COUNTIF, COUNTIFS, SUMIFS and AVERAGEIF over
            // #VALUE!, 1, 3, blank, 0 with criterion (A1,B1) or (A1:A2,B1:B2) take the #VALUE!
            // row alone).
            let [area] = reference.areas() else {
                return Ok(Criterion::Error(Op::Equal, WorksheetErrorCode::Value));
            };
            if area.cell_count() != 1 {
                // A criterion of several cells lifts the function over them: not modelled.
                return Err(site.not_modelled(Some(index)));
            }
            let mut found = CalcValue::empty();
            read_range(
                site,
                services,
                Range::of(index, *area),
                false,
                &mut |_, value| {
                    found = value.clone();
                    Ok(())
                },
            )?;
            dereferenced = found;
            &dereferenced
        }
        _ => argument,
    };
    // A LAMBDA asks for no cell's value (Excel 16.0.20625, 2026-12-16:
    // `=SUMIF(B1:B3,LAMBDA(x,x),C1:C3)` is 0 over a #CALC! cell, `=COUNTIF(A1:B4,LAMBDA(x,x))` 0).
    if value.callable_value().is_some() {
        return Ok(Criterion::Never);
    }
    match value.core_ref() {
        CoreRef::Number(n) if value.is_excel_overflow() => {
            Ok(Criterion::Number(Op::Equal, n, true))
        }
        CoreRef::Number(n) => Ok(Criterion::Number(
            Op::Equal,
            site.argument(index, coerce::operand(n))?,
            false,
        )),
        CoreRef::Logical(b) => Ok(Criterion::Logical(Op::Equal, b)),
        CoreRef::Error(code) => Ok(Criterion::Error(Op::Equal, code)),
        // An empty cell given as the criterion, and an omitted criterion, are the value 0.
        CoreRef::Empty | CoreRef::Missing => Ok(Criterion::Number(Op::Equal, 0.0, false)),
        CoreRef::Text(text) => criterion_text(site, index, text.utf16_code_units(), true),
        CoreRef::Array(_) | CoreRef::Reference(_) => Err(site.not_modelled(Some(index))),
    }
}

/// A criteria cell of a database function (DSUM and the others): a blank cell sets no condition
/// (`None`); text with no operator that is neither a number nor a logical matches the cells
/// whose text begins with it, as Microsoft's database function pages state; anything else is read
/// as a criterion of the *IFS functions.
pub(super) fn database_criterion(
    site: &Site<'_>,
    index: usize,
    value: &CalcValue,
) -> Step<Option<Criterion>> {
    let spelled: Vec<u16>;
    let units = match value.core_ref() {
        CoreRef::Empty | CoreRef::Missing => return Ok(None),
        // Empty text is a beginning every text has: it meets the text cells, blank cells not
        // (Excel 16.0.20625, 2026-12-16: over W "", 5 and blanks, `=DCOUNTA(A1:C6,,I1:I2)` with
        // I2 empty text is 1, and so is `=DCOUNT(A:C,,I1:I2)`).
        CoreRef::Text(text) if text.len_utf16_code_units() == 0 => {
            return Ok(Some(Criterion::Beginning(Vec::new())));
        }
        CoreRef::Text(text) => text.utf16_code_units(),
        // An error cell is read as its spelling: an error the formula language writes asks for
        // that error, as an *IFS criterion does, and #SPILL!, #FIELD!, #CALC! and the others are
        // text (Excel 16.0.20625, 2026-12-16: #N/A under Qty over 1, 2, blank and 5 makes DSUM 0
        // and DGET #VALUE!; under K over #DIV/0!, #N/A, #FIELD! and #CALC! cells, #DIV/0! and
        // #N/A each find their record, #FIELD! and #CALC! none).
        CoreRef::Error(code) => {
            spelled = code.excel_spelling().encode_utf16().collect();
            &spelled
        }
        _ => return database_value_criterion(site, index, value).map(Some),
    };
    let written = [b'<', b'>', b'='].iter().any(|&b| units[0] == u16::from(b));
    let criterion = criterion_text(site, index, units, false)?;
    Ok(Some(match criterion {
        Criterion::Text(Op::Equal, literal) if !written => {
            Criterion::Beginning(literal)
        }
        Criterion::Pattern(Op::Equal, pattern) if !written => {
            Criterion::Pattern(Op::Equal, pattern.then_anything())
        }
        other => other,
    }))
}

/// A criteria cell holding a number or a logical: that value.
fn database_value_criterion(site: &Site<'_>, index: usize, value: &CalcValue) -> Step<Criterion> {
    match value.core_ref() {
        CoreRef::Number(n) if value.is_excel_overflow() => Ok(Criterion::Number(Op::Equal, n, true)),
        CoreRef::Number(n) => Ok(Criterion::Number(
            Op::Equal,
            site.argument(index, coerce::operand(n))?,
            false,
        )),
        CoreRef::Logical(b) => Ok(Criterion::Logical(Op::Equal, b)),
        _ => Err(site.not_modelled(Some(index))),
    }
}

/// An error's place in [`ERROR_ORDER`], when it has one.
fn rank(code: WorksheetErrorCode) -> Option<usize> {
    ERROR_ORDER.iter().position(|known| *known == code)
}

/// A criterion written as text; see the module documentation. `bounded` applies the *IFS
/// functions' [`LONGEST_TEXT`]; a database function's criteria cell has no such bound (Excel
/// 16.0.20625 reads a 300-digit number text there, dc-lglmn).
fn criterion_text(
    site: &Site<'_>,
    index: usize,
    units: &[u16],
    bounded: bool,
) -> Step<Criterion> {
    if bounded && units.len() > LONGEST_TEXT {
        return Err(Exit::Error(WorksheetErrorCode::Value));
    }
    let starts = |prefix: &str| {
        units.len() >= prefix.len()
            && units
                .iter()
                .zip(prefix.bytes())
                .all(|(&u, b)| u == u16::from(b))
    };
    let (op, written, rest) = if starts("<=") {
        (Op::LessOrEqual, true, &units[2..])
    } else if starts(">=") {
        (Op::GreaterOrEqual, true, &units[2..])
    } else if starts("<>") {
        (Op::NotEqual, true, &units[2..])
    } else if starts("<") {
        (Op::Less, true, &units[1..])
    } else if starts(">") {
        (Op::Greater, true, &units[1..])
    } else if starts("=") {
        (Op::Equal, true, &units[1..])
    } else {
        (Op::Equal, false, units)
    };
    if rest.is_empty() {
        return Ok(match (op, written) {
            (Op::Equal, false) => Criterion::BlankOrEmptyText,
            (Op::Equal, true) => Criterion::Blank,
            (Op::NotEqual, _) => Criterion::NotBlank,
            _ => Criterion::Never,
        });
    }
    if let Some(&(_, code)) = ERROR_CRITERIA
        .iter()
        .find(|(spelling, _)| spells(rest, spelling))
    {
        return Ok(Criterion::Error(op, code));
    }
    if UNWRITTEN_ERRORS.iter().any(|spelling| spells(rest, spelling)) {
        return Ok(Criterion::Unwritten(op));
    }
    // A criterion is a wildcard pattern when it holds * or ?; then ~ takes any next character
    // literally and a final ~ is dropped. Without them it is plain text, a ~ included (Excel
    // 16.0.20527, dc-971p.37: =a~~ matches a~~ while =a~~* matches text beginning a~; Excel 16.0,
    // 2026-12-16, sweep280 text/tilde.txt: ~a* matches what a* does, *~ every text, ~~a only ~~a).
    if op.is_equality() && wildcard::has_wildcard(rest) {
        return Ok(Criterion::Pattern(op, Pattern::wildcards(rest)));
    }
    // No number is written with a ~.
    if op.is_equality() && rest.contains(&u16::from(b'~')) {
        return Ok(Criterion::Text(op, rest.to_vec()));
    }
    // VALUE reads "€5" as 5 under every region, a criterion under none, de-DE included: COUNTIF(5,"€5") is 0
    // (docs/research/locale-regions-2026-12-23).
    if rest.contains(&0x20AC) {
        return Ok(Criterion::Text(op, rest.to_vec()));
    }
    let operand = CalcValue::text(ExcelText::from_utf16_code_units(rest.to_vec()));
    let number = if bounded {
        site.number_argument(index, &operand)
    } else {
        site.unbounded_number_argument(index, &operand)
    };
    match number {
        Ok(n) => Ok(Criterion::Number(op, n, false)),
        // Text that reads as no number: no digit, out of the range Excel reads, or a word outside
        // the words coercion's measured list lets number text hold (such as the label 2016-17
        // Winter).
        Err(Exit::Error(_)) => {
            let logical = if spells(rest, TRUE_TEXT) {
                Some(true)
            } else if spells(rest, FALSE_TEXT) {
                Some(false)
            } else {
                None
            };
            Ok(match logical {
                Some(b) => Criterion::Logical(op, b),
                None => Criterion::Text(op, rest.to_vec()),
            })
        }
        Err(exit) => Err(exit),
    }
}

/// A comparison's step as a verdict: a refusal as not modelled is an unknown verdict, and any
/// other fault (ExactUnavailable) stops the call.
fn decided(step: Step<bool>) -> Step<Match> {
    match step {
        Ok(holds) => Ok(Match::of(holds)),
        Err(Exit::Fault(FunctionFault::NotImplemented { .. })) => Ok(Match::Unknown),
        Err(exit) => Err(exit),
    }
}

impl Criterion {
    /// The verdict of a cell of the range at argument `index` holding `value` (Empty for a blank
    /// cell).
    pub(super) fn verdict(&self, site: &Site<'_>, index: usize, value: &CalcValue) -> Step<Match> {
        if let CoreRef::Number(n) = value.core_ref()
            && !value.is_excel_overflow()
        {
            site.argument(index, coerce::operand(n))?;
        }
        let blank = matches!(value.core_ref(), CoreRef::Empty | CoreRef::Missing);
        match self {
            Criterion::BlankOrEmptyText => Ok(Match::of(
                blank
                    || value
                        .as_text()
                        .is_some_and(|t| t.len_utf16_code_units() == 0),
            )),
            Criterion::Blank => Ok(Match::of(blank)),
            Criterion::NotBlank => Ok(Match::of(!blank)),
            Criterion::Never => Ok(Match::No),
            Criterion::Unwritten(op) => Ok(Match::of(*op == Op::NotEqual)),
            Criterion::Number(op, operand, operand_overflow) => {
                let cell = match value.core_ref() {
                    CoreRef::Number(n) => Some((n, value.is_excel_overflow())),
                    // Text is never a number to an ordering or to <>; only = reads it as one.
                    CoreRef::Text(_) if *op != Op::Equal => None,
                    CoreRef::Text(_) => match site.number_argument(index, value) {
                        Ok(n) => Some((n, false)),
                        // Text that reads as no number (see the criterion's operand above).
                        Err(Exit::Error(_)) => None,
                        Err(exit) => return decided(Err(exit)),
                    },
                    _ => None,
                };
                let verdict = match cell {
                    Some((n, cell_overflow)) => decided(
                        comparison::criteria_numbers(
                            site,
                            n,
                            cell_overflow,
                            *operand,
                            *operand_overflow,
                        )
                        .map(|ordering| op.holds(ordering)),
                    )?,
                    None => Match::of(*op == Op::NotEqual),
                };
                Ok(verdict)
            }
            // Text never meets a logical criterion, even text spelling TRUE or FALSE in any case,
            // and <> counts it (Excel 16.0.20625, lane fxo4 2026-12-12: SUMIF, COUNTIF, the IFS
            // functions and the twelve D functions over the texts TRUE, true, True, FALSE, false
            // and =TRUE, against TRUE, FALSE and their texts under each operator, dc-hq44o).
            Criterion::Logical(op, operand) => Ok(match value.core_ref() {
                CoreRef::Logical(b) => Match::of(op.holds(b.cmp(operand))),
                _ => Match::of(*op == Op::NotEqual),
            }),
            Criterion::Error(op, operand) => Ok(match value.core_ref() {
                CoreRef::Error(code) => {
                    let ordering = if code == *operand {
                        Some(Ordering::Equal)
                    } else if op.is_equality() {
                        Some(Ordering::Less)
                    } else {
                        rank(code)
                            .zip(rank(*operand))
                            .map(|(code, operand)| code.cmp(&operand))
                    };
                    ordering.map_or(Match::Unknown, |ordering| Match::of(op.holds(ordering)))
                }
                // Text spelling an error literal is text: it never meets an error criterion
                // (Excel 16.0.20625, lane fxc1 2026-12-11: SUMIF over the text "#VALUE!" and the
                // error #VALUE! with criterion "#VALUE!" adds the error's row alone, "<>#VALUE!"
                // every other row, "<#VALUE!" no text).
                _ => Match::of(*op == Op::NotEqual),
            }),
            Criterion::Text(op, operand) => {
                let Some(text) = value.as_text() else {
                    return Ok(Match::of(*op == Op::NotEqual));
                };
                // A text longer than 255 characters compares as any text does (Excel 16.0.20625,
                // lane fxc1 2026-12-11: 256 and 300 x's against ">"&REPT("x",254), "<y" and a
                // 255-x criterion).
                let units = text.utf16_code_units();
                let want = if op.is_equality() {
                    Want::Equality
                } else {
                    Want::Order
                };
                Ok(match comparison::texts(units, operand, want) {
                    Ok(ordering) => Match::of(op.holds(ordering)),
                    Err(_) => Match::Unknown,
                })
            }
            Criterion::Pattern(op, pattern) => {
                let equal = match value.as_text() {
                    None => Match::No,
                    Some(text) => match pattern.matches(text.utf16_code_units()) {
                        Ok(matched) => Match::of(matched),
                        Err(_) => Match::Unknown,
                    },
                };
                Ok(equality(*op, equal))
            }
            // Excel 16.0.20625 (sweep280 db2.txt and db5.txt, 2026-12-17): "ss" finds ß and sst but
            // "ß" not sst, "aa" does not find a and U+30FC where COUNTIF's "aa*" does, "ssx" finds
            // ßx, e with a combining acute does not find é before x, and a soft hyphen counts as a
            // unit of the beginning.
            Criterion::Beginning(beginning) => Ok(match value.as_text() {
                None => Match::No,
                Some(text) => {
                    let units = text.utf16_code_units();
                    let first = &units[..units.len().min(beginning.len())];
                    match comparison::texts(first, beginning, comparison::Want::Equality) {
                        Ok(order) => Match::of(order.is_eq()),
                        Err(_) => Match::Unknown,
                    }
                }
            }),
        }
    }
}

/// An equality verdict under `op`, which is = or <>.
fn equality(op: Op, equal: Match) -> Match {
    if op == Op::NotEqual {
        equal.negated()
    } else {
        equal
    }
}

#[cfg(test)]
mod excel_criteria_tests {
    use super::{Range, areas_between};
    use crate::FunctionFault;
    use crate::call::{CellReader, PreparedArguments, Unreadable};
    use crate::value::{CalcValue, CellKey, ExcelText, GridArea, IdAllocator, NumericMode, ReferenceLike, SheetId, WorksheetErrorCode};
    use crate::{EvalServices, FunctionCallScratch, Notation, catalogue, invoke};
    use std::ops::ControlFlow;

    struct Sheet(Vec<(CellKey, CalcValue)>);

    impl CellReader for Sheet {
        fn read_area(
            &mut self,
            area: GridArea,
            visit: &mut dyn FnMut(CellKey, &CalcValue) -> ControlFlow<()>,
        ) -> Result<(), Unreadable> {
            for (key, value) in &self.0 {
                if area.contains(*key) && visit(*key, value).is_break() {
                    break;
                }
            }
            Ok(())
        }

        fn subtotal_exclusions(&mut self, _: GridArea) -> Option<crate::call::SubtotalExclusions> {
            None
        }
    }

    struct Given(Vec<CalcValue>);

    impl PreparedArguments for Given {
        fn count(&self) -> usize {
            self.0.len()
        }
        fn argument(&mut self, index: usize) -> CalcValue {
            self.0[index].clone()
        }
    }

    fn text(s: &str) -> CalcValue {
        CalcValue::text(ExcelText::from_interop_assignment(s))
    }

    /// Excel 16.0.20625 through Touchstone (lane fxc1, 2026-12-11; dc-dcyl4, quirks G013 and G014):
    /// A1:A8 hold the text "#VALUE!", the error #VALUE!, #N/A, the text "#N/A", #DIV/0!, 5, 255
    /// x's and 256 x's; B1:B8 hold 10, 20, 40, ..., 1280.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn sumif_reads_error_look_alike_text_and_long_text_as_text() {
        let sheet = IdAllocator::<SheetId>::new().issue().unwrap();
        let at = |row: u32, column: u32| CellKey::new(sheet, row, column).unwrap();
        let column_a = [
            text("#VALUE!"),
            CalcValue::error(WorksheetErrorCode::Value),
            CalcValue::error(WorksheetErrorCode::NA),
            text("#N/A"),
            CalcValue::error(WorksheetErrorCode::Div0),
            CalcValue::number(5.0),
            text(&"x".repeat(255)),
            text(&"x".repeat(256)),
        ];
        let mut cells = Vec::new();
        for (row, value) in column_a.into_iter().enumerate() {
            cells.push((at(row as u32 + 1, 1), value));
            cells.push((at(row as u32 + 1, 2), CalcValue::number(10.0 * f64::from(1u32 << row))));
        }
        let range = |column: u32| {
            CalcValue::reference(ReferenceLike::area(GridArea::new(at(1, column), at(8, column)).unwrap()))
        };
        let sumif = |criterion: CalcValue| {
            let mode = NumericMode::Fast;
            let mut reader = Sheet(cells.clone());
            let target = catalogue().resolve_surface(Notation::Call, "SUMIF").unwrap();
            invoke(
                target,
                &mut Given(vec![range(1), criterion, range(2)]),
                &mut EvalServices::with_cells(&mode, &mut reader),
                &mut FunctionCallScratch::new(),
            )
        };
        let n = |x: f64| Ok(CalcValue::number(x));
        assert_eq!(sumif(text("#VALUE!")), n(20.0));
        assert_eq!(sumif(CalcValue::error(WorksheetErrorCode::Value)), n(20.0));
        assert_eq!(sumif(text("#N/A")), n(40.0));
        assert_eq!(sumif(text("<>#VALUE!")), n(2530.0));
        assert_eq!(sumif(text("<#VALUE!")), n(160.0));
        assert_eq!(sumif(text(&"x".repeat(255))), n(640.0));
        assert_eq!(sumif(text("x*")), n(1920.0));
        assert_eq!(sumif(text("#*")), n(90.0));
        assert_eq!(sumif(text(&"x".repeat(256))), Ok(CalcValue::error(WorksheetErrorCode::Value)));
    }

    /// A reader that counts how often each area is read.
    struct Counted(Sheet, Vec<GridArea>);

    impl CellReader for Counted {
        fn read_area(
            &mut self,
            area: GridArea,
            visit: &mut dyn FnMut(CellKey, &CalcValue) -> ControlFlow<()>,
        ) -> Result<(), Unreadable> {
            self.1.push(area);
            self.0.read_area(area, visit)
        }

        fn subtotal_exclusions(&mut self, _: GridArea) -> Option<crate::call::SubtotalExclusions> {
            None
        }
    }

    /// A call given several criteria gives what a call for each gives, and reads a range once
    /// (dc-h25d7.6).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn several_criteria_give_what_each_gives_and_read_a_range_once() {
        let sheet = IdAllocator::<SheetId>::new().issue().unwrap();
        let at = |row: u32, column: u32| CellKey::new(sheet, row, column).unwrap();
        let held = [
            CalcValue::number(1.0), text("a"), CalcValue::number(2.0), text("1"), CalcValue::logical(true),
            CalcValue::error(WorksheetErrorCode::NA), text("A"), text(""), CalcValue::number(-1.0),
            // Values held twice, and values that differ from others in kind, case or sign alone.
            text("a"), text(""), CalcValue::number(1.0), CalcValue::logical(false), CalcValue::logical(true),
            CalcValue::error(WorksheetErrorCode::Div0), CalcValue::error(WorksheetErrorCode::NA), text("b"),
            CalcValue::number(0.0), CalcValue::number(-0.0), text("TRUE"), text("#N/A"), text("b"),
        ];
        // C holds an error in the row of the text "1", which a matched row of SUMIF gives back.
        let mut cells = Vec::new();
        for (row, value) in held.iter().enumerate() {
            let row = row as u32 + 1;
            cells.push((at(row, 1), value.clone()));
            cells.push((at(row, 2), CalcValue::number(f64::from(row))));
            cells.push((at(row, 3), if row == 4 { CalcValue::error(WorksheetErrorCode::Div0) } else { CalcValue::number(1.5) }));
        }
        let range = |column: u32, last: u32| {
            CalcValue::reference(ReferenceLike::area(GridArea::new(at(1, column), at(last, column)).unwrap()))
        };
        let run = |name: &str, given: Vec<CalcValue>| {
            let mut reader = Counted(Sheet(cells.clone()), Vec::new());
            let value = invoke(
                catalogue().resolve_surface(Notation::Call, name).unwrap(),
                &mut Given(given),
                &mut EvalServices::with_cells(&NumericMode::Fast, &mut reader),
                &mut FunctionCallScratch::new(),
            );
            (value.unwrap(), reader.1)
        };
        let mut criteria = held.to_vec();
        criteria.extend([text(">0"), text("<>a"), text("*"), text("="), CalcValue::empty(), text(">x")]);
        let list = CalcValue::array(
            crate::value::CalcArray::from_rows(criteria.iter().map(|value| vec![value.clone()]).collect()).unwrap(),
        );
        // The function, and its arguments around the criterion: A1:A25 has blank cells at its end.
        let calls: [(&str, Vec<CalcValue>, Vec<CalcValue>, usize); 7] = [
            ("COUNTIF", vec![range(1, 25)], vec![], 1),
            ("SUMIF", vec![range(1, 22)], vec![range(3, 22)], 2),
            ("SUMIF", vec![range(2, 22)], vec![], 1),
            ("AVERAGEIF", vec![range(1, 22)], vec![range(2, 22)], 2),
            ("COUNTIFS", vec![range(2, 22), text(">2"), range(1, 22)], vec![], 2),
            ("SUMIFS", vec![range(1, 22), range(1, 22)], vec![], 1),
            ("MAXIFS", vec![range(3, 22), range(1, 22)], vec![range(2, 22), text("<20")], 3),
        ];
        for (name, before, after, ranges) in calls {
            let call = |criterion: CalcValue| run(name, [before.clone(), vec![criterion], after.clone()].concat());
            let (together, reads) = call(list.clone());
            let together = together.as_array().unwrap().clone();
            for (row, criterion) in criteria.iter().enumerate() {
                assert_eq!(together.get(row, 0), Some(&call(criterion.clone()).0), "{name} {criterion:?}");
            }
            assert_eq!(reads.len(), ranges, "{name} read {reads:?}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_run_of_offsets_is_its_part_rows_and_its_whole_rows() {
        let sheet = IdAllocator::<SheetId>::new().issue().unwrap();
        let key = |row, column| CellKey::new(sheet, row, column).unwrap();
        // Three columns and four rows from B2; the criteria range has `width` columns.
        let parts = |width, from, to| {
            let target = Range { index: 2, area: GridArea::new(key(2, 2), key(5, 4)).unwrap(), width };
            areas_between(target, from, to)
                .iter()
                .map(|area| (area.first().row(), area.first().column(), area.last().row(), area.last().column()))
                .collect::<Vec<_>>()
        };
        assert_eq!(parts(3, 0, 12), [(2, 2, 5, 4)]);
        assert_eq!(parts(3, 4, 5), [(3, 3, 3, 3)]);
        assert_eq!(parts(3, 1, 5), [(2, 3, 2, 4), (3, 2, 3, 3)]);
        assert_eq!(parts(3, 2, 10), [(2, 4, 2, 4), (3, 2, 4, 4), (5, 2, 5, 2)]);
        assert_eq!(parts(3, 3, 9), [(3, 2, 4, 4)]);
        // Of a target cut at the sheet's last column the offsets past its own columns are left out.
        assert_eq!(parts(5, 3, 7), [(3, 2, 3, 3)]);
    }

    /// A sheet that can't give the cells still being worked out.
    struct Working(Sheet, Vec<CellKey>);
    impl CellReader for Working {
        fn read_area(
            &mut self,
            area: GridArea,
            visit: &mut dyn FnMut(CellKey, &CalcValue) -> ControlFlow<()>,
        ) -> Result<(), Unreadable> {
            if self.1.iter().any(|key| area.contains(*key)) {
                return Err(Unreadable);
            }
            self.0.read_area(area, visit)
        }
        fn subtotal_exclusions(&mut self, _: GridArea) -> Option<crate::call::SubtotalExclusions> {
            None
        }
    }

    /// See [`open_cells`].
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_target_cell_that_is_left_out_need_not_be_worked_out() {
        let sheet = IdAllocator::<SheetId>::new().issue().unwrap();
        let at = |row: u32, column: u32| CellKey::new(sheet, row, column).unwrap();
        let range = |column: u32| {
            CalcValue::reference(ReferenceLike::area(GridArea::new(at(1, column), at(6, column)).unwrap()))
        };
        // A: in, in, out, blank, in, blank. B holds 1, 2, 4, 8, 16, 32, and B3 or B6 is being worked out.
        let mut cells = Vec::new();
        for (row, name) in [Some("in"), Some("in"), Some("out"), None, Some("in"), None].into_iter().enumerate() {
            let row = row as u32 + 1;
            cells.extend(name.map(|name| (at(row, 1), text(name))));
            cells.push((at(row, 2), CalcValue::number(f64::from(1u32 << (row - 1)))));
        }
        let run = |name: &str, given: Vec<CalcValue>, working: &[u32]| {
            let mut reader = Working(Sheet(cells.clone()), working.iter().map(|row| at(*row, 2)).collect());
            invoke(
                catalogue().resolve_surface(Notation::Call, name).unwrap(),
                &mut Given(given),
                &mut EvalServices::with_cells(&NumericMode::Fast, &mut reader),
                &mut FunctionCallScratch::new(),
            )
        };
        let sumif = |criterion: &str, working: &[u32]| run("SUMIF", vec![range(1), text(criterion), range(2)], working);
        let n = |x: f64| Ok(CalcValue::number(x));
        assert_eq!(sumif("in", &[3]), n(19.0));
        assert_eq!(sumif("in", &[3, 4, 6]), n(19.0));
        assert_eq!(sumif("<>in", &[1, 2, 5]), n(44.0));
        assert_eq!(sumif("=", &[3]), n(40.0));
        assert_eq!(run("SUMIFS", vec![range(2), range(1), text("in")], &[3]), n(19.0));
        assert_eq!(run("AVERAGEIFS", vec![range(2), range(1), text("in")], &[6]), n(19.0 / 3.0));
        // Of a range that is tested, the criteria before it decide what is read.
        let first = vec![range(1), text("in"), range(2), text(">1")];
        let last = vec![range(2), text(">1"), range(1), text("in")];
        assert_eq!(run("COUNTIFS", first.clone(), &[3]), n(2.0));
        assert_eq!(run("SUMIFS", [vec![range(2)], first.clone()].concat(), &[3, 4]), n(18.0));
        // A selected cell is waited for, and the range that is tested first is read whole.
        for waits in [run("COUNTIFS", first, &[2]), run("COUNTIFS", last, &[3])] {
            assert!(matches!(waits, Err(FunctionFault::ReferenceUnreadable { .. })), "{waits:?}");
        }
        for waits in [sumif("out", &[3]), sumif("<>in", &[6]), run("SUMIF", vec![range(2), text(">0")], &[3])] {
            assert!(matches!(waits, Err(FunctionFault::ReferenceUnreadable { .. })), "{waits:?}");
        }
    }
}
